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
    /// Il suo posto nella lista della fonte. Serve quando il casuale si spegne.
    #[serde(default)]
    pub place: Option<usize>,
    /// Viene prima del brano da cui si è partiti in ordine, ma è arrivato col casuale tra quelli da ascoltare.
    #[serde(default)]
    early: bool,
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
    /// Il posto da cui la fonte è partita in ordine: i brani prima di questo stanno davanti, già passati.
    from: Option<usize>,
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
                    place: None,
                    early: false,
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
        self.from = None;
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

    /// Nell'ordine originale si va dopo lo stesso brano che precede `at` qui.
    fn original_after(&self, at: usize) -> usize {
        let previous = at.checked_sub(1).map(|i| self.entries[i].key);
        previous
            .and_then(|k| self.original.iter().position(|o| *o == k))
            .map_or(0, |i| i + 1)
    }

    fn insert(&mut self, songs: Vec<Song>, at: usize) {
        let place = self.original_after(at);
        let new = self.make(songs, false);
        self.original
            .splice(place..place, new.iter().map(|e| e.key));
        self.entries.splice(at..at, new);
        if self.current.is_none() && !self.entries.is_empty() {
            self.current = Some(0);
        }
    }

    /// Una coda che si riempie da fuori: i primi brani, ognuno col suo posto nella lista.
    pub fn start_source(&mut self, source: u64, songs: Vec<(Song, usize)>, shuffled: bool) {
        self.clear();
        self.shuffled = shuffled;
        self.feed(source, songs);
        self.shuffled = shuffled && !self.entries.is_empty();
        let first = self.entries.first().and_then(|e| e.place);
        self.from = first.filter(|_| !shuffled);
    }

    /// Altri brani della stessa fonte. In ordine vanno al loro posto nella lista; col casuale in fondo ai
    /// brani scelti, come li manda la fonte, e il posto vero resta nell'ordine di partenza.
    pub fn feed(&mut self, source: u64, songs: Vec<(Song, usize)>) {
        let mut order = if self.shuffled { self.original_marks() } else { Vec::new() };
        for (song, place) in songs {
            let Some(mut entry) = self.make([song], false).pop() else { continue };
            (entry.source, entry.place) = (Some(source), Some(place));
            entry.early = self.shuffled && self.from.is_some_and(|f| place < f);
            let at = self.spot_shown(place);
            let known = if self.shuffled { spot(&order, place) } else { None };
            let known = known.unwrap_or_else(|| self.original_after(at));
            if self.shuffled {
                order.insert(known, mark(&entry));
            }
            self.original.insert(known, entry.key);
            self.entries.insert(at, entry);
            self.current = Some(self.current.map_or(0, |c| c + usize::from(at <= c)));
        }
    }

    /// Dove si mostra un brano appena arrivato dalla fonte.
    fn spot_shown(&self, place: usize) -> usize {
        let first = self.current.map_or(0, |i| i + 1);
        let (heard, upcoming) = self.entries.split_at(first);
        if !self.shuffled {
            if self.is_behind(place) {
                let current = first.saturating_sub(1);
                return spot(&marks(heard), place).map_or(current, |i| i.min(current));
            }
            // Senza brani che vengono dopo va in fondo, come sempre.
            if upcoming.iter().any(|e| e.place > Some(place))
                && let Some(i) = spot(&marks(upcoming), place)
            {
                return first + i;
            }
        }
        let suggested = upcoming.iter().position(|e| e.suggested);
        first + suggested.unwrap_or(upcoming.len())
    }

    /// Vero se un brano della fonte, in ordine, sta davanti a quello attuale e non tra quelli da ascoltare.
    pub fn is_behind(&self, place: usize) -> bool {
        self.from.is_some_and(|f| place < f) && self.reached().is_none_or(|r| place < r)
    }

    /// Il posto nella lista a cui si è arrivati, anche se adesso suona un brano aggiunto a mano.
    fn reached(&self) -> Option<usize> {
        let heard = &self.entries[..self.current.map_or(0, |i| i + 1)];
        heard.iter().rev().find_map(|e| e.place)
    }

    fn original_marks(&self) -> Vec<Mark> {
        let known: HashMap<u64, Mark> = self.entries.iter().map(|e| (e.key, mark(e))).collect();
        let of = |k: &u64| known.get(k).copied().unwrap_or((None, false));
        self.original.iter().map(of).collect()
    }

    /// Rimette i posti dopo un riavvio, quando la lista può essere cambiata o la coda non li aveva ancora.
    pub fn set_places(&mut self, source: u64, places: &HashMap<u64, usize>) {
        let ours = |e: &&Entry| e.source == Some(source);
        let old = self.entries.iter().filter(ours).any(|e| e.place.is_none());
        let start = self.entries.iter().find(|e| e.place.is_some() && e.place == self.from);
        if let Some(place) = start.and_then(|e| places.get(&e.key)) {
            self.from = Some(*place);
        } else if old && !self.shuffled {
            self.from = self.entries.iter().find_map(|e| places.get(&e.key)).copied();
        }
        for entry in self.entries.iter_mut().filter(|e| e.source == Some(source)) {
            entry.place = places.get(&entry.key).copied();
        }
        if old && self.shuffled {
            // L'ordine di partenza era quello d'arrivo: i brani della fonte si riordinano tra loro.
            let known = |k: &u64| places.contains_key(k);
            let mut sorted: Vec<u64> = self.original.iter().copied().filter(known).collect();
            sorted.sort_by_key(|k| places[k]);
            let slots = self.original.iter_mut().filter(|k| places.contains_key(k));
            slots.zip(sorted).for_each(|(slot, key)| *slot = key);
        }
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
            let (behind, rest): (Vec<_>, Vec<_>) = rest
                .into_iter()
                .partition(|e| e.early && e.place.is_some_and(|p| self.is_behind(p)));
            self.entries.extend(rest);
            for entry in behind {
                let at = self.spot_shown(entry.place.unwrap_or(0));
                self.entries.insert(at, entry);
                self.current = self.current.map(|c| c + 1);
            }
            self.entries.iter_mut().for_each(|e| e.early = false);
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
                (entry.key, entry.source, entry.place) = (known.key, known.source, known.place);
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
                place: None,
                early: false,
            });
        }
        self.from = None;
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

