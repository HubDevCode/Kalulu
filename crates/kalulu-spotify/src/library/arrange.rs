//! Ordinare e cercare dentro a una lista, e le disposizioni scelte da chi ascolta.

use crate::model::{Entry, Track};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    /// L'ordine di Spotify.
    #[default]
    Spotify,
    Title,
    Artist,
    Album,
    Duration,
    DateAdded,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Order {
    pub sort: Sort,
    pub descending: bool,
}

impl Order {
    /// Nel verso con cui ci si aspetta di partire: per data, dal più recente.
    pub fn by(sort: Sort) -> Self {
        Self {
            sort,
            descending: sort == Sort::DateAdded,
        }
    }
}

/// I brani che corrispondono alla ricerca, nell'ordine chiesto. Con `Order::default()` e senza ricerca è la lista com'è.
pub fn arranged(items: &[Entry], query: &str, order: Order) -> Vec<Entry> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() && order == Order::default() {
        return items.to_vec();
    }
    let album = |t: &Track| {
        t.album
            .as_ref()
            .map_or(String::new(), |a| a.name.to_lowercase())
    };
    let matches = |t: &Track| {
        let artists: Vec<&str> = t.artists.iter().map(|a| a.name.as_str()).collect();
        let text = format!("{} {} {}", t.name, artists.join(" "), album(t)).to_lowercase();
        words.iter().all(|w| text.contains(w))
    };
    let mut found: Vec<(&Entry, &Track)> = items
        .iter()
        .filter_map(|e| Some((e, e.track.as_ref()?)))
        .filter(|(_, t)| matches(t))
        .collect();
    fn sort<K: Ord>(found: &mut [(&Entry, &Track)], descending: bool, key: impl Fn(&Track) -> K) {
        if descending {
            found.sort_by_key(|(_, t)| Reverse(key(t)))
        } else {
            found.sort_by_key(|(_, t)| key(t))
        }
    }
    let down = order.descending;
    match order.sort {
        Sort::Spotify if down => found.reverse(),
        Sort::Spotify => {}
        Sort::Title => sort(&mut found, down, |t| t.name.to_lowercase()),
        Sort::Artist => sort(&mut found, down, |t| {
            t.artists
                .first()
                .map_or(String::new(), |a| a.name.to_lowercase())
        }),
        Sort::Album => sort(&mut found, down, album),
        Sort::Duration => sort(&mut found, down, |t| t.duration_ms),
        Sort::DateAdded => {
            let (mut dated, undated): (Vec<_>, Vec<_>) = found
                .into_iter()
                .partition(|(e, _)| e.added_at.as_ref().is_some_and(|a| !a.is_empty()));
            dated.sort_by_key(|(e, _)| Reverse(e.added_at.clone()));
            if !down {
                dated.reverse();
            }
            dated.extend(undated);
            found = dated;
        }
    }
    found.into_iter().map(|(e, _)| e.clone()).collect()
}

const MAX_PLACED: usize = 1000;

/// L'ordine dato a mano a righe della home o playlist, e quelle spente. Le cose nuove vanno in fondo.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserOrder {
    pub placed: Vec<String>,
    pub off: Vec<String>,
}

impl UserOrder {
    pub fn apply<T>(&self, mut list: Vec<T>, name: impl Fn(&T) -> &str) -> Vec<T> {
        let mut rank: HashMap<&str, usize> = HashMap::new();
        for (i, placed) in self.placed.iter().enumerate() {
            rank.entry(placed).or_insert(i);
        }
        list.sort_by_key(|item| rank.get(name(item)).copied().unwrap_or(usize::MAX));
        list
    }

