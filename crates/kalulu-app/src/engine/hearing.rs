//! Il coniglio che riconosce la musica attorno, chi canticchia, o quella che suona il computer.

use kalulu_lang::tr;
use super::*;
use kalulu_ear::Heard;
use kalulu_player::capture::{Source, stream};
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
            let scanned = e.app.upgrade().is_some_and(|app| app.global::<Match>().get_scanned());
            e.close_match();
            if scanned { e.scan() } else { e.recognize() }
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
    found.on_pick(|at| with(|e| e.pick_hummed(at.max(0) as usize)));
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
                        None => e.toast(tr("I can't find this song on YouTube Music")),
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

/// Un brano possibile e quanto somiglia: niente se è proprio lui.
pub(super) type Guess = (yt::Song, Option<u8>);

/// Il coniglio smette di ascoltare e mostra com'è andata, se nel frattempo non lo si è fermato.
fn ended(stop: &Arc<AtomicBool>, show: impl FnOnce(&Rc<Engine>) + Send + 'static) {
    let stop = stop.clone();
    on_screen(move |e| {
        if !stop.load(Relaxed) {
            e.hearing.take();
            e.show_hearing(0);
            show(e);
        }
    });
}

fn failed(stop: &Arc<AtomicBool>, outcome: Outcome, text: &'static str) {
    ended(stop, move |e| e.show_no_match(outcome, text));
}

fn percent(sure: u8) -> String {
    format!("{sure}%")
}

