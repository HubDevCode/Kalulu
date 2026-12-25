//! La cronologia: i brani ascoltati, divisi per giorno come in Meld.

use kalulu_lang::{tr, trf};
use super::*;
use chrono::{Datelike, Local, NaiveDate, TimeZone};
use kalulu_data::HistoryEntry;

const STEP: u32 = 200;
/// Le copertine dietro al titolo.
const COLLAGE: usize = 12;

#[derive(Default)]
pub(super) struct Heard {
    all: Vec<HistoryEntry>,
    more: bool,
    chosen: HashSet<i64>,
    turn: u64,
}

pub(super) fn connect(app: &App) {
    let past = app.global::<Past>();
    past.on_load(|| with(|e| e.load_past(STEP)));
    past.on_more(|| {
        with(|e| {
            let now = e.heard.borrow().all.len() as u32;
            e.load_past(now + STEP);
        })
    });
    past.on_arrange(|| with(|e| e.show_past()));
    past.on_play(|key| {
        with(|e| {
            let song = e.heard.borrow().all.iter().find(|h| h.id.to_string() == key.as_str()).map(|h| h.song.clone());
            if let Some(song) = song {
                e.deck.play_radio(song);
            }
        })
    });
    past.on_is_picked(|key, _| {
        let mut on = false;
        with(|e| on = key.parse().is_ok_and(|id| e.heard.borrow().chosen.contains(&id)));
        on
    });
    past.on_pick(|key| {
        with(|e| {
            if let Ok(id) = key.parse() {
                let mut heard = e.heard.borrow_mut();
                if !heard.chosen.remove(&id) {
                    heard.chosen.insert(id);
                }
            }
            e.show_past_picks();
        })
    });
    past.on_pick_all(|| {
        with(|e| {
            {
                let shown: Vec<i64> = e.past_shown().iter().map(|h| h.id).collect();
                let mut heard = e.heard.borrow_mut();
                if shown.iter().all(|id| heard.chosen.contains(id)) { heard.chosen.clear() } else { heard.chosen.extend(shown) }
            }
            e.show_past_picks();
        })
    });
    past.on_pick_none(|| {
        with(|e| {
            e.heard.borrow_mut().chosen.clear();
            e.show_past_picks();
        })
    });
    past.on_remove(|key| with(|e| e.forget_past(key.parse().into_iter().collect())));
    past.on_remove_picked(|| {
        with(|e| {
            let chosen: Vec<i64> = e.heard.borrow_mut().chosen.drain().collect();
            e.forget_past(chosen);
            e.show_past_picks();
        })
    });
}

pub(super) fn day_of(at: i64) -> NaiveDate {
    Local.timestamp_millis_opt(at).single().map(|t| t.date_naive()).unwrap_or_default()
}

/// L'ora, come 18:05.
pub(super) fn clock_of(at: i64) -> String {
    Local.timestamp_millis_opt(at).single().map(|t| t.format("%H:%M").to_string()).unwrap_or_default()
}

/// Il gruppo di un ascolto: oggi, ieri, questa settimana, la scorsa, poi i mesi.
pub(super) fn period(at: NaiveDate, today: NaiveDate) -> String {
    let monday = today - chrono::Duration::days(today.weekday().num_days_from_monday().into());
    match (today - at).num_days() {
        ..=0 => tr("Today").into(),
        1 => tr("Yesterday").into(),
        _ if at >= monday => tr("This week").into(),
        _ if at >= monday - chrono::Duration::days(7) => tr("Last week").into(),
        _ => {
            let month = tr(recap::MONTHS[at.month0() as usize]);
            let (first, rest) = month.split_at(1);
            format!("{}{rest} {}", first.to_uppercase(), at.year())
        }
    }
}

pub(super) fn ago(ms: i64) -> String {
    let some = |n: i64, one: &str, many: &str| if n == 1 { trf!("1 {one} ago", one = one) } else { trf!("{n} {many} ago", n = n, many = many) };
    match ms.max(0) {
        ms if ms < 60_000 => tr("Now").into(),
        ms if ms < 3_600_000 => some(ms / 60_000, tr("minute"), tr("minutes")),
        ms if ms < 86_400_000 => some(ms / 3_600_000, tr("hour"), tr("hours")),
        ms => some(ms / 86_400_000, tr("day"), tr("days")),
    }
}

