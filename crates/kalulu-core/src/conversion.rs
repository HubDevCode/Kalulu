//! Una lista di Spotify che diventa una playlist di brani di YouTube Music.

use kalulu_spotify::Resolver;
use kalulu_spotify::model::Track;
use kalulu_youtube::pages::Song;
use std::sync::{Arc, Mutex};

/// A che punto è la conversione.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Converted {
    pub title: String,
    pub done: usize,
    pub total: usize,
    /// Pronti da salvare: ci sono quando `ready`.
    pub songs: Vec<Song>,
    /// Quanti su YouTube Music non ci sono.
    pub missing: usize,
    /// Quanti non si sono potuti cercare.
    pub unreachable: usize,
    pub ready: bool,
}

#[derive(Default)]
struct State {
    /// Cambia a ogni conversione: quella vecchia se ne accorge e smette.
    turn: u64,
    current: Option<Converted>,
}

/// Una conversione alla volta. Le copie sono la stessa cosa.
#[derive(Clone)]
pub struct Conversion {
    resolver: Resolver,
    state: Arc<Mutex<State>>,
    changed: Arc<dyn Fn() + Send + Sync>,
}

impl Conversion {
    /// `changed` avvisa che c'è da ridisegnare.
    pub fn new(resolver: Resolver, changed: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            resolver,
            state: Arc::default(),
            changed: Arc::new(changed),
        }
    }

    /// Comincia a cercare. Se ce n'era un'altra in corso si ferma.
    pub fn start(&self, title: &str, tracks: Vec<Track>) {
        let turn = {
            let mut state = self.state.lock().unwrap();
            state.turn += 1;
            state.current = Some(Converted {
                title: title.into(),
                total: tracks.len(),
                ..Default::default()
            });
            state.turn
        };
        (self.changed)();
        let this = self.clone();
        std::thread::spawn(move || {
            let update = |change: &dyn Fn(&mut Converted)| {
                let mut state = this.state.lock().unwrap();
                let live = state.turn == turn && state.current.is_some();
                if live {
                    state.current.as_mut().map(change);
                    drop(state);
                    (this.changed)();
                }
                live
            };
            let progress = |done, total| {
                update(&|c| {
                    c.done = done;
                    c.total = total;
                })
            };
            if let Some(found) = this.resolver.resolve_list(&tracks, progress) {
                update(&|c| {
                    c.songs = found.songs.clone();
                    c.missing = found.missing;
                    c.unreachable = found.failed;
                    c.done = c.total;
                    c.ready = true;
                });
            }
        });
    }

    pub fn state(&self) -> Option<Converted> {
        self.state.lock().unwrap().current.clone()
    }

    /// Smette e dimentica tutto.
    pub fn close(&self) {
        self.state.lock().unwrap().current = None;
        (self.changed)();
    }

    /// Prende i brani trovati, da dare a [`crate::Playlists`]. `None` se non ha finito.
    pub fn take(&self) -> Option<Converted> {
        let taken = self.state.lock().unwrap().current.take_if(|c| c.ready);
        if taken.is_some() {
            (self.changed)();
        }
        taken
    }
}