/// Il posto nella lista della fonte, se ce l'ha, e se è un consiglio.
type Mark = (Option<usize>, bool);

fn mark(entry: &Entry) -> Mark {
    (entry.place, entry.suggested)
}

fn marks(entries: &[Entry]) -> Vec<Mark> {
    entries.iter().map(mark).collect()
}

/// Dove va `place` tra brani che possono anche essere stati spostati: dopo l'ultimo che viene prima nella
/// lista, e dopo quelli aggiunti a mano che lo seguono; se non ce ne sono, davanti al primo che viene dopo.
fn spot(order: &[Mark], place: usize) -> Option<usize> {
    if let Some(i) = order.iter().rposition(|(p, _)| p.is_some_and(|p| p < place)) {
        let added = order[i + 1..].iter().take_while(|m| **m == (None, false));
        return Some(i + 1 + added.count());
    }
    let after = order.iter().enumerate().filter_map(|(i, (p, _))| Some((p.filter(|p| *p >= place)?, i)));
    after.min().map(|(_, i)| i)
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

    /// Brani di una fonte: il posto di ognuno è quello della lettera nell'alfabeto.
    fn placed(ids: &str) -> Vec<(Song, usize)> {
        let one = |c: char| (song(&c.to_string()), c as usize - 'a' as usize);
        ids.chars().map(one).collect()
    }

    fn source(first: &str, shuffled: bool) -> Queue {
        let mut q = Queue::default();
        q.start_source(7, placed(first), shuffled);
        q
    }

    fn original(q: &Queue) -> String {
        let mut order: Vec<_> = q.original_places().into_iter().zip(q.entries()).collect();
        order.sort_by_key(|(place, _)| *place);
        order.iter().map(|(_, e)| e.song.id.as_str()).collect()
    }

    #[test]
    fn una_fonte_riempie_la_coda_intorno_al_brano() {
        let mut q = source("c", false);
        q.append(songs("Z"), true);
        q.feed(7, placed("de"));
        q.feed(7, placed("ab"));
        assert_eq!((ids(&q).as_str(), playing(&q)), ("abcdeZ", "c"));
        let ours = q.entries().iter().filter(|e| e.source == Some(7));
        assert_eq!(ours.count(), 5);
        q.toggle_shuffle();
        q.toggle_shuffle();
        assert_eq!((ids(&q).as_str(), playing(&q)), ("abcdeZ", "c"));
    }

    #[test]
    fn spento_il_casuale_una_fonte_torna_nell_ordine_della_lista() {
        let mut q = source("a", true);
        q.feed(7, placed("fchbgde"));
        assert_eq!((ids(&q).as_str(), original(&q).as_str()), ("afchbgde", "abcdefgh"));
        q.toggle_shuffle();
        assert_eq!(ids(&q), "abcdefgh");
        // Dopo aver ascoltato qualcosa restano fermi solo gli ascoltati.
        let mut q = source("d", true);
        q.feed(7, placed("fbhace"));
        q.go_to(1);
        q.toggle_shuffle();
        assert_eq!((ids(&q).as_str(), playing(&q)), ("dfabceh", "f"));
    }

    #[test]
    fn i_brani_arrivati_dopo_vanno_al_loro_posto() {
        let mut q = source("e", true);
        q.feed(7, placed("jb"));
        q.toggle_shuffle();
        q.feed(7, placed("acd"));
        q.feed(7, placed("fghi"));
        q.feed(7, placed("kl"));
        assert_eq!((ids(&q).as_str(), playing(&q)), ("eabcdfghijkl", "e"));
        // Acceso e spento di nuovo, con altri che arrivano in mezzo.
        let mut q = source("a", true);
        q.feed(7, placed("he"));
        q.toggle_shuffle();
        q.feed(7, placed("bc"));
        q.toggle_shuffle();
        q.feed(7, placed("gd"));
        q.go_to(1);
        q.toggle_shuffle();
        let heard = ids(&q)[..2].to_owned();
        q.feed(7, placed("f"));
        let rest: String = "bcdefgh".chars().filter(|c| !heard.contains(*c)).collect();
        assert_eq!(ids(&q), heard + &rest);
    }

    #[test]
    fn quelli_prima_del_brano_scelto_tornano_davanti() {
        let mut q = source("e", false);
        q.feed(7, placed("fg"));
        q.feed(7, placed("d"));
        q.toggle_shuffle();
        q.feed(7, placed("bhc"));
        assert!(q.upcoming().iter().any(|e| e.song.id == "b"));
        q.toggle_shuffle();
        assert_eq!((ids(&q).as_str(), playing(&q)), ("bcdefgh", "e"));
        q.feed(7, placed("a"));
        q.feed(7, placed("i"));
        assert_eq!((ids(&q).as_str(), playing(&q)), ("abcdefghi", "e"));
        assert_eq!(original(&q), ids(&q));
        // Se col casuale si è arrivati a uno di quelli, la lista va avanti da lì.
        let mut q = source("e", false);
        q.toggle_shuffle();
        q.feed(7, placed("cgdb"));
        q.go_to(1);
        q.toggle_shuffle();
        q.feed(7, placed("af"));
        assert_eq!((ids(&q).as_str(), playing(&q)), ("eabcdfg", "c"));
    }

    #[test]
    fn i_brani_aggiunti_a_mano_restano_vicini() {
        let mut q = source("a", true);
        q.play_next(songs("X"), false);
        q.append(songs("Z"), true);
        q.feed(7, placed("dbc"));
        assert_eq!(ids(&q), "aXdbcZ");
        q.toggle_shuffle();
        assert_eq!(ids(&q), "aXbcdZ");
        // Quelli in fondo ai brani scelti ci restano: la fonte continua dopo, come prima.
        let mut q = source("a", false);
        q.feed(7, placed("b"));
        q.add(songs("X"), false);
        q.feed(7, placed("c"));
        assert_eq!(ids(&q), "abXc");
    }

    #[test]
    fn ritrova_i_posti_dopo_il_riavvio() {
        // Una coda salvata prima dei posti: `original` è l'ordine d'arrivo.
        let mut q = queue("adcb", 0);
        q.shuffled = true;
        q.entries.iter_mut().for_each(|e| e.source = Some(7));
        let saved = serde_json::to_string(&q).unwrap();
        let saved = saved.replace(r#","place":null,"early":false"#, "").replace(r#","from":null"#, "");
        assert!(!saved.contains("early") && !saved.contains("from"));
        let mut q = serde_json::from_str::<Queue>(&saved).unwrap().repaired();
        let places = |q: &Queue| -> HashMap<u64, usize> {
            let place = |e: &Entry| e.song.id.as_bytes()[0] as usize - 'a' as usize;
            q.entries().iter().map(|e| (e.key, place(e))).collect()
        };
        q.set_places(7, &places(&q));
        q.toggle_shuffle();
        assert_eq!(ids(&q), "abcd");
        // In ordine: quelli prima continuano ad andare davanti.
        let mut q = queue("cd", 1);
        q.entries.iter_mut().for_each(|e| e.source = Some(7));
        q.set_places(7, &places(&q));
        q.feed(7, placed("ab"));
        q.feed(7, placed("e"));
        assert_eq!((ids(&q).as_str(), playing(&q)), ("abcde", "d"));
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
