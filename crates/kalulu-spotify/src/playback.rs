//! Suona le liste di Spotify: il brano scelto parte subito, gli altri si abbinano man mano che servono.

use crate::model::{Error, Track};
use crate::resolver::{Match, Resolver};
use kalulu_data::Data;
use kalulu_player::{Event, Player, Queue};
use kalulu_youtube::pages::Song;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Brani abbinati alla volta.
const WINDOW: usize = 10;
/// Brani della fonte ancora da ascoltare sotto i quali se ne aggiungono altri.
const LOW_WATER: usize = 4;
const RETRY: Duration = Duration::from_secs(2);
const MAX_RETRY: Duration = Duration::from_secs(60);
const SPACE: &str = "coda-spotify";

/// Le pagine dopo: `None` quando sono finite.
pub type Pages = Box<dyn FnMut() -> Result<Option<Vec<Track>>, Error> + Send>;

/// Cosa suonare. `then` sono brani di YouTube da mettere dopo quelli di Spotify.
#[derive(Default)]
pub struct Request {
    pub tracks: Vec<Track>,
    pub start: usize,
    pub title: Option<String>,
    pub shuffle: bool,
    pub then: Vec<Song>,
    /// Come ritrovare la lista al prossimo avvio, per esempio `playlist:…`.
    pub origin: Option<String>,
    pub more: Option<Pages>,
}

/// Com'è andato l'abbinamento, da mostrare a chi ascolta.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Summary {
    pub title: Option<String>,
    /// Il brano chiesto non si trova: si è partiti da quello dopo.
    pub first_missing: bool,
    pub missing: Vec<Track>,
    pub failed: Vec<Track>,
    pub uncertain: Vec<Track>,
}

#[derive(Serialize, Deserialize)]
struct Memory {
    source: u64,
    origin: String,
    /// I brani sono stati pescati a caso: nella coda può mancarne qualcuno in mezzo.
    #[serde(default)]
    drawn: bool,
}

/// Copiarlo costa poco.
#[derive(Clone)]
pub struct Playback(Arc<Inner>);

struct Inner {
    resolver: Resolver,
    player: Player,
    data: Data,
    /// Cresce a ogni richiesta: chi lavorava per quella di prima smette.
    request: AtomicU64,
    summary: Mutex<Summary>,
}

/// Una fonte che sta riempiendo la coda.
struct Feed {
    id: u64,
    source: u64,
    /// I brani da mandare col loro posto nella lista, in ordine.
    rest: VecDeque<(usize, Track)>,
    /// Il posto del primo brano della pagina dopo.
    next: usize,
    more: Option<Pages>,
    then: Vec<Song>,
    drawn: bool,
    events: Receiver<Event>,
}

/// I brani col loro posto, a partire da `first`.
fn numbered(tracks: Vec<Track>, first: usize) -> impl Iterator<Item = (usize, Track)> {
    tracks.into_iter().enumerate().map(move |(i, t)| (first + i, t))
}

fn random(limit: usize) -> usize {
    (RandomState::new().build_hasher().finish() % limit.max(1) as u64) as usize
}

impl Playback {
    pub fn new(resolver: Resolver, player: Player, data: Data) -> Self {
        Self(Arc::new(Inner {
            resolver,
            player,
            data,
            request: AtomicU64::new(0),
            summary: Mutex::default(),
        }))
    }

    pub fn summary(&self) -> Summary {
        self.0.summary.lock().unwrap().clone()
    }

