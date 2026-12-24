//! Il coniglio che riconosce la musica attorno, o quella che suona il computer.

use super::*;
use kalulu_player::capture::{Source, record};
use kalulu_services::Recognized;
use kalulu_services::recognize::{LISTEN, RATE};

/// Ciò che si vede dopo aver ascoltato.
#[derive(Clone, Copy)]
enum Outcome {
    Unknown,
    Failed,
}

pub(super) fn connect(app: &App) {
    app.global::<Catalog>().on_recognize(|| with(|e| e.recognize()));
    let found = app.global::<Match>();
    found.on_again(|| {
        with(|e| {
            e.close_match();
            e.recognize();
        })
    });
    found.on_close(|| with(|e| e.close_match()));
    found.on_play(|| with(|e| if let Some(song) = e.matched_song() { e.deck.play_radio(song) }));
    found.on_like(|| {
        with(|e| {
            if let Some(song) = e.matched_song() {
                e.like(&song);
                let liked = e.data.is_liked(&song.id).unwrap_or(false);
                e.ui(|app| app.global::<Match>().set_liked(liked));
            }
        })
    });
    found.on_search(|| {
        with(|e| {
            let Some(found) = e.matched.borrow().clone() else { return };
            let words = format!("{} {}", found.title, found.artist);
            e.close_match();
            e.ui(|app| app.global::<Catalog>().set_typed(words.trim().into()));
            e.search(words.trim());
        })
    });
    found.on_load(|| with(|e| e.show_matches()));
    found.on_play_past(|key| {
        with(|e| {
            let all = e.data.recognitions::<Recognized>().unwrap_or_default();
            let Some(found) = all.into_iter().find(|r| r.0.to_string() == key.as_str()).map(|r| r.2) else { return };
            match song_of(&found) {
                Some(song) => e.deck.play_radio(song),
                None => {
                    // Quella volta non si era trovato: si riprova.
                    let recognizer = e.recognizer.clone();
                    work(move || song_of(&recognizer.locate(found)), |e, song| match song {
                        Some(song) => e.deck.play_radio(song),
                        None => e.toast("Non trovo questo brano su YouTube Music"),
                    });
                }
            }
        })
    });
    found.on_forget(|key| {
        with(|e| {
            if let Ok(id) = key.parse() {
                log("riconoscimenti", e.data.forget_recognition(Some(id)));
                e.show_matches();
            }
        })
    });
}

/// Il brano da suonare, se si è trovato.
fn song_of(found: &Recognized) -> Option<yt::Song> {
    Some(yt::Song {
        id: found.video_id.clone()?,
        title: found.title.clone(),
        artists: vec![yt::ArtistRef { id: None, name: found.artist.clone() }],
        thumbnail: found.cover.clone(),
        ..Default::default()
    })
}

