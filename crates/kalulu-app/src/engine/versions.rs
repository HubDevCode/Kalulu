//! Quale brano di YouTube suona al posto di uno di Spotify: quando l'abbinamento è sbagliato si sceglie a mano.

use kalulu_lang::{tr, trf};
use super::*;
use crate::{ImportRow, Versions};
use kalulu_spotify::Resolver;
use kalulu_spotify::model::Track;

/// Ciò che c'è nella finestra aperta.
#[derive(Default)]
pub(super) struct Desk {
    track: Option<Track>,
    songs: Vec<yt::Song>,
    /// Chi è arrivato tardi non scrive più.
    turn: u64,
    /// I brani di YouTube sostituiti da poco: in coda ci sono ancora, e da lì si può cambiare di nuovo idea.
    replaced: HashMap<String, Track>,
}

pub(super) fn connect(app: &App) {
    let versions = app.global::<Versions>();
    versions.on_choose(|at| {
        with(|e| {
            let Some(song) = e.version_at(at) else { return };
            e.change_version(move |resolver, track| {
                resolver.choose(track, Some(song));
                Ok(())
            });
        })
    });
    versions.on_listen(|at| with(|e| if let Some(song) = e.version_at(at) { e.hear_version(song) }));
    versions.on_paste(|link| {
        with(|e| {
            let link = link.trim().to_owned();
            if link.is_empty() {
                return;
            }
            e.change_version(move |resolver, track| match resolver.choose_link(track, &link) {
                Ok(Some(_)) => Ok(()),
                Ok(None) => Err(tr("This link doesn't lead to a song").into()),
                Err(why) => Err(imports::capital(&why)),
            });
        })
    });
    versions.on_automatic(|| {
        with(|e| {
            e.change_version(|resolver, track| {
                resolver.forget(&track.id);
                // Così è pronto per il prossimo ascolto; senza rete lo si cerca allora.
                resolver.resolve(track);
                Ok(())
            })
        })
    });
}

/// Titolo, artisti e durata, per riconoscere quello giusto.
fn wanted(track: &Track) -> String {
    let artists = track.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
    let length = (track.duration_ms > 0).then(|| tone::clock(track.duration_ms / 1000));
    join([Some(track.name.clone()), Some(artists), length])
}

/// Quella in uso va per prima, anche se la ricerca non la trova.
fn arranged(mut found: Vec<yt::Song>, now: Option<&yt::Song>) -> Vec<yt::Song> {
    if let Some(now) = now {
        found.retain(|s| s.id != now.id);
        found.insert(0, now.clone());
    }
    found
}

impl Engine {
    /// Il brano è in coda perché viene da una lista di Spotify.
    pub(super) fn came_from_spotify(&self, id: &str) -> bool {
        self.state.borrow().queue.entries().iter().any(|e| e.source.is_some() && e.song.id == id)
    }

    /// Dalla coda si conosce il brano di YouTube: si risale a quello di Spotify.
    pub(super) fn open_versions_of(&self, id: String) {
        let replaced = self.versions.borrow().replaced.get(&id).cloned();
        let resolver = self.reader.resolver.clone();
        work(move || resolver.track_of(&id).or(replaced), |e, track| match track {
            Some(track) => e.open_versions(track),
            None => e.toast(tr("This song doesn't come from a Spotify list")),
        });
    }

    pub(super) fn open_versions(&self, track: Track) {
        let turn = {
            let mut desk = self.versions.borrow_mut();
            desk.turn += 1;
            desk.songs.clear();
            desk.track = Some(track.clone());
            desk.turn
        };
        self.ui(|app| {
            let versions = app.global::<Versions>();
            versions.set_wanted(trf!("Which one is right? You had: {known}", known = wanted(&track)).into());
            versions.set_rows(Default::default());
            versions.set_link(SharedString::new());
            versions.set_problem(SharedString::new());
            versions.set_manual(false);
            versions.set_busy(true);
            app.global::<Nav>().set_dialog(Dialog::Version);
        });
        let resolver = self.reader.resolver.clone();
        work(
            move || {
                let now = resolver.resolve(&track).song().cloned();
                (resolver.versions(&track), now, resolver.is_manual(&track.id))
            },
            move |e, (found, now, manual)| {
                if e.versions.borrow().turn != turn {
                    return;
                }
                let (found, why) = match found {
                    Ok(found) => (found, String::new()),
                    Err(why) => (Vec::new(), imports::capital(&why)),
                };
                e.show_versions(arranged(found, now.as_ref()), now.as_ref(), manual, why);
            },
        );
    }

