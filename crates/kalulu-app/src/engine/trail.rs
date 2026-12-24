//! La strada fatta tra le pagine, per tornare indietro una alla volta.

use super::*;

/// Quante pagine si ricordano.
const LONGEST: usize = 60;

pub(super) struct Trail {
    here: (Page, Item),
    behind: Vec<(Page, Item)>,
}

impl Default for Trail {
    fn default() -> Self {
        Self { here: (Page::Home, Item::default()), behind: Vec::new() }
    }
}

impl Trail {
    fn same(a: &(Page, Item), b: &(Page, Item)) -> bool {
        a.0 == b.0 && (a.0 != Page::Collection || a.1.song.id == b.1.song.id)
    }

    fn visit(&mut self, page: Page, item: Item) {
        let next = (page, item);
        if Self::same(&self.here, &next) {
            return;
        }
        self.behind.push(std::mem::replace(&mut self.here, next));
        if self.behind.len() > LONGEST {
            self.behind.remove(0);
        }
    }

    /// Senza una strada si torna alla home.
    fn back(&mut self) -> (Page, Item) {
        self.here = self.behind.pop().unwrap_or((Page::Home, Item::default()));
        self.here.clone()
    }
}

pub(super) fn connect(app: &App) {
    let nav = app.global::<Nav>();
    nav.on_visited(|| {
        with(|e| {
            e.ui(|app| {
                let nav = app.global::<Nav>();
                e.trail.borrow_mut().visit(nav.get_page(), nav.get_item());
                if nav.get_page() == Page::Podcasts {
                    e.show_podcasts();
                    e.find_podcasts();
                }
            })
        })
    });
    nav.on_back(|| {
        with(|e| {
            let (page, item) = e.trail.borrow_mut().back();
            e.ui(|app| {
                let nav = app.global::<Nav>();
                if page == Page::Collection {
                    nav.set_item(item.clone());
                    e.open(&item);
                }
                nav.invoke_go(page);
            })
        })
    });
    nav.on_set_full(|on| with(|e| e.set_full(on)));
}

impl Engine {
    pub(super) fn set_full(&self, on: bool) {
        self.ui(|app| {
            app.window().set_fullscreen(on);
            app.global::<Nav>().set_full(on);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str) -> Item {
        Item { song: Song { id: id.into(), ..Default::default() }, ..Default::default() }
    }

    #[test]
    fn it_goes_back_one_page_at_a_time() {
        let mut trail = Trail::default();
        trail.visit(Page::Search, item(""));
        trail.visit(Page::Collection, item("artista"));
        trail.visit(Page::Collection, item("artista"));
        trail.visit(Page::Collection, item("album"));
        assert_eq!(trail.back().1.song.id, "artista");
        assert_eq!(trail.back().0, Page::Search);
        assert_eq!(trail.back().0, Page::Home);
        assert_eq!(trail.back().0, Page::Home);
    }
}
