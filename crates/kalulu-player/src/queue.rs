//! La coda: ordine mostrato, ordine originale e casuale, con le stesse regole di Meld.

use kalulu_youtube::pages::Song;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{BuildHasher, Hasher, RandomState};

/// Un posto nella coda. La chiave distingue due copie dello stesso brano.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub key: u64,
    pub song: Song,
    /// Aggiunto dai consigli, non da chi ascolta.
    #[serde(default)]
    pub suggested: bool,
    /// Chi lo ha portato, se la coda si riempie un po' alla volta da fuori.
    #[serde(default)]
    pub source: Option<u64>,
}

/// Si salva così com'è per ritrovare la coda al prossimo avvio.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Queue {
    entries: Vec<Entry>,
    /// Chiavi nell'ordine di partenza, quello a cui si torna togliendo il casuale.
    original: Vec<u64>,
    current: Option<usize>,
    shuffled: bool,
    next_key: u64,
}

/// Quello che serve per rimettere i brani tolti.
#[derive(Debug, Clone, PartialEq)]
pub struct Removal {
    items: Vec<(usize, Entry)>,
    original: Vec<(usize, u64)>,
    current: Option<u64>,
}

impl Queue {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    pub fn current(&self) -> Option<&Entry> {
        self.entries.get(self.current?)
    }

