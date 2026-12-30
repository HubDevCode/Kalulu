//! I "mi piace" tenuti uguali tra qui e Spotify.
//!
//! Quelli messi qui vanno in una lista di cose da mandare, che resta anche se si chiude tutto a metà.
//! Quelli di Spotify si rileggono ogni ora e si aggiungono qui man mano che si trovano su YouTube.

pub mod order;

use crate::api::{Range, Spotify};
use crate::dates::parse_iso;
use crate::matching::{self, Candidate, Confidence, Query};
use crate::model::{Entry, Error, Page, Result, Track};
use crate::resolver::{Match, Resolver};
use kalulu_data::{Data, now_ms};
use kalulu_youtube::pages::Song;
use order::{ANCHOR_WINDOW, BULK_RUN, Known, Origin, Unresolved};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const URI: &str = "spotify:track:";
const LIKED: &str = "spotify-mi-piace";
const OUTGOING: &str = "spotify-da-mandare";
const DISLIKED: &str = "non-mi-piace";
const PAGE: u32 = 50;
const BATCH: usize = 10;
const PULL_EVERY: Duration = Duration::from_secs(3600);
const MAX_BACKOFF: Duration = Duration::from_secs(1800);

/// Spotify, o uno finto nei test.
pub trait Remote: Send + Sync {
    fn liked(&self, offset: u32) -> Result<Page<Entry>>;
    fn find(&self, text: &str) -> Result<Vec<Track>>;
    fn add(&self, uris: &[String]) -> Result<()>;
    fn remove(&self, uris: &[String]) -> Result<()>;
}

impl Remote for Spotify {
    fn liked(&self, offset: u32) -> Result<Page<Entry>> {
        Spotify::liked(
            self,
            Range {
                offset,
                limit: PAGE,
            },
        )
    }
    fn find(&self, text: &str) -> Result<Vec<Track>> {
        Ok(self.search(text, Range::first(20))?.tracks.items)
    }
    fn add(&self, uris: &[String]) -> Result<()> {
        self.add_to_library(uris)
    }
    fn remove(&self, uris: &[String]) -> Result<()> {
        self.remove_from_library(uris)
    }
}

