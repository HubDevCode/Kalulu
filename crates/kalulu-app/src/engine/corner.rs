//! L'icona di sistema, accanto all'orologio, e che cosa succede chiudendo la finestra. Senza nessuno che
//! mostri l'icona Kalulu non resta mai aperto di nascosto.

use kalulu_lang::tr;
use super::prefs::{Group, Row, group};
use super::*;
use kalulu_desktop::tray;
use slint::CloseRequestResponse;

/// Una barra che si riavvia torna in pochi secondi: prima non vale la pena di riaprire la finestra.
const GRACE: Duration = Duration::from_secs(10);
/// Con un doppio clic ne arrivano due.
const DOUBLE: Duration = Duration::from_millis(500);
/// Il menu è largo quanto la riga più lunga.
const LABEL: usize = 60;

#[derive(Default)]
pub(super) struct Desk {
    tray: RefCell<Option<Tray>>,
    /// Qualcuno mostra l'icona.
    hosted: Cell<bool>,
    watching: Cell<bool>,
    gone: Timer,
    clicked: Cell<Option<Instant>>,
}

/// Vero se chiusa la finestra Kalulu resta aperto.
fn stays(choices: &Choices, hosted: bool) -> bool {
    choices.has_tray() && choices.tray && hosted
}

/// Vero se la finestra va nascosta e non mostrata: solo quando è già davanti a tutte.
fn hides(visible: bool, minimized: bool, front: bool) -> bool {
    visible && !minimized && front
}

/// Il brano come riga di menu: corto, e coi segni che i menu userebbero per le scorciatoie.
fn label(song: &str) -> String {
    let mut short: String = song.chars().take(LABEL).collect();
    if short.len() < song.len() {
        short = format!("{}…", short.trim_end());
    }
    if cfg!(windows) { short.replace('&', "&&") } else { short.replace('_', "__") }
}

fn in_front(app: &App) -> bool {
    #[cfg(windows)]
    {
        // Col clic sulla barra il fuoco è già suo: conta chi sta sopra agli altri.
        let _ = app;
        kalulu_windows::window::in_front()
    }
    #[cfg(not(windows))]
    slint::private_unstable_api::re_exports::WindowInner::from_pub(app.window()).active()
}

impl Engine {
    /// Da chiamare quando c'è una finestra vera: mette l'icona, se la si vuole, e decide che cosa fa la chiusura.
    pub(super) fn dock(self: &Rc<Self>) {
        self.ui(|app| {
            app.window().on_close_requested(|| {
                let mut hidden = false;
                with(|e| hidden = e.close_window());
                if hidden {
                    return CloseRequestResponse::KeepWindowShown;
                }
                // Con l'icona il programma andrebbe avanti da solo anche senza finestre.
                drop(slint::quit_event_loop());
                CloseRequestResponse::HideWindow
            })
        });
        self.show_tray();
    }

    /// Nasconde la finestra se Kalulu deve restare aperto; altrimenti risponde falso.
    fn close_window(&self) -> bool {
        if !stays(&self.saved.borrow().choices, self.corner.hosted.get()) {
            return false;
        }
        self.hide_window();
        if !std::mem::replace(&mut self.saved.borrow_mut().choices.tray_told, true) {
            self.save_settings();
            std::thread::spawn(|| {
                if let Err(e) = tray::tell(tr("Kalulu is still open"), tr("You'll find it next to the clock. To close it, use Quit in the icon's menu.")) {
                    eprintln!("notice: {e}");
                }
            });
        }
        true
    }

    fn hide_window(&self) {
        self.ui(|app| {
            log("finestra", app.hide());
            app.global::<Look>().set_asleep(true);
        });
        self.pace_pulse();
        self.watch_window();
        // Da qui in poi il computer può spegnersi senza che la finestra si chiuda.
        self.saved.borrow_mut().choices.was_playing = self.state.borrow().playing;
        self.save_session();
        self.save_settings();
    }

    /// Riporta la finestra, da nascosta o da ridotta a icona.
    pub(super) fn bring_window(&self) {
        self.ui(|app| {
            app.global::<Look>().set_asleep(false);
            log("finestra", app.show());
            app.window().set_minimized(false);
            #[cfg(windows)]
            kalulu_windows::window::raise();
        });
        self.pace_pulse();
        self.watch_window();
    }

    fn touch_tray(&self) {
        let now = Instant::now();
        if self.corner.clicked.replace(Some(now)).is_some_and(|last| now - last < DOUBLE) {
            return;
        }
        let Some(app) = self.app.upgrade() else { return };
        let window = app.window();
        if hides(window.is_visible(), window.is_minimized(), in_front(&app)) {
            return self.hide_window();
        }
        // Su Linux una finestra non può passare davanti da sola: quella che si riapre sì.
        if cfg!(not(windows)) && window.is_visible() {
            log("finestra", app.hide());
        }
        self.bring_window();
    }

