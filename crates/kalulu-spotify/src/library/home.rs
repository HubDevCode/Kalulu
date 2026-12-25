//! Le righe di Spotify per la home, con lo stesso ordine e gli stessi doppioni tolti di Meld.

use super::{Card, Library, unique};
use crate::model::{Album, Category, Home, HomeItem, Result};
use std::collections::HashSet;
use std::sync::mpsc::channel;
use std::time::Duration;

const LISTENING_WAIT: Duration = Duration::from_secs(8);
const MAX_CATEGORIES: usize = 24;
const ITEMS: u32 = 10;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shelf {
    pub key: String,
    /// `None` per le righe di Kalulu: il titolo lo sceglie la grafica dalla chiave.
    pub title: Option<String>,
    pub cards: Vec<Card>,
    /// La prima riga, con le schede piccole.
    pub compact: bool,
    /// L'artista di cui parla la riga.
    pub subject: Option<String>,
    /// Nome che non cambia da un giorno all'altro, per l'ordine scelto a mano.
    pub order_name: String,
}

impl Shelf {
    pub const NEW_RELEASES: &str = "new-releases";
    pub const MORE: &str = "more";
    pub const SIMILAR: &str = "like-listened";
    pub const NEW_FROM_LISTENED: &str = "new-from-listened";
    pub const MIXES: &str = "mixes-listened";
    pub const FINISH_ALBUMS: &str = "finish-albums";

    pub(super) fn new(key: &str, cards: Vec<Card>) -> Self {
        Self {
            key: key.into(),
            order_name: key.into(),
            cards,
            ..Default::default()
        }
    }
}

fn card(item: &HomeItem) -> Card {
    match item {
        HomeItem::Playlist { playlist, .. } => playlist.into(),
        HomeItem::Album(album) => album.into(),
        HomeItem::Artist(artist) => artist.into(),
    }
}

/// Unisce le righe con lo stesso titolo e mette insieme quelle con una scheda sola.
pub(super) fn shelves(home: &Home) -> Vec<Shelf> {
    let mut rows: Vec<Shelf> = Vec::new();
    for (i, section) in home.sections.iter().enumerate() {
        let title = section.title.clone().or_else(|| home.greeting.clone());
        let slug = title.as_deref().unwrap_or("").trim().to_lowercase();
        let order_name = [section.uri.trim(), &slug]
            .into_iter()
            .find(|n| !n.is_empty());
        let shelf = Shelf {
            key: format!("{i}:{}", section.uri),
            cards: unique(section.items.iter().map(card)),
            compact: i == 0,
            order_name: order_name.map_or_else(|| i.to_string(), String::from),
            subject: None,
            title,
        };
        let same = |r: &&mut Shelf| {
            !r.compact
                && !slug.is_empty()
                && r.title
                    .as_ref()
                    .is_some_and(|t| t.trim().to_lowercase() == slug)
        };
        match rows.iter_mut().find(same).filter(|_| !shelf.compact) {
            Some(first) => {
                first.cards = unique(
                    std::mem::take(&mut first.cards)
                        .into_iter()
                        .chain(shelf.cards),
                )
            }
            None => rows.push(shelf),
        }
    }
    let (mut rows, alone): (Vec<_>, Vec<_>) = rows
        .into_iter()
        .partition(|r| r.compact || r.cards.len() > 1);
    let shown: HashSet<_> = rows
        .iter()
        .flat_map(|r| &r.cards)
        .map(|c| (c.kind, c.id.clone()))
        .collect();
    let mut gathered = unique(alone.into_iter().flat_map(|r| r.cards));
    gathered.retain(|c| !shown.contains(&(c.kind, c.id.clone())));
    if gathered.len() > 1 {
        rows.push(Shelf::new(Shelf::MORE, gathered));
    }
    rows
}