/// Se c'è un account con cui parlare.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Link {
    Connected(String),
    /// Accesso scaduto o rete assente: si tiene tutto e si aspetta.
    #[default]
    Paused,
    /// Uscito dall'account: si dimentica tutto.
    Disconnected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Options {
    /// Manda a Spotify i "mi piace" messi qui.
    pub push: bool,
    /// Porta qui quelli di Spotify.
    pub pull: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            push: true,
            pull: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    pub pending: usize,
    /// Brani che su Spotify non si trovano.
    pub not_found: usize,
    pub synced_at: i64,
    pub syncing: bool,
    pub import_done: usize,
    pub import_total: usize,
    /// Com'è andata l'ultima sincronizzazione chiesta a mano: quanti mandati, o l'errore.
    pub result: Option<Result<usize>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Liked {
    youtube: Option<String>,
    /// Ancora da cercare su YouTube.
    pending: bool,
    added_at: Option<i64>,
    origin: Origin,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Outgoing {
    liked: bool,
    not_found: bool,
    created_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Memory {
    account: String,
    fingerprint: String,
    synced_at: i64,
    /// Il giorno in cui la libreria è arrivata qui.
    first_import_at: i64,
}

#[derive(Default)]
struct State {
    options: Options,
    link: Link,
    memory: Memory,
    liked: BTreeMap<String, Liked>,
    outgoing: HashMap<String, Outgoing>,
    status: Status,
    sent: usize,
}

enum Command {
    Flush,
    Pull,
    SyncNow,
}

/// Chiamata quando i brani che piacciono su Spotify cambiano: aggiunti, e codici tolti.
pub type OnChange = Box<dyn Fn(&[Track], &[String]) + Send + Sync>;

/// Copiarlo costa poco.
#[derive(Clone)]
pub struct Likes {
    core: Arc<Core>,
    commands: Sender<Command>,
}

struct Core {
    remote: Arc<dyn Remote>,
    resolver: Resolver,
    data: Data,
    on_change: OnChange,
    state: Mutex<State>,
    listeners: Mutex<Vec<Sender<Status>>>,
}

impl Likes {
    pub fn new(
        remote: Arc<dyn Remote>,
        resolver: Resolver,
        data: Data,
        options: Options,
        on_change: OnChange,
    ) -> Self {
        let state = State {
            options,
            memory: data.get(LIKED, "").ok().flatten().unwrap_or_default(),
            liked: data
                .all(LIKED)
                .unwrap_or_default()
                .into_iter()
                .filter(|(id, _)| !id.is_empty())
                .collect(),
            outgoing: data.all(OUTGOING).unwrap_or_default().into_iter().collect(),
            ..Default::default()
        };
        let core = Core {
            remote,
            resolver,
            data,
            on_change,
            state: Mutex::new(state),
            listeners: Mutex::default(),
        };
        let core = Arc::new(core);
        core.publish();
        let (commands, receiver) = channel();
        let weak = Arc::downgrade(&core);
        std::thread::Builder::new()
            .name("kalulu-mi-piace".into())
            .spawn(move || {
                let mut worker = Worker::default();
                loop {
                    let command = receiver.recv_timeout(worker.wait());
                    let Some(core) = weak.upgrade() else { return };
                    match command {
                        Err(RecvTimeoutError::Disconnected) => return,
                        command => worker.step(&core, command.ok(), &receiver),
                    }
                }
            })
            .expect("impossibile creare un thread");
        Self { core, commands }
    }

    fn send(&self, command: Command) {
        self.commands.send(command).ok();
    }

    /// Da chiamare quando si entra, si esce o l'accesso scade.
    pub fn set_link(&self, link: Link) {
        let connected = matches!(link, Link::Connected(_));
        self.core.adopt(link);
        if connected {
            self.send(Command::Flush);
            self.send(Command::Pull);
        }
    }

    pub fn set_options(&self, options: Options) {
        self.core.state().options = options;
        self.send(Command::Flush);
        self.send(Command::Pull);
    }

    /// Chi ascolta ha messo o tolto un "mi piace" qui. Va chiamato solo per i gesti suoi.
    pub fn voted(&self, youtube_id: &str, liked: bool) {
        self.core.record(youtube_id, liked);
        self.send(Command::Flush);
    }

    /// Manda e rilegge tutto adesso.
    pub fn sync_now(&self) {
        self.send(Command::SyncNow);
    }

    /// Mette o toglie il "mi piace" a un brano di Spotify. Aspetta la risposta.
    pub fn set_liked(&self, track: &Track, liked: bool) -> Result<()> {
        self.core.set_liked(track, liked)?;
        self.send(Command::Pull);
        Ok(())
    }

    pub fn is_liked(&self, track_id: &str) -> bool {
        self.core.state().liked.contains_key(track_id)
    }

    pub fn status(&self) -> Status {
        self.core.state().status.clone()
    }

    pub fn subscribe(&self) -> Receiver<Status> {
        let (sender, receiver) = channel();
        self.core.listeners.lock().unwrap().push(sender);
        receiver
    }

    /// Il brano di Spotify che corrisponde a uno di YouTube, cercandolo se serve.
    pub fn track_for(&self, song: &Song) -> Result<Option<Track>> {
        let known = self
            .core
            .resolver
            .trusted_tracks_of(&song.id)
            .into_iter()
            .find(|t| t.playable != Some(false));
        known.map_or_else(|| self.core.find_on_spotify(song), |track| Ok(Some(track)))
    }

    /// Rimette in ordine la lista di YouTube, dal più recente, con le date che Spotify conosce.
    /// `held` sono i "mi piace" copiati da Spotify che a YouTube non si mandano.
    pub fn order(&self, recency: &[String], held: &HashMap<String, i64>) -> Vec<String> {
        self.core.order(recency, held)
    }
}

/// I tempi del thread: quando rileggere e quando riprovare.
#[derive(Default)]
struct Worker {
    next_pull: Option<Instant>,
    retry: Option<Instant>,
    failures: u32,
}

impl Worker {
    fn wait(&self) -> Duration {
        let next = [self.next_pull, self.retry].into_iter().flatten().min();
        next.map_or(PULL_EVERY, |at| {
            at.saturating_duration_since(Instant::now())
        })
    }

    fn step(&mut self, core: &Core, command: Option<Command>, more: &Receiver<Command>) {
        match command {
            Some(Command::Flush) => self.flush(core),
            Some(Command::Pull) => self.pull(core, more),
            Some(Command::SyncNow) => self.sync_now(core, more),
            None => {
                let now = Instant::now();
                if self.retry.is_some_and(|at| at <= now) {
                    self.flush(core);
                }
                if self.next_pull.is_some_and(|at| at <= now) {
                    self.pull(core, more);
                }
            }
        }
    }

    fn flush(&mut self, core: &Core) {
        self.retry = None;
        match core.flush() {
            Ok(()) => {
                self.failures = 0;
                let mut state = core.state();
                if state.can_push() && !state.options.pull {
                    state.memory.synced_at = now_ms();
                    core.save_memory(&state);
                }
                drop(state);
                core.publish();
            }
            // Si riprova quando si rientra.
            Err(Error::Expired | Error::NotLoggedIn | Error::Off) => {}
            Err(error) => {
                self.failures += 1;
                let mut wait =
                    Duration::from_secs(30 << (self.failures - 1).min(6)).min(MAX_BACKOFF);
                if let Error::RateLimited(seconds) = error {
                    wait = wait.max(Duration::from_secs(seconds));
                }
                self.retry = Some(Instant::now() + wait);
            }
        }
    }

    /// Mentre si importa una libreria grande si mandano lo stesso i "mi piace" nuovi.
    fn pull(&mut self, core: &Core, more: &Receiver<Command>) {
        self.next_pull = core.state().can_pull().then(|| Instant::now() + PULL_EVERY);
        core.pull(false, &mut || {
            if more.try_iter().any(|c| matches!(c, Command::Flush)) {
                self.flush(core);
            }
        })
        .ok();
    }

    fn sync_now(&mut self, core: &Core, more: &Receiver<Command>) {
        let (push, pull, before) = {
            let mut state = core.state();
            state.status.syncing = true;
            state.status.result = None;
            (state.can_push(), state.can_pull(), state.sent)
        };
        core.publish();
        let mut result = Ok(());
        if push {
            core.retry_not_found();
            result = core.flush();
            if result.is_err() {
                self.flush(core);
            }
        }
        if pull {
            let pulled = core.pull(true, &mut || {
                if more.try_iter().any(|c| matches!(c, Command::Flush)) {
                    core.flush().ok();
                }
            });
            result = result.and(pulled);
        }
        let mut state = core.state();
        state.status.syncing = false;
        if push || pull {
            if result.is_ok() {
                state.memory.synced_at = now_ms();
                core.save_memory(&state);
            }
            state.status.result = Some(result.map(|()| state.sent - before));
        }
        drop(state);
        core.publish();
    }
}

impl State {
    fn is_active(&self) -> bool {
        matches!(&self.link, Link::Connected(id) if *id == self.memory.account)
    }

    fn can_push(&self) -> bool {
        self.options.push && self.is_active()
    }

    fn can_pull(&self) -> bool {
        self.options.pull && self.is_active()
    }

    fn liked_as<'a>(&'a self, youtube_id: &'a str) -> impl Iterator<Item = &'a String> {
        self.liked
            .iter()
            .filter(move |(_, l)| l.youtube.as_deref() == Some(youtube_id))
            .map(|(id, _)| id)
    }
}

impl Core {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    fn publish(&self) {
        let mut state = self.state();
        state.status.pending = state.outgoing.values().filter(|o| !o.not_found).count();
        state.status.not_found = state.outgoing.len() - state.status.pending;
        state.status.synced_at = state.memory.synced_at;
        let status = state.status.clone();
        drop(state);
        self.listeners
            .lock()
            .unwrap()
            .retain(|l| l.send(status.clone()).is_ok());
    }

    // Quello che non si riesce a scrivere si rifà alla prossima sincronizzazione.

    fn save_memory(&self, state: &State) {
        self.data.put(LIKED, "", &state.memory).ok();
    }

    fn put_liked(&self, state: &mut State, id: &str, liked: Liked) {
        self.data.put(LIKED, id, &liked).ok();
        state.liked.insert(id.into(), liked);
    }

    fn drop_liked(&self, state: &mut State, id: &str) -> Option<Liked> {
        self.data.delete(LIKED, Some(id)).ok();
        state.liked.remove(id)
    }

    fn put_outgoing(&self, state: &mut State, id: &str, outgoing: Outgoing) {
        self.data.put(OUTGOING, id, &outgoing).ok();
        state.outgoing.insert(id.into(), outgoing);
    }

    fn drop_outgoing(&self, state: &mut State, id: &str) {
        self.data.delete(OUTGOING, Some(id)).ok();
        state.outgoing.remove(id);
    }

    /// Con un altro account si ricomincia: a lui non deve arrivare niente di quello di prima.
    fn adopt(&self, link: Link) {
        let mut state = self.state();
        let id = if let Link::Connected(id) = &link {
            Some(id.clone())
        } else {
            None
        };
        let leaves =
            link == Link::Disconnected || id.as_ref().is_some_and(|id| *id != state.memory.account);
        if leaves && !state.memory.account.is_empty() {
            self.data.delete(LIKED, None).ok();
            self.data.delete(OUTGOING, None).ok();
            state.liked.clear();
            state.outgoing.clear();
            state.memory = Memory {
                first_import_at: state.memory.first_import_at,
                ..Default::default()
            };
            state.status.result = None;
        }
        if let Some(id) = id {
            state.memory.account = id;
        }
        state.link = link;
        self.save_memory(&state);
        drop(state);
        self.publish();
    }

    fn record(&self, youtube_id: &str, liked: bool) {
        let targets = self.targets(youtube_id);
        let mut state = self.state();
        if !state.options.push || state.memory.account.is_empty() {
            return;
        }
        let existing = state.outgoing.get(youtube_id);
        if existing.is_some_and(|e| e.liked) && !liked && targets.is_empty() {
            // Mai mandato: i due gesti si annullano.
            self.drop_outgoing(&mut state, youtube_id);
        } else if existing.is_none_or(|e| e.liked != liked || e.not_found) {
            // Mai due uguali: serve a capire se intanto si è cambiata idea.
            let last = state
                .outgoing
                .values()
                .map(|o| o.created_at)
                .max()
                .unwrap_or(0);
            let outgoing = Outgoing {
                liked,
                not_found: false,
                created_at: now_ms().max(last + 1),
            };
            self.put_outgoing(&mut state, youtube_id, outgoing);
        }
        drop(state);
        self.publish();
    }

    /// I brani piaciuti su Spotify che corrispondono a questo.
    fn targets(&self, youtube_id: &str) -> Vec<String> {
        let matched = self.resolver.trusted_tracks_of(youtube_id);
        let state = self.state();
        let mut ids: Vec<String> = state.liked_as(youtube_id).cloned().collect();
        for track in matched {
            if state.liked.contains_key(&track.id) && !ids.contains(&track.id) {
                ids.push(track.id);
            }
        }
        ids
    }

    fn retry_not_found(&self) {
        let mut state = self.state();
        let missing: Vec<_> = state
            .outgoing
            .iter()
            .filter(|(_, o)| o.not_found)
            .map(|(id, _)| id.clone())
            .collect();
        for id in missing {
            let outgoing = Outgoing {
                not_found: false,
                ..state.outgoing[&id].clone()
            };
            self.put_outgoing(&mut state, &id, outgoing);
        }
    }

    fn flush(&self) -> Result<()> {
        let result = loop {
            match self.send_next() {
                Ok(true) => self.publish(),
                Ok(false) => break Ok(()),
                Err(error) => break Err(error),
            }
        };
        self.publish();
        result
    }

    fn send_next(&self) -> Result<bool> {
        let next = {
            let state = self.state();
            let waiting = state
                .outgoing
                .iter()
                .filter(|(_, o)| !o.not_found && state.can_push());
            waiting
                .min_by_key(|(_, o)| o.created_at)
                .map(|(id, o)| (id.clone(), o.clone()))
        };
        let Some((youtube_id, outgoing)) = next else {
            return Ok(false);
        };
        if outgoing.liked {
            let stored = self.data.song(&youtube_id).ok().flatten();
            let song = stored
                .filter(|s| s.liked_at.is_some() && !s.is_local)
                .map(|s| s.song);
            if let Some(song) = song.filter(|_| self.targets(&youtube_id).is_empty()) {
                let known = self
                    .resolver
                    .trusted_tracks_of(&youtube_id)
                    .into_iter()
                    .find(|t| t.playable != Some(false));
                let track = known.map_or_else(|| self.find_on_spotify(&song), |t| Ok(Some(t)))?;
                let Some(track) = track else {
                    self.put_outgoing(
                        &mut self.state(),
                        &youtube_id,
                        Outgoing {
                            not_found: true,
                            ..outgoing
                        },
                    );
                    return Ok(true);
                };
                self.remote.add(&[track.uri()])?;
                let mut state = self.state();
                state.sent += 1;
                let liked = Liked {
                    youtube: Some(youtube_id.clone()),
                    pending: false,
                    added_at: Some(now_ms()),
                    origin: Origin::Anchor,
                };
                self.put_liked(&mut state, &track.id, liked);
                // Tolto proprio mentre si mandava: ora va tolto anche di là.
                if !state.outgoing.contains_key(&youtube_id) {
                    self.put_outgoing(
                        &mut state,
                        &youtube_id,
                        Outgoing {
                            liked: false,
                            created_at: now_ms(),
                            ..outgoing
                        },
                    );
                    drop(state);
                    (self.on_change)(&[track], &[]);
                    return Ok(true);
                }
                drop(state);
                (self.on_change)(&[track], &[]);
            }
        } else {
            let targets = self.targets(&youtube_id);
            if !targets.is_empty() {
                self.remote.remove(
                    &targets
                        .iter()
                        .map(|id| format!("{URI}{id}"))
                        .collect::<Vec<_>>(),
                )?;
                let mut state = self.state();
                state.sent += 1;
                targets
                    .iter()
                    .for_each(|id| drop(self.drop_liked(&mut state, id)));
                drop(state);
                (self.on_change)(&[], &targets);
            }
        }
        // Se intanto si è cambiata idea, il gesto nuovo resta da mandare.
        let mut state = self.state();
        if state
            .outgoing
            .get(&youtube_id)
            .is_some_and(|o| o.created_at == outgoing.created_at)
        {
            self.drop_outgoing(&mut state, &youtube_id);
        }
        Ok(true)
    }

    /// Solo un abbinamento sicuro: un "mi piace" al brano sbagliato è peggio che nessuno.
    fn find_on_spotify(&self, song: &Song) -> Result<Option<Track>> {
        let song = self.resolver.complete(song);
        let candidate = Candidate::from(&song);
        let query = Query {
            title: candidate.title,
            artists: candidate.artists,
            album: candidate.album,
            duration_ms: candidate.duration_ms,
            explicit: song.explicit.then_some(true),
            isrc: None,
        };
        for step in matching::plan(&query, false)
            .into_iter()
            .filter(|s| !s.videos)
        {
            let mut tracks = self.remote.find(&step.text)?;
            tracks.retain(|t| t.playable != Some(false));
            let candidates = tracks.iter().map(|t| Candidate {
                id: t.id.clone(),
                title: t.name.clone(),
                artists: t.artists.iter().map(|a| a.name.clone()).collect(),
                album: t.album.as_ref().map(|a| a.name.clone()),
                duration_ms: Some(t.duration_ms),
                explicit: Some(t.explicit),
                video: false,
            });
            let best = matching::best(&query, candidates.collect())
                .filter(|(_, s)| s.confidence == Confidence::High);
            if let Some((best, score)) = best {
                let track = tracks
                    .into_iter()
                    .find(|t| t.id == best.id)
                    .expect("viene da questa lista");
                self.resolver.remember(&track, &song, score.total);
                return Ok(Some(track));
            }
        }
        Ok(None)
    }

    fn set_liked(&self, track: &Track, liked: bool) -> Result<()> {
        if liked {
            self.remote.add(&[track.uri()])?;
            let mut state = self.state();
            if !state.liked.contains_key(&track.id) {
                let new = Liked {
                    pending: true,
                    added_at: Some(now_ms()),
                    ..Default::default()
                };
                self.put_liked(&mut state, &track.id, new);
            }
            drop(state);
            (self.on_change)(std::slice::from_ref(track), &[]);
        } else {
            self.remote.remove(&[track.uri()])?;
            let mut state = self.state();
            let gone = self.drop_liked(&mut state, &track.id);
            let pull = state.can_pull();
            drop(state);
            if let Some(gone) = gone.filter(|_| pull) {
                self.unlike_here(vec![gone]);
            }
            (self.on_change)(&[], std::slice::from_ref(&track.id));
        }
        self.publish();
        Ok(())
    }

    /// Rilegge i brani che piacciono su Spotify. `pause` si chiama tra un gruppo e l'altro.
    fn pull(&self, force: bool, pause: &mut dyn FnMut()) -> Result<()> {
        if !self.state().can_pull() {
            return Ok(());
        }
        self.state().status.syncing = true;
        self.publish();
        let result = self.read_all(force, pause);
        let mut state = self.state();
        if result.is_ok() {
            state.memory.synced_at = now_ms();
            self.save_memory(&state);
        }
        (
            state.status.syncing,
            state.status.import_done,
            state.status.import_total,
        ) = (false, 0, 0);
        drop(state);
        self.publish();
        result
    }

    fn read_all(&self, force: bool, pause: &mut dyn FnMut()) -> Result<()> {
        if force {
            let mut state = self.state();
            let unmatched = state
                .liked
                .iter()
                .filter(|(_, l)| l.youtube.is_none() && !l.pending);
            for (id, liked) in unmatched
                .map(|(id, l)| (id.clone(), l.clone()))
                .collect::<Vec<_>>()
            {
                self.put_liked(
                    &mut state,
                    &id,
                    Liked {
                        pending: true,
                        ..liked
                    },
                );
            }
        }
        let mut page = self.remote.liked(0)?;
        let total = page.total;
        let uris: Vec<&str> = page
            .items
            .iter()
            .map(|e| e.uri.as_deref().unwrap_or(""))
            .collect();
        let fingerprint = format!("{}:{}", total.unwrap_or(0), uris.join(","));
        {
            let state = self.state();
            if !force
                && fingerprint == state.memory.fingerprint
                && state.liked.values().all(|l| !l.pending)
            {
                return Ok(());
            }
        }
        let mut same_total = true;
        let mut items = std::mem::take(&mut page.items);
        while let Some(next) = page.next {
            page = self.remote.liked(next)?;
            same_total = page.total == total;
            items.append(&mut page.items);
        }
        // Dal più recente. I brani dello stesso secondo tengono l'ordine della lista.
        let count = items.len();
        let mut tracks: Vec<(String, Option<Track>)> = Vec::new();
        let mut dates: HashMap<String, i64> = HashMap::new();
        let (mut newer, mut identified) = (i64::MAX, true);
        for item in items {
            let Some(uri) = item.uri.or_else(|| item.track.as_ref().map(Track::uri)) else {
                identified = false;
                continue;
            };
            let Some(id) = uri.strip_prefix(URI) else {
                continue;
            };
            if let Some(at) = item.added_at.as_deref().and_then(parse_iso) {
                newer = (at + 999).min(newer - 1);
                dates.insert(id.into(), newer);
            }
            tracks.push((id.into(), item.track));
        }
        let mut gone = Vec::new();
        let whole = {
            let mut state = self.state();
            let whole = identified
                && same_total
                && total.is_some_and(|t| t as usize == count)
                && (!tracks.is_empty() || state.liked.is_empty());
            for (id, _) in &tracks {
                let known = state.liked.get(id).cloned();
                let date = dates.get(id).copied();
                match known {
                    None => {
                        let new = Liked {
                            pending: true,
                            added_at: date,
                            ..Default::default()
                        };
                        self.put_liked(&mut state, id, new);
                    }
                    Some(known) if date.is_some() && known.added_at != date => {
                        self.put_liked(
                            &mut state,
                            id,
                            Liked {
                                added_at: date,
                                ..known
                            },
                        );
                    }
                    _ => {}
                }
            }
            if whole {
                let still: HashSet<&String> = tracks.iter().map(|(id, _)| id).collect();
                let missing: Vec<String> = state
                    .liked
                    .keys()
                    .filter(|id| !still.contains(id))
                    .cloned()
                    .collect();
                gone.extend(
                    missing
                        .iter()
                        .filter_map(|id| self.drop_liked(&mut state, id)),
                );
            }
            whole
        };
        self.unlike_here(gone);
        let imported = self.import(tracks, &dates, pause);
        if whole && imported {
            let mut state = self.state();
            state.memory.fingerprint = fingerprint;
            self.save_memory(&state);
        }
        Ok(())
    }

    /// Toglie il "mi piace" ai brani che non piacciono più su Spotify, se nessun altro li tiene.
    fn unlike_here(&self, gone: Vec<Liked>) {
        let state = self.state();
        let keep: HashSet<&String> = state
            .liked
            .values()
            .filter_map(|l| l.youtube.as_ref())
            .chain(state.outgoing.keys())
            .collect();
        for id in gone
            .iter()
            .filter_map(|l| l.youtube.as_ref())
            .filter(|id| !keep.contains(id))
        {
            if let Ok(Some(stored)) = self.data.song(id) {
                self.data.set_liked(&stored.song, false).ok();
            }
        }
    }

    /// Cerca su YouTube i brani nuovi, dal più vecchio. Falso se ne resta qualcuno da rifare.
    fn import(
        &self,
        tracks: Vec<(String, Option<Track>)>,
        dates: &HashMap<String, i64>,
        pause: &mut dyn FnMut(),
    ) -> bool {
        let mut todo = tracks;
        {
            let mut state = self.state();
            if state.memory.first_import_at == 0 && state.liked.values().all(|l| l.pending) {
                state.memory.first_import_at = now_ms();
                self.save_memory(&state);
            }
            todo.retain(|(id, _)| state.liked.get(id).is_some_and(|l| l.pending));
            todo.reverse();
            (state.status.import_done, state.status.import_total) = (0, todo.len());
        }
        let mut complete = true;
        for batch in todo.chunks(BATCH) {
            self.publish();
            pause();
            if !self.state().can_pull() {
                return false;
            }
            // Anche quelli che Spotify non fa più ascoltare: su YouTube Music possono esserci.
            let wanted: Vec<Track> = batch.iter().filter_map(|(_, t)| t.clone()).collect();
            let found: Mutex<HashMap<String, Match>> = Mutex::default();
            self.resolver.resolve_all(&wanted, |i, m| {
                drop(found.lock().unwrap().insert(wanted[i].id.clone(), m))
            });
            let mut found = found.into_inner().unwrap();
            let failed = found
                .values()
                .filter(|m| matches!(m, Match::Failed(_)))
                .count();
            complete &= failed == 0;
            if failed == wanted.len() && failed > 0 {
                return false;
            }
            for (id, _) in batch {
                let song = match found.remove(id) {
                    Some(Match::Failed(_)) => continue,
                    Some(Match::Found {
                        song,
                        uncertain: false,
                    }) => Some(song),
                    _ => None,
                };
                self.bring(id, song.as_deref(), dates.get(id).copied());
            }
            self.state().status.import_done += batch.len();
        }
        complete
    }

    fn bring(&self, id: &str, song: Option<&Song>, liked_at: Option<i64>) {
        let known = song
            .and_then(|s| self.data.song(&s.id).ok().flatten())
            .is_some_and(|s| s.liked_at.is_some());
        let mut state = self.state();
        if let Some(song) = song {
            let disliked = self
                .data
                .get::<Song>(DISLIKED, &song.id)
                .ok()
                .flatten()
                .is_some();
            if !known && !disliked && !state.outgoing.contains_key(&song.id) {
                self.data
                    .set_liked_at(song, Some(liked_at.unwrap_or_else(now_ms)))
                    .ok();
            }
        }
        let origin = match liked_at {
            _ if song.is_none() => Origin::Unknown,
            Some(at) if now_ms() - at <= ANCHOR_WINDOW => Origin::Anchor,
            _ if known => Origin::Unknown,
            _ => Origin::Copied,
        };
        let liked = Liked {
            youtube: song.map(|s| s.id.clone()),
            pending: false,
            added_at: liked_at,
            origin,
        };
        self.put_liked(&mut state, id, liked);
    }

    // ---- Ordine ----

    fn order(&self, recency: &[String], held: &HashMap<String, i64>) -> Vec<String> {
        let mut state = self.state();
        let here: HashSet<&String> = recency.iter().collect();
        // Quelli abbinati ma non sicuri servono lo stesso per la data.
        let mut unsure: HashMap<String, i64> = HashMap::new();
        let mut rows = Vec::new();
        for (id, liked) in &state.liked {
            let Some(at) = liked.added_at else { continue };
            match &liked.youtube {
                Some(youtube) => rows.push((id.clone(), youtube.clone(), at, liked.origin)),
                None if liked.pending => {}
                None => {
                    if let Some((song, _)) = self
                        .resolver
                        .matched_at(id)
                        .filter(|(song, _)| here.contains(song))
                    {
                        let date = unsure.entry(song).or_insert(at);
                        *date = at.max(*date);
                    }
                }
            }
        }
        let waiting = state.liked.values().filter(|l| l.pending).count();
        let coming = waiting >= BULK_RUN || waiting > 0 && state.status.import_total > 0;
        if rows.iter().any(|r| r.3 == Origin::Unknown) && !coming {
            let like = |r: &(String, String, i64, Origin)| Unresolved {
                youtube: r.1.clone(),
                liked_at: r.2,
                matched_at: self.resolver.matched_at(&r.0).map(|m| m.1),
            };
            let all: Vec<Unresolved> = rows.iter().map(like).collect();
            if state.memory.first_import_at == 0
                && let Some(at) = order::estimate_first_import(&all)
            {
                state.memory.first_import_at = at;
                self.save_memory(&state);
            }
            let unknown: Vec<Unresolved> = rows
                .iter()
                .zip(&all)
                .filter(|(r, _)| r.3 == Origin::Unknown)
                .map(|(_, l)| l.clone())
                .collect();
            let dated = rows
                .iter()
                .map(|r| r.1.clone())
                .chain(unsure.keys().cloned())
                .collect();
            let copies = rows
                .iter()
                .filter(|r| r.3 == Origin::Copied)
                .map(|r| r.1.clone());
            let copied = copies.chain(unsure.keys().cloned()).collect();
            let first = Some(state.memory.first_import_at).filter(|at| *at > 0);
            let found = order::resolve_origins(recency, &unknown, &dated, &copied, first);
            for row in rows.iter_mut().filter(|r| r.3 == Origin::Unknown) {
                if let Some(origin) = found.get(&row.1) {
                    row.3 = *origin;
                    let liked = Liked {
                        origin: *origin,
                        ..state.liked[&row.0].clone()
                    };
                    self.put_liked(&mut state, &row.0, liked);
                }
            }
        }
        let mut known = Known::default();
        for (_, youtube, at, origin) in rows {
            let date = known.dates.entry(youtube.clone()).or_insert(at);
            *date = at.max(*date);
            let best = known.origins.entry(youtube).or_insert(origin);
            *best = origin.max(*best);
        }
        for (youtube, at) in unsure {
            if !known.dates.contains_key(&youtube) {
                known.origins.insert(youtube.clone(), Origin::Copied);
                known.dates.insert(youtube, at);
            }
        }
        known.spotify_in_use =
            order::spotify_was_in_use(known.dates.values(), state.memory.first_import_at);
        drop(state);
        for (id, at) in held {
            known.dates.entry(id.clone()).or_insert(*at);
            known.origins.insert(id.clone(), Origin::Copied);
        }
        order::order(recency, &known)
    }
}

#[cfg(test)]
mod tests;