/// Il brano come lo conosce YouTube Music, o almeno come l'ha detto chi lo ha riconosciuto.
fn complete(hit: kalulu_hum::Hit, known: &[yt::Song]) -> Guess {
    let mut song = known.iter().find(|s| s.id == hit.id).cloned().unwrap_or_default();
    song.id = hit.id;
    song.title = hit.title;
    if song.artists.is_empty() {
        song.artists = vec![yt::ArtistRef { id: None, name: hit.artist }];
    }
    if song.album.is_none() && !hit.album.is_empty() {
        song.album = Some(yt::AlbumRef { id: None, name: hit.album });
    }
    if song.thumbnail.is_none() {
        song.thumbnail = Some(format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", song.id));
    }
    (song, hit.sure)
}

/// Come sta nella cronologia dei brani riconosciuti.
fn remembered((song, sure): &Guess) -> Recognized {
    Recognized {
        track_id: song.id.clone(),
        title: song.title.clone(),
        artist: song.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", "),
        album: song.album.as_ref().map(|a| a.name.clone()),
        cover: song.thumbnail.clone(),
        video_id: Some(song.id.clone()),
        sure: *sure,
        ..Default::default()
    }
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
        let voice = source == Source::Microphone;
        if voice {
            // La musica di Kalulu coprirebbe la voce, o riconoscerebbe sé stessa.
            self.player.pause();
        }
        let (recognizer, youtube, data) = (self.recognizer.clone(), self.youtube.clone(), self.data.clone());
        std::thread::spawn(move || {
            // Dal computer arriva la registrazione vera: nessuno canticchia.
            let tune = voice.then(|| {
                let place = youtube.locale();
                kalulu_hum::Session::start(&place.language, &place.country)
            });
            let printer = recognizer.clone();
            let heard = kalulu_ear::listen(
                |give| stream(&source, RATE, if voice { kalulu_ear::LISTEN } else { LISTEN }, give),
                move |audio| printer.identify(audio).map_err(|e| e.to_string()),
                tune,
                |level| {
                    on_screen(move |e| e.ui(|app| app.global::<Catalog>().set_loudness(level.clamp(0.0, 1.0))));
                    !stop.load(Relaxed)
                },
                || on_screen(|e| e.show_hearing(2)),
            );
            let heard = match heard {
                Ok(Some(heard)) => heard,
                Ok(None) => return,
                Err(error) => {
                    eprintln!("listening: {error}");
                    return failed(&stop, Outcome::Failed, tr("Couldn't listen: check the microphone"));
                }
            };
            // Copertine, durata e artisti li sa YouTube Music; se non risponde basta ciò che c'è.
            let known = |hits: Vec<kalulu_hum::Hit>| -> Vec<Guess> {
                let ids: Vec<&str> = hits.iter().map(|h| h.id.as_str()).collect();
                let known = if ids.is_empty() { Vec::new() } else { youtube.songs(&ids).unwrap_or_default() };
                hits.into_iter().map(|hit| complete(hit, &known)).collect()
            };
            match heard {
                Heard::Song(found, hits) => {
                    // Il brano si vede subito; intanto lo si cerca su YouTube Music.
                    let first = (*found).clone();
                    ended(&stop, move |e| e.show_match(first, true));
                    let found = recognizer.locate(*found);
                    let others = known(hits);
                    on_screen(move |e| {
                        let same = e.matched.borrow().as_ref().is_some_and(|m| m.track_id == found.track_id && m.title == found.title);
                        if !same {
                            return;
                        }
                        match song_of(&found).filter(|_| !others.is_empty()) {
                            Some(song) => {
                                e.hummed.replace(std::iter::once((song, None)).chain(others).collect());
                                e.pick_hummed(0);
                            }
                            None => e.show_match(found, false),
                        }
                    });
                }
                Heard::Tune(hits) => {
                    let found = known(hits);
                    if !stop.load(Relaxed) {
                        log("riconoscimenti", data.remember_recognition(&remembered(&found[0])));
                    }
                    ended(&stop, move |e| {
                        e.hummed.replace(found);
                        e.pick_hummed(0);
                    });
                }
                Heard::Perhaps(hits) => {
                    let found = known(hits);
                    ended(&stop, move |e| {
                        e.hummed.replace(found);
                        e.show_guesses();
                    });
                }
                Heard::Unknown if voice => failed(&stop, Outcome::Unknown, tr("I don't know this one. Move closer to the music, or hum the best known part.")),
                Heard::Unknown => failed(&stop, Outcome::Unknown, tr("Couldn't identify this song. Try again with a clearer part or a higher volume.")),
                Heard::Unreachable(why) => {
                    eprintln!("recognition: {why}");
                    failed(&stop, Outcome::Failed, tr("Couldn't reach the recognition service. Check your connection and try again."));
                }
            }
        });
    }

    /// Nessuno è abbastanza sicuro: si mostrano tutti, e sceglie chi ha canticchiato.
    fn show_guesses(&self) {
        self.matched.take();
        let rows = self.guesses(&self.hummed.borrow());
        self.ui(|app| {
            let page = app.global::<Match>();
            page.set_song(Default::default());
            page.set_album(Default::default());
            page.set_sure(Default::default());
            page.set_resolving(false);
            page.set_playable(false);
            page.set_others(rows);
            page.set_unsure(true);
            page.set_state(1);
        });
    }

    fn guesses(&self, all: &[Guess]) -> ModelRc<Song> {
        let row = |(song, sure): &Guess| {
            self.ask(song);
            Song { length: sure.map(percent).unwrap_or_default().into(), ..self.song(song) }
        };
        list(all.iter().map(row).collect())
    }

    /// Mette in grande uno dei brani trovati canticchiando, e gli altri sotto.
    fn pick_hummed(&self, at: usize) {
        let mut all = self.hummed.borrow_mut();
        if at >= all.len() {
            return;
        }
        // Gli altri restano in ordine di somiglianza.
        let chosen = all.remove(at);
        all.sort_by_key(|one| std::cmp::Reverse(one.1.unwrap_or(u8::MAX)));
        all.insert(0, chosen);
        let found = remembered(&all[0]);
        let others = self.guesses(&all[1..]);
        drop(all);
        if self.app.upgrade().is_some_and(|app| app.global::<Match>().get_unsure()) {
            // Scelto fra quelli possibili: adesso si sa qual era.
            log("riconoscimenti", self.data.remember_recognition(&found));
        }
        self.show_match(found, false);
        self.ui(|app| app.global::<Match>().set_others(others));
    }

    fn show_hearing(&self, phase: i32) {
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_hearing(phase);
            catalog.set_loudness(0.0);
        });
    }

    fn matched_song(&self) -> Option<yt::Song> {
        let found = song_of(self.matched.borrow().as_ref()?)?;
        // Di quelli canticchiati si sa di più: durata, album, artisti.
        let hummed = self.hummed.borrow().iter().find(|(song, _)| song.id == found.id).map(|(song, _)| song.clone());
        Some(hummed.unwrap_or(found))
    }

    pub(super) fn show_match(&self, found: Recognized, resolving: bool) {
        let id = found.video_id.clone().filter(|_| !resolving).unwrap_or_default();
        if let Some(url) = &found.cover {
            self.covers.borrow_mut().ask(url, self.card_side(), true);
        }
        let mut song = match song_of(&found).filter(|_| !resolving) {
            Some(song) => self.song(&self.hummed.borrow().iter().find(|(one, _)| one.id == song.id).map_or(song, |(one, _)| one.clone())),
            None => self.look(&found.track_id, &found.title, found.artist.clone(), found.cover.as_deref()),
        };
        // Resta la copertina chiesta qui sopra: quella del brano di YouTube Music può essere un'altra.
        if let Some(url) = found.cover.as_deref().filter(|url| song.art != *url) {
            (song.art, song.cover, song.sharp) = (url.into(), Default::default(), Default::default());
            self.paint(&mut song);
        }
        self.ui(|app| {
            let page = app.global::<Match>();
            page.set_song(song);
            page.set_album(found.album.as_deref().unwrap_or_default().into());
            page.set_resolving(resolving);
            page.set_sure(found.sure.map(percent).unwrap_or_default().into());
            page.set_others(Default::default());
            page.set_unsure(false);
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

    /// Ciò che nella ricerca si chiude prima della pagina: falso se non c'è niente.
    pub(super) fn close_in_search(&self) -> bool {
        let Some(app) = self.app.upgrade() else { return false };
        let (page, catalog) = (app.global::<Match>(), app.global::<Catalog>());
        if page.get_past() {
            page.set_past(false);
        } else if page.get_state() > 0 {
            page.invoke_leave();
        } else if app.global::<Scan>().get_open() {
            self.stop_scan();
        } else if self.hearing.borrow().is_some() {
            self.recognize();
        } else if !catalog.get_typed().is_empty() {
            catalog.set_typed(SharedString::new());
            catalog.set_seeking(false);
            catalog.invoke_search(SharedString::new());
        } else if catalog.get_seeking() {
            catalog.set_seeking(false);
        } else if catalog.get_genres_open() {
            catalog.set_genres_open(false);
        } else {
            return false;
        }
        true
    }

    pub(super) fn close_match(&self) {
        self.matched.take();
        self.hummed.take();
        self.ui(|app| {
            let page = app.global::<Match>();
            page.set_state(0);
            page.set_scanned(false);
            page.set_unsure(false);
            page.set_leaving(false);
            page.set_retry(false);
        });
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
        repaint(&page.get_others(), |song| self.paint(song));
        for day in page.get_days().iter() {
            repaint(&day.rows, |one| self.paint(&mut one.song));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(id: &str) -> kalulu_hum::Hit {
        kalulu_hum::Hit { id: id.into(), title: "Bella ciao".into(), artist: "Milva".into(), album: "La filanda".into(), sure: Some(34) }
    }

    #[test]
    fn a_hummed_song_can_be_played_even_if_youtube_says_nothing() {
        let (song, sure) = complete(hit("a"), &[]);
        assert_eq!((song.title.as_str(), song.artists[0].name.as_str(), sure), ("Bella ciao", "Milva", Some(34)));
        assert_eq!(song.album.as_ref().unwrap().name, "La filanda");
        assert!(song.thumbnail.is_some());
        let kept = remembered(&(song, sure));
        assert_eq!((song_of(&kept).unwrap().id.as_str(), kept.sure), ("a", Some(34)));
    }

    #[test]
    fn what_youtube_knows_wins() {
        let known = yt::Song { id: "a".into(), duration: Some(100), thumbnail: Some("c".into()), ..Default::default() };
        let (song, _) = complete(hit("a"), &[known]);
        assert_eq!((song.duration, song.thumbnail.as_deref()), (Some(100), Some("c")));
        assert_eq!(song.artists[0].name, "Milva");
    }

    #[test]
    fn songs_recognized_before_humming_existed_still_open() {
        let old: Recognized = serde_json::from_str(r#"{"title":"Hello"}"#).unwrap();
        assert_eq!(old.sure, None);
    }
}
