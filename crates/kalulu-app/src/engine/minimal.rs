//! L'app minimale: un interruttore solo che spegne tutto ciò che pesa su processore e memoria.
//! Le scelte salvate non si toccano: [`Saved::used`] dice quali valgono adesso, e chi le applica legge quelle.
//! Il resto (animazioni, ombre, orologi, copertine) guarda [`crate::still`] o `Look.minimal`.

use super::*;
use kalulu_lang::tr;

/// Le righe delle impostazioni che intanto non cambiano niente.
const IDLE_ROWS: [&str; 23] = [
    "cover-zoom", "cover-live", "backdrop", "show-style", "show-palette", "visualizer", "slider", "rise-fade", "mini-spin", "mini-videos", "effect", "blur",
    "canvas", "lock-film", "canvas-only", "canvas-height", "covers", "cover-size", "artist-images", "artist-videos", "artist-size", "videos", "video-height",
];
/// Quelle che non avrebbero senso nemmeno da guardare.
const GONE_ROWS: [&str; 2] = ["w:cover", "w:tuning"];

/// Lo stato che sta fuori dal motore. Va detto prima di far partire il resto.
pub(super) fn settle(on: bool) {
    if on {
        memory::gather();
    }
    i_slint_core::animations::set_still(on);
    kalulu_token::hurry(on);
}

/// Il sistema dà a ogni filo una scorta di memoria sua, e quella liberata la restituisce di rado.
mod memory {
    #[cfg(any(target_os = "android", all(target_os = "linux", target_env = "gnu")))]
    unsafe extern "C" {
        fn mallopt(what: i32, value: i32) -> i32;
        #[cfg(not(target_os = "android"))]
        fn malloc_trim(keep: usize) -> i32;
    }

    /// Poche scorte in comune. Vale per i fili che nascono da qui in poi.
    pub fn gather() {
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        // SAFETY: `M_ARENA_MAX` si può cambiare in ogni momento.
        unsafe {
            const ARENA_MAX: i32 = -8;
            mallopt(ARENA_MAX, 2);
        }
    }

    /// Restituisce quella libera.
    pub fn give_back() {
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        // SAFETY: non tocca la memoria in uso.
        std::thread::spawn(|| unsafe { malloc_trim(0) });
        #[cfg(target_os = "android")]
        // SAFETY: lo stesso, col nome che ha su Android; dove non c'è non fa niente.
        std::thread::spawn(|| unsafe {
            const PURGE: i32 = -101;
            mallopt(PURGE, 0)
        });
    }
}
pub(super) use memory::give_back;

impl Saved {
    /// Le scelte che valgono adesso.
    pub(super) fn used(&self) -> Saved {
        let mut s = self.clone();
        if !s.choices.minimal {
            return s;
        }
        (s.vinyl, s.canvas_only, s.wavy, s.parts) = (false, false, false, false);
        // Il DJ scarica e analizza i brani dopo; lo stesso fa la dissolvenza, se deve saltare i silenzi.
        let transition = &mut s.player.transition;
        if transition.mode == Mode::Dj {
            transition.mode = Mode::Crossfade;
        }
        transition.skip_silence = false;
        transition.pick = Pick::Never;
        (s.style.animation, s.style.blur) = (4, false);
        let c = &mut s.choices;
        (c.cover_zoom, c.cover_live, c.rise_fade) = (false, false, false);
        (c.backdrop, c.visualizer) = (3, 2);
        (c.mini.spin, c.mini.videos) = (false, false);
        // Lo sfondo sfocato non viene più preparato.
        if c.mini.back == 1 {
            c.mini.back = 0;
        }
        let m = &mut s.motion;
        (m.covers, m.canvas, m.lock, m.videos, m.artist_images, m.artist_videos) = (false, false, false, false, false, false);
        s
    }
}

/// Spegne le righe che nell'app minimale non fanno niente.
pub(super) fn quiet(pages: &mut [prefs::Page]) {
    for group in pages.iter_mut().flat_map(|p| &mut p.groups) {
        group.rows.retain(|r| !GONE_ROWS.contains(&r.data.id.as_str()));
        group.rows.iter_mut().filter(|r| IDLE_ROWS.contains(&r.data.id.as_str()) || r.data.id.starts_with("canvas-source:")).for_each(|r| r.data.enabled = false);
    }
}

impl Engine {
    pub(super) fn minimal(&self) -> bool {
        self.saved.borrow().choices.minimal
    }

    pub(super) fn used(&self) -> Saved {
        self.saved.borrow().used()
    }

    pub(super) fn tell_minimal(&self) {
        self.toast(tr("It's off in the minimal app: turn that off in Appearance"));
    }

    /// Passa dall'app intera a quella minimale e ritorno, senza riavviare.
    pub(super) fn switch_minimal(self: &Rc<Self>, on: bool) {
        if on {
            self.set_show(false);
            self.set_video(false);
        }
        self.saved.borrow_mut().choices.minimal = on;
        settle(on);
        self.ui(|app| {
            if on {
                app.global::<crate::Tilt>().set_open(false);
            }
            self.fill_player(app);
            self.fill_motion(app);
        });
        self.choose(|_| {});
        self.switch_parts();
        self.steer();
        // Le copertine grandi si rifanno alla misura di adesso, con o senza la copia sfocata.
        self.covers.borrow_mut().forget_large();
        self.hazed.take();
        let url = self.state.borrow().song.as_ref().and_then(|s| s.thumbnail.clone());
        if let Some(url) = url {
            self.covers.borrow_mut().ask(&url, LARGE, true);
        }
        self.ui(|app| {
            let player = app.global::<Player>();
            player.set_haze_odd(Default::default());
            player.set_haze_even(Default::default());
            player.set_mist_odd(Default::default());
            player.set_mist_even(Default::default());
            self.show_cover(app);
        });
        self.timers.borrow_mut().clear();
        self.start_clocks();
        #[cfg(target_os = "android")]
        pocket::calm(on);
        self.show_motion();
        self.pace();
        self.ui(|app| app.window().request_redraw());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choices_come_back() {
        let mut saved = Saved::default();
        saved.motion.canvas = true;
        let before = serde_json::to_value(&saved).unwrap();
        assert_eq!(serde_json::to_value(saved.used()).unwrap(), before);
        saved.choices.minimal = true;
        let used = saved.used();
        assert!(!used.vinyl && !used.wavy && !used.motion.canvas && !used.motion.videos);
        assert!(used.player.transition.mode == Mode::Crossfade && !used.player.transition.skip_silence);
        assert_eq!((used.choices.backdrop, used.choices.visualizer, used.style.animation), (3, 2, 4));
        // Chi ha scelto di non sfumare non si ritrova una dissolvenza.
        saved.player.transition.mode = Mode::Off;
        assert!(saved.used().player.transition.mode == Mode::Off);
        saved.player.transition.mode = Mode::Dj;
        saved.choices.minimal = false;
        assert_eq!(serde_json::to_value(&saved).unwrap(), before);
    }
}
