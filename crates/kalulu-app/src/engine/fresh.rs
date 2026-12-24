//! Ricaricare la pagina aperta trascinandola giù, come in Meld.

use super::*;
use crate::{Fresh, Podcasts};

/// L'indicatore si vede almeno così, e non più di così se la rete non risponde.
const SHORTEST: Duration = Duration::from_millis(700);
const LONGEST: Duration = Duration::from_secs(20);

#[derive(Default)]
pub(super) struct Again {
    timer: Timer,
    /// Quante letture della libreria sono in viaggio.
    pub(super) reading: Cell<u32>,
}

pub(super) fn connect(app: &App) {
    app.global::<Fresh>().on_again(|| with(|e| e.load_again()));
}

impl Engine {
    fn load_again(self: &Rc<Self>) {
        let Some(app) = self.app.upgrade() else { return };
        let page = app.global::<Nav>().get_page();
        match page {
            Page::Home => self.load_home(true),
            Page::Library => {
                self.load_library();
                self.sync_votes();
            }
            Page::Collection => self.reopen(),
            Page::Podcasts => {
                self.forget_podcasts();
                self.show_podcasts();
                self.find_podcasts();
            }
            Page::History => self.load_past(app.global::<crate::Past>().get_total().max(0) as u32),
            Page::Stats => app.global::<crate::Stats>().invoke_load(),
            _ => {}
        }
        let began = Instant::now();
        self.again.timer.start(TimerMode::Repeated, Duration::from_millis(100), move || {
            with(|e| {
                let gone = began.elapsed();
                if gone >= SHORTEST && (gone >= LONGEST || !e.still_loading(page)) {
                    e.again.timer.stop();
                    e.ui(|app| app.global::<Fresh>().set_busy(false));
                }
            })
        });
    }

    fn still_loading(&self, page: Page) -> bool {
        let Some(app) = self.app.upgrade() else { return false };
        // Cambiata pagina non c'è più niente da aspettare.
        app.global::<Nav>().get_page() == page
            && match page {
                Page::Home => self.home.view().loading,
                Page::Library => self.again.reading.get() > 0,
                Page::Collection => app.global::<Catalog>().get_loading() || app.global::<Podcasts>().get_loading(),
                Page::Podcasts => self.finding_podcasts(),
                Page::Stats => app.global::<crate::Stats>().get_loading(),
                _ => false,
            }
    }
}
