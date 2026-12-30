//! L'interruttore di Spotify. Da spento Kalulu non ne mostra niente e non gli chiede niente, ma l'accesso, i
//! «mi piace» già abbinati e quelli da mandare restano dove sono: riaccendendolo si riprende da lì.

use super::*;
use kalulu_spotify::Link;
use slint::Model;

impl Engine {
    /// Accende o spegne Spotify per tutto il motore. Vero se è cambiato: allora va chiamata `spotify_switched`.
    pub(super) fn switch_spotify(&self, on: bool) -> bool {
        if self.spotify.is_enabled() == on {
            return false;
        }
        self.spotify.set_enabled(on);
        self.likes.set_link(if on { self.access.link() } else { Link::Paused });
        true
    }

    /// Rifà ciò che si vede dopo averlo acceso o spento.
    pub(super) fn spotify_switched(&self) {
        let on = self.spotify.is_logged_in();
        self.reader.library.reset();
        self.visuals.again();
        self.show_accounts();
        if on {
            self.load_home(false);
            // Le liste tenute scaricate possono avere brani nuovi.
            self.spotify_downloads.start();
        } else {
            self.shelves.borrow_mut().cards.clear();
            self.show_home();
            self.show_cells();
            self.ui(|app| {
                let catalog = app.global::<Catalog>();
                let kept: Vec<Item> = catalog.get_results().iter().filter(|i| !i.song.id.starts_with("spotify:")).collect();
                catalog.set_results(list(kept));
            });
        }
        self.load_library();
    }

    /// Chi entra o esce dall'account ritrova Spotify acceso.
    pub(super) fn want_spotify(&self) {
        if !self.saved.borrow().choices.use_spotify {
            self.saved.borrow_mut().choices.use_spotify = true;
            self.save_settings();
            self.use_choices();
        }
    }
}
