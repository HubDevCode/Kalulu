//! Il riepilogo dell'anno, raccontato un capitolo alla volta.

use super::*;
use chrono::Datelike;
use kalulu_core::{Chapter as Part, Recap as Told, card_due, listens};
use kalulu_data::Listen;
use kalulu_services::scrobble::Service;
use stats::{lasting, relative};

const DISMISSED: &str = "recap_dismissed";
const TOP: usize = 5;
pub(super) const MONTHS: [&str; 12] = [
    "gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre",
];

/// `2026-12-24` come `24 dicembre`.
fn long_day(day: &str) -> String {
    let mut parts = day.split('-').skip(1).map(|p| p.parse::<usize>().unwrap_or(1));
    let (month, day) = (parts.next().unwrap_or(1), parts.next().unwrap_or(1));
    format!("{day} {}", MONTHS[(month.max(1) - 1).min(11)])
}

fn plays(n: u32) -> String {
    format!("{n} {}", if n == 1 { "ascolto" } else { "ascolti" })
}

pub(super) fn connect(app: &App) {
    let recap = app.global::<Recap>();
    recap.on_start(|| with(|e| e.load_recap()));
    recap.on_dismiss(|| {
        with(|e| {
            log("riepilogo", e.data.put(DISMISSED, "", &i64::from(chrono::Local::now().year())));
            e.invite_recap();
        })
    });
    recap.on_turned(|| with(|e| e.recap_turned()));
}

impl Engine {
    pub(super) fn invite_recap(&self) {
        let today = chrono::Local::now().date_naive();
        let dismissed = self.data.get::<i64>(DISMISSED, "").ok().flatten().unwrap_or(0);
        let due = card_due((today.year().into(), today.month(), today.day()), dismissed);
        self.ui(|app| {
            let recap = app.global::<Recap>();
            recap.set_invited(due);
            // Il primo gennaio si racconta ancora l'anno prima.
            let year = if (today.month(), today.day()) == (1, 1) { today.year() - 1 } else { today.year() };
            recap.set_year(year);
        });
        let data = self.data.clone();
        work(
            move || {
                let now = kalulu_data::now_ms();
                let year = i64::from(chrono::Local::now().year());
                let from = data.days_range((year - 1, 12, 31), (year, 1, 1)).map_or(now, |r| r.0);
                data.stats_with(from, now + 1, kalulu_data::Ranking::Time, &[]).unwrap_or_default()
            },
            |e, n| {
                e.ui(|app| {
                    let recap = app.global::<Recap>();
                    let mut seen = HashSet::new();
                    let songs = n.songs.iter().map(|s| &s.song).filter(|s| s.thumbnail.as_ref().is_some_and(|t| seen.insert(t.clone())));
                    let covers = songs.take(3).map(|s| {
                        e.ask(s);
                        e.song(s)
                    });
                    recap.set_covers(list(covers.collect()));
                    recap.set_teaser(if n.plays < 5 { SharedString::new() } else { format!("{} minuti, {} brani e {} artisti", n.heard_ms / 60_000, n.songs.len(), n.artists.len()).into() });
                })
            },
        );
    }

