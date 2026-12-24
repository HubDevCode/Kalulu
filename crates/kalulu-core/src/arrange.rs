//! Gli ordini in cui si guarda una playlist e la ricerca al suo interno.

use kalulu_data::{PlayValues, PlaylistEntry, search_key};
use kalulu_youtube::pages::Song;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaylistSort {
    /// Come l'ha messa in fila chi ascolta: l'unico ordine in cui si possono spostare i brani.
    #[default]
    Original,
    DateAdded,
    Title,
    Artist,
    Album,
    Duration,
    Year,
    ListeningTime,
    MostPlayed,
    LastUsed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistOrder {
    pub sort: PlaylistSort,
    pub descending: bool,
}

impl PlaylistOrder {
    /// Un ordine appena scelto: i più ascoltati e gli ultimi partono dal più alto, gli altri tengono il verso.
    pub fn choose(self, sort: PlaylistSort) -> Self {
        let falls = matches!(sort, PlaylistSort::MostPlayed | PlaylistSort::LastUsed);
        Self {
            sort,
            descending: falls || self.descending,
        }
    }

    pub fn can_move(self) -> bool {
        self.sort == PlaylistSort::Original
    }
}

fn year(song: &Song) -> Option<u32> {
    let date = song.date.as_ref()?;
    date.split(|c: char| !c.is_ascii_digit())
        .find(|p| p.len() == 4)?
        .parse()
        .ok()
}

/// Titolo, artisti e album contengono quello che si cerca, accenti a parte.
pub fn matches(song: &Song, query: &str) -> bool {
    let query = search_key(query.trim());
    let album = song.album.as_ref().map_or("", |a| a.name.as_str());
    query.is_empty()
        || search_key(&format!("{} {} {album}", song.title, song.artist_names())).contains(&query)
}

/// I brani della playlist nell'ordine chiesto, solo quelli cercati. A chi manca il dato tocca il fondo.
pub fn arranged(
    entries: &[PlaylistEntry],
    query: &str,
    order: PlaylistOrder,
    plays: &HashMap<String, PlayValues>,
) -> Vec<PlaylistEntry> {
    let mut found: Vec<PlaylistEntry> = entries
        .iter()
        .filter(|e| matches(&e.song, query))
        .cloned()
        .collect();
    fn by<K: Ord>(
        found: &mut [PlaylistEntry],
        down: bool,
        key: impl Fn(&PlaylistEntry) -> Option<K>,
    ) {
        found.sort_by(|a, b| match (key(a), key(b)) {
            (None, None) => Ordering::Equal,
            (None, _) => Ordering::Greater,
            (_, None) => Ordering::Less,
            (Some(a), Some(b)) if down => b.cmp(&a),
            (Some(a), Some(b)) => a.cmp(&b),
        });
    }
    let down = order.descending;
    let value = |e: &PlaylistEntry, get: fn(&PlayValues) -> i64| plays.get(&e.song.id).map(get);
    match order.sort {
        PlaylistSort::Original => {}
        PlaylistSort::DateAdded => by(&mut found, down, |e| Some(e.entry)),
        PlaylistSort::Title => by(&mut found, down, |e| Some(e.song.title.to_lowercase())),
        PlaylistSort::Artist => by(&mut found, down, |e| {
            Some(e.song.artist_names().to_lowercase())
        }),
        PlaylistSort::Album => by(&mut found, down, |e| {
            Some(e.song.album.as_ref()?.name.to_lowercase())
        }),
        PlaylistSort::Duration => by(&mut found, down, |e| e.song.duration),
        PlaylistSort::Year => by(&mut found, down, |e| year(&e.song)),
        PlaylistSort::ListeningTime => by(&mut found, down, |e| value(e, |v| v.heard_ms)),
        PlaylistSort::MostPlayed => by(&mut found, down, |e| value(e, |v| v.plays)),
        PlaylistSort::LastUsed => by(&mut found, down, |e| value(e, |v| v.last_at)),
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> Vec<PlaylistEntry> {
        [
            ("b", "Città vuota", Some(180)),
            ("a", "Amandoti", None),
            ("c", "bang", Some(90)),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (id, title, duration))| PlaylistEntry {
            entry: 10 - i as i64,
            song: Song {
                id: id.into(),
                title: title.into(),
                duration,
                ..Default::default()
            },
        })
        .collect()
    }

    fn ids(sort: PlaylistSort, descending: bool, query: &str) -> String {
        let plays = HashMap::from([(
            "c".into(),
            PlayValues {
                plays: 3,
                ..Default::default()
            },
        )]);
        arranged(
            &entries(),
            query,
            PlaylistOrder { sort, descending },
            &plays,
        )
        .iter()
        .map(|e| e.song.id.as_str())
        .collect()
    }

    #[test]
    fn ordini() {
        assert_eq!(ids(PlaylistSort::Original, true, ""), "bac");
        assert_eq!(ids(PlaylistSort::Title, false, ""), "acb");
        assert_eq!(ids(PlaylistSort::DateAdded, false, ""), "cab");
        // Chi non ha la durata resta in fondo nei due versi.
        assert_eq!(ids(PlaylistSort::Duration, false, ""), "cba");
        assert_eq!(ids(PlaylistSort::Duration, true, ""), "bca");
        assert_eq!(ids(PlaylistSort::MostPlayed, true, ""), "cba");
        assert_eq!(ids(PlaylistSort::Original, false, "citta"), "b");
        let order = PlaylistOrder::default().choose(PlaylistSort::LastUsed);
        assert!(order.descending && !order.can_move());
    }
}
