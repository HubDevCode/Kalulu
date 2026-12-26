//! Il mini player: le scelte di Meld, con gli stessi valori di partenza, e l'iscrizione all'artista.

use super::*;
use crate::{Mini as Shown, MiniBack, MiniKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Mini {
    /// Espressivo, Moderno, Vintage.
    pub kind: i32,
    /// A tema, copertina sfocata, gradiente, nero.
    pub back: i32,
    pub videos: bool,
    pub add: bool,
    pub like: bool,
    pub follow: bool,
    pub scalloped: bool,
    pub spin: bool,
    pub ring: bool,
    pub tap_cover: bool,
    pub key_previous: bool,
    pub key_play: bool,
    pub key_next: bool,
    pub key_add: bool,
    pub key_follow: bool,
    pub key_like: bool,
    /// Sensibilità dello scorrimento, da 0 a 100.
    pub swipe: f32,
    pub swipe_cover: bool,
}

impl Default for Mini {
    fn default() -> Self {
        Self {
            kind: 0,
            back: 0,
            videos: false,
            add: true,
            like: true,
            follow: false,
            scalloped: true,
            spin: true,
            ring: false,
            tap_cover: false,
            key_previous: true,
            key_play: true,
            key_next: true,
            key_add: false,
            key_follow: false,
            // Sul computer il cuore è sempre stato accanto al brano.
            key_like: cfg!(not(target_os = "android")),
            swipe: 73.0,
            swipe_cover: true,
        }
    }
}

pub(super) fn connect(app: &App) {
    app.global::<Shown>().on_toggle_follow(|| {
        with(|e| {
            if let Some(artist) = e.playing_artist() {
                e.switch_saved(&artist);
            }
        })
    });
}

pub(super) fn fill(app: &App, m: &Mini) {
    let mini = app.global::<Shown>();
    mini.set_kind(match m.kind {
        1 => MiniKind::Modern,
        2 => MiniKind::Vintage,
        _ => MiniKind::Expressive,
    });
    mini.set_back(match m.back {
        1 => MiniBack::Blurred,
        2 => MiniBack::Gradient,
        3 => MiniBack::Black,
        _ => MiniBack::Themed,
    });
    mini.set_videos(m.videos);
    mini.set_add(m.add);
    mini.set_like(m.like);
    mini.set_follow(m.follow);
    mini.set_cookie(m.scalloped);
    mini.set_spin(m.spin);
    mini.set_ring(m.ring);
    mini.set_tap_cover(m.tap_cover);
    mini.set_key_previous(m.key_previous);
    mini.set_key_play(m.key_play);
    mini.set_key_next(m.key_next);
    mini.set_key_add(m.key_add);
    mini.set_key_follow(m.key_follow);
    mini.set_key_like(m.key_like);
    mini.set_swipe(m.swipe);
    mini.set_swipe_cover(m.swipe_cover);
}

impl Engine {
    /// Il primo artista del brano in ascolto che ha una pagina.
    fn playing_artist(&self) -> Option<SavedItem> {
        let state = self.state.borrow();
        let artist = state.song.as_ref()?.artists.iter().find_map(|a| Some((a.id.clone().filter(|id| !id.is_empty())?, a.name.clone())))?;
        Some(SavedItem::Artist(yt::Artist { id: artist.0, title: artist.1, ..Default::default() }))
    }

    pub(super) fn show_follow(&self, app: &App) {
        self.show_singing(app);
        let artist = self.playing_artist();
        let mini = app.global::<Shown>();
        mini.set_can_follow(artist.is_some());
        mini.set_followed(artist.is_some_and(|a| self.data.is_saved(&a).unwrap_or(false)));
    }
}