    fn show_versions(&self, songs: Vec<yt::Song>, now: Option<&yt::Song>, manual: bool, why: String) {
        let row = |s: &yt::Song| {
            self.ask(s);
            let mut song = self.song(s);
            song.artist = join([Some(song.artist.to_string()), Some(song.length.to_string()), None]).into();
            ImportRow { song, picked: now.is_some_and(|n| n.id == s.id), ..Default::default() }
        };
        let rows = songs.iter().map(row).collect();
        self.versions.borrow_mut().songs = songs;
        self.ui(|app| {
            let versions = app.global::<Versions>();
            versions.set_rows(list(rows));
            versions.set_manual(manual);
            versions.set_problem(why.into());
            versions.set_busy(false);
        });
    }

    fn version_at(&self, at: i32) -> Option<yt::Song> {
        self.versions.borrow().songs.get(at.max(0) as usize).cloned()
    }

    /// Lo fa sentire subito. La coda resta: dopo si va avanti da dove si era.
    fn hear_version(&self, song: yt::Song) {
        if self.state.borrow().queue.entries().is_empty() {
            return self.deck.play(vec![song], 0, None);
        }
        self.deck.play_next(vec![song]);
        self.deck.next();
    }

    /// Vale dal prossimo ascolto: ciò che sta suonando non si interrompe.
    fn change_version(&self, change: impl FnOnce(&Resolver, &Track) -> Result<(), String> + Send + 'static) {
        let (track, turn) = {
            let mut desk = self.versions.borrow_mut();
            let Some(track) = desk.track.clone() else { return };
            desk.turn += 1;
            (track, desk.turn)
        };
        self.ui(|app| {
            app.global::<Versions>().set_problem(SharedString::new());
            app.global::<Versions>().set_busy(true);
        });
        let resolver = self.reader.resolver.clone();
        work(
            move || {
                let before = resolver.known(&track.id).and_then(|m| m.song().map(|s| s.id.clone()));
                let done = change(&resolver, &track);
                (before, resolver.is_manual(&track.id), track, done)
            },
            move |e, (before, manual, track, done)| {
                let title = track.name.clone();
                if let (Some(id), Ok(())) = (before, &done) {
                    e.versions.borrow_mut().replaced.insert(id, track);
                }
                let same = e.versions.borrow().turn == turn;
                match done {
                    Ok(()) => {
                        e.ui(|app| {
                            let nav = app.global::<Nav>();
                            if same && nav.get_dialog() == Dialog::Version {
                                nav.set_dialog(Dialog::None);
                            }
                        });
                        let text = if manual { trf!("From the next time, {title} plays this version", title = title) } else { trf!("{title} is back to the automatic choice", title = title) };
                        e.toast(&text);
                    }
                    Err(why) if same => e.ui(|app| {
                        app.global::<Versions>().set_problem(why.into());
                        app.global::<Versions>().set_busy(false);
                    }),
                    Err(_) => {}
                }
            },
        );
    }

    /// Le copertine appena arrivate.
    pub(super) fn paint_versions(&self, app: &App) {
        repaint(&app.global::<Versions>().get_rows(), |row| self.paint(&mut row.song));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_one_in_use_comes_first() {
        let song = |id: &str| yt::Song { id: id.into(), ..Default::default() };
        let ids = |all: Vec<yt::Song>| all.into_iter().map(|s| s.id).collect::<Vec<_>>();
        let found = || vec![song("a"), song("b"), song("c")];
        assert_eq!(ids(arranged(found(), Some(&song("b")))), ["b", "a", "c"]);
        assert_eq!(ids(arranged(found(), Some(&song("mio")))), ["mio", "a", "b", "c"]);
        assert_eq!(ids(arranged(found(), None)), ["a", "b", "c"]);
    }

    #[test]
    fn what_is_known_of_the_song() {
        let artists = ["Mina", "Celentano"].map(|name| kalulu_spotify::model::Artist { name: name.into(), ..Default::default() }).into();
        let track = Track { name: "Uno".into(), artists, duration_ms: 200_000, ..Default::default() };
        assert_eq!(wanted(&track), "Uno · Mina, Celentano · 3:20");
        assert_eq!(wanted(&Track { name: "Uno".into(), ..Default::default() }), "Uno");
    }
}
