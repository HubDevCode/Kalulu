//! Quanto e che cosa si ascolta.

use kalulu_lang::tr;
use super::*;
use kalulu_data::Stats as Numbers;

const SHOWN: usize = 10;

pub(super) fn connect(app: &App) {
    app.global::<Stats>().on_load(|| with(|e| e.load_stats()));
}

/// Un tempo a parole: `3 h 20 min`.
pub(super) fn lasting(ms: i64) -> String {
    let minutes = ms / 60_000;
    if minutes >= 60 { format!("{} h {} min", minutes / 60, minutes % 60) } else { format!("{minutes} min") }
}

/// Ogni valore rispetto al più grande.
pub(super) fn relative(values: impl Iterator<Item = u32> + Clone) -> Vec<f32> {
    let top = values.clone().max().unwrap_or(0).max(1) as f32;
    values.map(|v| v as f32 / top).collect()
}

/// `2026-12-24` come `24/12`.
fn short_day(day: &str) -> String {
    let mut parts = day.split('-').skip(1);
    let (month, day) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    format!("{day}/{month}")
}

/// Gli ultimi `count` giorni fino a `today`, con zero dove non si è ascoltato.
fn every_day(heard: &[(String, u32)], today: chrono::NaiveDate, count: i64) -> Vec<(String, u32)> {
    let days = (0..count).rev().map(|ago| (today - chrono::Duration::days(ago)).to_string());
    days.map(|day| {
        let plays = heard.iter().find(|h| h.0 == day).map_or(0, |h| h.1);
        (day, plays)
    })
    .collect()
}

impl Engine {
    fn load_stats(&self) {
        let Some(app) = self.app.upgrade() else { return };
        let days = match app.global::<Stats>().get_period() {
            0 => Some(7),
            1 => Some(30),
            2 => Some(365),
            _ => None,
        };
        let period = days;
        let (data, lastfm) = (self.data.clone(), app.global::<Stats>().get_with_lastfm().then(|| self.lastfm_listens()));
        let turn = self.counting.get() + 1;
        self.counting.set(turn);
        app.global::<Stats>().set_loading(lastfm.is_some());
        work(
            move || {
                let now = kalulu_data::now_ms();
                let from = days.map_or(0, |d| now - d * DAY_MS);
                let listens = lastfm.map(|read| read(from, now)).unwrap_or_default();
                let numbers = data.stats_with(from, now + 1, kalulu_data::Ranking::Time, &listens).unwrap_or_default();
                // Un anno è il massimo che si riesce a leggere.
                let first = days.filter(|d| *d > 30).map(|d| now - d * DAY_MS);
                let weeks = data.activity(&numbers.days, first, now).unwrap_or_default();
                (numbers, weeks)
            },
            move |e, (mut numbers, weeks)| {
                if e.counting.get() != turn {
                    return;
                }
                let top = weeks.iter().flatten().flatten().map(|d| d.1).max().unwrap_or(0).max(1) as f32;
                let days = weeks.iter().flatten().map(|d| d.as_ref().map_or(-1.0, |d| d.1 as f32 / top));
                e.ui(|app| {
                    let stats = app.global::<Stats>();
                    stats.set_habits(list(days.collect()));
                    stats.set_loading(false);
                });
                // Si vedono anche i giorni senza musica.
                if let Some(days @ ..=30) = period {
                    numbers.days = every_day(&numbers.days, chrono::Local::now().date_naive(), days);
                }
                e.show_stats(numbers)
            },
        );
    }

    fn show_stats(&self, n: Numbers) {
        self.ui(|app| {
            let stats = app.global::<Stats>();
            stats.set_time(lasting(n.heard_ms).into());
            stats.set_plays(n.plays.to_string().into());
            stats.set_streak(lasting(n.longest_session.map_or(0, |s| s.heard_ms)).into());
            let hour = (0..24).filter(|h| n.hours[*h] > 0).max_by_key(|h| n.hours[*h]);
            stats.set_favourite_hour(hour.map_or("–".into(), |h| format!("{h}:00")).into());
            stats.set_hours(list(relative(n.hours.iter().copied())));
            stats.set_days(list(relative(n.days.iter().map(|d| d.1))));
            stats.set_first_day(n.days.first().map(|d| short_day(&d.0)).unwrap_or_default().into());
            stats.set_last_day(n.days.last().map(|d| short_day(&d.0)).unwrap_or_default().into());
            let note = |plays: u32, ms: i64| -> SharedString {
                format!("{plays} {} · {}", if plays == 1 { tr("play") } else { tr("plays") }, lasting(ms)).into()
            };
            let top = n.songs.first().map_or(1, |s| s.heard_ms.max(1)) as f32;
            let songs = n.songs.iter().take(SHOWN).map(|s| {
                self.ask(&s.song);
                Ranked { song: self.song(&s.song), note: note(s.plays, s.heard_ms), part: s.heard_ms as f32 / top }
            });
            stats.set_songs(list(songs.collect()));
            let ranking = |all: &[kalulu_data::Stat], found: &dyn Fn(&kalulu_data::Stat, String) -> Found| {
                let top = all.first().map_or(1, |s| s.heard_ms.max(1)) as f32;
                let rows = all.iter().take(SHOWN).map(|s| Ranked {
                    song: match &s.id {
                        Some(id) => self.item(&found(s, id.clone())).song,
                        None => self.look("", &s.name, String::new(), s.thumbnail.as_deref()),
                    },
                    note: note(s.plays, s.heard_ms),
                    part: s.heard_ms as f32 / top,
                });
                list(rows.collect())
            };
            stats.set_artists(ranking(&n.artists, &|s, id| {
                Found::Artist(yt::Artist { id, title: s.name.clone(), thumbnail: s.thumbnail.clone(), ..Default::default() })
            }));
            stats.set_albums(ranking(&n.albums, &|s, id| {
                Found::Album(yt::Album { id, title: s.name.clone(), thumbnail: s.thumbnail.clone(), ..Default::default() })
            }));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silent_days_stay_in_the_chart() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
        let days = every_day(&[("2026-02-28".into(), 4)], today, 7);
        assert_eq!((days.len(), days[5].clone()), (7, ("2026-02-28".into(), 4)));
        assert_eq!((days[0].0.as_str(), days[6].clone()), ("2026-02-23", ("2026-03-01".into(), 0)));
    }

    #[test]
    fn numbers_are_easy_to_read() {
        assert_eq!([59_000, 3_540_000, 12_000_000].map(lasting), ["0 min", "59 min", "3 h 20 min"]);
        assert_eq!(short_day("2026-12-24"), "24/12");
        assert_eq!(relative([0, 2, 4].into_iter()), [0.0, 0.5, 1.0]);
        assert_eq!(relative([0, 0].into_iter()), [0.0, 0.0]);
    }
}