    /// Ritorna subito: il lavoro va avanti per conto suo.
    pub fn play(&self, request: Request) {
        let id = self.0.request.fetch_add(1, SeqCst) + 1;
        *self.0.summary.lock().unwrap() = Summary {
            title: request.title.clone(),
            ..Default::default()
        };
        if request.tracks.is_empty() && request.more.is_none() {
            if !request.then.is_empty() {
                self.0.player.play(request.then, 0, None);
            }
            return;
        }
        let next = request.tracks.len();
        let start = request.start.min(next.saturating_sub(1));
        let queue = self.0.player.state().queue.clone();
        let feed = Feed {
            id,
            source: RandomState::new().build_hasher().finish(),
            rest: numbered(request.tracks, 0).collect(),
            next,
            more: request.more,
            then: request.then,
            drawn: false,
            events: self.0.player.subscribe(),
        };
        let this = self.clone();
        spawn(move || this.start(feed, start, request.shuffle, request.origin, queue));
    }

    /// Riprende a riempire la coda ritrovata all'avvio. `content` rilegge la lista: brani e quelli di YouTube dopo.
    pub fn resume(
        &self,
        content: impl Fn(&str) -> Result<(Vec<Track>, Vec<Song>), Error> + Send + 'static,
    ) {
        let state = self.0.player.state();
        let Some(source) = state.source else { return };
        let memory = self.0.data.get::<Memory>(SPACE, "attuale").ok().flatten();
        let Some(memory) = memory.filter(|m| m.source == source) else {
            return self.0.player.end_source(source);
        };
        let (id, this) = (self.0.request.load(SeqCst), self.clone());
        let events = self.0.player.subscribe();
        spawn(move || {
            let mut wait = RETRY;
            let (tracks, then) = loop {
                match content(&memory.origin) {
                    Ok(content) => break content,
                    Err(_) if this.is_current(id, source) => std::thread::sleep(wait),
                    Err(_) => return,
                }
                wait = (wait * 2).min(MAX_RETRY);
            };
            let queue = this.0.player.state().queue.clone();
            let next = tracks.len();
            let places = this.places(&tracks, &queue, source);
            let Some(rest) = remainder(tracks, &queue, &places, memory.drawn) else {
                return this.0.player.end_source(source);
            };
            this.0.player.set_places(source, places);
            let queued: HashSet<&str> =
                queue.entries().iter().map(|e| e.song.id.as_str()).collect();
            let then = then
                .into_iter()
                .filter(|s| !queued.contains(s.id.as_str()))
                .collect();
            this.fill(Feed {
                id,
                source,
                rest,
                next,
                more: None,
                then,
                drawn: memory.drawn,
                events,
            });
        });
    }