    fn show_tray(self: &Rc<Self>) {
        if !self.saved.borrow().choices.has_tray() {
            self.corner.tray.take();
            return;
        }
        if self.corner.tray.borrow().is_some() {
            return;
        }
        let Some(tray) = log("tray icon", Tray::new()) else { return };
        tray.on_toggle(|| with(|e| e.deck.toggle()));
        tray.on_next(|| with(|e| e.skip(1)));
        tray.on_previous(|| with(|e| e.skip(-1)));
        tray.on_like(|| {
            with(|e| {
                let song = e.state.borrow().song.clone();
                if let Some(song) = song {
                    e.like(&song);
                }
            })
        });
        tray.on_open(|| with(|e| e.bring_window()));
        tray.on_settings(|| {
            with(|e| {
                e.bring_window();
                e.open_prefs("");
            })
        });
        tray.on_quit(|| drop(slint::quit_event_loop()));
        tray.on_touched(|| with(|e| e.touch_tray()));
        self.ui(|app| tray.set_badge(app.global::<Look>().get_badge()));
        log("tray icon", tray.show());
        self.corner.tray.replace(Some(tray));
        self.tell_tray();
        if !self.corner.watching.replace(true) {
            tray::watch(|on| on_screen(move |e| e.host_changed(on)));
        }
    }

    /// Chi mostra l'icona è arrivato o se n'è andato.
    fn host_changed(self: &Rc<Self>, on: bool) {
        if on {
            self.corner.gone.stop();
            self.corner.hosted.set(true);
            self.refresh_prefs();
            self.show_setup();
        } else if self.corner.hosted.get() {
            self.corner.gone.start(TimerMode::SingleShot, GRACE, || with(|e| e.host_lost()));
        }
    }

    fn host_lost(self: &Rc<Self>) {
        self.corner.hosted.set(false);
        self.refresh_prefs();
        self.show_setup();
        if self.app.upgrade().is_some_and(|app| !app.window().is_visible()) {
            self.bring_window();
            self.toast(tr("The icon next to the clock is gone, so the window is back"));
        }
    }

    pub(super) fn tell_tray(&self) {
        let Some(tray) = &*self.corner.tray.borrow() else { return };
        let state = self.state.borrow();
        let song = state.song.as_ref().map(|s| match s.artist_names() {
            names if names.is_empty() => s.title.clone(),
            names => format!("{} · {names}", s.title),
        });
        let song = song.unwrap_or_default();
        tray.set_playing(state.playing);
        tray.set_song_label(label(&song).into());
        tray.set_song(song.into());
        self.ui(|app| tray.set_liked(app.global::<Player>().get_liked()));
    }

    pub(super) fn badge_tray(&self, badge: slint::Image) {
        if let Some(tray) = &*self.corner.tray.borrow() {
            tray.set_badge(badge);
        }
    }

    pub(super) fn leave_tray(&self) {
        self.corner.tray.take();
    }

    pub(super) fn corner_rows(&self) -> Group {
        let (icon, stay) = {
            let choices = &self.saved.borrow().choices;
            (choices.has_tray(), choices.tray)
        };
        let note = match (icon, self.corner.hosted.get()) {
            (false, _) => tr("Staying open needs the tray icon"),
            (true, false) if self.corner.watching.get() => tr("No bar is showing the icon right now, so Kalulu will close anyway"),
            _ => tr("While it stays open the music keeps playing. To really close it, use Quit in the icon's menu"),
        };
        group(tr("Window and tray icon"), vec![
            Row::switch("tray", tr("Tray icon"), tr("It sits next to the clock while Kalulu is open, with the current song and controls"), icon, |e, on| {
                e.choose(|s| {
                    s.choices.tray_icon = Some(on);
                    s.choices.tray &= on;
                });
                e.show_tray();
            }),
            Row::choice("closing", tr("When you close the window"), note, &[tr("Quit Kalulu"), tr("Stay next to the clock")], stay.into(), |s, i| s.choices.tray = i == 1)
                .when(icon),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_never_leaves_a_hidden_program() {
        let choice = |icon, tray| Choices { tray, tray_icon: Some(icon), ..Default::default() };
        assert!(stays(&choice(true, true), true));
        // Senza icona, senza chi la mostra o senza averlo chiesto si chiude tutto.
        assert!(!stays(&choice(true, true), false));
        assert!(!stays(&choice(false, true), true));
        assert!(!stays(&choice(true, false), true));
        assert!(!stays(&Choices::default(), true));
    }

    #[test]
    fn a_click_hides_only_what_is_in_front() {
        assert!(hides(true, false, true));
        assert!(!hides(true, false, false));
        assert!(!hides(true, true, true));
        assert!(!hides(false, false, true));
    }

    #[test]
    fn the_song_fits_in_the_menu() {
        assert_eq!(label("Alba · Luna"), "Alba · Luna");
        let long = label(&"è".repeat(200));
        assert!(long.chars().count() == LABEL + 1 && long.ends_with('…'));
        assert_eq!(label("a_b & c"), if cfg!(windows) { "a_b && c" } else { "a__b & c" });
    }
}