    pub fn is_shuffled(&self) -> bool {
        self.shuffled
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&Entry> {
        self.entries.get(index)
    }

    pub fn index_of(&self, key: u64) -> Option<usize> {
        self.entries.iter().position(|e| e.key == key)
    }

    /// Brani che restano dopo quello attuale.
    pub fn upcoming(&self) -> &[Entry] {
        &self.entries[self.current.map_or(0, |i| i + 1)..]
    }

    fn make(&mut self, songs: impl IntoIterator<Item = Song>, suggested: bool) -> Vec<Entry> {
        let playable = songs.into_iter().filter(|s| !s.unavailable);
        playable
            .map(|song| {
                self.next_key += 1;
                Entry {
                    key: self.next_key,
                    song,
                    suggested,
                    source: None,
                }
            })
            .collect()
    }

    /// Una coda nuova. `start` conta anche i brani non disponibili, che si tolgono.
    pub fn set(&mut self, songs: Vec<Song>, start: usize) {
        let before = songs.iter().take(start).filter(|s| !s.unavailable).count();
        self.entries = self.make(songs, false);
        self.original = self.entries.iter().map(|e| e.key).collect();
        self.shuffled = false;
        self.current = (!self.entries.is_empty()).then(|| before.min(self.entries.len() - 1));
    }

    /// Una coda nuova tutta mescolata, anche il primo brano.
    pub fn set_shuffled(&mut self, songs: Vec<Song>) {
        self.set(songs, 0);
        shuffle(&mut self.entries);
        self.shuffled = !self.entries.is_empty();
    }

    pub fn clear(&mut self) {
        *self = Self {
            next_key: self.next_key,
            ..Default::default()
        };
    }

    pub fn go_to(&mut self, index: usize) -> Option<&Entry> {
        self.entries.get(index)?;
        self.current = Some(index);
        self.current()
    }

    /// Altri brani in fondo, per esempio la pagina dopo di una playlist. Col casuale si mescolano a quelli che mancano.
    pub fn append(&mut self, songs: Vec<Song>, suggested: bool) {
        let new = self.make(songs, suggested);
        self.original.extend(new.iter().map(|e| e.key));
        if self.shuffled && !suggested {
            let first = self.current.map_or(0, |i| i + 1);
            for entry in new {
                let at = first + random(self.entries.len() - first + 1);
                self.entries.insert(at, entry);
            }
        } else {
            self.entries.extend(new);
        }
    }

    /// Aggiunge in fondo ai brani scelti, prima dei consigli.
    pub fn add(&mut self, songs: Vec<Song>, no_duplicates: bool) {
        let songs = self.without_duplicates(songs, no_duplicates);
        let first = self.current.map_or(0, |i| i + 1);
        let at = self.entries[first..]
            .iter()
            .position(|e| e.suggested)
            .map_or(self.entries.len(), |i| first + i);
        self.insert(songs, at);
    }

    /// Mette i brani subito dopo quello attuale.
    pub fn play_next(&mut self, songs: Vec<Song>, no_duplicates: bool) {
        let songs = self.without_duplicates(songs, no_duplicates);
        self.insert(songs, self.current.map_or(0, |i| i + 1));
    }

    fn insert(&mut self, songs: Vec<Song>, at: usize) {
        // Nell'ordine originale vanno dopo lo stesso brano che li precede qui.
        let previous = at.checked_sub(1).map(|i| self.entries[i].key);
        let place = previous
            .and_then(|k| self.original.iter().position(|o| *o == k))
            .map_or(0, |i| i + 1);
        let new = self.make(songs, false);
        self.original
            .splice(place..place, new.iter().map(|e| e.key));
        self.entries.splice(at..at, new);
        if self.current.is_none() && !self.entries.is_empty() {
            self.current = Some(0);
        }
    }

    /// Una coda che si riempie da fuori: i primi brani.
    pub fn start_source(&mut self, source: u64, songs: Vec<Song>, shuffled: bool) {
        self.set(songs, 0);
        self.entries
            .iter_mut()
            .for_each(|e| e.source = Some(source));
        self.shuffled = shuffled && !self.entries.is_empty();
    }

    /// Altri brani della stessa fonte: davanti ai suoi (quelli che vengono prima) o dopo i brani scelti.
    /// L'ordine lo decide la fonte, anche col casuale.
    pub fn feed(&mut self, source: u64, songs: Vec<Song>, front: bool) {
        let playing = self.current().map(|e| e.key);
        let at = if front {
            self.entries.iter().position(|e| e.source == Some(source))
        } else {
            let first = self.current.map_or(0, |i| i + 1);
            let suggested = self.entries[first..].iter().position(|e| e.suggested);
            suggested.map(|i| first + i)
        };
        let known = self.next_key;
        self.insert(songs, at.unwrap_or(self.entries.len()));
        for entry in self.entries.iter_mut().filter(|e| e.key > known) {
            entry.source = Some(source);
        }
        self.current = playing.and_then(|k| self.index_of(k)).or(self.current);
    }

    pub fn has_source(&self, source: u64) -> bool {
        self.entries.iter().any(|e| e.source == Some(source))
    }

    fn without_duplicates(&mut self, songs: Vec<Song>, active: bool) -> Vec<Song> {
        if !active {
            return songs;
        }
        let playing = self.current().map(|e| e.song.id.clone());
        let mut seen: HashSet<String> = HashSet::new();
        let songs: Vec<Song> = songs
            .into_iter()
            .filter(|s| Some(&s.id) != playing.as_ref() && seen.insert(s.id.clone()))
            .collect();
        let old: Vec<usize> = (0..self.entries.len())
            .filter(|i| Some(*i) != self.current && seen.contains(&self.entries[*i].song.id))
            .collect();
        self.remove(&old);
        songs
    }

    /// Sposta un brano senza che diventi una scelta di chi ascolta.
    pub fn bring(&mut self, from: usize, to: usize) {
        let suggested = self.get(from).is_some_and(|e| e.suggested);
        self.move_to(from, to);
        if let Some(entry) = self.entries.get_mut(to) {
            entry.suggested = suggested;
        }
    }

    pub fn move_to(&mut self, from: usize, to: usize) {
        if from >= self.entries.len() || to >= self.entries.len() || from == to {
            return;
        }
        let playing = self.current().map(|e| e.key);
        let entry = self.entries.remove(from);
        self.entries.insert(
            to,
            Entry {
                suggested: false,
                ..entry
            },
        );
        if !self.shuffled {
            self.original = self.entries.iter().map(|e| e.key).collect();
        }
        self.current = playing.and_then(|k| self.index_of(k));
    }

    /// Toglie dei posti. Se c'è anche quello attuale, il prossimo prende il suo posto.
    pub fn remove(&mut self, indices: &[usize]) -> Removal {
        let gone: HashSet<usize> = indices
            .iter()
            .copied()
            .filter(|i| *i < self.entries.len())
            .collect();
        let keys: HashSet<u64> = gone.iter().map(|i| self.entries[*i].key).collect();
        let playing = self.current().map(|e| e.key);
        let mut removal = Removal {
            items: Vec::new(),
            original: Vec::new(),
            current: playing,
        };
        let before = self
            .current
            .map(|c| c - gone.iter().filter(|i| **i < c).count());
        for (i, key) in self
            .original
            .iter()
            .enumerate()
            .filter(|(_, k)| keys.contains(k))
        {
            removal.original.push((i, *key));
        }
        self.original.retain(|k| !keys.contains(k));
        for (i, entry) in std::mem::take(&mut self.entries).into_iter().enumerate() {
            if gone.contains(&i) {
                removal.items.push((i, entry))
            } else {
                self.entries.push(entry)
            }
        }
        self.current = before
            .filter(|_| !self.entries.is_empty())
            .map(|c| c.min(self.entries.len() - 1));
        removal
    }

    /// Annulla [`Queue::remove`], anche se intanto la coda è cambiata.
    pub fn restore(&mut self, removal: Removal) {
        let playing = self.current().map(|e| e.key);
        let known: HashSet<u64> = self.original.iter().copied().collect();
        for (i, key) in removal.original.iter().filter(|(_, k)| !known.contains(k)) {
            self.original.insert((*i).min(self.original.len()), *key);
        }
        for (i, entry) in removal
            .items
            .into_iter()
            .filter(|(_, e)| !known.contains(&e.key))
        {
            self.entries.insert(i.min(self.entries.len()), entry);
        }
        self.current = playing
            .and_then(|k| self.index_of(k))
            .or_else(|| removal.current.and_then(|k| self.index_of(k)));
    }

    /// Mescola quelli che mancano, tenendo gli ascoltati al loro posto e i consigli in fondo; o rimette l'ordine di prima.
    pub fn toggle_shuffle(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        let first = self.current.map_or(0, |i| i + 1);
        let rest = self.entries.split_off(first);
        self.shuffled = !self.shuffled;
        if self.shuffled {
            let (suggested, mut chosen): (Vec<_>, Vec<_>) =
                rest.into_iter().partition(|e| e.suggested);
            shuffle(&mut chosen);
            self.entries.extend(chosen);
            self.entries.extend(suggested);
        } else {
            let mut rest = rest;
            let place = |k: u64| self.original.iter().position(|o| *o == k);
            rest.sort_by_key(|e| place(e.key));
            self.entries.extend(rest);
            self.original = self.entries.iter().map(|e| e.key).collect();
        }
    }

    /// Sostituisce tutto quello che viene dopo il brano attuale.
    pub fn replace_upcoming(&mut self, songs: Vec<Song>, suggested: bool) {
        self.entries.truncate(self.current.map_or(0, |i| i + 1));
        let kept: HashSet<u64> = self.entries.iter().map(|e| e.key).collect();
        self.original.retain(|k| kept.contains(k));
        let new = self.make(songs, suggested);
        self.original.extend(new.iter().map(|e| e.key));
        self.entries.extend(new);
    }

    /// Come `replace_upcoming`, ma i brani che c'erano già restano gli stessi posti.
    pub fn set_upcoming(&mut self, songs: Vec<Song>) {
        let first = self.current.map_or(0, |i| i + 1);
        let mut old = self.entries.split_off(first);
        let mut new = self.make(songs, false);
        for entry in &mut new {
            if let Some(i) = old.iter().position(|o| o.song.id == entry.song.id) {
                let known = old.remove(i);
                (entry.key, entry.source) = (known.key, known.source);
            }
        }
        self.entries.extend(new);
        self.original = self.entries.iter().map(|e| e.key).collect();
        self.shuffled = false;
    }

    /// Dove sta ogni posto nell'ordine di partenza.
    pub fn original_places(&self) -> Vec<usize> {
        let places: HashMap<u64, usize> = self
            .original
            .iter()
            .enumerate()
            .map(|(i, k)| (*k, i))
            .collect();
        let place = |e: &Entry| places.get(&e.key).copied().unwrap_or(0);
        self.entries.iter().map(place).collect()
    }

    /// Una coda decisa altrove: i brani mostrati, il loro posto nell'ordine di partenza e quello attuale.
    /// I brani che c'erano già restano gli stessi posti; con `keep` quello attuale non si tocca.
    pub fn arrange(
        &mut self,
        songs: Vec<(Song, bool)>,
        places: &[usize],
        current: Option<usize>,
        shuffled: bool,
        keep: bool,
    ) {
        let mut playing = self.current().map(|e| e.key);
        let mut old: HashMap<String, VecDeque<u64>> = HashMap::new();
        for entry in &self.entries {
            if Some(entry.key) != playing {
                let keys = old.entry(entry.song.id.clone()).or_default();
                keys.push_back(entry.key);
            }
        }
        let mut order = Vec::new();
        let mut entries = Vec::new();
        let mut now = None;
        for (i, (song, suggested)) in songs.into_iter().enumerate() {
            if song.unavailable {
                continue;
            }
            let is_current = current == Some(i);
            let known = if is_current && keep {
                playing.take()
            } else {
                old.get_mut(&song.id).and_then(VecDeque::pop_front)
            };
            let key = known.unwrap_or_else(|| {
                self.next_key += 1;
                self.next_key
            });
            if is_current {
                now = Some(entries.len());
            }
            order.push((places.get(i).copied().unwrap_or(i), key));
            entries.push(Entry {
                key,
                song,
                suggested,
                source: None,
            });
        }
        order.sort_by_key(|(place, _)| *place);
        self.original = order.into_iter().map(|(_, key)| key).collect();
        self.current = now.or((!entries.is_empty()).then_some(0));
        self.shuffled = shuffled && !entries.is_empty();
        self.entries = entries;
    }

    /// Cambia i dati di un brano senza spostarlo (durata, passaggio da audio a video…).
    pub fn update(&mut self, key: u64, change: impl FnOnce(&mut Song)) {
        if let Some(i) = self.index_of(key) {
            change(&mut self.entries[i].song);
        }
    }

    /// Rimette a posto una coda letta dal disco, che può essere rovinata o di una versione vecchia.
    pub fn repaired(mut self) -> Self {
        let mut seen = HashSet::new();
        let playing = self.current().map(|e| e.key);
        self.entries
            .retain(|e| seen.insert(e.key) && !e.song.id.is_empty() && !e.song.unavailable);
        let keys: HashSet<u64> = self.entries.iter().map(|e| e.key).collect();
        let mut listed = HashSet::new();
        self.original
            .retain(|k| keys.contains(k) && listed.insert(*k));
        if self.original.len() != self.entries.len() {
            self.original = self.entries.iter().map(|e| e.key).collect();
        }
        self.next_key = keys.iter().copied().max().unwrap_or(0).max(self.next_key);
        self.current = playing
            .and_then(|k| self.index_of(k))
            .or((!self.entries.is_empty()).then_some(0));
        self
    }
}

/// Un numero a caso sotto `limit`.
pub(crate) fn random(limit: usize) -> usize {
    (RandomState::new().build_hasher().finish() % limit.max(1) as u64) as usize
}

fn shuffle<T>(items: &mut [T]) {
    for i in (1..items.len()).rev() {
        items.swap(i, random(i + 1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str) -> Song {
        Song {
            id: id.into(),
            title: id.into(),
            ..Default::default()
        }
    }

    fn songs(ids: &str) -> Vec<Song> {
        ids.chars().map(|c| song(&c.to_string())).collect()
    }

    fn queue(ids: &str, start: usize) -> Queue {
        let mut q = Queue::default();
        q.set(songs(ids), start);
        q
    }

    fn ids(q: &Queue) -> String {
        q.entries().iter().map(|e| e.song.id.as_str()).collect()
    }

    fn playing(q: &Queue) -> &str {
        &q.current().unwrap().song.id
    }

    #[test]
    fn una_fonte_riempie_la_coda_intorno_al_brano() {
        let make = |ids: &[&str]| -> Vec<Song> {
            let song = |id: &&str| Song {
                id: (*id).into(),
                ..Default::default()
            };
            ids.iter().map(song).collect()
        };
        let mut q = Queue::default();
        q.start_source(7, make(&["c"]), false);
        q.append(make(&["consiglio"]), true);
        q.feed(7, make(&["d", "e"]), false);
        q.feed(7, make(&["a", "b"]), true);
        let ids = |q: &Queue| {
            q.entries()
                .iter()
                .map(|e| e.song.id.clone())
                .collect::<String>()
        };
        assert_eq!(ids(&q), "abcdeconsiglio");
        assert_eq!(q.current().unwrap().song.id, "c");
        assert_eq!(
            q.entries().iter().filter(|e| e.source == Some(7)).count(),
            5
        );
        q.toggle_shuffle();
        q.toggle_shuffle();
        assert_eq!(ids(&q), "abcdeconsiglio");
    }

    #[test]
    fn salta_i_brani_non_disponibili() {
        let mut list = songs("abcd");
        list[1].unavailable = true;
        let mut q = Queue::default();
        q.set(list, 2);
        assert_eq!((ids(&q).as_str(), playing(&q)), ("acd", "c"));
    }

    #[test]
    fn aggiunge_dopo_e_in_fondo() {
        let mut q = queue("abc", 1);
        q.play_next(songs("xy"), false);
        q.add(songs("z"), false);
        assert_eq!(ids(&q), "abxycz");
        q.append(songs("rs"), true);
        q.add(songs("w"), false);
        assert_eq!(ids(&q), "abxyczwrs");
    }

    #[test]
    fn senza_doppioni_sposta_quelli_gia_presenti() {
        let mut q = queue("abcad", 1);
        q.play_next(songs("dba"), true);
        assert_eq!((ids(&q).as_str(), playing(&q)), ("bdac", "b"));
    }

    #[test]
    fn togliere_quello_attuale_passa_al_successivo() {
        let mut q = queue("abcd", 1);
        let undo = q.remove(&[0, 1]);
        assert_eq!((ids(&q).as_str(), playing(&q)), ("cd", "c"));
        q.restore(undo);
        assert_eq!((ids(&q).as_str(), playing(&q)), ("abcd", "c"));
        let all = q.remove(&[0, 1, 2, 3]);
        assert!(q.is_empty() && q.current_index().is_none());
        q.restore(all);
        assert_eq!((ids(&q).as_str(), playing(&q)), ("abcd", "c"));
    }

    #[test]
    fn casuale_e_ritorno() {
        let all = "abcdefghijklmnopqrst";
        let mut q = queue(all, 3);
        q.append(songs("XY"), true);
        q.toggle_shuffle();
        let mixed = ids(&q);
        assert!(
            q.is_shuffled()
                && mixed.starts_with("abcd")
                && mixed.ends_with("XY")
                && !mixed.starts_with(all)
        );
        let mut sorted: Vec<char> = mixed.chars().collect();
        sorted.sort_unstable();
        assert_eq!(sorted.len(), 22);
        q.toggle_shuffle();
        assert_eq!(
            (ids(&q).as_str(), playing(&q)),
            ("abcdefghijklmnopqrstXY", "d")
        );
    }

    #[test]
    fn col_casuale_quelli_ascoltati_restano_dove_sono() {
        let mut q = queue("abcdefgh", 0);
        q.toggle_shuffle();
        q.go_to(3);
        let heard = ids(&q)[..4].to_owned();
        q.toggle_shuffle();
        assert!(ids(&q).starts_with(&heard));
        let rest = &ids(&q)[4..];
        assert!(rest.chars().is_sorted());
    }

    #[test]
    fn spostare_segue_il_brano_attuale() {
        let mut q = queue("abcd", 1);
        q.move_to(3, 0);
        assert_eq!((ids(&q).as_str(), playing(&q)), ("dabc", "b"));
        q.move_to(2, 3);
        assert_eq!((ids(&q).as_str(), playing(&q)), ("dacb", "b"));
    }

    #[test]
    fn sostituisce_quello_che_viene_dopo() {
        let mut q = queue("abcd", 1);
        q.replace_upcoming(songs("xy"), true);
        assert_eq!((ids(&q).as_str(), playing(&q)), ("abxy", "b"));
    }

    #[test]
    fn prende_una_coda_decisa_altrove() {
        let mut q = queue("abc", 1);
        let key = q.current().unwrap().key;
        let shown = songs("cbx").into_iter().map(|s| (s, false)).collect();
        q.arrange(shown, &[2, 0, 1], Some(1), true, true);
        assert_eq!((ids(&q).as_str(), playing(&q)), ("cbx", "b"));
        assert_eq!(q.current().unwrap().key, key);
        assert_eq!(q.original_places(), [2, 0, 1]);
        q.toggle_shuffle();
        assert_eq!(ids(&q), "cbx");
    }

    #[test]
    fn ripara_una_coda_rovinata() {
        let mut q = queue("abc", 2);
        q.original = vec![7, 7];
        q.entries[1].key = q.entries[0].key;
        let q = q.repaired();
        assert_eq!((ids(&q).as_str(), playing(&q)), ("ac", "c"));
        assert_eq!(q.original.len(), 2);
    }
}