    /// Gli ascolti di Last.fm tra due istanti, se c'è l'account.
    pub(super) fn lastfm_listens(&self) -> impl FnOnce(i64, i64) -> Vec<Listen> + Send + 'static {
        let name = self.access.scrobble().into_iter().find_map(|a| match a.service {
            Service::LastFm { name, .. } => Some(name),
            _ => None,
        });
        let lastfm = self.scrobbler.lastfm();
        move |from, to| {
            let Some(name) = name else { return Vec::new() };
            let history = lastfm.history(&name, (from / 1000).max(0) as u64, (to / 1000).max(0) as u64, |page, _| page < 50);
            log("ascolti di Last.fm", history).map(listens).unwrap_or_default()
        }
    }

    fn load_recap(&self) {
        let busy = self.app.upgrade().is_none_or(|app| {
            let recap = app.global::<Recap>();
            recap.get_loading() || recap.get_open()
        });
        if busy {
            return;
        }
        self.ui(|app| app.global::<Recap>().set_loading(true));
        let (data, youtube, listens) = (self.data.clone(), self.youtube.clone(), self.lastfm_listens());
        work(
            move || {
                let now = kalulu_data::now_ms();
                let year = i64::from(chrono::Local::now().year());
                let from = data.days_range((year - 1, 12, 31), (year, 1, 1)).map_or(now, |r| r.0);
                let heard = listens(from, now);
                log("riepilogo", Told::build(&data, Some(&youtube), &heard, now)).flatten()
            },
            |e, told| {
                e.ui(|app| app.global::<Recap>().set_loading(false));
                match told {
                    Some(told) => e.tell(told),
                    None => e.toast("Quest'anno non hai ancora ascoltato niente"),
                }
            },
        );
    }

    fn tell(&self, told: Told) {
        self.ui(|app| {
            let recap = app.global::<Recap>();
            recap.set_year(told.year as i32);
            recap.set_chapters(list(told.chapters.iter().map(|c| self.chapter(&told, *c)).collect()));
            recap.set_at(0);
            recap.set_open(true);
        });
        // La coda di chi ascolta torna com'era alla fine.
        let free = self.deck.remote().is_none() && !self.state.borrow().locked && !self.state.borrow().in_room;
        self.before_recap.replace(free.then(|| (self.player.session(), self.state.borrow().playing)));
        self.told.replace(Some(told));
        self.recap_turned();
    }

    fn chapter(&self, told: &Told, part: Part) -> Chapter {
        let stats = &told.stats;
        let ranked = |all: &[kalulu_data::Stat]| {
            let rows = all.iter().take(TOP).map(|s| {
                if let Some(url) = &s.thumbnail {
                    self.covers.borrow_mut().ask(url, SMALL, true);
                }
                Ranked { song: self.look("", &s.name, String::new(), s.thumbnail.as_deref()), note: lasting(s.heard_ms).into(), part: 1.0 }
            });
            list(rows.collect())
        };
        let first = |all: &[kalulu_data::Stat]| all.first().map(|a| a.name.clone()).unwrap_or_default();
        let (mut title, mut big, mut note) = (String::new(), String::new(), String::new());
        let mut page = Chapter::default();
        match part {
            Part::Cover => {
                title = "Il tuo anno in musica".into();
                big = told.year.to_string();
                note = "Tocca a destra per andare avanti".into();
            }
            Part::Time => {
                title = "Hai ascoltato musica per".into();
                let minutes = stats.heard_ms / 60_000;
                big = format!("{minutes} minuti");
                let days = minutes as f64 / 1440.0;
                note = if days >= 1.0 { format!("Sono {days:.1} giorni interi").replace('.', ",") } else { lasting(stats.heard_ms) };
            }
            Part::Hours => {
                title = "Le tue ore preferite".into();
                page.bars = list(relative(told.hours.iter().map(|h| stats.hours[*h])));
                page.first = format!("{}:00", told.hours.first().unwrap_or(&0)).into();
                page.last = format!("{}:00", told.hours.last().unwrap_or(&0)).into();
                let top = (0..24).rev().max_by_key(|h| stats.hours[*h]).unwrap_or(0);
                note = format!("Il momento migliore: le {top}:00");
            }
            Part::Songs => {
                title = "I brani che non hai mollato".into();
                let rows = stats.songs.iter().take(TOP).map(|s| {
                    self.ask(&s.song);
                    Ranked { song: self.song(&s.song), note: format!("{} · {}", s.song.artist_names(), plays(s.plays)).into(), part: 1.0 }
                });
                page.list = list(rows.collect());
            }
            Part::Streak => {
                if let Some((from, to, days)) = &told.streak {
                    title = "Il periodo senza mai fermarti".into();
                    big = format!("{days} {}", if *days == 1 { "giorno" } else { "giorni di fila" });
                    note = if from == to { long_day(from) } else { format!("Dal {} al {}", long_day(from), long_day(to)) };
                }
                if let Some(session) = &stats.longest_session {
                    note += &format!("\nLa volta più lunga: {} di seguito", lasting(session.heard_ms));
                }
            }
            Part::Artists => {
                title = "Gli artisti del tuo anno".into();
                page.list = ranked(&stats.artists);
            }
            Part::Mix => {
                title = "In tutto hai ascoltato".into();
                big = format!("{} artisti", stats.artists.len());
                let names: Vec<_> = stats.artists.iter().skip(TOP).take(8).map(|a| a.name.as_str()).collect();
                note = if names.is_empty() { String::new() } else { format!("Anche {}", names.join(", ")) };
            }
            Part::Day => {
                if let Some((day, count)) = &told.biggest_day {
                    title = "Il giorno più musicale".into();
                    big = long_day(day);
                    note = plays(*count);
                }
            }
            Part::Albums => {
                title = "Gli album sul piatto".into();
                page.list = ranked(&stats.albums);
            }
            Part::ListeningAge => {
                if let Some(age) = told.age {
                    title = "I tuoi gusti hanno".into();
                    big = format!("{} anni", age.age);
                    note = format!("La tua musica è in media del {}, e il decennio che preferisci è quello del {}", age.average_year, age.decade);
                }
            }
            Part::Summary => {
                title = format!("Il tuo {}", told.year);
                big = lasting(stats.heard_ms);
                let song = stats.songs.first().map(|s| s.song.title.clone()).unwrap_or_default();
                let lines = [("Brano", song), ("Artista", first(&stats.artists)), ("Album", first(&stats.albums))];
                let lines: Vec<_> = lines.into_iter().filter(|l| !l.1.is_empty()).map(|(what, name)| format!("{what}: {name}")).collect();
                note = lines.join("\n");
            }
        }
        (page.title, page.big, page.note) = (title.into(), big.into(), note.into());
        page
    }

    /// La colonna sonora segue il capitolo; alla fine torna la musica di prima.
    fn recap_turned(&self) {
        let Some(app) = self.app.upgrade() else { return };
        let recap = app.global::<Recap>();
        if !recap.get_open() {
            self.told.take();
            if let Some((session, playing)) = self.before_recap.take()
                && self.recap_song.take().is_some()
            {
                self.player.stop();
                self.player.restore_session(session);
                if playing {
                    self.player.resume();
                }
            }
            return;
        }
        if self.before_recap.borrow().is_none() {
            return;
        }
        if !recap.get_music() {
            return self.player.pause();
        }
        let told = self.told.borrow();
        let part = told.as_ref().and_then(|t| t.chapters.get(recap.get_at().max(0) as usize));
        let song = part.and_then(|p| told.as_ref()?.soundtrack.iter().find(|s| s.0 == *p)).map(|s| s.1.clone());
        let Some(song) = song else { return };
        if self.recap_song.replace(Some(song.id.clone())).as_ref() == Some(&song.id) {
            return self.player.resume();
        }
        // Dopo l'introduzione, dove di solito c'è il pezzo più bello.
        let from = u64::from(song.duration.unwrap_or(0)) * 1000 * 3 / 10;
        self.player.play(vec![song], 0, None);
        self.player.seek(from);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_written_in_words() {
        assert_eq!(long_day("2026-12-24"), "24 dicembre");
        assert_eq!(long_day("2026-01-01"), "1 gennaio");
        assert_eq!((plays(1), plays(7)), ("1 ascolto".into(), "7 ascolti".into()));
    }
}
