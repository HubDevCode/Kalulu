//! Indietro: il tasto del telefono ed Esc sul computer chiudono ciò che sta più in alto, nello stesso ordine.

use super::*;

impl Engine {
    /// Falso quando non c'è più niente da chiudere: si è nella Home.
    pub(super) fn close_top(self: &Rc<Self>) -> bool {
        let Some(app) = self.app.upgrade() else { return false };
        let (nav, prefs, recap) = (app.global::<Nav>(), app.global::<crate::Prefs>(), app.global::<Recap>());
        let cinema = app.global::<crate::Cinema>();
        // Sul computer testo e coda sono metà del player, non schede sopra.
        let sheets = app.global::<Look>().get_compact();
        if app.global::<Site>().get_open() {
            app.global::<Site>().invoke_leave();
        } else if nav.get_dialog() != Dialog::None {
            nav.set_dialog(Dialog::None);
        } else if app.global::<crate::Show>().get_full() {
            self.set_show(false);
        } else if prefs.get_open() && !prefs.get_asking().is_empty() {
            prefs.set_asking(SharedString::new());
        } else if prefs.get_open() && !prefs.get_opened().is_empty() {
            prefs.set_opened(SharedString::new());
        } else if prefs.get_open() {
            self.prefs_back();
        } else if recap.get_open() {
            recap.set_open(false);
            recap.invoke_turned();
        } else if app.global::<crate::Tour>().get_open() {
            let tour = app.global::<crate::Tour>();
            if tour.get_step() == 0 {
                return false;
            }
            tour.set_step(tour.get_step() - 1);
        } else if nav.get_setup() {
            if nav.get_setup_step() == 0 {
                return false;
            }
            nav.set_setup_step(nav.get_setup_step() - 1);
        } else if nav.get_menu() {
            nav.set_menu(false);
        } else if cinema.get_open() {
            if cinema.get_aside() == crate::Aside::None {
                cinema.invoke_leave();
            } else {
                cinema.set_aside(crate::Aside::None);
            }
        } else if app.global::<crate::Tilt>().get_open() {
            app.global::<crate::Tilt>().set_open(false);
        } else if nav.get_expanded() {
            if nav.get_text_tools() {
                nav.set_text_tools(false);
            } else if sheets && nav.get_queue() {
                nav.set_queue(false);
            } else if sheets && nav.get_lyrics() {
                nav.set_lyrics(false);
            } else {
                nav.set_expanded(false);
            }
        } else if nav.get_drawer() {
            nav.set_drawer(false);
        } else if nav.get_page() == Page::Search && self.close_in_search() {
        } else if nav.get_page() == Page::Imports && self.import_back() {
        } else if nav.get_page() != Page::Home {
            nav.invoke_back();
        } else {
            return false;
        }
        true
    }
}