    /// Sposta una riga tra quelle mostrate. Le altre conosciute restano in coda all'ordine.
    pub fn move_to(&mut self, shown: &[String], from: usize, to: usize) {
        let mut names: Vec<String> = Vec::new();
        for name in shown {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        if from < names.len() && to < names.len() {
            let name = names.remove(from);
            names.insert(to, name);
            let rest: Vec<String> = self
                .placed
                .iter()
                .filter(|p| !names.contains(p))
                .cloned()
                .collect();
            names.extend(rest);
            names.truncate(MAX_PLACED);
            self.placed = names;
        }
    }

    pub fn set_off(&mut self, name: &str, off: bool) {
        self.off.retain(|n| n != name);
        if off {
            self.off.push(name.into());
        }
    }

    pub fn is_off(&self, name: &str) -> bool {
        self.off.iter().any(|n| n == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Album, Artist};

    fn list() -> Vec<Entry> {
        let item =
            |id: &str, name: &str, artist: &str, album: &str, seconds: u64, added: Option<&str>| {
                Entry {
                    uid: Some(id.into()),
                    added_at: added.map(String::from),
                    track: Some(Track {
                        name: name.into(),
                        artists: vec![Artist {
                            name: artist.into(),
                            ..Default::default()
                        }],
                        album: Some(Album {
                            name: album.into(),
                            ..Default::default()
                        }),
                        duration_ms: seconds * 1000,
                        ..Default::default()
                    }),
                    ..Default::default()
                }
            };
        vec![
            item(
                "a",
                "Numb",
                "Linkin Park",
                "Meteora",
                187,
                Some("2026-01-03T10:00:00Z"),
            ),
            item(
                "b",
                "Faint",
                "Linkin Park",
                "Meteora",
                162,
                Some("2026-03-01T10:00:00Z"),
            ),
            item("c", "Feel Good Inc.", "Gorillaz", "Demon Days", 222, None),
            Entry {
                uid: Some("d".into()),
                ..Default::default()
            },
        ]
    }

    fn ids(query: &str, sort: Sort, turned: bool) -> String {
        let mut order = Order::by(sort);
        order.descending ^= turned;
        arranged(&list(), query, order)
            .into_iter()
            .map(|e| e.uid.unwrap())
            .collect()
    }

    #[test]
    fn cerca_e_ordina() {
        for (query, expected) in [
            ("", "abcd"),
            ("linkin", "ab"),
            ("demon good", "c"),
            ("METEORA faint", "b"),
            ("linkin demon", ""),
        ] {
            assert_eq!(ids(query, Sort::Spotify, false), expected, "{query}");
        }
        for (sort, normal, turned) in [
            (Sort::Title, "bca", "acb"),
            (Sort::Artist, "cab", "abc"),
            (Sort::Album, "cab", "abc"),
            (Sort::Duration, "bac", "cab"),
            (Sort::DateAdded, "bac", "abc"),
            (Sort::Spotify, "abcd", "cba"),
        ] {
            assert_eq!(
                (ids("", sort, false).as_str(), ids("", sort, true).as_str()),
                (normal, turned),
                "{sort:?}"
            );
        }
    }

    #[test]
    fn ordine_a_mano() {
        let names = |text: &str| text.split(' ').map(String::from).collect::<Vec<_>>();
        let shown = |order: &UserOrder, text| order.apply(names(text), |n| n).join(" ");
        let mut order = UserOrder {
            placed: names("c via a b"),
            ..Default::default()
        };
        assert_eq!(shown(&order, "x a b y c"), "c a b x y");
        order.move_to(&names("a b"), 1, 0);
        assert_eq!(order.placed, names("b a c via"));
        order.move_to(&names("a b"), 0, 5);
        assert_eq!(order.placed, names("b a c via"));
        let mut order = UserOrder::default();
        for to in 0..3 {
            let now = order.apply(names("a b c d"), |n| n);
            order.move_to(&now, 3, to);
        }
        assert_eq!(shown(&order, "a b c d"), "d c b a");
        order.set_off("a", true);
        order.set_off("a", true);
        assert!(order.is_off("a") && order.off.len() == 1);
        order.set_off("a", false);
        assert!(!order.is_off("a"));
    }
}