/// Prima riga di Spotify, uscite nuove, righe da quello che si ascolta, poi il resto.
fn arrange(home: Vec<Shelf>, releases: &[Album], listening: Vec<Shelf>) -> Vec<Shelf> {
    let releases = unique(releases.iter().map(Card::from));
    let released: HashSet<_> = releases.iter().map(|c| c.id.clone()).collect();
    let own = listening.into_iter().filter_map(|mut shelf| {
        if shelf.key == Shelf::NEW_FROM_LISTENED {
            shelf.cards.retain(|c| !released.contains(&c.id));
            if shelf.cards.len() < 2 {
                return None;
            }
        }
        Some(shelf)
    });
    let mut home = home.into_iter();
    let new = (!releases.is_empty()).then(|| Shelf::new(Shelf::NEW_RELEASES, releases));
    home.next()
        .into_iter()
        .chain(new)
        .chain(own)
        .chain(home)
        .collect()
}

impl Library {
    /// Le righe della home. `listening` aggiunge quelle ricavate dagli ascolti, se arrivano in tempo.
    pub fn home(&self, time_zone: &str, listening: bool) -> Result<Vec<Shelf>> {
        let (sender, own) = channel();
        if listening {
            let library = self.clone();
            // Se ci mette troppo si va avanti senza: quello che trova resta pronto per la prossima volta.
            std::thread::spawn(move || sender.send(library.listening_shelves()));
        } else {
            drop(sender);
        }
        std::thread::scope(|s| {
            let releases = s.spawn(|| {
                let list = self.new_releases();
                list.refresh(false)
                    .map(|()| list.state().items.clone())
                    .unwrap_or_default()
            });
            let home = shelves(&self.0.spotify.home(time_zone, ITEMS)?);
            let own = own.recv_timeout(LISTENING_WAIT).unwrap_or_default();
            Ok(arrange(home, &releases.join().unwrap_or_default(), own))
        })
    }

    /// Generi e umori, da mostrare come filtri.
    pub fn categories(&self) -> Result<Vec<Category>> {
        let mut all = self.0.spotify.categories()?;
        all.truncate(MAX_CATEGORIES);
        Ok(all)
    }

    pub fn category(&self, uri: &str) -> Result<Vec<Shelf>> {
        Ok(shelves(&self.0.spotify.browse_page(uri, ITEMS)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{HomeSection, Playlist};

    fn section(uri: &str, title: Option<&str>, ids: &str) -> HomeSection {
        let item = |id: &str| HomeItem::Playlist {
            playlist: Playlist {
                id: id.into(),
                ..Default::default()
            },
            format: None,
            color: None,
            made_for: None,
        };
        HomeSection {
            uri: uri.into(),
            title: title.map(String::from),
            items: ids.split(' ').map(item).collect(),
            ..Default::default()
        }
    }

    fn show(rows: &[Shelf]) -> Vec<String> {
        let ids = |r: &Shelf| {
            r.cards
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        };
        rows.iter()
            .map(|r| format!("{}|{}", r.title.as_deref().unwrap_or(&r.key), ids(r)))
            .collect()
    }

    #[test]
    fn unisce_doppioni_e_righe_corte() {
        let sections = vec![
            section("s0", None, "a b"),
            section("s1", Some("For you"), "c d"),
            section("s2", Some("Solo uno"), "e"),
            section("s3", Some(" for you "), "d f"),
            section("s4", Some("More"), "a"),
            section("", Some("Fine"), "g"),
        ];
        let home = Home {
            greeting: Some("Good evening".into()),
            sections,
        };
        let rows = shelves(&home);
        assert_eq!(show(&rows), ["Good evening|a b", "For you|c d f", "more|e g"]);
        assert_eq!((rows[0].compact, rows[1].order_name.as_str()), (true, "s1"));
        let album = |id: &str| Album {
            id: id.into(),
            ..Default::default()
        };
        let cards = |ids: &[&str]| ids.iter().map(|i| Card::from(&album(i))).collect();
        let own = vec![
            Shelf::new(Shelf::MIXES, cards(&["m"])),
            Shelf::new(Shelf::NEW_FROM_LISTENED, cards(&["n1", "n2"])),
        ];
        let rows = arrange(rows, &[album("n1")], own);
        assert_eq!(
            show(&rows),
            [
                "Good evening|a b",
                "new-releases|n1",
                "mixes-listened|m",
                "For you|c d f",
                "more|e g"
            ]
        );
    }
}