    /// Il posto nella lista, com'è adesso, dei brani che la fonte ha già messo in coda.
    fn places(&self, tracks: &[Track], queue: &Queue, source: u64) -> HashMap<u64, usize> {
        let mut free: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, track) in tracks.iter().enumerate().rev() {
            if let Some(Match::Found { song, .. }) = self.0.resolver.known(&track.id) {
                free.entry(song.id).or_default().push(i);
            }
        }
        let ours = || queue.entries().iter().filter(|e| e.source == Some(source));
        let mut places = HashMap::new();
        // Prima chi è rimasto dov'era: di un brano ripetuto ogni copia ritrova la sua.
        for entry in ours() {
            let same = |all: &mut Vec<usize>| {
                let i = all.iter().position(|p| Some(*p) == entry.place)?;
                Some(all.remove(i))
            };
            if let Some(place) = free.get_mut(&entry.song.id).and_then(same) {
                places.insert(entry.key, place);
            }
        }
        for entry in ours() {
            if !places.contains_key(&entry.key)
                && let Some(place) = free.get_mut(&entry.song.id).and_then(Vec::pop)
            {
                places.insert(entry.key, place);
            }
        }
        places
    }

    pub fn play_next(&self, tracks: Vec<Track>) {
        let this = self.clone();
        spawn(move || {
            let mut songs = Vec::new();
            for chunk in tracks.chunks(WINDOW) {
                let Some(found) = this.resolve(chunk) else {
                    return;
                };
                songs.extend(found.into_iter().map(|(_, song)| song));
            }
            if !songs.is_empty() {
                this.0.player.play_next(songs);
            }
        });
    }

    pub fn add_to_queue(&self, tracks: Vec<Track>) {
        let this = self.clone();
        spawn(move || {
            for chunk in tracks.chunks(WINDOW) {
                match this.resolve(chunk) {
                    Some(songs) if !songs.is_empty() => {
                        let songs = songs.into_iter().map(|(_, song)| song).collect();
                        this.0.player.add_to_queue(songs)
                    }
                    Some(_) => {}
                    None => return,
                }
            }
        });
    }

    fn is_latest(&self, id: u64) -> bool {
        self.0.request.load(SeqCst) == id
    }

    fn is_current(&self, id: u64, source: u64) -> bool {
        self.is_latest(id) && self.0.player.state().source == Some(source)
    }

    /// Abbina brani finché non ne trova uno, e con quello comincia.
    fn start(&self, mut feed: Feed, mut at: usize, shuffle: bool, origin: Option<String>, queue: Arc<Queue>) {
        loop {
            if at >= feed.rest.len() {
                self.load_page(&mut feed, |this, id| this.is_latest(id));
            }
            // Se dopo non c'è più niente si prova con quelli prima, dal più vicino.
            at = at.min(feed.rest.len().saturating_sub(1));
            let Some((place, track)) = feed.rest.remove(at) else {
                return;
            };
            let Some(songs) = self.resolve(&[track]) else {
                return;
            };
            if !self.is_latest(feed.id) {
                return;
            }
            if songs.is_empty() {
                self.0.summary.lock().unwrap().first_missing = true;
                continue;
            }
            if !self
                .0
                .player
                .play_source(feed.source, placed(songs, &[place]), shuffle, queue)
            {
                return;
            }
            break;
        }
        match origin {
            Some(origin) => {
                let memory = Memory {
                    source: feed.source,
                    origin,
                    drawn: false,
                };
                self.0.data.put(SPACE, "attuale", &memory).ok()
            }
            None => self.0.data.delete(SPACE, None).ok(),
        };
        self.fill(feed);
    }

    /// Chiede la pagina dopo, riprovando finché serve ancora.
    fn load_page(&self, feed: &mut Feed, needed: impl Fn(&Self, u64) -> bool) {
        let mut wait = RETRY;
        while let Some(more) = &mut feed.more {
            match more() {
                Ok(Some(tracks)) => {
                    let first = feed.next;
                    feed.next += tracks.len();
                    return feed.rest.extend(numbered(tracks, first));
                }
                Ok(None) => feed.more = None,
                Err(_) => {
                    std::thread::sleep(wait);
                    wait = (wait * 2).min(MAX_RETRY);
                    if !needed(self, feed.id) {
                        return;
                    }
                }
            }
        }
    }

    /// Da adesso nella coda può mancare qualche brano in mezzo: serve saperlo anche dopo un riavvio.
    fn remember_drawn(&self, feed: &mut Feed) {
        feed.drawn = true;
        let memory = self.0.data.get::<Memory>(SPACE, "attuale").ok().flatten();
        if let Some(memory) = memory.filter(|m| m.source == feed.source) {
            let memory = Memory { drawn: true, ..memory };
            self.0.data.put(SPACE, "attuale", &memory).ok();
        }
    }

    fn fill(&self, mut feed: Feed) {
        let source = feed.source;
        while !feed.rest.is_empty() || feed.more.is_some() {
            // In ordine, i primi `behind` stanno davanti a quello che suona, gli altri dopo.
            let (wanted, shuffled, behind) = loop {
                if !self.is_current(feed.id, source) {
                    return;
                }
                let queue = self.0.player.state().queue.clone();
                let behind = feed.rest.partition_point(|(p, _)| queue.is_behind(*p));
                let ours = || queue.upcoming().iter().filter(|e| e.source == Some(source));
                // Tolto il casuale, quelli che vanno in mezzo a brani già in coda servono subito.
                let first = feed.rest.get(behind).map(|(p, _)| *p);
                let gap = first.is_some_and(|p| ours().any(|e| e.place > Some(p)));
                let wanted = gap || ours().count() < LOW_WATER;
                // Dietro si riempie subito, davanti solo quando i brani stanno per finire.
                if wanted || queue.is_shuffled() || behind > 0 {
                    break (wanted, queue.is_shuffled(), behind);
                }
                if let Err(RecvTimeoutError::Disconnected) =
                    feed.events.recv_timeout(Duration::from_secs(60))
                {
                    return;
                }
            };
            let current = |this: &Self, id| this.is_current(id, source);
            if shuffled {
                if !feed.drawn {
                    self.remember_drawn(&mut feed);
                }
                // Per pescare a caso serve tutta la lista.
                while feed.more.is_some() && current(self, feed.id) {
                    self.load_page(&mut feed, current);
                }
            } else if wanted && behind == feed.rest.len() {
                self.load_page(&mut feed, current);
            }
            let rest = &mut feed.rest;
            let batch: Vec<(usize, Track)> = if shuffled {
                let count = WINDOW.min(rest.len());
                (0..count).filter_map(|_| rest.remove(random(rest.len()))).collect()
            } else if wanted && behind < rest.len() {
                rest.drain(behind..rest.len().min(behind + WINDOW)).collect()
            } else {
                rest.drain(behind.saturating_sub(WINDOW)..behind).collect()
            };
            let (places, batch): (Vec<usize>, Vec<Track>) = batch.into_iter().unzip();
            // Se non si è potuto cercare niente la rete non va: inutile bruciare tutta la lista.
            let Some(songs) = self.resolve(&batch) else {
                return self.0.player.end_source(source);
            };
            if !self.is_latest(feed.id)
                || !songs.is_empty() && !self.0.player.feed(source, placed(songs, &places))
            {
                return;
            }
        }
        if !feed.then.is_empty() {
            let then = feed.then.into_iter().enumerate();
            let then = then.map(|(i, song)| (song, feed.next + i)).collect();
            self.0.player.feed(source, then);
        }
        self.0.player.end_source(source);
    }

    /// I brani trovati, in ordine, ognuno con la sua posizione in `tracks`. `None` se non si è riusciti a cercarne nemmeno uno.
    fn resolve(&self, tracks: &[Track]) -> Option<Vec<(usize, Song)>> {
        let results = Mutex::new(vec![None; tracks.len()]);
        self.0
            .resolver
            .resolve_all(tracks, |i, found| results.lock().unwrap()[i] = Some(found));
        let results = results.into_inner().unwrap();
        let mut summary = self.0.summary.lock().unwrap();
        let mut songs = Vec::new();
        let mut failed = 0;
        for (i, (track, found)) in tracks.iter().zip(results).enumerate() {
            let Some(found) = found else { continue };
            match found {
                Match::Found { song, uncertain } => {
                    songs.push((i, *song));
                    if uncertain {
                        summary.uncertain.push(track.clone());
                    }
                }
                Match::Missing => summary.missing.push(track.clone()),
                Match::Failed(_) => {
                    failed += 1;
                    summary.failed.push(track.clone());
                }
            }
        }
        (failed < tracks.len() || tracks.is_empty()).then_some(songs)
    }
}