impl Engine {
    /// Toccandolo di nuovo mentre ascolta smette.
    pub(super) fn recognize(&self) {
        if let Some(stop) = self.hearing.take() {
            stop.store(true, Relaxed);
            return self.show_hearing(0);
        }
        let Some(app) = self.app.upgrade() else { return };
        let source = if app.global::<Catalog>().get_hear_computer() { Source::System } else { Source::Microphone };
        #[cfg(target_os = "android")]
        if !pocket::allowed("microphone") {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.hearing.replace(Some(stop.clone()));
        self.show_hearing(1);
        let recognizer = self.recognizer.clone();
        std::thread::spawn(move || {
            let still = || !stop.load(Relaxed);
            let audio = record(&source, RATE, LISTEN, |level| {
                on_screen(move |e| e.ui(|app| app.global::<Catalog>().set_loudness(level.clamp(0.0, 1.0))));
                still()
            });
            let failed = |outcome: Outcome, text: &'static str| on_screen(move |e| {
                e.hearing.take();
                e.show_hearing(0);
                e.show_no_match(outcome, text);
            });
            let audio = match audio {
                Ok(Some(audio)) => audio,
                Ok(None) => return,
                Err(error) => {
                    eprintln!("ascolto: {error}");
                    return failed(Outcome::Failed, "Non riesco ad ascoltare: controlla il microfono");
                }
            };
            on_screen(|e| e.show_hearing(2));
            let found = recognizer.identify(&audio);
            if !still() {
                return;
            }
            match found {
                Ok(Some(found)) => {
                    // Il brano si vede subito; intanto lo si cerca su YouTube Music.
                    let first = found.clone();
                    on_screen(move |e| {
                        e.hearing.take();
                        e.show_hearing(0);
                        e.show_match(first, true);
                    });
                    let found = recognizer.locate(found);
                    on_screen(move |e| {
                        let same = e.matched.borrow().as_ref().is_some_and(|m| m.track_id == found.track_id && m.title == found.title);
                        if same {
                            e.show_match(found, false);
                        }
                    });
                }
                Ok(None) => failed(Outcome::Unknown, "Impossibile identificare questo brano. Riprova con una parte più chiara o a volume più alto."),
                Err(error) => {
                    eprintln!("riconoscimento: {error}");
                    failed(Outcome::Failed, "Impossibile raggiungere il servizio di riconoscimento. Controlla la connessione e riprova.")
                }
            }
        });
    }

    fn show_hearing(&self, phase: i32) {
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_hearing(phase);
            catalog.set_loudness(0.0);
        });
    }

    fn matched_song(&self) -> Option<yt::Song> {
        self.matched.borrow().as_ref().and_then(song_of)
    }

    fn show_match(&self, found: Recognized, resolving: bool) {
        let id = found.video_id.clone().filter(|_| !resolving).unwrap_or_default();
        if let Some(url) = &found.cover {
            self.covers.borrow_mut().ask(url, SMALL, true);
        }
        let song = match song_of(&found).filter(|_| !resolving) {
            Some(song) => self.song(&song),
            None => self.look(&found.track_id, &found.title, found.artist.clone(), found.cover.as_deref()),
        };
        self.ui(|app| {
            let page = app.global::<Match>();
            page.set_song(song);
            page.set_album(found.album.as_deref().unwrap_or_default().into());
            page.set_resolving(resolving);
            page.set_playable(!id.is_empty());
            page.set_liked(!id.is_empty() && self.data.is_liked(&id).unwrap_or(false));
            page.set_state(1);
        });
        self.matched.replace(Some(found));
    }

    fn show_no_match(&self, outcome: Outcome, text: &str) {
        self.ui(|app| {
            let page = app.global::<Match>();
            page.set_message(text.into());
            page.set_state(match outcome {
                Outcome::Unknown => 2,
                Outcome::Failed => 3,
            });
        });
    }

    fn close_match(&self) {
        self.matched.take();
        self.ui(|app| app.global::<Match>().set_state(0));
    }

    /// I brani riconosciuti finora, divisi per giorno.
    fn show_matches(&self) {
        let all = log("riconoscimenti", self.data.recognitions::<Recognized>()).unwrap_or_default();
        let today = chrono::Local::now().date_naive();
        let mut days: Vec<(String, Vec<Played>)> = Vec::new();
        for (id, at, found) in all {
            let title = past::period(past::day_of(at), today);
            if let Some(url) = &found.cover {
                self.covers.borrow_mut().ask(url, SMALL, false);
            }
            let note = [Some(found.artist.as_str()), found.album.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" · ");
            let row = Played {
                key: id.to_string().into(),
                song: self.look(&found.track_id, &found.title, note, found.cover.as_deref()),
                when: past::clock_of(at).into(),
            };
            match days.last_mut().filter(|d| d.0 == title) {
                Some(day) => day.1.push(row),
                None => days.push((title, vec![row])),
            }
        }
        self.ui(|app| app.global::<Match>().set_days(list(days.into_iter().map(|(title, rows)| Day { title: title.into(), rows: list(rows) }).collect())));
    }

    pub(super) fn paint_matches(&self, app: &App) {
        let page = app.global::<Match>();
        let mut song = page.get_song();
        if self.paint(&mut song) {
            page.set_song(song);
        }
        for day in page.get_days().iter() {
            repaint(&day.rows, |one| self.paint(&mut one.song));
        }
    }
}
