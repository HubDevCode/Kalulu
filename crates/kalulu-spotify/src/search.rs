//! Risultati di ricerca che crescono una pagina alla volta.

use crate::api::{Range, Spotify};
use crate::library::{Card, unique};
use crate::model::{Result, Search, Track};
use std::collections::HashSet;

const PAGE: u32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Tracks,
    Artists,
    Albums,
    Playlists,
}

const KINDS: [Kind; 4] = [Kind::Tracks, Kind::Artists, Kind::Albums, Kind::Playlists];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Results {
    pub query: String,
    pub tracks: Vec<Track>,
    pub artists: Vec<Card>,
    pub albums: Vec<Card>,
    pub playlists: Vec<Card>,
    next: [Option<u32>; 4],
}

impl Results {
    /// Una ricerca vuota non chiede niente.
    pub fn find(spotify: &Spotify, query: &str) -> Result<Self> {
        let mut results = Self {
            query: query.trim().into(),
            ..Default::default()
        };
        if !results.query.is_empty() {
            let page = spotify.search(&results.query, Range::first(PAGE))?;
            results.add(page, &KINDS);
        }
        Ok(results)
    }

    pub fn has_more(&self, kind: Kind) -> bool {
        self.next[kind as usize].is_some()
    }

    /// Aggiunge la pagina dopo. `false` se non ce ne sono altre.
    pub fn more(&mut self, spotify: &Spotify, kind: Kind) -> Result<bool> {
        let Some(offset) = self.next[kind as usize] else {
            return Ok(false);
        };
        // Spotify risponde con tutto: il resto non serve di nuovo.
        let page = spotify.search(
            &self.query,
            Range {
                offset,
                limit: PAGE,
            },
        )?;
        self.add(page, &[kind]);
        Ok(true)
    }

    fn add(&mut self, page: Search, kinds: &[Kind]) {
        for kind in kinds {
            let next = &mut self.next[*kind as usize];
            match kind {
                Kind::Tracks => {
                    *next = page.tracks.next;
                    self.tracks.extend_from_slice(&page.tracks.items);
                    let mut seen = HashSet::new();
                    self.tracks.retain(|t| seen.insert(t.id.clone()));
                }
                Kind::Artists => {
                    *next = page.artists.next;
                    grow(&mut self.artists, page.artists.items.iter().map(Card::from));
                }
                Kind::Albums => {
                    *next = page.albums.next;
                    grow(&mut self.albums, page.albums.items.iter().map(Card::from));
                }
                Kind::Playlists => {
                    *next = page.playlists.next;
                    grow(
                        &mut self.playlists,
                        page.playlists.items.iter().map(Card::from),
                    );
                }
            }
        }
    }
}

fn grow(list: &mut Vec<Card>, more: impl Iterator<Item = Card>) {
    *list = unique(std::mem::take(list).into_iter().chain(more));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Album, Page};

    fn page(ids: &[&str], next: Option<u32>) -> Search {
        let track = |id: &&str| Track {
            id: id.to_string(),
            ..Default::default()
        };
        let album = |id: &&str| Album {
            id: id.to_string(),
            ..Default::default()
        };
        Search {
            tracks: Page {
                items: ids.iter().map(track).collect(),
                total: None,
                next,
            },
            albums: Page {
                items: ids.iter().map(album).collect(),
                total: None,
                next,
            },
            ..Default::default()
        }
    }

    #[test]
    fn cresce_solo_quello_che_si_guarda() {
        let mut results = Results::default();
        results.add(page(&["a", "b"], Some(20)), &KINDS);
        assert!(
            results.has_more(Kind::Tracks)
                && results.has_more(Kind::Albums)
                && !results.has_more(Kind::Artists)
        );
        results.add(page(&["b", "c"], None), &[Kind::Tracks]);
        assert_eq!(
            results
                .tracks
                .iter()
                .map(|t| t.id.as_str())
                .collect::<Vec<_>>(),
            ["a", "b", "c"]
        );
        assert_eq!(results.albums.len(), 2);
        assert!(!results.has_more(Kind::Tracks) && results.has_more(Kind::Albums));
    }
}
