//! L'accesso rapido: le cose fissate, poi quelle consigliate.

use crate::policy::{key, unique};
use kalulu_youtube::pages::{ArtistRef, Item, Song};
use std::collections::HashSet;

/// Posti in tutto, compreso quello per la sorpresa.
pub const PLACES: usize = 28;
const LIMIT: usize = 27;

/// Mescolare con lo stesso seme dà sempre lo stesso ordine.
pub fn shuffle<T>(items: &mut [T], mut seed: u64) {
    for i in (1..items.len()).rev() {
        // xorshift*: basta per non ripetere sempre le stesse cose.
        seed = seed.max(1);
        seed ^= seed >> 12;
        seed ^= seed << 25;
        seed ^= seed >> 27;
        items.swap(
            i,
            (seed.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) as usize % (i + 1),
        );
    }
}

/// Una riga da cui si pesca. Conta solo se tutte le righe da cui dipende sono visibili.
#[derive(Debug, Clone, Default)]
pub struct Source {
    pub items: Vec<Item>,
    pub visible: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Pool {
    pub listen_again: Vec<Source>,
    pub quick_picks: Vec<Source>,
    pub history: Vec<Source>,
    pub others: Vec<Source>,
}

impl Pool {
    /// Prima quello che si riascolta, poi le scelte rapide, la cronologia e infine un po' da ogni riga.
    pub fn candidates(
        &self,
        hidden: &HashSet<String>,
        excluded: impl Fn(&Item) -> bool,
    ) -> Vec<Item> {
        let all = [
            &self.listen_again,
            &self.quick_picks,
            &self.history,
            &self.others,
        ];
        let off = all
            .into_iter()
            .flatten()
            .filter(|s| !s.visible)
            .flat_map(|s| &s.items)
            .map(key);
        let hidden: HashSet<String> = hidden.iter().cloned().chain(off).collect();
        let others: Vec<&Source> = self.others.iter().filter(|s| s.visible).collect();
        let longest = others.iter().map(|s| s.items.len()).max().unwrap_or(0);
        let mixed = (0..longest).flat_map(|i| others.iter().filter_map(move |s| s.items.get(i)));
        let first = all[..3]
            .iter()
            .flat_map(|l| l.iter())
            .filter(|s| s.visible)
            .flat_map(|s| &s.items);
        let good = |i: &&Item| {
            !matches!(i, Item::Song(s) if s.unavailable)
                && !matches!(i, Item::Playlist(p) if p.editable)
                && !hidden.contains(&key(i))
                && !excluded(i)
        };
        unique(first.chain(mixed).filter(good).cloned())
    }
}

/// Cambia l'ordine solo dentro ai posti che si vedono, così resta il meglio.
pub fn shuffle_visible(items: &mut [Item], pinned: &HashSet<String>, seed: u64) {
    let places = (LIMIT - 1).saturating_sub(pinned.len());
    let slots: Vec<usize> = (0..items.len())
        .filter(|i| !pinned.contains(&key(&items[*i])))
        .take(places)
        .collect();
    let mut chosen: Vec<Item> = slots.iter().map(|i| items[*i].clone()).collect();
    shuffle(&mut chosen, seed);
    for (slot, item) in slots.into_iter().zip(chosen) {
        items[slot] = item;
    }
}

pub fn fill(pinned: Vec<Item>, recommended: &[Item]) -> Vec<Item> {
    let updated = |pin: Item| match recommended.iter().find(|r| r.id() == pin.id()) {
        Some(new) => complete(new.clone(), &pin),
        None => pin,
    };
    let pinned = unique(pinned.into_iter().map(updated));
    let limit = (LIMIT - 1).max(pinned.len());
    let mut all = unique(pinned.into_iter().chain(recommended.iter().cloned()));
    all.truncate(limit);
    all
}

fn or<T>(new: &mut Option<T>, old: &Option<T>)
where
    T: Clone,
{
    if new.is_none() {
        new.clone_from(old);
    }
}

fn artists(new: &mut Vec<ArtistRef>, old: &[ArtistRef]) {
    if new.is_empty() {
        *new = old.to_vec();
    }
    for artist in new.iter_mut().filter(|a| a.id.is_none()) {
        artist.id = old
            .iter()
            .find(|o| o.name.eq_ignore_ascii_case(&artist.name))
            .and_then(|o| o.id.clone());
    }
}

/// Un brano appena letto, completato con quello che si sapeva già.
pub fn complete_song(mut new: Song, old: &Song) -> Song {
    if new.title.trim().is_empty() {
        new.title.clone_from(&old.title);
    }
    artists(&mut new.artists, &old.artists);
    or(&mut new.thumbnail, &old.thumbnail);
    or(&mut new.album, &old.album);
    or(&mut new.duration, &old.duration);
    or(&mut new.kind, &old.kind);
    new.explicit |= old.explicit;
    new
}

fn complete(new: Item, old: &Item) -> Item {
    match (new, old) {
        (Item::Song(new), Item::Song(old)) => Item::Song(complete_song(new, old)),
        (Item::Album(mut new), Item::Album(old)) => {
            artists(&mut new.artists, &old.artists);
            or(&mut new.thumbnail, &old.thumbnail);
            or(&mut new.year, &old.year);
            or(&mut new.playlist_id, &old.playlist_id);
            or(&mut new.kind, &old.kind);
            new.explicit |= old.explicit;
            Item::Album(new)
        }
        (Item::Artist(mut new), Item::Artist(old)) => {
            or(&mut new.thumbnail, &old.thumbnail);
            or(&mut new.subtitle, &old.subtitle);
            Item::Artist(new)
        }
        (Item::Playlist(mut new), Item::Playlist(old)) => {
            // La copertina fissata può essere stata scelta a mano.
            new.thumbnail = old.thumbnail.clone().or(new.thumbnail);
            or(&mut new.author, &old.author);
            or(&mut new.count, &old.count);
            or(&mut new.description, &old.description);
            new.editable |= old.editable;
            Item::Playlist(new)
        }
        (Item::Podcast(mut new), Item::Podcast(old)) => {
            or(&mut new.thumbnail, &old.thumbnail);
            or(&mut new.author, &old.author);
            or(&mut new.channel_id, &old.channel_id);
            Item::Podcast(new)
        }
        (_, old) => old.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{ids, playlist, songs};

    fn source(items: &str, visible: bool) -> Source {
        Source {
            items: songs(items),
            visible,
        }
    }

    #[test]
    fn mescola_le_righe_e_rispetta_quelle_spente() {
        let mut mine = source("o3 o4", true);
        mine.items.push(playlist("PLmia", true));
        let pool = Pool {
            listen_again: vec![source("a b", true)],
            quick_picks: vec![source("b c x", true)],
            history: vec![source("d x", false)],
            others: vec![source("o1 o2", true), mine],
        };
        let found = pool.candidates(&HashSet::from(["c".into()]), |i| i.id() == "o2");
        assert_eq!(ids(&found), "a b o1 o3 o4");
    }

    #[test]
    fn i_fissati_restano_e_il_resto_si_mescola() {
        let names: Vec<String> = (0..40).map(|i| format!("s{i}")).collect();
        let mut items = songs(&names.join(" "));
        let pinned = HashSet::from(["s1".into()]);
        shuffle_visible(&mut items, &pinned, 7);
        assert_eq!((items[1].id(), items[30].id()), ("s1", "s30"));
        assert_ne!(ids(&items), names.join(" "));
        let filled = fill(songs("p1 s5"), &items);
        assert_eq!((filled.len(), ids(&filled[..2]).as_str()), (26, "p1 s5"));
        let many: Vec<String> = (0..27).map(|i| format!("p{i}")).collect();
        assert_eq!(fill(songs(&many.join(" ")), &items).len(), 27);
    }
}
