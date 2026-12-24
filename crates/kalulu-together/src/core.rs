//! Lo stato della stanza e cosa fare a ogni messaggio. Tutto in un thread solo.

use crate::protocol::{Action, FEATURES, Message, Room, Track, User, pack, room_hash, unpack};
use crate::rules::{self, Clock, Correction, correction, publishable, reconcile, reduce};
use crate::socket;
use crate::wire::Writer;
use kalulu_data::Data;
use kalulu_player::player::Asked;
use kalulu_player::queue::Queue;
use kalulu_youtube::pages::Song;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

const STORE: &str = "insieme";
const MAX_ATTEMPTS: u32 = 15;
const REQUEST_LIMIT: i64 = 5 * 60_000;
const READY_LIMIT: i64 = 30_000;
const BARRIER_LIMIT: i64 = 25_000;
const PONG_LIMIT: i64 = 45_000;
const CAPABILITIES_LIMIT: i64 = 15_000;
/// Quante volte si riprova da soli un brano che non si carica.
const SONG_ATTEMPTS: u32 = 3;
const MAX_TRACKED: usize = 128;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Server {
    pub url: String,
    pub name: String,
    pub operator: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub enabled: bool,
    /// Come ci vedono gli altri.
    pub name: String,
    pub server: String,
    /// Server aggiunti a mano.
    pub servers: Vec<Server>,
    pub accept_joins: bool,
    pub accept_suggestions: bool,
    /// Da ospite segue il volume di chi guida.
    pub follow_volume: bool,
    pub blocked: Vec<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            enabled: true,
            name: String::new(),
            server: rules::DEFAULT_SERVER.into(),
            servers: Vec::new(),
            accept_joins: false,
            accept_suggestions: false,
            follow_volume: true,
            blocked: Vec::new(),
        }
    }
}