/// A ogni brano trovato il posto nella lista di quello da cui viene.
fn placed(songs: Vec<(usize, Song)>, places: &[usize]) -> Vec<(Song, usize)> {
    songs.into_iter().map(|(i, song)| (song, places[i])).collect()
}

/// Quello che manca alla coda. In ordine si tolgono anche i posti saltati in mezzo: sono brani che non si
/// trovano o tolti da chi ascolta. Se però si è pescato a caso, lì possono esserci brani ancora da mandare.
fn remainder(
    tracks: Vec<Track>,
    queue: &Queue,
    places: &HashMap<u64, usize>,
    drawn: bool,
) -> Option<VecDeque<(usize, Track)>> {
    let there: Vec<usize> = queue
        .entries()
        .iter()
        .filter_map(|e| places.get(&e.key).copied())
        .collect();
    let (first, last) = (*there.first()?, *there.last()?);
    let in_order = !drawn && !queue.is_shuffled() && there.is_sorted();
    let there: HashSet<usize> = there.into_iter().collect();
    let missing = |i: &usize| {
        if in_order {
            *i < first || *i > last
        } else {
            !there.contains(i)
        }
    };
    Some(numbered(tracks, 0).filter(|(i, _)| missing(i)).collect())
}

fn spawn(work: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .name("kalulu-spotify".into())
        .spawn(work)
        .expect("impossibile creare un thread");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matching::Step;
    use crate::model::Artist;
    use crate::resolver::Finder;
    use kalulu_player::{Library, More, OpenError, Opened, Settings, Silent};
    use kalulu_youtube::pages::ArtistRef;
    use std::time::Instant;

    /// Non si suona davvero: qui conta solo la coda.
    struct Mute;

    impl Library for Mute {
        fn open(&self, _: &Song, _: &HashSet<String>) -> Result<Opened, OpenError> {
            Err(OpenError::Network)
        }
        fn radio(&self, _: &Song) -> Result<More, OpenError> {
            Err(OpenError::Network)
        }
        fn radio_more(&self, _: &str) -> Result<More, OpenError> {
            Err(OpenError::Network)
        }
        fn list_more(&self, _: &str) -> Result<More, OpenError> {
            Err(OpenError::Network)
        }
    }

    /// Ogni titolo dà il brano con lo stesso nome; `x…` non esiste, `rotto…` non risponde.
    struct Fake;

    impl Finder for Fake {
        fn search(&self, step: &Step) -> Result<Vec<Song>, String> {
            let title = step.text.trim_start_matches("Mina ").to_owned();
            if title.starts_with("rotto") {
                return Err("rete".into());
            }
            if title.starts_with('x') {
                return Ok(vec![]);
            }
            let artists = vec![ArtistRef {
                id: None,
                name: "Mina".into(),
            }];
            Ok(vec![Song {
                id: format!("yt-{title}"),
                title,
                artists,
                duration: Some(200),
                ..Default::default()
            }])
        }

        fn song(&self, _: &str) -> Result<Option<Song>, String> {
            Ok(None)
        }
    }

    fn track(name: &str) -> Track {
        let artists = vec![Artist {
            name: "Mina".into(),
            ..Default::default()
        }];
        Track {
            id: format!("sp-{name}"),
            name: name.into(),
            artists,
            duration_ms: 200_000,
            ..Default::default()
        }
    }

    fn tracks(range: std::ops::Range<usize>) -> Vec<Track> {
        range.map(|i| track(&format!("n{i}"))).collect()
    }

    fn scene() -> (Playback, Player) {
        let data = Data::in_memory().unwrap();
        let settings = Settings {
            autoplay: false,
            ..Default::default()
        };
        let player = Player::new(Arc::new(Mute), Box::new(Silent::new(1.0, false)), settings);
        (
            Playback::new(
                Resolver::new(Arc::new(Fake), data.clone()),
                player.clone(),
                data,
            ),
            player,
        )
    }

    fn ids(player: &Player) -> Vec<String> {
        player
            .state()
            .queue
            .entries()
            .iter()
            .map(|e| e.song.id.replace("yt-n", ""))
            .collect()
    }

    fn numbers(range: std::ops::Range<usize>) -> Vec<String> {
        range.map(|i| i.to_string()).collect()
    }

    fn wait(what: &str, done: impl Fn() -> bool) {
        let limit = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < limit, "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn mette_in_coda_tutta_la_lista_intorno_al_brano_scelto() {
        let (playback, player) = scene();
        playback.play(Request {
            tracks: tracks(0..28),
            start: 20,
            ..Default::default()
        });
        wait("lista completa", || {
            ids(&player) == numbers(0..28) && player.state().source.is_none()
        });
        assert_eq!(player.state().song.as_ref().unwrap().id, "yt-n20");
    }

    #[test]
    fn aggiunge_brani_solo_quando_servono() {
        let (playback, player) = scene();
        let mut pages = vec![None, Some(tracks(13..19))];
        let more: Pages = Box::new(move || Ok(pages.pop().flatten()));
        playback.play(Request {
            tracks: tracks(0..13),
            more: Some(more),
            ..Default::default()
        });
        wait("primi brani", || ids(&player) == numbers(0..11));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(ids(&player).len(), 11);
        assert!(player.state().source.is_some());
        player.play_index(7);
        wait("resto della prima pagina", || {
            ids(&player) == numbers(0..13)
        });
        player.play_index(9);
        wait("seconda pagina", || ids(&player) == numbers(0..19));
        player.play_index(16);
        wait("fine", || player.state().source.is_none());
    }

    #[test]
    fn col_casuale_passa_da_tutti_una_volta() {
        let (playback, player) = scene();
        playback.play(Request {
            tracks: tracks(0..30),
            start: 3,
            shuffle: true,
            ..Default::default()
        });
        wait("tutti", || ids(&player).len() == 30);
        let mut found = ids(&player);
        assert_eq!(found[0], "3");
        let sorted = found.is_sorted_by_key(|i| i.parse::<usize>().unwrap());
        found.sort_by_key(|i| i.parse::<usize>().unwrap());
        assert!(found == numbers(0..30) && !sorted);
    }

    #[test]
    fn salta_quelli_che_non_ci_sono() {
        let (playback, player) = scene();
        let list = ["x0", "n1", "x2", "n3", "rotto4", "n6"].map(track).to_vec();
        playback.play(Request {
            tracks: list,
            ..Default::default()
        });
        wait("fine", || {
            ids(&player) == ["1", "3", "6"] && player.state().source.is_none()
        });
        let summary = playback.summary();
        assert_eq!(
            (
                summary.missing.len(),
                summary.failed.len(),
                summary.first_missing
            ),
            (2, 1, true)
        );
    }

    #[test]
    fn un_altra_coda_ferma_la_fonte() {
        let (playback, player) = scene();
        playback.play(Request {
            tracks: tracks(0..12),
            ..Default::default()
        });
        wait("partenza", || ids(&player).len() == 11);
        player.play(
            vec![Song {
                id: "altro".into(),
                ..Default::default()
            }],
            0,
            None,
        );
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(ids(&player), ["altro"]);
    }

    #[test]
    fn riprende_dopo_il_riavvio() {
        let (playback, player) = scene();
        playback.play(Request {
            tracks: tracks(0..25),
            origin: Some("playlist:p".into()),
            ..Default::default()
        });
        wait("partenza", || ids(&player).len() == 11);
        // Come dopo un riavvio: nessuno lavora più, ma la coda ricorda la fonte.
        playback.0.request.fetch_add(1, SeqCst);
        playback.resume(|origin| {
            assert_eq!(origin, "playlist:p");
            Ok((
                tracks(0..25),
                vec![Song {
                    id: "yt-n99".into(),
                    ..Default::default()
                }],
            ))
        });
        player.play_index(9);
        wait("seguito", || ids(&player).len() == 21);
        player.play_index(20);
        let mut all = numbers(0..25);
        all.push("99".into());
        wait("fine", || ids(&player) == all);
    }

    #[test]
    fn spento_il_casuale_la_lista_torna_in_ordine() {
        let (playback, player) = scene();
        let mut pages = vec![None, Some(tracks(20..30))];
        let more: Pages = Box::new(move || Ok(pages.pop().flatten()));
        playback.play(Request {
            tracks: tracks(0..20),
            start: 3,
            shuffle: true,
            more: Some(more),
            then: vec![Song {
                id: "yt-n99".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
        wait("tutti", || ids(&player).len() == 31 && player.state().source.is_none());
        player.toggle_shuffle();
        player.settle();
        let mut all = numbers(0..30);
        all.remove(3);
        all.insert(0, "3".into());
        all.push("99".into());
        assert_eq!(ids(&player), all);
    }

    #[test]
    fn spento_a_meta_quelli_che_mancano_vanno_al_loro_posto() {
        let (playback, player) = scene();
        playback.play(Request {
            tracks: tracks(0..300),
            start: 100,
            shuffle: true,
            ..Default::default()
        });
        wait("qualcuno", || ids(&player).len() > 10);
        player.toggle_shuffle();
        let mut all = numbers(0..300);
        all.remove(100);
        all.insert(0, "100".into());
        // I buchi si riempiono da soli; dopo l'ultimo si aggiunge solo quando serve.
        wait("in ordine", || all.starts_with(&ids(&player)));
        wait("fine", || {
            player.play_index(ids(&player).len() - 1);
            player.state().source.is_none()
        });
        assert_eq!(ids(&player), all);
    }

    #[test]
    fn acceso_e_spento_dal_player_si_torna_come_prima() {
        let (playback, player) = scene();
        playback.play(Request {
            tracks: tracks(0..60),
            start: 30,
            ..Default::default()
        });
        wait("partenza", || ids(&player).len() > 1);
        player.toggle_shuffle();
        wait("tutti", || player.state().source.is_none());
        player.toggle_shuffle();
        player.settle();
        assert_eq!(ids(&player), numbers(0..60));
        assert_eq!(player.state().song.as_ref().unwrap().id, "yt-n30");
    }

    #[test]
    fn dopo_il_riavvio_i_brani_tornano_al_loro_posto() {
        let (playback, player) = scene();
        // Come una coda pescata a caso, col casuale spento e l'app chiusa prima di aver mandato tutto.
        let one = |i: usize| {
            playback.0.resolver.resolve(&track(&format!("n{i}")));
            let song = Song {
                id: format!("yt-n{i}"),
                ..Default::default()
            };
            (song, i)
        };
        assert!(player.play_source(5, vec![one(0)], true, player.state().queue.clone()));
        assert!(player.feed(5, vec![one(9), one(4)]));
        player.toggle_shuffle();
        player.settle();
        let memory = Memory {
            source: 5,
            origin: "playlist:p".into(),
            drawn: true,
        };
        playback.0.data.put(SPACE, "attuale", &memory).unwrap();
        playback.resume(|_| Ok((tracks(0..12), vec![])));
        wait("fine", || player.state().source.is_none());
        assert_eq!(ids(&player), numbers(0..12));
    }

    #[test]
    fn i_brani_tolti_da_spotify_suonano_da_youtube() {
        let (playback, player) = scene();
        let gone = |name: &str| Track {
            playable: Some(false),
            ..track(name)
        };
        playback.play(Request {
            tracks: vec![track("n0"), gone("n1"), gone("x2"), track("n3")],
            start: 1,
            ..Default::default()
        });
        wait("fine", || ids(&player) == ["0", "1", "3"] && player.state().source.is_none());
        assert_eq!(player.state().song.as_ref().unwrap().id, "yt-n1");
        assert_eq!(playback.summary().missing, [gone("x2")]);
    }

    #[test]
    fn se_l_ultimo_non_si_trova_parte_quello_prima() {
        let (playback, player) = scene();
        playback.play(Request {
            tracks: ["n0", "n1", "x2"].map(track).to_vec(),
            start: 2,
            ..Default::default()
        });
        wait("fine", || ids(&player) == ["0", "1"] && player.state().source.is_none());
        assert_eq!(player.state().song.as_ref().unwrap().id, "yt-n1");
        assert!(playback.summary().first_missing);
    }
}