impl Engine {
    pub(super) fn load_past(&self, count: u32) {
        let turn = {
            let mut heard = self.heard.borrow_mut();
            heard.turn += 1;
            heard.turn
        };
        self.ui(|app| app.global::<Past>().set_loading(true));
        let data = self.data.clone();
        work(
            move || log("cronologia", data.history("", count + 1, 0)).unwrap_or_default(),
            move |e, mut all| {
                {
                    let mut heard = e.heard.borrow_mut();
                    if heard.turn != turn {
                        return;
                    }
                    heard.more = all.len() > count as usize;
                    all.truncate(count as usize);
                    heard.all = all;
                }
                e.ui(|app| app.global::<Past>().set_loading(false));
                e.show_past();
            },
        );
    }

    /// Gli ascolti cercati, nell'ordine scelto.
    fn past_shown(&self) -> Vec<HistoryEntry> {
        let Some(app) = self.app.upgrade() else { return Vec::new() };
        let past = app.global::<Past>();
        let query = past.get_query().trim().to_lowercase();
        let mut shown: Vec<_> = self.heard.borrow().all.iter()
            .filter(|h| query.is_empty() || format!("{} {}", h.song.title, h.song.artist_names()).to_lowercase().contains(&query))
            .cloned()
            .collect();
        match past.get_sort() {
            1 => shown.sort_by_key(|h| h.song.title.to_lowercase()),
            2 => shown.sort_by_key(|h| h.song.artist_names().to_lowercase()),
            3 => shown.sort_by_key(|h| std::cmp::Reverse(h.heard_ms)),
            _ => {}
        }
        if past.get_reverse() {
            shown.reverse();
        }
        shown
    }

    pub(super) fn show_past(&self) {
        let shown = self.past_shown();
        let (now, today) = (kalulu_data::now_ms(), Local::now().date_naive());
        self.ui(|app| {
            let past = app.global::<Past>();
            let sort = past.get_sort();
            let mut days: Vec<(String, Vec<Played>)> = Vec::new();
            for h in &shown {
                self.ask(&h.song);
                let title = if sort == 0 { period(day_of(h.at), today) } else { String::new() };
                let when = if sort == 3 { stats::lasting(h.heard_ms) } else { ago(now - h.at) };
                let row = Played { key: h.id.to_string().into(), song: self.song(&h.song), when: when.into() };
                match days.last_mut().filter(|d| d.0 == title) {
                    Some(day) => day.1.push(row),
                    None => days.push((title, vec![row])),
                }
            }
            let heard = self.heard.borrow();
            let mut seen = HashSet::new();
            let covers = heard.all.iter().filter(|h| h.song.thumbnail.as_ref().is_some_and(|t| seen.insert(t.clone()))).take(COLLAGE);
            past.set_covers(list(covers.map(|h| self.song(&h.song)).collect()));
            past.set_days(list(days.into_iter().map(|(title, rows)| Day { title: title.into(), rows: list(rows) }).collect()));
            past.set_total(heard.all.len() as i32);
            past.set_has_more(heard.more);
        });
    }

    fn show_past_picks(&self) {
        self.ui(|app| {
            let past = app.global::<Past>();
            past.set_picked(self.heard.borrow().chosen.len() as i32);
            past.set_picks_made(past.get_picks_made() + 1);
        });
    }

    fn forget_past(&self, ids: Vec<i64>) {
        if ids.is_empty() {
            return;
        }
        log("cronologia", self.data.delete_history(&ids));
        self.heard.borrow_mut().all.retain(|h| !ids.contains(&h.id));
        self.show_past();
        self.toast(if ids.len() == 1 { tr("Removed from your history") } else { tr("Removed from your history") });
    }

    pub(super) fn paint_past(&self, app: &App) {
        let past = app.global::<Past>();
        repaint(&past.get_covers(), |song| self.paint(song));
        for day in past.get_days().iter() {
            repaint(&day.rows, |one| self.paint(&mut one.song));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plays_are_grouped_by_day_week_and_month() {
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();
        // Giovedì.
        let today = day("2026-12-24");
        let of = |text| period(day(text), today);
        assert_eq!(
            ["2026-12-24", "2026-12-23", "2026-12-21", "2026-12-20", "2026-12-14", "2026-12-13", "2025-05-02"].map(of),
            ["Today", "Yesterday", "This week", "Last week", "Last week", "December 2026", "May 2025"]
        );
    }

    #[test]
    fn times_are_told_in_words() {
        assert_eq!([5_000, 60_000, 7_200_000, 90_000_000].map(ago), ["Now", "1 minute ago", "2 hours ago", "1 day ago"]);
    }
}
