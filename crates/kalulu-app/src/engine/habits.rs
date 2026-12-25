//! Le «Varie» di Meld sul computer: schermo acceso, pausa a volume zero, cuffie Bluetooth e icona.

use super::*;
use kalulu_desktop::awake::Awake;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

#[derive(Default)]
pub(super) struct Habits {
    awake: Awake,
    /// La musica l'ha fermata il volume a zero, non chi ascolta.
    hushed: Cell<bool>,
    icon: RefCell<Option<String>>,
}

/// Le cuffie ci mettono un attimo a diventare l'uscita del computer.
const READY: Duration = Duration::from_millis(1500);

pub(super) fn connect() {
    kalulu_desktop::bluetooth::watch(|| {
        std::thread::sleep(READY);
        on_screen(|e| {
            let paused = e.state.borrow().song.is_some() && !e.state.borrow().playing;
            if paused && e.saved.borrow().choices.phone.bluetooth && e.deck.remote().is_none() {
                e.deck.resume();
            }
        });
    });
}

/// Vero se con questa scelta lo schermo deve restare acceso: 1 col player, 2 coi testi, 3 con tutti e due.
fn stays(mode: i32, player: bool, lyrics: bool, video: bool) -> bool {
    player && video || mode & 1 != 0 && player || mode & 2 != 0 && lyrics
}

impl Engine {
    pub(super) fn keep_awake(&self) {
        let mode = self.saved.try_borrow().map_or(0, |s| s.choices.phone.awake);
        let playing = self.state.borrow().playing;
        self.ui(|app| {
            let (nav, player, lyrics) = (app.global::<Nav>(), app.global::<Player>(), app.global::<Lyrics>());
            let seen = playing && app.window().is_visible() && !app.global::<Look>().get_asleep();
            let film = player.get_video_on() || app.global::<crate::Cinema>().get_open();
            self.habits.awake.set(seen && stays(mode, nav.get_expanded(), nav.get_expanded() && lyrics.get_watched(), film));
        });
    }

    /// A volume zero si ferma, se lo si è scelto, e riparte quando torna; se nel frattempo non l'ha fatto qualcun altro.
    pub(super) fn heed_volume(&self, volume: f32) {
        let silent = volume <= 0.01;
        if !silent && self.habits.hushed.take() {
            if !self.state.borrow().playing {
                self.deck.resume();
            }
        } else if silent && !self.habits.hushed.get() && self.saved.borrow().choices.phone.pause_on_mute && self.state.borrow().playing && self.deck.remote().is_none() {
            self.habits.hushed.set(true);
            self.player.pause();
        }
    }

    /// L'icona scelta: nella finestra, accanto all'orologio e per chi apre i link.
    pub(super) fn show_icon(&self) {
        let name = self.saved.borrow().choices.phone.icon.clone();
        if self.habits.icon.borrow().as_ref() == Some(&name) {
            return;
        }
        let png = kalulu_share::icon_file(&name);
        let Some(icon) = log("icona", image::load_from_memory(&png)) else { return };
        let icon = image::imageops::thumbnail(&icon.into_rgba8(), 256, 256);
        let shown = Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(icon.as_raw(), icon.width(), icon.height()));
        self.ui(|app| app.global::<Look>().set_badge(shown.clone()));
        if let Some(tray) = &*self.tray.borrow() {
            tray.set_badge(shown);
        }
        self.habits.icon.replace(Some(name));
        std::thread::spawn(move || {
            if let Err(e) = kalulu_desktop::links::set_icon(&png).and_then(|()| kalulu_desktop::register()) {
                eprintln!("icona: {e}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_stays_on_only_where_chosen() {
        assert!(!stays(0, true, true, false));
        assert!(stays(1, true, false, false) && !stays(1, false, false, false));
        assert!(stays(2, true, true, false) && !stays(2, true, false, false));
        assert!(stays(3, true, false, false));
        // Un video tiene acceso sempre.
        assert!(stays(0, true, false, true));
    }
}