impl Options {
    fn is_blocked(&self, name: &str) -> bool {
        self.blocked
            .iter()
            .any(|b| b.to_lowercase() == name.trim().to_lowercase())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Connection {
    #[default]
    Off,
    Connecting,
    On,
    /// Tentativo numero.
    Reconnecting(u32),
    Failed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    None,
    /// Sceglie la musica per tutti.
    Host,
    Guest,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    Create,
    /// `sent` diventa vero quando la richiesta è arrivata e si aspetta chi guida la stanza.
    Join {
        code: String,
        sent: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub id: String,
    pub from: String,
    pub track: Track,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub options: Options,
    pub connection: Connection,
    pub role: Role,
    pub room: Option<Room>,
    /// Il nostro codice nella stanza.
    pub me: Option<String>,
    pub request: Option<Request>,
    /// Chi vuole entrare: codice e nome.
    pub joins: Vec<(String, String)>,
    pub suggestions: Vec<Suggestion>,
    /// Brani proposti da noi che aspettano una risposta.
    pub proposed: Vec<(String, Track)>,
    /// Il brano della stanza che non si riesce ad ascoltare.
    pub failed: Option<Track>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    ConnectionFailed,
    Created,
    Joined,
    Rejected(String),
    Kicked(String),
    ServerError(String),
    QueueTooLong,
    SongFailed,
    BecameHost,
    HostChanged,
    Reconnected,
    SuggestionSent,
    SuggestionApproved,
    SuggestionRejected,
    /// Accettata da sola, secondo le opzioni.
    SuggestionAdded(Suggestion),
}

#[derive(Debug, Clone)]
pub enum Event {
    State(Arc<State>),
    Notice(Notice),
    /// Un ospite ha scelto dei brani: si può chiedere se proporli a chi guida.
    Asked(Asked),
}

/// Il player in questo momento.
#[derive(Debug, Clone, Default)]
pub struct Now {
    /// Cambia a ogni posto della coda, anche con lo stesso brano.
    pub key: u64,
    pub song: Option<Song>,
    pub playing: bool,
    pub audible: bool,
    /// `None` se il brano non si è caricato.
    pub ready: Option<bool>,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub volume: f32,
    pub queue: Arc<Queue>,
    pub title: Option<String>,
    pub choice: u64,
}

impl Now {
    fn id(&self) -> Option<&str> {
        self.song.as_ref().map(|s| s.id.as_str())
    }

    fn upcoming(&self) -> Vec<Song> {
        self.queue
            .upcoming()
            .iter()
            .map(|e| e.song.clone())
            .collect()
    }
}

/// Quello che la stanza chiede al player. Ogni comando deve aver finito quando torna.
pub trait Playback: Send {
    fn now(&self) -> Now;
    fn enter(&self, guest: Option<Sender<Asked>>);
    fn leave(&self);
    fn load(&self, songs: Vec<Song>, title: Option<String>, choice: Option<u64>) -> bool;
    fn set_upcoming(&self, songs: Vec<Song>);
    fn set_title(&self, title: Option<String>);
    fn set_playing(&self, playing: bool);
    fn seek(&self, ms: i64);
    fn skip(&self, forward: bool);
    fn set_speed(&self, speed: f64);
    fn set_volume(&self, volume: f32);
}

pub enum Msg {
    Do(Box<dyn FnOnce(&mut Core) + Send>),
    /// Dal collegamento con questo numero.
    Frame(u64, Vec<u8>),
    Lost(u64),
    Closed,
}

/// La stanza da ritrovare al prossimo avvio.
#[derive(Clone, Serialize, Deserialize)]
struct Session {
    token: String,
    code: String,
    host_ready: bool,
    server: String,
}

struct Link {
    number: u64,
    out: Sender<Vec<u8>>,
    /// Il server ha detto cosa sa fare.
    ready: bool,
    /// Siamo dentro alla stanza.
    inside: bool,
    compress: bool,
    features: HashSet<String>,
    opened: i64,
}

/// Un brano della stanza che si sta caricando.
struct Loading {
    track: String,
    queue: Option<Vec<Track>>,
    /// Si parte solo quando tutti sono pronti.
    barrier: bool,
    position_ms: i64,
    at: Option<i64>,
    playing: bool,
    limit: i64,
}

/// Pronti, in attesa degli altri.
struct Barrier {
    track: String,
    position_ms: i64,
    at: Option<i64>,
    playing: bool,
    /// Falso finché il player non è pronto (stesso brano ricominciato).
    ready: bool,
    limit: i64,
}

enum Later {
    /// Nuovo host: comanda lui da quando si sente la sua musica.
    HostPlays {
        after_pause: bool,
    },
    Sync(i64),
    Barrier(i64),
}

struct Ping {
    sent: i64,
    position: Option<i64>,
    at: i64,
    generation: u64,
}

/// L'ultima cosa pubblicata da host, per mandare solo i cambiamenti.
#[derive(Default)]
struct Published {
    track: Option<String>,
    key: Option<u64>,
    playing: Option<bool>,
    bucket: Option<i64>,
    queue: Option<Vec<Track>>,
    title: Option<String>,
    volume: Option<f32>,
}

/// Una richiesta al server, per capire a cosa risponde.
struct Sent {
    kind: &'static str,
    /// Brano proposto o proposta decisa.
    about: Option<String>,
}

/// Un collegamento da aprire.
struct Socket {
    number: u64,
    url: String,
    outgoing: Receiver<Vec<u8>>,
    jobs: Sender<Msg>,
}

fn open_socket(socket: Socket) {
    let Socket {
        number,
        url,
        outgoing,
        jobs,
    } = socket;
    let work = move || {
        socket::run(&url, &outgoing, |bytes| {
            jobs.send(Msg::Frame(number, bytes)).is_ok()
        })
        .ok();
        jobs.send(Msg::Lost(number)).ok();
    };
    std::thread::Builder::new()
        .name("kalulu-stanza".into())
        .spawn(work)
        .expect("impossibile creare un thread");
}

pub struct Core {
    player: Box<dyn Playback>,
    data: Data,
    jobs: Sender<Msg>,
    events: Sender<Event>,
    pub shared: Arc<Mutex<Arc<State>>>,
    time: Box<dyn Fn() -> i64 + Send>,
    state: State,
    session: Option<Session>,
    open: fn(Socket),
    link: Option<Link>,
    links: u64,
    /// Quando richiamare il server, e il ritardo annunciato da lui.
    reconnect_at: Option<i64>,
    restart_in: Option<i64>,
    attempts: u32,
    session_refused: bool,
    request_limit: i64,
    asked: (Sender<Asked>, Receiver<Asked>),
    clock: Clock,
    pings: BTreeMap<i64, Ping>,
    ping_at: i64,
    ping_number: i64,
    last_pong: i64,
    sent: BTreeMap<i64, Sent>,
    sent_number: i64,
    /// Proposte da mandare, con il collegamento su cui sono partite.
    proposals: Vec<(Track, Option<u64>)>,
    automatic: HashMap<String, Suggestion>,
    revision: i64,
    track_revision: i64,
    // Ospite, e host appena diventato tale.
    loading: Option<Loading>,
    barrier: Option<Barrier>,
    waiting_queue: Option<Vec<Track>>,
    later: Option<Later>,
    drift: Option<(i64, i64, f64, i64)>,
    failures: (String, u32),
    generation: u64,
    /// `choice` del player quando si è presa in mano la stanza.
    handoff: Option<u64>,
    // Host.
    host_ready: bool,
    published: Published,
    seen: Option<Now>,
    observe_at: i64,
    host_sequence: i64,
    host_queues: VecDeque<Vec<Track>>,
    seek_seen: Option<(u64, i64, i64)>,
}

impl Core {
    pub fn new(
        player: Box<dyn Playback>,
        data: Data,
        jobs: Sender<Msg>,
        events: Sender<Event>,
        time: Box<dyn Fn() -> i64 + Send>,
    ) -> Self {
        let mut options: Options = data
            .get(STORE, "opzioni")
            .ok()
            .flatten()
            .unwrap_or_default();
        if !rules::is_allowed_server(&options.server) {
            options.server = rules::DEFAULT_SERVER.into();
        }
        let session: Option<Session> = data.get(STORE, "stanza").ok().flatten();
        let session = session.filter(|s| options.enabled && s.server == options.server);
        let state = State {
            options,
            ..Default::default()
        };
        Self {
            player,
            data,
            jobs,
            events,
            shared: Arc::new(Mutex::new(Arc::new(state.clone()))),
            time,
            state,
            host_ready: session.as_ref().is_some_and(|s| s.host_ready),
            session,
            open: open_socket,
            link: None,
            links: 0,
            reconnect_at: None,
            restart_in: None,
            attempts: 0,
            session_refused: false,
            request_limit: 0,
            asked: channel(),
            clock: Clock::default(),
            pings: BTreeMap::new(),
            ping_at: 0,
            ping_number: 0,
            last_pong: 0,
            sent: BTreeMap::new(),
            sent_number: 0,
            proposals: Vec::new(),
            automatic: HashMap::new(),
            revision: 0,
            track_revision: 0,
            loading: None,
            barrier: None,
            waiting_queue: None,
            later: None,
            drift: None,
            failures: Default::default(),
            generation: 0,
            handoff: None,
            published: Published::default(),
            seen: None,
            observe_at: 0,
            host_sequence: 0,
            host_queues: VecDeque::new(),
            seek_seen: None,
        }
    }

    fn now_ms(&self) -> i64 {
        (self.time)()
    }

    pub fn is_busy(&self) -> bool {
        self.link.is_some()
            || self.reconnect_at.is_some()
            || self.state.request.is_some()
            || self.state.room.is_some()
    }

    pub fn on(&mut self, message: Msg) {
        match message {
            Msg::Do(job) => job(self),
            Msg::Frame(number, bytes) if self.link.as_ref().is_some_and(|l| l.number == number) => {
                // Un messaggio che non si capisce si salta, come fa Meld.
                if let Ok((message, request)) = unpack(&bytes) {
                    self.on_message(message, request);
                }
            }
            Msg::Lost(number) if self.link.as_ref().is_some_and(|l| l.number == number) => {
                self.on_lost()
            }
            _ => {}
        }
    }

    pub fn publish_state(&self) {
        let mut shared = self.shared.lock().unwrap();
        if **shared != self.state {
            *shared = Arc::new(self.state.clone());
            self.events.send(Event::State(shared.clone())).ok();
        }
    }

    fn notice(&self, notice: Notice) {
        self.publish_state();
        self.events.send(Event::Notice(notice)).ok();
    }

    fn is(&self, role: Role) -> bool {
        self.state.role == role && self.state.room.is_some()
    }

    fn inside(&self) -> bool {
        self.link.as_ref().is_some_and(|l| l.inside)
    }

    fn has(&self, feature: &str) -> bool {
        self.link
            .as_ref()
            .is_some_and(|l| l.features.contains(feature))
    }

    fn server_time(&self) -> Option<i64> {
        self.clock.server_time(self.now_ms())
    }

    // ---- Collegamento ----

    pub fn connect(&mut self) {
        let wanted =
            self.state.request.is_some() || self.session.is_some() || self.state.room.is_some();
        if !self.state.options.enabled || self.link.is_some() || !wanted {
            return;
        }
        self.reconnect_at = None;
        self.links += 1;
        let (out, outgoing) = channel();
        let (number, jobs, url) = (
            self.links,
            self.jobs.clone(),
            self.state.options.server.clone(),
        );
        self.state.connection = match self.attempts {
            0 => Connection::Connecting,
            n => Connection::Reconnecting(n),
        };
        let mut hello = Writer::default()
            .bool(1, true)
            .bool(2, true)
            .string(3, env!("CARGO_PKG_VERSION"));
        for feature in FEATURES {
            hello = hello.string(4, feature);
        }
        out.send(pack("client_capabilities", &hello.0, false, 0).unwrap_or_default())
            .ok();
        self.link = Some(Link {
            number,
            out,
            ready: false,
            inside: false,
            compress: false,
            features: HashSet::new(),
            opened: self.now_ms(),
        });
        (self.open)(Socket {
            number,
            url,
            outgoing,
            jobs,
        });
    }

    fn on_capabilities(&mut self, protobuf: bool, compression: bool, features: Vec<String>) {
        let Some(link) = &mut self.link else { return };
        if !protobuf {
            self.link = None;
            self.state.request = None;
            self.state.connection = Connection::Failed;
            return self.notice(Notice::ConnectionFailed);
        }
        link.compress = compression;
        if link.ready {
            return;
        }
        link.ready = true;
        link.features = features.into_iter().collect();
        if self.session.is_none() {
            self.attempts = 0;
            self.session_refused = false;
        }
        self.state.connection = Connection::On;
        self.clock = Clock::default();
        self.pings.clear();
        self.sent.clear();
        (self.ping_number, self.last_pong, self.ping_at) = (0, 0, 0);
        self.send_request();
    }

    /// Chiede la stanza che si voleva, o rientra in quella di prima.
    fn send_request(&mut self) {
        let name = self.state.options.name.clone();
        match self.state.request.clone() {
            Some(Request::Create) => {
                self.send("create_room", Writer::default().string(1, &name), None);
            }
            Some(Request::Join { code, .. }) => {
                let sent = self.send(
                    "join_room",
                    Writer::default().string(1, &code).string(2, &name),
                    None,
                );
                self.state.request = Some(Request::Join { code, sent });
            }
            None => {
                if let Some(token) = self.session.as_ref().map(|s| s.token.clone()) {
                    self.send("reconnect", Writer::default().string(1, &token), None);
                }
            }
        }
    }

    fn send(&mut self, kind: &'static str, content: Writer, about: Option<String>) -> bool {
        let numbered = self.has("request_id");
        let Some(link) = self.link.as_ref().filter(|l| l.ready) else {
            return false;
        };
        let number = if numbered { self.sent_number + 1 } else { 0 };
        let Some(bytes) = pack(kind, &content.0, link.compress, number) else {
            return false;
        };
        if link.out.send(bytes).is_err() {
            return false;
        }
        if numbered {
            self.sent_number = number;
            self.sent.insert(number, Sent { kind, about });
            if self.sent.len() > MAX_TRACKED {
                self.sent.pop_first();
            }
        }
        true
    }

    /// Solo dentro alla stanza.
    fn send_inside(&mut self, kind: &'static str, content: Writer, about: Option<String>) -> bool {
        self.inside() && self.send(kind, content, about)
    }

    fn on_lost(&mut self) {
        self.link = None;
        self.cancel_remote(true);
        if let Some(Request::Join { sent, .. }) = &mut self.state.request {
            *sent = false;
        }
        if self.session.is_none() && self.state.room.is_none() && self.state.request.is_none() {
            self.state.connection = Connection::Off;
            return;
        }
        if self.attempts >= MAX_ATTEMPTS {
            if self.session_refused {
                self.cleanup();
            }
            self.state.request = None;
            self.state.connection = Connection::Failed;
            return self.notice(Notice::ConnectionFailed);
        }
        let announced = self.restart_in.take();
        if announced.is_none() {
            self.attempts += 1;
        }
        let attempt = self.attempts.max(1);
        let delay = announced.unwrap_or_else(|| {
            let base = (1000 << (attempt - 1).min(6)).min(60_000);
            base + random(base / 5)
        });
        self.state.connection = Connection::Reconnecting(attempt);
        self.reconnect_at = Some(self.now_ms() + delay);
    }

    pub fn retry_connection(&mut self) {
        if self.state.connection == Connection::Failed {
            self.attempts = 0;
            self.connect();
        }
    }

    fn disconnect(&mut self) {
        self.link = None;
        self.reconnect_at = None;
        self.attempts = 0;
        self.state.connection = Connection::Off;
    }

    fn disconnect_if_idle(&mut self) {
        if self.state.room.is_none() && self.state.request.is_none() {
            self.disconnect();
        }
    }

    // ---- Comandi ----

    pub fn set_options(&mut self, mut options: Options) {
        if !rules::is_allowed_server(&options.server) {
            options.server = rules::DEFAULT_SERVER.into();
        }
        options.servers.retain(|s| rules::is_allowed_server(&s.url));
        options.name = options.name.trim().into();
        let leave = !options.enabled || options.server != self.state.options.server;
        self.data.put(STORE, "opzioni", &options).ok();
        self.state.options = options;
        if leave && (self.is_busy() || self.session.is_some()) {
            self.leave();
        }
        let options = &self.state.options;
        self.state
            .joins
            .retain(|(_, name)| !options.is_blocked(name));
    }

    pub fn request(&mut self, request: Request) {
        let options = &self.state.options;
        if options.enabled
            && !options.name.is_empty()
            && self.state.room.is_none()
            && self.state.request.is_none()
        {
            // Una stanza vecchia che non risponde non deve impedire di entrare in una nuova.
            self.forget_session();
            self.state.request = Some(request);
            self.request_limit = self.now_ms() + REQUEST_LIMIT;
            self.attempts = 0;
            if self.link.as_ref().is_some_and(|l| l.ready) {
                self.send_request();
            } else {
                self.connect();
            }
        }
    }

    pub fn cancel_request(&mut self) {
        if self.state.request.take().is_some() {
            self.disconnect_if_idle();
        }
    }

    pub fn leave(&mut self) {
        self.send("leave_room", Writer::default(), None);
        self.state.request = None;
        self.cleanup();
        self.disconnect();
    }

    /// Alla chiusura dell'app: la stanza resta da ritrovare.
    pub fn close(&mut self) {
        self.link = None;
        if self.state.room.is_some() {
            self.player.leave();
        }
    }

    pub fn answer_join(&mut self, user: &str, accept: bool, reason: Option<&str>) {
        let content = Writer::default()
            .string(1, user)
            .string(2, reason.unwrap_or_default());
        if self.send_inside(
            if accept {
                "approve_join"
            } else {
                "reject_join"
            },
            content,
            None,
        ) {
            self.state.joins.retain(|j| j.0 != user);
        }
    }

    pub fn answer_suggestion(&mut self, id: &str, accept: bool) {
        self.automatic.remove(id);
        self.decide(id, accept);
    }

    fn decide(&mut self, id: &str, accept: bool) {
        let kind = if accept {
            "approve_suggestion"
        } else {
            "reject_suggestion"
        };
        // Se il server risponde alle richieste, la proposta sparisce solo quando conferma.
        if self.send_inside(kind, Writer::default().string(1, id), Some(id.into()))
            && !self.has("request_id")
        {
            self.state.suggestions.retain(|s| s.id != id);
        }
    }

    pub fn suggest(&mut self, songs: &[Song]) {
        if !self.is(Role::Guest) {
            return;
        }
        for song in songs {
            if !self.proposals.iter().any(|p| p.0.id == song.id) {
                self.proposals.push((Track::of(song), None));
            }
        }
        self.send_proposals();
    }

    fn send_proposals(&mut self) {
        if !self.is(Role::Guest) || !self.inside() {
            return;
        }
        let (confirmed, number) = (self.has("suggestion_ack"), self.links);
        let mut left = Vec::new();
        for (track, sent_on) in std::mem::take(&mut self.proposals) {
            let mut sent_on = sent_on;
            if sent_on != Some(number) {
                let content = Writer::default().bytes(1, &track.write());
                if self.send("suggest_track", content, Some(track.id.clone())) {
                    if !confirmed {
                        continue;
                    }
                    sent_on = Some(number);
                }
            }
            left.push((track, sent_on));
        }
        self.proposals = left;
    }

    pub fn make_host(&mut self, user: &str) {
        let here = |r: &Room| r.users.iter().any(|u| u.id == user && u.connected);
        if self.is(Role::Host)
            && self.state.me.as_deref() != Some(user)
            && self.state.room.as_ref().is_some_and(here)
        {
            self.send_inside("transfer_host", Writer::default().string(1, user), None);
        }
    }

    pub fn kick(&mut self, user: &str, reason: Option<&str>) {
        self.send_inside(
            "kick_user",
            Writer::default()
                .string(1, user)
                .string(2, reason.unwrap_or_default()),
            None,
        );
    }

    pub fn block(&mut self, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if !self.state.options.is_blocked(name) {
            self.state.options.blocked.push(name.into());
            self.data.put(STORE, "opzioni", &self.state.options).ok();
        }
        self.state.joins.retain(|j| !j.1.eq_ignore_ascii_case(name));
        if self.is(Role::Host) {
            let users = self.state.room.iter().flat_map(|r| &r.users);
            let ids: Vec<String> = users
                .filter(|u| u.name.eq_ignore_ascii_case(name))
                .map(|u| u.id.clone())
                .collect();
            ids.iter()
                .for_each(|id| self.kick(id, Some("blocked_by_host")));
        }
    }

    pub fn retry_song(&mut self) {
        if self.inside() && !self.host_ready {
            self.failures = Default::default();
            self.reload_room_track();
        }
    }

    fn reload_room_track(&mut self) {
        let Some(room) = self.state.room.clone() else {
            return;
        };
        if let Some(track) = &room.track {
            self.start_remote(
                track,
                Some(room.queue.clone()),
                room.position_ms,
                room.playing,
                Some(room.updated),
                false,
            );
        }
    }

    fn request_sync(&mut self) {
        if self.is(Role::Guest) {
            self.send_inside("request_sync", Writer::default(), None);
        }
    }

    // ---- Entrare e uscire ----

    fn forget_session(&mut self) {
        self.session = None;
        self.data.delete(STORE, Some("stanza")).ok();
    }

    fn save_session(&mut self) {
        if let Some(session) = &mut self.session {
            session.host_ready = self.host_ready;
            self.data.put(STORE, "stanza", session).ok();
        }
    }

    /// Dentro alla stanza: il player da qui segue le sue regole.
    fn enter(&mut self, user: String, room: Room, role: Role, token: Option<String>) {
        if let Some(token) = token {
            let server = self.state.options.server.clone();
            self.session = Some(Session {
                token,
                code: room.code.clone(),
                host_ready: false,
                server,
            });
        } else if let Some(session) = &mut self.session {
            session.code.clone_from(&room.code);
        }
        if let Some(link) = &mut self.link {
            link.inside = true;
        }
        self.revision = room.revision;
        self.state.me = Some(user);
        self.state.room = Some(room);
        self.state.request = None;
        self.attempts = 0;
        self.session_refused = false;
        self.set_role(role);
        self.save_session();
    }

    fn set_role(&mut self, role: Role) {
        self.state.role = role;
        self.player
            .enter((role == Role::Guest).then(|| self.asked.0.clone()));
    }

    fn cleanup(&mut self) {
        self.forget_session();
        self.cancel_remote(false);
        if self.state.room.take().is_some() {
            self.player.leave();
        }
        self.host_ready = false;
        self.state.role = Role::None;
        self.state.me = None;
        if let Some(link) = &mut self.link {
            link.inside = false;
        }
        self.state.joins.clear();
        self.state.suggestions.clear();
        self.state.proposed.clear();
        self.state.failed = None;
        self.proposals.clear();
        self.automatic.clear();
        self.sent.clear();
        self.attempts = 0;
        self.session_refused = false;
        self.reset_published(true);
        self.revision = 0;
        self.clock = Clock::default();
    }

    // ---- Messaggi ----

    fn on_message(&mut self, message: Message, request: i64) {
        if !self.link.as_ref().is_some_and(|l| l.ready)
            && !matches!(message, Message::Capabilities(_))
        {
            return;
        }
        let sent = self.sent.remove(&request);
        match message {
            Message::Capabilities(c) => self.on_capabilities(c.protobuf, c.compression, c.features),
            Message::Ack => {
                let decided =
                    sent.filter(|s| matches!(s.kind, "approve_suggestion" | "reject_suggestion"));
                if let Some(id) = decided.and_then(|s| s.about) {
                    self.state.suggestions.retain(|s| s.id != id);
                    self.confirm_automatic(&id);
                }
            }
            Message::Restarting(eta) => {
                let eta = eta.clamp(0, 60_000);
                self.restart_in = Some(eta + random(eta / 2 + 1));
            }
            Message::Created { code, user, token } if self.state.request.is_some() => {
                self.on_created(code, user, token)
            }
            Message::Joined { user, token, room } if self.state.request.is_some() => {
                self.cancel_remote(false);
                self.host_ready = false;
                self.enter(user, room, Role::Guest, Some(token));
                self.notice(Notice::Joined);
                self.apply_room();
            }
            Message::Rejected(reason) => {
                if self.state.request.take().is_some() {
                    self.notice(Notice::Rejected(reason));
                    self.disconnect_if_idle();
                }
            }
            Message::JoinRequest { user, name } if self.is(Role::Host) => {
                if self.state.options.is_blocked(&name) {
                    self.answer_join(&user, false, Some("user_is_blocked"));
                } else if self.state.options.accept_joins {
                    self.answer_join(&user, true, None);
                } else {
                    self.state.joins.retain(|j| j.0 != user);
                    self.state.joins.push((user, name));
                }
            }
            Message::UserJoined { user, name } => {
                self.state.joins.retain(|j| j.0 != user);
                if let Some(room) = &mut self.state.room {
                    room.users.retain(|u| u.id != user);
                    room.users.push(User {
                        id: user,
                        name,
                        host: false,
                        connected: true,
                    });
                }
            }
            Message::UserLeft(user) => {
                if let Some(room) = &mut self.state.room {
                    room.users.retain(|u| u.id != user);
                }
            }
            Message::UserOnline(user, online) => {
                let users = self.state.room.iter_mut().flat_map(|r| &mut r.users);
                users
                    .filter(|u| u.id == user)
                    .for_each(|u| u.connected = online);
            }
            Message::HostChanged(user) => self.on_host_changed(user),
            Message::Playback(action) => self.on_playback(&action),
            Message::Sync(room) => self.on_sync(room),
            Message::BufferComplete(track) => self.complete_barrier(&track),
            Message::Pong {
                sent,
                received,
                replied,
                sequence,
                drift,
            } => {
                self.on_pong(sent, received, replied, sequence, drift);
            }
            Message::Reconnected { user, room, host } => self.on_reconnected(user, room, host),
            Message::Suggestion { id, name, track } if self.is(Role::Host) => {
                let suggestion = Suggestion {
                    id: id.clone(),
                    from: name,
                    track,
                };
                self.state.suggestions.retain(|s| s.id != id);
                self.state.suggestions.push(suggestion.clone());
                if self.state.options.accept_suggestions {
                    self.automatic.insert(id.clone(), suggestion);
                    self.decide(&id, true);
                }
            }
            Message::SuggestionSubmitted(id, track) if self.is(Role::Guest) => {
                self.proposals.retain(|p| p.0.id != track.id);
                self.state
                    .proposed
                    .retain(|p| p.1.id != track.id && p.0 != id);
                self.state.proposed.push((id, track));
                self.notice(Notice::SuggestionSent);
            }
            Message::SuggestionApproved(id) => {
                self.state.suggestions.retain(|s| s.id != id);
                self.confirm_automatic(&id);
                self.on_answer(&id, Notice::SuggestionApproved);
            }
            Message::SuggestionRejected(id) => {
                self.state.suggestions.retain(|s| s.id != id);
                self.automatic.remove(&id);
                self.on_answer(&id, Notice::SuggestionRejected);
            }
            Message::Kicked(reason) => {
                self.cleanup();
                self.notice(Notice::Kicked(reason));
                self.disconnect_if_idle();
            }
            Message::Error { code, message } => self.on_error(&code, message, sent),
            _ => {}
        }
    }

    fn confirm_automatic(&mut self, id: &str) {
        if let Some(suggestion) = self.automatic.remove(id).filter(|_| self.is(Role::Host)) {
            self.notice(Notice::SuggestionAdded(suggestion));
        }
    }

    /// Risposta a una proposta nostra.
    fn on_answer(&mut self, id: &str, notice: Notice) {
        let before = self.state.proposed.len();
        self.state.proposed.retain(|p| p.0 != id);
        if self.state.proposed.len() < before {
            self.notice(notice);
        }
    }

    fn on_error(&mut self, code: &str, message: String, sent: Option<Sent>) {
        let kind = sent.as_ref().map(|s| s.kind);
        let about = sent.and_then(|s| s.about);
        match (kind, about) {
            (Some("approve_suggestion" | "reject_suggestion"), Some(id)) => {
                self.automatic.remove(&id);
                if code == "suggestion_not_found" {
                    self.state.suggestions.retain(|s| s.id != id);
                }
            }
            (Some("suggest_track"), Some(track)) => {
                self.proposals.retain(|p| p.0.id != track);
                if code == "duplicate_suggestion" {
                    return self.notice(Notice::SuggestionSent);
                }
            }
            _ => {}
        }
        // Errori di messaggi mandati da soli: non si disturba nessuno.
        if matches!(
            kind,
            Some("playback_action" | "buffer_ready" | "request_sync" | "ping")
        ) && code != "queue_too_large"
        {
            if code == "sync_rate_limited" && self.later.is_none() {
                self.later = Some(Later::Sync(self.now_ms() + 1100));
            }
            return;
        }
        if self.session.is_some() && code == "session_not_found" {
            // Può essere il server appena riavviato: si riprova prima di arrendersi.
            self.session_refused = true;
            return self.on_lost();
        }
        let requested = self.state.request.take().is_some();
        let nobody = code == "user_not_found" || message == "User not found in room";
        let other_person =
            kind == Some("transfer_host") || kind.is_none() && self.inside() && self.is(Role::Host);
        let gone = matches!(
            code,
            "session_not_found" | "session_expired" | "room_not_found" | "not_in_room"
        ) || message == "You are not in a room"
            || nobody && !other_person;
        if gone {
            self.cleanup();
        }
        let inside = self.inside();
        self.notice(if code == "queue_too_large" {
            Notice::QueueTooLong
        } else {
            Notice::ServerError(message)
        });
        if requested || self.session.is_none() {
            self.disconnect_if_idle();
        } else if !inside {
            self.on_lost();
        }
    }

    fn on_created(&mut self, code: String, user: String, token: String) {
        let now = self.player.now();
        let me = User {
            id: user.clone(),
            name: self.state.options.name.clone(),
            host: true,
            connected: true,
        };
        let room = Room {
            code,
            host: user.clone(),
            users: vec![me],
            track: now.song.as_ref().map(Track::of),
            playing: now.playing,
            position_ms: now.position_ms,
            volume: now.volume,
            queue: now.upcoming().iter().map(Track::of).collect(),
            title: now.title,
            ..Default::default()
        };
        self.host_ready = true;
        self.reset_published(true);
        self.enter(user, room, Role::Host, Some(token));
        self.notice(Notice::Created);
    }

    fn on_host_changed(&mut self, host: String) {
        let mine = self.state.me.as_ref() == Some(&host);
        if mine || self.state.role == Role::Host {
            self.cancel_remote(false);
        }
        self.host_ready = false;
        let Some(room) = &mut self.state.room else {
            return;
        };
        room.users.iter_mut().for_each(|u| u.host = u.id == host);
        room.host = host;
        self.set_role(if mine { Role::Host } else { Role::Guest });
        if mine {
            self.apply_room();
        } else {
            self.automatic.clear();
            self.state.joins.clear();
            self.state.suggestions.clear();
        }
        self.save_session();
        self.notice(if mine {
            Notice::BecameHost
        } else {
            Notice::HostChanged
        });
    }

    fn on_reconnected(&mut self, user: String, room: Room, host: bool) {
        let known = self.state.room.as_ref().map(|r| &r.code);
        let same_host = host
            && self.state.role == Role::Host
            && known == Some(&room.code)
            && self.state.me.as_ref() == Some(&user);
        // Al primo avvio vale quello che si era salvato.
        if !host || known.is_some() && !same_host {
            self.host_ready = false;
        }
        self.cancel_remote(same_host);
        if !host {
            self.automatic.clear();
        }
        self.host_queues.clear();
        let track = room.track.as_ref().map(|t| t.id.clone());
        let (queue, volume) = (room.queue.clone(), room.volume);
        self.enter(
            user,
            room,
            if host { Role::Host } else { Role::Guest },
            None,
        );
        self.notice(Notice::Reconnected);
        if !self.host_ready {
            self.apply_room();
            return self.send_proposals();
        }
        self.reset_published(false);
        let now = self.player.now();
        if now.song.is_some() && now.id() == track.as_deref() {
            self.published.track = track;
            self.published.key = Some(now.key);
            self.published.queue = Some(queue);
            self.published.volume = Some(volume);
        }
        self.publish(&now);
    }

    // ---- Host: racconta la sua musica ----

    fn reset_published(&mut self, queues: bool) {
        self.published = Published::default();
        self.seen = None;
        self.seek_seen = None;
        if queues {
            self.host_queues.clear();
        }
    }

    fn action(&mut self, action: Action) -> bool {
        if !self.inside() {
            return false;
        }
        if action.kind == "sync_queue" && !self.has("origin_tag") {
            self.host_queues.push_back(action.queue.clone());
            if self.host_queues.len() > MAX_TRACKED {
                self.host_queues.pop_front();
            }
        }
        let captured_at = action.captured_at.or_else(|| self.server_time());
        let content = Writer(
            Action {
                captured_at,
                ..action
            }
            .write(),
        );
        self.send("playback_action", content, None)
    }

    /// Manda quello che è cambiato dall'ultima volta.
    fn publish(&mut self, now: &Now) {
        if !self.host_ready || !self.is(Role::Host) || self.loading.is_some() || !self.inside() {
            return;
        }
        let captured_at = self.server_time();
        self.host_sequence += 1;
        let (id, position_ms) = (now.id().map(String::from), now.position_ms);
        let mut queue: Vec<Track> = now.upcoming().iter().map(Track::of).collect();
        queue.truncate(publishable(&queue).len());
        let previous = self
            .published
            .track
            .clone()
            .or_else(|| Some(self.state.room.as_ref()?.track.as_ref()?.id.clone()));
        let track = now.song.as_ref().map(Track::of);
        if let Some(room) = &mut self.state.room {
            room.track.clone_from(&track);
            (room.playing, room.position_ms, room.volume) = (now.playing, position_ms, now.volume);
            room.updated = captured_at.unwrap_or(0);
            room.queue.clone_from(&queue);
            room.title.clone_from(&now.title);
        }
        let base = Action {
            track_id: id.clone(),
            position_ms,
            captured_at,
            host_sequence: self.host_sequence,
            ..Default::default()
        };
        if id.is_none() {
            if previous.is_some()
                && self.action(Action {
                    kind: "pause".into(),
                    track_id: previous,
                    ..base.clone()
                })
            {
                self.published.track = None;
                self.published.key = None;
                self.published.playing = Some(false);
                self.published.bucket = None;
            }
        } else if self.published.track != id || self.published.key != Some(now.key) {
            let change = Action {
                kind: "change_track".into(),
                track,
                queue: queue.clone(),
                title: now.title.clone(),
                replace_queue: true,
                ..base.clone()
            };
            if self.action(Action {
                host_sequence: 0,
                ..change
            }) {
                self.published = Published {
                    track: id.clone(),
                    key: Some(now.key),
                    queue: Some(queue.clone()),
                    title: now.title.clone(),
                    volume: self.published.volume,
                    ..Default::default()
                };
            }
        }
        if self.published.queue.as_ref() != Some(&queue) || self.published.title != now.title {
            let sync = Action {
                kind: "sync_queue".into(),
                track_id: id.clone(),
                queue: queue.clone(),
                title: now.title.clone(),
                ..Default::default()
            };
            if self.action(sync) {
                self.published.queue = Some(queue);
                self.published.title.clone_from(&now.title);
            }
        }
        if self
            .published
            .volume
            .is_none_or(|v| (v - now.volume).abs() > 0.01)
        {
            let volume = Action {
                kind: "set_volume".into(),
                volume: Some(now.volume),
                ..Default::default()
            };
            if self.action(volume) {
                self.published.volume = Some(now.volume);
            }
        }
        if id.is_none() {
            return;
        }
        let bucket = position_ms / 3000;
        if self.published.playing != Some(now.playing) {
            let kind = if now.playing { "play" } else { "pause" };
            if self.action(Action {
                kind: kind.into(),
                ..base
            }) {
                self.published.playing = Some(now.playing);
            }
        } else if now.playing
            && self.published.bucket != Some(bucket)
            && self.action(Action {
                kind: "play".into(),
                ..base
            })
        {
            self.published.bucket = Some(bucket);
        }
    }

    /// Guarda il player: subito se è cambiato qualcosa, sennò ogni tanto.
    fn observe(&mut self) {
        if !self.host_ready || !self.is(Role::Host) || !self.inside() {
            return;
        }
        let (now, time) = (self.player.now(), self.now_ms());
        // Uno spostamento nel brano non cambia lo stato: si riconosce dalla posizione che salta.
        let jumped = self.seek_seen.is_some_and(|(key, position, at)| {
            let expected = position + if now.audible { time - at } else { 0 };
            key == now.key && (now.position_ms - expected).abs() > 700
        });
        self.seek_seen = Some((now.key, now.position_ms, time));
        // Tenere la coda vista impedisce che una nuova abbia lo stesso indirizzo.
        let same = self.seen.as_ref().is_some_and(|s| {
            (s.key, s.playing, s.audible, s.volume)
                == (now.key, now.playing, now.audible, now.volume)
                && Arc::ptr_eq(&s.queue, &now.queue)
        });
        if !same || time >= self.observe_at || jumped {
            self.seen = Some(now.clone());
            self.observe_at = time + 800;
            self.publish(&now);
        }
        if jumped && self.loading.is_none() {
            self.host_sequence += 1;
            let seek = Action {
                kind: "seek".into(),
                track_id: now.id().map(String::from),
                position_ms: now.position_ms,
                host_sequence: self.host_sequence,
                ..Default::default()
            };
            self.action(seek);
        }
    }

    // ---- Ospite: segue la musica della stanza ----

    fn is_old(&self, revision: i64, time: Option<i64>) -> bool {
        let Some(room) = &self.state.room else {
            return false;
        };
        revision > 0 && revision == room.revision && time.is_some_and(|t| t < room.updated)
    }

    fn accept(&mut self, revision: i64) -> bool {
        if revision > 0 && revision < self.revision {
            return false;
        }
        self.revision = self.revision.max(revision);
        true
    }

    /// Il brano della stanza è quello nel player.
    fn has_room_track(&self, now: &Now) -> bool {
        let room = self.state.room.as_ref().and_then(|r| r.track.as_ref());
        now.ready.is_some() && room.is_some_and(|t| now.id() == Some(&t.id))
    }

    fn on_playback(&mut self, action: &Action) {
        if self.is_old(action.revision, action.server_time) || !self.accept(action.revision) {
            return;
        }
        if matches!(
            action.kind.as_str(),
            "queue_add" | "queue_remove" | "queue_clear" | "sync_queue"
        ) {
            return self.on_queue(action);
        }
        let Some(room) = &mut self.state.room else {
            return;
        };
        reduce(room, action);
        let (playing, queue) = (room.playing, room.queue.clone());
        if self.state.role != Role::Guest {
            return;
        }
        let now = self.player.now();
        let settled = self.loading.is_none() && self.has_room_track(&now);
        let (position, time) = (action.position_ms, action.server_time);
        match action.kind.as_str() {
            kind @ ("play" | "pause" | "seek") => {
                let wanted = match kind {
                    "play" => Some(true),
                    "pause" => Some(false),
                    _ => None,
                };
                let track = action
                    .track_id
                    .clone()
                    .or_else(|| now.id().map(String::from));
                if self.update_barrier(track.as_deref(), position, time, wanted) {
                    return;
                }
                if kind == "pause" {
                    self.stop_drift();
                }
                if settled {
                    if kind == "pause" {
                        self.player.seek(position);
                    } else {
                        self.sync_position(position, time, playing);
                    }
                    if let Some(playing) = wanted {
                        self.player.set_playing(playing);
                    }
                }
            }
            "change_track" => {
                let Some(track) = &action.track else { return };
                self.track_revision = action.revision;
                let whole = action.replace_queue || action.revision > 0;
                let loading = self.loading.as_ref().is_some_and(|l| l.track == track.id);
                if loading || now.ready.is_some() && now.id() == Some(&track.id) {
                    if whole {
                        self.apply_queue(&queue);
                    }
                    if self.loading.is_none() {
                        self.restart_same(track, action);
                    }
                    return;
                }
                self.start_remote(
                    track,
                    whole.then(|| action.queue.clone()),
                    position,
                    false,
                    time,
                    true,
                );
            }
            "skip_next" | "skip_prev" if settled => {
                self.cancel_remote(false);
                self.player.skip(action.kind == "skip_next");
            }
            "set_volume" => self.follow_volume(action.volume),
            _ => {}
        }
    }

    fn on_queue(&mut self, action: &Action) {
        let Some(room) = &mut self.state.room else {
            return;
        };
        let previous = room.clone();
        reduce(room, action);
        let host = self.state.role == Role::Host;
        // I server vecchi non dicono chi ha cambiato la coda: si riconosce la nostra.
        let mut echo = false;
        if host
            && action.origin.is_none()
            && action.kind == "sync_queue"
            && let Some(index) = self.host_queues.iter().position(|q| *q == action.queue)
        {
            self.host_queues.drain(..=index);
            echo = true;
        }
        echo |= host && action.origin.is_some() && action.origin == self.state.me;
        if !echo {
            let canonical = match &self.published.queue {
                Some(published) if host && action.revision == 0 && action.kind != "sync_queue" => {
                    let mut before = Room {
                        queue: published.clone(),
                        ..previous
                    };
                    reduce(&mut before, action);
                    before.queue
                }
                _ => self
                    .state
                    .room
                    .as_ref()
                    .map(|r| r.queue.clone())
                    .unwrap_or_default(),
            };
            self.apply_queue(&canonical);
        }
        if host {
            let queue = self.player.now().upcoming().iter().map(Track::of).collect();
            if let Some(room) = &mut self.state.room {
                room.queue = queue;
            }
        }
    }

    fn on_sync(&mut self, new: Room) {
        if self.is_old(new.revision, Some(new.updated)) || !self.accept(new.revision) {
            return;
        }
        let Some(room) = &mut self.state.room else {
            return;
        };
        *room = Room {
            code: room.code.clone(),
            host: room.host.clone(),
            users: std::mem::take(&mut room.users),
            revision: room.revision.max(new.revision),
            ..new
        };
        let room = room.clone();
        let track = room.track.as_ref();
        let loading_id = self.loading.as_ref().map(|l| l.track.clone());
        if self.state.role == Role::Host {
            if self.host_ready || loading_id.is_none() || self.replaced_by_host() {
                return;
            }
            if loading_id.as_ref() == track.map(|t| &t.id) {
                self.apply_queue(&room.queue);
            } else {
                self.cancel_remote(false);
                self.apply_room();
            }
            return;
        }
        let Some(track) = track else {
            self.state.failed = None;
            self.cancel_remote(false);
            self.player.set_playing(false);
            self.apply_queue(&room.queue);
            return self.follow_volume(Some(room.volume));
        };
        if self.has_room_track(&self.player.now()) || loading_id.as_ref() == Some(&track.id) {
            self.apply_queue(&room.queue);
            self.follow_or_wait(track, &room);
        } else {
            self.start_remote(
                track,
                Some(room.queue.clone()),
                room.position_ms,
                room.playing,
                Some(room.updated),
                false,
            );
        }
        self.follow_volume(Some(room.volume));
    }

    /// Il brano c'è già: si allinea, o aggiorna quello che si farà quando è pronto.
    fn follow_or_wait(&mut self, track: &Track, room: &Room) {
        let updated = self.update_barrier(
            Some(&track.id),
            room.position_ms,
            Some(room.updated),
            Some(room.playing),
        );
        if !updated && self.loading.is_none() {
            self.sync_position(room.position_ms, Some(room.updated), room.playing);
            self.player.set_playing(room.playing);
        }
    }

    /// Porta il player allo stato della stanza, da ospite o da nuovo host.
    fn apply_room(&mut self) {
        let Some(room) = self.state.room.clone() else {
            return;
        };
        let adopting = self.state.role == Role::Host;
        let now = self.player.now();
        if adopting {
            self.reset_published(true);
            self.state.failed = None;
            if self.replaced_by_host() {
                self.later = Some(Later::HostPlays { after_pause: false });
                return;
            }
            self.handoff = Some(now.choice);
        }
        let loaded = self.has_room_track(&now) && (!adopting || now.ready == Some(true));
        match &room.track {
            Some(track) if loaded || self.loading.as_ref().is_some_and(|l| l.track == track.id) => {
                self.apply_queue(&room.queue);
                self.follow_or_wait(track, &room);
            }
            Some(track) => {
                self.start_remote(
                    track,
                    Some(room.queue.clone()),
                    room.position_ms,
                    room.playing,
                    Some(room.updated),
                    false,
                );
            }
            None => {
                if !adopting {
                    self.apply_queue(&room.queue);
                }
                self.player.set_playing(false);
            }
        }
        self.follow_volume(Some(room.volume));
        if adopting && loaded {
            self.take_over();
        }
        if adopting && room.track.is_none() {
            self.later = Some(Later::HostPlays { after_pause: true });
        }
    }

    /// Il nuovo host ha scelto altro mentre si caricava il brano della stanza.
    fn replaced_by_host(&self) -> bool {
        self.handoff
            .is_some_and(|choice| self.player.now().choice != choice)
    }

    fn take_over(&mut self) {
        if !self.is(Role::Host) || !self.inside() || self.host_ready {
            return;
        }
        let now = self.player.now();
        self.published.track = self
            .state
            .room
            .as_ref()
            .and_then(|r| r.track.as_ref())
            .map(|t| t.id.clone());
        self.published.key = Some(now.key);
        self.state.failed = None;
        self.host_ready = true;
        self.handoff = None;
        self.save_session();
        self.publish(&now);
    }

    fn start_remote(
        &mut self,
        track: &Track,
        queue: Option<Vec<Track>>,
        position_ms: i64,
        playing: bool,
        at: Option<i64>,
        barrier: bool,
    ) {
        self.later = None;
        self.stop_drift();
        self.generation += 1;
        self.barrier = None;
        self.waiting_queue = None;
        self.state.failed = None;
        if self.failures.0 != track.id {
            self.failures = (track.id.clone(), 0);
        }
        // La coda della stanza può essere già cambiata di nuovo.
        let latest = self
            .state
            .room
            .as_ref()
            .filter(|r| r.track.as_ref().is_some_and(|t| t.id == track.id));
        let queue = queue.map(|q| latest.map_or(q, |r| r.queue.clone()));
        let title = self.state.room.as_ref().and_then(|r| r.title.clone());
        let now = self.player.now();
        self.handoff = (self.state.role == Role::Host).then_some(now.choice);
        let known = now
            .queue
            .entries()
            .iter()
            .find(|e| e.song.id == track.id)
            .map(|e| e.song.clone());
        let mut songs = vec![track.merge(known)];
        songs.extend(queue.iter().flatten().map(Track::song));
        if !self.player.load(songs, title, self.handoff) {
            self.later = Some(Later::HostPlays { after_pause: false });
            return;
        }
        let limit = self.now_ms() + READY_LIMIT;
        self.loading = Some(Loading {
            track: track.id.clone(),
            queue,
            barrier,
            position_ms,
            at,
            playing,
            limit,
        });
        self.check_loading();
    }

    fn check_loading(&mut self) {
        let Some(loading) = &self.loading else { return };
        let now = self.player.now();
        if self.replaced_by_host() {
            self.loading = None;
            self.later = Some(Later::HostPlays { after_pause: false });
            return;
        }
        let here = now.id() == Some(&loading.track);
        if here && now.ready.is_none() || self.now_ms() >= loading.limit {
            return self.on_song_failed();
        }
        if !here || now.ready != Some(true) {
            return;
        }
        let Some(loading) = self.loading.take() else {
            return;
        };
        let latest = self
            .state
            .room
            .as_ref()
            .filter(|r| r.track.as_ref().is_some_and(|t| t.id == loading.track));
        let (position_ms, at, playing) = latest
            .map_or((loading.position_ms, loading.at, loading.playing), |r| {
                (r.position_ms, Some(r.updated), r.playing)
            });
        if loading.barrier {
            let track = loading.track;
            self.barrier = Some(Barrier {
                track: track.clone(),
                position_ms,
                at,
                playing,
                ready: true,
                limit: 0,
            });
            self.player.seek(self.position_at(position_ms, at, playing));
            self.send_ready(&track);
            self.apply_waiting_queue();
        } else {
            self.apply_waiting_queue();
            self.sync_position(position_ms, at, playing);
            self.player.set_playing(playing);
            self.take_over();
        }
    }

    fn send_ready(&mut self, track: &str) {
        let content = Writer::default()
            .string(1, track)
            .long(2, self.track_revision);
        self.send("buffer_ready", content, None);
        self.later = Some(Later::Barrier(self.now_ms() + BARRIER_LIMIT));
    }

    /// Chi guida ha fatto ricominciare il brano che c'è già.
    fn restart_same(&mut self, track: &Track, action: &Action) {
        let room = self
            .state
            .room
            .as_ref()
            .filter(|r| r.track.as_ref().is_some_and(|t| t.id == track.id));
        let (position_ms, at, playing) = room
            .map_or((action.position_ms, action.server_time, false), |r| {
                (r.position_ms, Some(r.updated), r.playing)
            });
        if let Some(barrier) = self.barrier.as_mut().filter(|b| b.track == track.id) {
            (barrier.position_ms, barrier.at, barrier.playing) = (position_ms, at, playing);
            if barrier.ready {
                self.send_ready(&track.id);
            }
            return;
        }
        self.later = None;
        let limit = self.now_ms() + READY_LIMIT;
        self.barrier = Some(Barrier {
            track: track.id.clone(),
            position_ms,
            at,
            playing,
            ready: false,
            limit,
        });
        self.check_same();
    }

    fn check_same(&mut self) {
        let Some(barrier) = self.barrier.as_ref().filter(|b| !b.ready) else {
            return;
        };
        let now = self.player.now();
        if now.ready.is_none() || self.now_ms() >= barrier.limit {
            return self.on_song_failed();
        }
        if now.id() != Some(&barrier.track) || now.ready != Some(true) {
            return;
        }
        let (track, target) = (
            barrier.track.clone(),
            self.position_at(barrier.position_ms, barrier.at, barrier.playing),
        );
        self.stop_drift();
        self.player.seek(target);
        self.player.set_playing(false);
        if let Some(barrier) = &mut self.barrier {
            barrier.ready = true;
        }
        self.send_ready(&track);
    }

    fn update_barrier(
        &mut self,
        track: Option<&str>,
        position_ms: i64,
        at: Option<i64>,
        playing: Option<bool>,
    ) -> bool {
        let Some(barrier) = self
            .barrier
            .as_mut()
            .filter(|b| Some(b.track.as_str()) == track)
        else {
            return false;
        };
        barrier.position_ms = position_ms;
        barrier.at = at.or(barrier.at);
        barrier.playing = playing.unwrap_or(barrier.playing);
        true
    }

    /// Sono tutti pronti.
    fn complete_barrier(&mut self, track: &str) {
        let Some(barrier) = self.barrier.take_if(|b| b.track == track && b.ready) else {
            return;
        };
        self.later = None;
        if barrier.playing {
            self.sync_position(barrier.position_ms, barrier.at, true);
        } else {
            self.stop_drift();
            self.player
                .seek(self.position_at(barrier.position_ms, barrier.at, false));
        }
        self.player.set_playing(barrier.playing);
    }

    fn on_song_failed(&mut self) {
        self.loading = None;
        self.barrier = None;
        self.waiting_queue = None;
        self.player.set_playing(false);
        self.state.failed = self.state.room.as_ref().and_then(|r| r.track.clone());
        self.later = if self.state.role == Role::Host {
            Some(Later::HostPlays { after_pause: true })
        } else {
            self.failures.1 += 1;
            (self.failures.1 <= SONG_ATTEMPTS).then(|| Later::Sync(self.now_ms() + 1000))
        };
        self.notice(Notice::SongFailed);
    }

    fn cancel_remote(&mut self, keep_handoff: bool) {
        self.stop_drift();
        self.generation += 1;
        self.loading = None;
        self.barrier = None;
        self.waiting_queue = None;
        self.later = None;
        if !keep_handoff {
            self.handoff = None;
        }
    }

    fn apply_queue(&mut self, canonical: &[Track]) {
        let (now, guest) = (self.player.now(), self.state.role == Role::Guest);
        let room = self.state.room.as_ref();
        let (idle, title) = (
            room.is_some_and(|r| r.track.is_none()),
            room.and_then(|r| r.title.clone()),
        );
        if guest && canonical.is_empty() && self.loading.is_none() && idle {
            self.player.set_upcoming(Vec::new());
            return self.player.set_title(title);
        }
        if self.loading.is_some() || guest && !self.has_room_track(&now) {
            let same = self
                .loading
                .as_ref()
                .is_some_and(|l| l.queue.as_deref() == Some(canonical));
            self.waiting_queue = (!same).then(|| canonical.to_vec());
            return;
        }
        let local = now.upcoming();
        let local_tracks: Vec<Track> = local.iter().map(Track::of).collect();
        let target = match &self.published.queue {
            Some(published) if !guest && *published != local_tracks => {
                reconcile(published, &local_tracks, canonical)
            }
            _ => canonical.to_vec(),
        };
        let mut left = local.clone();
        let merged: Vec<Song> = target
            .iter()
            .map(|t| {
                t.merge(
                    left.iter()
                        .position(|s| s.id == t.id)
                        .map(|i| left.remove(i)),
                )
            })
            .collect();
        if merged != local {
            self.player.set_upcoming(merged);
        }
        if !self.host_ready {
            self.player.set_title(title);
        }
        if !guest {
            self.published.queue = Some(canonical.to_vec());
        }
    }

    fn apply_waiting_queue(&mut self) {
        if let Some(queue) = self.waiting_queue.take() {
            self.apply_queue(&queue);
        }
    }

    fn follow_volume(&self, volume: Option<f32>) {
        // Chi ha tolto l'audio non se lo ritrova acceso.
        let follow = self.state.options.follow_volume
            && self.is(Role::Guest)
            && self.player.now().volume > 0.01;
        if let Some(volume) = volume.filter(|_| follow) {
            self.player.set_volume(volume.clamp(0.0, 1.0));
        }
    }

    // ---- Allineamento ----

    fn position_at(&self, position: i64, at: Option<i64>, playing: bool) -> i64 {
        self.clock.position(
            position,
            at,
            playing,
            self.player.now().duration_ms,
            self.now_ms(),
        )
    }

    fn sync_position(&mut self, position: i64, at: Option<i64>, playing: bool) {
        let target = self.position_at(position, at, playing);
        let clock = at.is_some() && self.server_time().is_some();
        match correction(self.player.now().position_ms, target, playing, clock) {
            Correction::None => self.stop_drift(),
            Correction::Seek(ms) => {
                self.stop_drift();
                self.player.seek(ms);
            }
            Correction::Speed(speed, time) => {
                self.player.set_speed(speed);
                self.drift = Some((position, at.unwrap_or(0), speed, self.now_ms() + time));
            }
        }
    }

    fn stop_drift(&mut self) {
        if self.drift.take().is_some() {
            self.player.set_speed(1.0);
        }
    }

    fn check_drift(&mut self) {
        let Some((position, at, speed, limit)) = self.drift else {
            return;
        };
        let left = self.position_at(position, Some(at), true) - self.player.now().position_ms;
        if self.now_ms() >= limit || left.abs() < 50 || (left > 0) != (speed > 1.0) {
            self.stop_drift();
        }
    }

    fn ping(&mut self) {
        let time = self.now_ms();
        self.ping_number += 1;
        let mut content = Writer::default().long(1, time).long(2, self.ping_number);
        let mut ping = Ping {
            sent: time,
            position: None,
            at: 0,
            generation: self.generation,
        };
        if self.is(Role::Guest) {
            let now = self.player.now();
            let playing = self.state.room.as_ref().is_some_and(|r| r.playing);
            let settled = self.loading.is_none() && self.barrier.is_none() && self.drift.is_none();
            let server = self.server_time().filter(|_| {
                playing && settled && self.has_room_track(&now) && self.has("drift_report")
            });
            if let Some(at) = server {
                (ping.position, ping.at) = (Some(now.position_ms), at);
                content = content
                    .bool(3, true)
                    .string(4, now.id().unwrap_or_default());
                content = content.long(5, now.position_ms).long(6, at);
            }
            if self.has("desync_canary") {
                let queue: Vec<Track> = now.upcoming().iter().map(Track::of).collect();
                content = content.bool(7, true).long(8, room_hash(now.id(), &queue));
            }
        }
        self.pings.insert(self.ping_number, ping);
        if self.pings.len() > MAX_TRACKED {
            self.pings.pop_first();
        }
        self.send("ping", content, None);
        self.ping_at = time + if self.clock.samples < 5 { 2000 } else { 15_000 };
    }

    fn on_pong(
        &mut self,
        sent: i64,
        received: i64,
        replied: i64,
        sequence: i64,
        drift: Option<i64>,
    ) {
        if (sent, received, replied, sequence) == (0, 0, 0, 0) {
            // I server vecchi rispondono senza dire niente.
            return self.pings.clear();
        }
        let known = self.pings.get(&sequence).is_some_and(|p| p.sent == sent);
        if sequence <= self.last_pong || !known {
            return;
        }
        self.last_pong = sequence;
        let ping = self.pings.remove(&sequence);
        self.pings.retain(|s, _| *s > sequence);
        if !self.clock.sample(sent, received, replied, self.now_ms()) {
            return;
        }
        if let (Some(drift), Some(ping)) = (drift, ping) {
            self.correct_drift(&ping, drift);
        }
        if self.clock.samples == 1 {
            self.request_sync();
        }
    }

    /// Il server ha confrontato la nostra posizione con quella di chi guida.
    fn correct_drift(&mut self, ping: &Ping, drift: i64) {
        let Some(position) = ping.position else {
            return;
        };
        let fresh = self
            .state
            .room
            .as_ref()
            .is_some_and(|r| r.playing && ping.at >= r.updated);
        let settled =
            self.loading.is_none() && self.barrier.is_none() && ping.generation == self.generation;
        if self.is(Role::Guest) && fresh && settled && self.has_room_track(&self.player.now()) {
            self.sync_position(position - drift, Some(ping.at), true);
        }
    }

    // ---- Tempo che passa ----

    pub fn tick(&mut self) {
        let time = self.now_ms();
        while let Ok(asked) = self.asked.1.try_recv() {
            self.events.send(Event::Asked(asked)).ok();
        }
        if self.state.request.is_some() && time >= self.request_limit {
            self.state.request = None;
            self.disconnect();
            self.state.connection = Connection::Failed;
            self.notice(Notice::ConnectionFailed);
        }
        if self.reconnect_at.is_some_and(|at| time >= at) {
            self.connect();
        }
        if let Some(link) = &self.link {
            let silent = !link.ready && time - link.opened > CAPABILITIES_LIMIT;
            if silent
                || self
                    .pings
                    .values()
                    .next()
                    .is_some_and(|p| time - p.sent >= PONG_LIMIT)
            {
                self.on_lost();
            } else if link.ready && time >= self.ping_at {
                self.ping();
            }
        }
        if self.state.room.is_none() {
            return;
        }
        self.check_loading();
        self.check_same();
        self.check_drift();
        match self.later {
            Some(Later::HostPlays { after_pause }) => {
                let audible = self.player.now().audible;
                if after_pause && !audible {
                    self.later = Some(Later::HostPlays { after_pause: false });
                } else if !after_pause && audible {
                    self.later = None;
                    self.take_over();
                }
            }
            Some(Later::Sync(at)) if time >= at => {
                self.later = None;
                self.request_sync();
            }
            Some(Later::Barrier(at)) if time >= at => {
                self.later = None;
                self.barrier = None;
                self.request_sync();
            }
            _ => {}
        }
        self.recover_song();
        self.observe();
    }

    /// Un ospite a cui il brano si è rotto mentre suonava.
    fn recover_song(&mut self) {
        let idle = self.loading.is_none() && self.later.is_none() && self.state.failed.is_none();
        if !self.is(Role::Guest) || !self.inside() || !idle {
            return;
        }
        let now = self.player.now();
        let room = self
            .state
            .room
            .as_ref()
            .and_then(|r| r.track.as_ref())
            .map(|t| t.id.clone());
        if now.ready.is_none() && now.id().is_some() && now.id() == room.as_deref() {
            if self.failures.0 != room.clone().unwrap_or_default() {
                self.failures = (room.unwrap_or_default(), 0);
            }
            if self.failures.1 < SONG_ATTEMPTS {
                self.failures.1 += 1;
                self.reload_room_track();
            } else {
                self.on_song_failed();
            }
        }
    }
}

fn random(limit: i64) -> i64 {
    use std::hash::{BuildHasher, RandomState};
    let number = RandomState::new().hash_one(0) >> 1;
    number as i64 % limit.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Capabilities;
    use crate::wire::Fields;
    use std::cell::RefCell;
    use std::sync::MutexGuard;
    use std::sync::atomic::{AtomicI64, Ordering::Relaxed};

    #[derive(Default)]
    struct Deck {
        queue: Queue,
        now: Now,
        speed: f64,
        guest: Option<bool>,
        /// Codici che non si caricano.
        broken: Vec<String>,
        seeks: Vec<i64>,
    }

    /// Un player finto: il tempo lo fa andare avanti la prova.
    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<Deck>>);

    impl Fake {
        fn deck(&self) -> MutexGuard<'_, Deck> {
            self.0.lock().unwrap()
        }

        fn refresh(deck: &mut Deck) {
            let entry = deck.queue.current().cloned();
            deck.now.key = entry.as_ref().map_or(0, |e| e.key);
            deck.now.song = entry.map(|e| e.song);
            deck.now.queue = Arc::new(deck.queue.clone());
        }

        /// Chi ascolta sceglie una coda.
        fn choose(&self, ids: &str) {
            let mut deck = self.deck();
            deck.queue.set(songs(ids), 0);
            deck.now.choice += 1;
            (
                deck.now.ready,
                deck.now.playing,
                deck.now.audible,
                deck.now.position_ms,
            ) = (Some(true), true, true, 0);
            Self::refresh(&mut deck);
        }

        fn ids(&self) -> String {
            self.deck()
                .queue
                .entries()
                .iter()
                .map(|e| e.song.id.as_str())
                .collect()
        }
    }

    impl Playback for Fake {
        fn now(&self) -> Now {
            self.deck().now.clone()
        }
        fn enter(&self, guest: Option<Sender<Asked>>) {
            self.deck().guest = Some(guest.is_some());
        }
        fn leave(&self) {
            self.deck().guest = None;
        }
        fn load(&self, songs: Vec<Song>, title: Option<String>, choice: Option<u64>) -> bool {
            let mut deck = self.deck();
            if choice.is_some_and(|c| c != deck.now.choice) {
                return false;
            }
            deck.queue.set(songs, 0);
            Self::refresh(&mut deck);
            let broken = deck
                .broken
                .iter()
                .any(|b| Some(b.as_str()) == deck.now.id());
            deck.now.title = title;
            deck.now.ready = if broken { None } else { Some(false) };
            (deck.now.playing, deck.now.audible, deck.now.position_ms) = (false, false, 0);
            true
        }
        fn set_upcoming(&self, songs: Vec<Song>) {
            let mut deck = self.deck();
            deck.queue.set_upcoming(songs);
            Self::refresh(&mut deck);
        }
        fn set_title(&self, title: Option<String>) {
            self.deck().now.title = title;
        }
        fn set_playing(&self, playing: bool) {
            let mut deck = self.deck();
            (deck.now.playing, deck.now.audible) = (playing, playing);
        }
        fn seek(&self, ms: i64) {
            let mut deck = self.deck();
            deck.now.position_ms = ms;
            deck.seeks.push(ms);
        }
        fn skip(&self, forward: bool) {
            let mut deck = self.deck();
            let index = deck.queue.current_index().unwrap_or(0);
            deck.queue.go_to(if forward {
                index + 1
            } else {
                index.saturating_sub(1)
            });
            Self::refresh(&mut deck);
        }
        fn set_speed(&self, speed: f64) {
            self.deck().speed = speed;
        }
        fn set_volume(&self, volume: f32) {
            self.deck().now.volume = volume;
        }
    }

    fn songs(ids: &str) -> Vec<Song> {
        ids.chars()
            .map(|c| Song {
                id: c.into(),
                title: c.into(),
                duration: Some(200),
                ..Default::default()
            })
            .collect()
    }

    fn tracks(ids: &str) -> Vec<Track> {
        songs(ids).iter().map(Track::of).collect()
    }

    thread_local!(static OPENED: RefCell<Vec<Socket>> = const { RefCell::new(Vec::new()) });

    struct Scene {
        core: Core,
        player: Fake,
        time: Arc<AtomicI64>,
        events: Receiver<Event>,
    }

    /// Il server finto è avanti di un milione di millisecondi.
    const AHEAD: i64 = 1_000_000;

    fn scene_with(data: Data, options: Options) -> Scene {
        OPENED.with_borrow_mut(Vec::clear);
        let (time, player) = (Arc::new(AtomicI64::new(1000)), Fake::default());
        player.deck().now.volume = 1.0;
        let (events, receiver) = channel();
        let clock = time.clone();
        data.put(STORE, "opzioni", &options).unwrap();
        let mut core = Core::new(
            Box::new(player.clone()),
            data,
            channel().0,
            events,
            Box::new(move || clock.load(Relaxed)),
        );
        core.open = |s| OPENED.with_borrow_mut(|o| o.push(s));
        Scene {
            core,
            player,
            time,
            events: receiver,
        }
    }

    fn scene() -> Scene {
        scene_with(
            Data::in_memory().unwrap(),
            Options {
                name: "Io".into(),
                ..Default::default()
            },
        )
    }

    fn all_features() -> Vec<String> {
        FEATURES.iter().map(|f| f.to_string()).collect()
    }

    impl Scene {
        fn get(&mut self, message: Message) {
            self.core.on_message(message, 0);
            self.core.tick();
        }

        fn capabilities(&mut self, features: Vec<String>) {
            self.get(Message::Capabilities(Capabilities {
                protobuf: true,
                compression: false,
                features,
            }));
        }

        /// Entra in una stanza come ospite.
        fn join(&mut self, room: Room) {
            self.core.request(Request::Join {
                code: "ABCD1234".into(),
                sent: false,
            });
            self.capabilities(all_features());
            self.get(Message::Joined {
                user: "io".into(),
                token: "t".into(),
                room,
            });
            self.sync_clock();
        }

        fn create(&mut self) {
            self.core.request(Request::Create);
            self.capabilities(all_features());
            self.get(Message::Created {
                code: "ABCD1234".into(),
                user: "io".into(),
                token: "t".into(),
            });
        }

        fn sync_clock(&mut self) {
            let time = self.time.load(Relaxed);
            let sequence = self.core.ping_number;
            let message = Message::Pong {
                sent: time,
                received: time + AHEAD,
                replied: time + AHEAD,
                sequence,
                drift: None,
            };
            self.get(message);
            assert_eq!(self.core.server_time(), Some(time + AHEAD));
        }

        /// Passa del tempo, e la musica va avanti.
        fn pass(&mut self, ms: i64) {
            for _ in 0..ms / 50 {
                self.time.fetch_add(50, Relaxed);
                let mut deck = self.player.deck();
                if deck.now.audible {
                    deck.now.position_ms += 50;
                }
                drop(deck);
                self.core.tick();
            }
        }

        /// Il player ha finito di caricare.
        fn loaded(&mut self) {
            self.player.deck().now.ready = Some(true);
            self.core.tick();
        }

        /// I messaggi mandati al server, come `tipo` o `tipo:azione`.
        fn sent(&self) -> Vec<String> {
            OPENED.with_borrow(|o| {
                let bytes = o.last().unwrap().outgoing.try_iter();
                let name = |bytes: Vec<u8>| {
                    let f = Fields::read(&bytes).unwrap();
                    let kind = f.string(1).unwrap();
                    if kind != "playback_action" {
                        return kind;
                    }
                    format!(
                        "{}@{}",
                        Fields::read(f.bytes(2).unwrap())
                            .unwrap()
                            .string(1)
                            .unwrap(),
                        { Fields::read(f.bytes(2).unwrap()).unwrap().long(3).unwrap() }
                    )
                };
                bytes.map(name).filter(|n| n != "ping").collect()
            })
        }

        fn notices(&self) -> Vec<Notice> {
            let notice = |e| {
                if let Event::Notice(n) = e {
                    Some(n)
                } else {
                    None
                }
            };
            self.events.try_iter().filter_map(notice).collect()
        }

        fn server_now(&self) -> i64 {
            self.time.load(Relaxed) + AHEAD
        }
    }

    fn room(track: &str, queue: &str, playing: bool, position_ms: i64, updated: i64) -> Room {
        let user = |id: &str, host| User {
            id: id.into(),
            name: id.to_uppercase(),
            host,
            connected: true,
        };
        Room {
            code: "ABCD1234".into(),
            host: "capo".into(),
            users: vec![user("capo", true), user("io", false)],
            track: tracks(track).pop(),
            queue: tracks(queue),
            playing,
            position_ms,
            updated,
            volume: 0.5,
            revision: 1,
            title: Some("Festa".into()),
        }
    }

    fn action(kind: &str, position_ms: i64, server_time: i64, revision: i64) -> Action {
        Action {
            kind: kind.into(),
            position_ms,
            server_time: Some(server_time),
            revision,
            ..Default::default()
        }
    }

    #[test]
    fn un_ospite_segue_la_stanza() {
        let mut s = scene();
        s.join(room("a", "bc", true, 10_000, 1000 + AHEAD));
        assert_eq!(s.player.deck().guest, Some(true));
        assert_eq!(
            (s.player.ids().as_str(), s.player.now().volume),
            ("abc", 0.5)
        );
        s.pass(500);
        s.loaded();
        // Mentre si caricava la stanza è andata avanti.
        assert_eq!(
            (s.player.now().position_ms, s.player.now().playing),
            (10_500, true)
        );
        assert_eq!(s.player.now().title.as_deref(), Some("Festa"));
        assert_eq!(s.notices(), [Notice::Joined]);
        assert_eq!(
            s.sent(),
            ["client_capabilities", "join_room", "request_sync"]
        );

        // Uno scarto piccolo si recupera cambiando velocità, senza saltare.
        let seeks = s.player.deck().seeks.len();
        s.get(Message::Playback(Action {
            track_id: Some("a".into()),
            ..action("play", 10_800, s.server_now(), 2)
        }));
        assert!(s.player.deck().speed > 1.0 && s.player.deck().seeks.len() == seeks);
        s.pass(25_000);
        assert_eq!(s.player.deck().speed, 1.0);
        s.get(Message::Playback(action(
            "pause",
            40_000,
            s.server_now(),
            3,
        )));
        assert_eq!(
            (s.player.now().position_ms, s.player.now().playing),
            (40_000, false)
        );
        // Un comando vecchio arrivato tardi non conta.
        s.get(Message::Playback(action("play", 1, s.server_now(), 2)));
        assert!(!s.player.now().playing);

        // Nuovo brano: si aspetta che siano pronti tutti.
        let at = s.server_now();
        let change = Action {
            track: tracks("b").pop(),
            queue: tracks("cd"),
            replace_queue: true,
            ..action("change_track", 0, at, 4)
        };
        s.get(Message::Playback(change));
        assert_eq!(s.player.ids(), "bcd");
        s.get(Message::Playback(Action {
            track_id: Some("b".into()),
            ..action("play", 0, at, 5)
        }));
        s.loaded();
        assert_eq!(s.sent().last().unwrap(), "buffer_ready");
        assert!(!s.player.now().playing);
        s.pass(1000);
        s.get(Message::BufferComplete("b".into()));
        assert_eq!(
            (s.player.now().position_ms, s.player.now().playing),
            (1000, true)
        );

        s.core.leave();
        assert_eq!(
            (s.player.deck().guest, s.core.state.connection),
            (None, Connection::Off)
        );
        assert!(
            s.core
                .data
                .get::<Session>(STORE, "stanza")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn un_brano_che_non_va() {
        let mut s = scene();
        s.player.deck().broken.push("a".into());
        s.join(room("a", "", true, 0, 1000 + AHEAD));
        for _ in 0..6 {
            s.pass(1100);
            let (now, revision) = (s.server_now(), s.core.revision + 1);
            s.get(Message::Sync(Room {
                revision,
                ..room("a", "", true, 0, now)
            }));
        }
        assert_eq!(
            s.sent().iter().filter(|m| *m == "request_sync").count(),
            1 + SONG_ATTEMPTS as usize
        );
        assert_eq!(s.core.state.failed.as_ref().unwrap().id, "a");
        s.player.deck().broken.clear();
        s.core.retry_song();
        s.loaded();
        assert!(s.player.now().playing && s.core.state.failed.is_none());
    }

    #[test]
    fn chi_guida_racconta_la_musica() {
        let mut s = scene();
        s.player.choose("abc");
        s.create();
        assert_eq!(s.player.deck().guest, Some(false));
        let first = s.sent();
        assert_eq!(
            first,
            [
                "client_capabilities",
                "create_room",
                "change_track@0",
                "set_volume@0",
                "play@0"
            ]
        );
        s.pass(4000);
        assert_eq!(s.sent(), ["play@800", "play@3200"]);
        s.player.seek(90_000);
        s.pass(50);
        assert_eq!(s.sent(), ["play@90050", "seek@90050"]);
        s.player.set_playing(false);
        s.pass(50);
        assert_eq!(s.sent(), ["pause@90050"]);
        s.pass(5000);
        assert!(s.sent().is_empty());
        // Un ospite ha aggiunto un brano: si unisce a quello che si è fatto qui.
        s.player.set_upcoming(songs("bcx"));
        let add = Action {
            queue: tracks("bcz"),
            origin: Some("altro".into()),
            revision: 7,
            ..action("sync_queue", 0, 0, 7)
        };
        s.get(Message::Playback(add));
        assert_eq!(s.player.ids(), "abcxz");
        assert_eq!(s.sent(), ["sync_queue@0"]);
    }

    #[test]
    fn richieste_e_proposte() {
        let options = Options {
            name: "Io".into(),
            blocked: vec!["Tizio".into()],
            ..Default::default()
        };
        let mut s = scene_with(Data::in_memory().unwrap(), options);
        s.player.choose("a");
        s.create();
        s.sent();
        s.get(Message::JoinRequest {
            user: "1".into(),
            name: "tizio".into(),
        });
        s.get(Message::JoinRequest {
            user: "2".into(),
            name: "Caio".into(),
        });
        assert_eq!(s.core.state.joins, [("2".into(), "Caio".into())]);
        s.core.answer_join("2", true, None);
        assert!(s.core.state.joins.is_empty());
        assert_eq!(s.sent(), ["reject_join", "approve_join"]);

        let suggestion = |id: &str| Message::Suggestion {
            id: id.into(),
            name: "Caio".into(),
            track: tracks("z").pop().unwrap(),
        };
        s.get(suggestion("p"));
        s.core.answer_suggestion("p", true);
        // Sparisce quando il server conferma.
        assert_eq!(s.core.state.suggestions.len(), 1);
        s.core.on_message(Message::Ack, s.core.sent_number);
        assert!(s.core.state.suggestions.is_empty());
        s.core.set_options(Options {
            accept_suggestions: true,
            ..s.core.state.options.clone()
        });
        s.notices();
        s.get(suggestion("q"));
        s.core.on_message(
            Message::Error {
                code: "queue_full".into(),
                message: "no".into(),
            },
            s.core.sent_number,
        );
        assert_eq!(s.core.state.suggestions.len(), 1);
        s.get(suggestion("r"));
        s.core.on_message(Message::Ack, s.core.sent_number);
        assert!(
            matches!(&s.notices()[..], [Notice::ServerError(_), Notice::SuggestionAdded(a)] if a.id == "r")
        );
    }

    #[test]
    fn un_ospite_propone_una_volta_sola() {
        let mut s = scene();
        s.join(room("a", "", false, 0, 0));
        s.loaded();
        s.sent();
        s.core.suggest(&songs("zz"));
        s.core.suggest(&songs("z"));
        assert_eq!(s.sent(), ["suggest_track"]);
        // Cade la linea prima della risposta: si rimanda.
        s.core.on(Msg::Lost(1));
        assert_eq!(s.core.state.connection, Connection::Reconnecting(1));
        s.pass(1300);
        s.capabilities(all_features());
        s.get(Message::Reconnected {
            user: "io".into(),
            room: room("a", "", false, 0, 0),
            host: false,
        });
        assert_eq!(
            s.sent(),
            ["client_capabilities", "reconnect", "suggest_track"]
        );
        let track = tracks("z").pop().unwrap();
        s.get(Message::SuggestionSubmitted("p".into(), track));
        assert_eq!(s.core.state.proposed.len(), 1);
        s.get(Message::SuggestionApproved("p".into()));
        assert_eq!(
            s.notices(),
            [
                Notice::Joined,
                Notice::Reconnected,
                Notice::SuggestionSent,
                Notice::SuggestionApproved
            ]
        );
    }

    #[test]
    fn da_ospite_a_host() {
        let mut s = scene();
        s.join(room("a", "b", true, 0, 1000 + AHEAD));
        s.loaded();
        s.sent();
        s.get(Message::HostChanged("io".into()));
        assert!(s.core.host_ready && s.core.state.role == Role::Host);
        assert_eq!(s.player.deck().guest, Some(false));
        s.player.choose("xy");
        s.pass(50);
        assert!(s.sent().iter().any(|m| m.starts_with("change_track")));
        s.get(Message::HostChanged("capo".into()));
        assert!(!s.core.host_ready && s.core.state.role == Role::Guest);

        // Se il brano della stanza non va, comanda da quando mette altro.
        let mut s = scene();
        s.player.deck().broken.push("a".into());
        s.join(room("a", "b", true, 0, 1000 + AHEAD));
        s.get(Message::HostChanged("io".into()));
        s.pass(500);
        s.sent();
        assert!(!s.core.host_ready);
        s.player.choose("x");
        s.pass(100);
        assert!(s.core.host_ready);
        assert!(s.sent().iter().any(|m| m.starts_with("change_track")));
    }

    #[test]
    fn collegamento_perso_e_ritrovato() {
        let data = Data::in_memory().unwrap();
        let options = Options {
            name: "Io".into(),
            ..Default::default()
        };
        let mut s = scene_with(data.clone(), options.clone());
        s.player.choose("ab");
        s.create();
        // Il server tace: dopo un po' si richiama.
        s.pass(46_000);
        assert!(matches!(
            s.core.state.connection,
            Connection::Reconnecting(1)
        ));
        s.get(Message::Ack);
        s.pass(1300);
        s.capabilities(Vec::new());
        s.sent();
        let host = Room {
            host: "io".into(),
            ..room("a", "b", true, 0, 0)
        };
        s.get(Message::Reconnected {
            user: "io".into(),
            room: host,
            host: true,
        });
        // Il brano è lo stesso: non ricomincia per gli altri.
        assert!(!s.sent().iter().any(|m| m.starts_with("change_track")));

        // Alla riapertura dell'app ci rientra da solo.
        let mut s = scene_with(data.clone(), options);
        assert!(s.core.host_ready);
        s.core.connect();
        s.core.on_message(Message::Restarting(2000), 0);
        s.capabilities(all_features());
        assert_eq!(s.sent(), ["client_capabilities", "reconnect"]);
        let refused = Message::Error {
            code: "session_not_found".into(),
            message: String::new(),
        };
        for _ in 0..MAX_ATTEMPTS {
            s.get(refused.clone());
            s.pass(75_000);
            s.capabilities(all_features());
        }
        s.get(refused);
        assert_eq!(s.core.state.connection, Connection::Failed);
        assert!(data.get::<Session>(STORE, "stanza").unwrap().is_none());
    }

    #[test]
    fn collegamento_vero_su_questo_computer() {
        use std::net::TcpListener;
        use tungstenite::Message as Frame;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = format!("ws://{}/ws", listener.local_addr().unwrap());
        let serve = std::thread::spawn(move || {
            let mut socket = tungstenite::accept(listener.accept().unwrap().0).unwrap();
            let mut kinds = Vec::new();
            while let Ok(frame) = socket.read() {
                let Frame::Binary(bytes) = frame else {
                    continue;
                };
                let kind = Fields::read(&bytes).unwrap().string(1).unwrap();
                let answer = match kind.as_str() {
                    "client_capabilities" => Some(pack(
                        "server_capabilities",
                        &Writer::default().bool(1, true).bool(2, true).0,
                        false,
                        0,
                    )),
                    "create_room" => {
                        let created = Writer::default()
                            .string(1, "ABCD1234")
                            .string(2, "io")
                            .string(3, "t");
                        Some(pack("room_created", &created.0, true, 0))
                    }
                    _ => None,
                };
                kinds.push(kind);
                if let Some(answer) = answer {
                    socket.send(Frame::Binary(answer.unwrap().into())).unwrap();
                }
            }
            kinds
        });
        let data = Data::in_memory().unwrap();
        data.put(
            STORE,
            "opzioni",
            &Options {
                name: "Io".into(),
                server,
                ..Default::default()
            },
        )
        .unwrap();
        let player = Fake::default();
        player.choose("ab");
        let (together, events) = crate::Together::new(player, data);
        together.create();
        let wait = std::time::Duration::from_secs(10);
        while !matches!(
            events.recv_timeout(wait).unwrap(),
            Event::Notice(Notice::Created)
        ) {}
        assert_eq!(together.state().room.as_ref().unwrap().code, "ABCD1234");
        std::thread::sleep(std::time::Duration::from_millis(200));
        together.leave();
        let kinds = serve.join().unwrap();
        assert_eq!(
            (kinds[1].as_str(), kinds.last().unwrap().as_str()),
            ("create_room", "leave_room")
        );
        assert!(kinds.contains(&"playback_action".to_string()));
    }

    /// Due Kalulu nella stessa stanza del server pubblico, per pochi secondi.
    /// `cargo test -p kalulu-together dal_vivo -- --ignored --nocapture`
    #[test]
    #[ignore = "usa la rete"]
    fn dal_vivo() {
        use std::time::{Duration, Instant};
        let open = |name: &str| {
            let data = Data::in_memory().unwrap();
            data.put(
                STORE,
                "opzioni",
                &Options {
                    name: name.into(),
                    accept_joins: true,
                    ..Default::default()
                },
            )
            .unwrap();
            let player = Fake::default();
            player.deck().now.volume = 1.0;
            let (together, events) = crate::Together::new(player.clone(), data);
            (together, player, events)
        };
        let until = |what: &str, done: &dyn Fn() -> bool| {
            let start = Instant::now();
            while !done() {
                assert!(start.elapsed() < Duration::from_secs(15), "{what}");
                std::thread::sleep(Duration::from_millis(20));
            }
            println!("{what}: {:?}", start.elapsed());
        };
        let (host, host_player, _a) = open("Prova uno");
        host_player.choose("abc");
        host.create();
        until("creata", &|| host.state().room.is_some());
        let (guest, player, _b) = open("Prova due");
        guest.join(&host.state().room.as_ref().unwrap().code);
        until("entrato", &|| guest.state().role == Role::Guest);
        until("coda uguale", &|| player.ids() == "abc");
        player.deck().now.ready = Some(true);
        until("suona", &|| player.now().playing);
        host_player.choose("xy");
        until("brano cambiato", &|| player.ids() == "xy");
        player.deck().now.ready = Some(true);
        until("riparte per tutti", &|| player.now().playing);
        host_player.set_playing(false);
        until("in pausa", &|| !player.now().playing);
        guest.suggest(songs("z"));
        until("proposta", &|| host.state().suggestions.len() == 1);
        host.answer_suggestion(&host.state().suggestions[0].id, true);
        until("accettata", &|| {
            host_player.ids().contains('z') && player.ids().contains('z')
        });
        guest.leave();
        until("uscito", &|| {
            host.state()
                .room
                .as_ref()
                .is_some_and(|r| r.users.len() == 1)
        });
        host.leave();
        until("chiusa", &|| host.state().room.is_none());
        std::thread::sleep(Duration::from_millis(300));
    }
}
