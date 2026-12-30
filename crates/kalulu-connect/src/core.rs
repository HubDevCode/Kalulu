//! Tiene insieme ricerca, collegamenti, abbinamenti e ascolto. Vive in un thread solo.

use crate::discovery::{DeviceKind, Discovery, Found, Sighting};
use crate::link::{Account, Link, Refusal, Step};
use crate::net::{self, Admission, Endpoints, Rescan, Retry};
use crate::playback::SyncMessage;
use crate::remote::{Abilities, Port, Remote, Status};
use crate::socket::{self, Handle, Server};
use crate::store::Store;
use crate::wire::{DeviceInfo, PLAYBACK_VERSION};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::net::{IpAddr, TcpStream};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Instant;

const PING: i64 = 5_000;
const MAX_LINKS: usize = 8;
const MAX_FOUND: usize = 128;
const MAX_OUTBOX: usize = 16;
/// Si trovano tutti e due insieme: uno aspetta, così non partono due collegamenti.
const YIELD: i64 = 2_000;

pub enum Msg {
    Do(Box<dyn FnOnce(&mut Core) + Send>),
    /// Quale ricerca l'ha visto.
    Seen(u64, Sighting),
    Incoming(TcpStream, IpAddr),
    Opened(u64, Result<Handle, String>),
    Text(u64, String),
    Sent(u64),
    Closed(u64),
    Quit,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PeerState {
    #[default]
    Found,
    Connecting,
    /// Si stanno riconoscendo o si aspetta la conferma del codice.
    Pairing,
    Connected,
    OtherAccount,
    /// Non si sa ancora quale account c'è di qui o di là.
    UnknownAccount,
    Disconnected,
    Failed,
}

impl PeerState {
    fn is_live(self) -> bool {
        matches!(self, Self::Connecting | Self::Pairing | Self::Connected)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub model: String,
    pub kind: DeviceKind,
    pub host: String,
    pub port: u16,
    pub state: PeerState,
    pub paired: bool,
    service: String,
    since: i64,
}

/// Un abbinamento in corso: su tutti e due gli schermi deve esserci lo stesso codice.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub id: u64,
    pub device: String,
    pub name: String,
    pub code: String,
    /// Falso se da qui si è già detto di sì e si aspetta l'altro.
    pub needs_answer: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PairedDevice {
    pub id: String,
    pub name: String,
    pub model: String,
    pub kind: DeviceKind,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub enabled: bool,
    /// La porta su cui ci si può collegare; 0 se è spento o non è riuscito a partire.
    pub port: u16,
    /// L'indirizzo da scrivere a mano sull'altro dispositivo.
    pub address: Option<String>,
    pub server_failed: bool,
    pub search_failed: bool,
    /// L'indirizzo scritto a mano non ha funzionato.
    pub direct_failed: bool,
    pub id: String,
    pub name: String,
    pub account: Account,
    pub peers: Vec<Peer>,
    pub requests: Vec<Request>,
    pub paired: Vec<PairedDevice>,
    pub default: Option<String>,
    pub playback: Status,
}

struct Conn {
    /// Il codice del dispositivo, o l'indirizzo finché non si sa chi è.
    key: String,
    host: String,
    port: u16,
    service: String,
    incoming: bool,
    /// Chi non si è ancora fatto riconoscere occupa uno dei pochi posti.
    guest: Option<IpAddr>,
    direct: bool,
    may_pair: bool,
    link: Option<Link>,
    handle: Option<Handle>,
    outbox: VecDeque<SyncMessage>,
    sending: bool,
    /// Gli indirizzi dello stesso dispositivo che non hanno risposto.
    tried: Vec<(String, u16)>,
}

impl Conn {
    fn is_connected(&self) -> bool {
        self.link.as_ref().is_some_and(|l| l.connected)
    }

    fn peer(&self) -> Option<&str> {
        self.link.as_ref()?.peer.as_deref()
    }

    fn flush(&mut self) {
        if let (Some(link), Some(handle)) = (&mut self.link, &self.handle) {
            link.out.drain(..).for_each(|text| handle.send(text));
        }
    }

    /// Prepara il prossimo messaggio solo quando quello di prima è partito. Falso se non passa.
    fn pump(&mut self) -> bool {
        if self.sending {
            return true;
        }
        let Some(message) = self.outbox.pop_front() else {
            return true;
        };
        let sent = self
            .link
            .as_mut()
            .is_some_and(|l| l.send_playback(&message));
        self.flush();
        if let Some(handle) = &self.handle {
            handle.mark();
        }
        self.sending = true;
        sent
    }
}

pub struct Core {
    jobs: Sender<Msg>,
    store: Store,
    account: Account,
    /// Falso nelle prove: non si annuncia niente in rete.
    search: bool,
    start: Instant,
    now: i64,
    server: Option<Server>,
    discovery: Option<Discovery>,
    generation: u64,
    search_failed: bool,
    server_failed: bool,
    direct_failed: bool,
    addresses: Vec<IpAddr>,
    conns: HashMap<u64, Conn>,
    last_id: u64,
    peers: BTreeMap<String, Peer>,
    endpoints: Endpoints,
    retry: Retry,
    rescan: Rescan,
    admission: Admission,
    requests: Vec<Request>,
    pub remote: Remote,
    members: HashSet<String>,
    next_ping: i64,
    pub shared: Arc<Mutex<Arc<State>>>,
}

impl Core {
    pub fn new(
        port: Box<dyn Port>,
        mut store: Store,
        account: Account,
        search: bool,
        start: Instant,
        jobs: Sender<Msg>,
    ) -> Self {
        if store.saved.name.is_empty() {
            store.saved.name = host_name();
        }
        let mut core = Self {
            jobs,
            remote: Remote::new(port, store.saved.id.clone()),
            store,
            account,
            search,
            start,
            now: 0,
            server: None,
            discovery: None,
            generation: 0,
            search_failed: false,
            server_failed: false,
            direct_failed: false,
            addresses: Vec::new(),
            conns: HashMap::new(),
            last_id: 0,
            peers: BTreeMap::new(),
            endpoints: Endpoints::default(),
            retry: Retry::default(),
            rescan: Rescan::default(),
            admission: Admission::default(),
            requests: Vec::new(),
            members: HashSet::new(),
            next_ping: 0,
            shared: Arc::default(),
        };
        core.update_default();
        core.publish();
        core
    }

    pub fn set_time(&mut self) {
        self.now = self.start.elapsed().as_millis() as i64;
        self.remote.set_now(self.now);
        for conn in self.conns.values_mut() {
            if let Some(link) = &mut conn.link {
                link.set_now(self.now);
            }
        }
    }

    fn info(&self) -> DeviceInfo {
        DeviceInfo {
            device_id: self.store.saved.id.clone(),
            device_name: self.store.saved.name.clone(),
            model: if cfg!(any(target_os = "android", target_os = "ios")) { "Phone" } else { "Desktop" }.into(),
            playback_version: PLAYBACK_VERSION,
            supports_playback_clock: true,
            supports_playback_pitch: true,
            device_type: DeviceKind::HERE.name().into(),
        }
    }

    fn is_paired(&self, id: &str) -> bool {
        self.store.secret(id).is_some()
    }

    // ---- Accendere e spegnere ----

    /// Riparte se era acceso alla chiusura.
    pub fn resume(&mut self) {
        if self.store.saved.enabled {
            self.turn_on();
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.store.saved.enabled = enabled;
        self.store.write().ok();
        if enabled {
            self.turn_on();
        } else {
            self.turn_off();
        }
    }

    fn turn_on(&mut self) {
        if self.server.is_some() {
            return;
        }
        match Server::start(self.store.saved.port, self.jobs.clone()) {
            Ok(server) => {
                self.server_failed = false;
                self.server = Some(server);
                self.addresses = net::addresses();
                self.rescan.reset(self.now);
                self.next_ping = self.now + PING;
                self.start_search();
            }
            Err(_) => self.server_failed = true,
        }
    }

    pub fn turn_off(&mut self) {
        self.remote.stop();
        self.deliver();
        for id in self.conns.keys().copied().collect::<Vec<_>>() {
            self.close(id, true, true);
        }
        self.discovery = None;
        self.generation += 1;
        self.server = None;
        self.peers.clear();
        self.endpoints.clear();
        self.retry.clear();
        self.requests.clear();
        (self.search_failed, self.server_failed, self.direct_failed) = (false, false, false);
    }

    pub fn set_port(&mut self, port: u16) {
        if port != self.store.saved.port && (port == 0 || port >= 1024) {
            self.store.saved.port = port;
            self.store.write().ok();
            if self.store.saved.enabled {
                self.turn_off();
                self.turn_on();
            }
        }
    }

    pub fn set_name(&mut self, name: &str) {
        let name = net::clean_name(name);
        self.store.saved.name = if name.is_empty() { host_name() } else { name };
        self.store.write().ok();
        let info = self.info();
        for conn in self.conns.values_mut() {
            if let Some(link) = &mut conn.link {
                link.send_info(&info);
            }
            conn.flush();
        }
        self.search_again();
    }

    pub fn set_account(&mut self, account: Account) {
        if account == self.account {
            return;
        }
        // Solo Meld e le versioni vecchie si collegano fra account uguali: gli altri restano.
        let strict = |c: &Conn| !c.link.as_ref().is_some_and(Link::any_account);
        let ending: Vec<u64> = self.conns.iter().filter(|(_, c)| strict(c)).map(|(id, _)| *id).collect();
        if ending.iter().any(|id| self.conns[id].is_connected()) {
            self.remote.stop();
            self.deliver();
        }
        for id in ending {
            self.close(id, true, false);
        }
        self.account = account;
        self.retry.clear();
        for peer in self.peers.values_mut().filter(|p| !p.state.is_live()) {
            peer.state = PeerState::Found;
        }
        self.update_default();
    }

    pub fn set_default(&mut self, device: Option<String>) {
        self.store.saved.default = device;
        self.store.write().ok();
        self.update_default();
    }

    fn update_default(&mut self) {
        let device = self.store.saved.default.clone();
        let device = device.filter(|d| self.is_paired(d));
        self.remote.set_default(device);
    }

    // ---- Ricerca ----

    fn start_search(&mut self) {
        self.generation += 1;
        let Some(server) = self.server.as_ref().filter(|_| self.search) else {
            return;
        };
        let (jobs, generation) = (self.jobs.clone(), self.generation);
        let seen = move |sighting| {
            jobs.send(Msg::Seen(generation, sighting)).ok();
        };
        let saved = &self.store.saved;
        self.discovery = Discovery::start(&saved.id, &saved.name, server.port, seen).ok();
        self.search_failed = self.discovery.is_none();
    }

    /// Ricomincia a cercare; restano solo i dispositivi con cui si sta parlando.
    pub fn search_again(&mut self) {
        self.discovery = None;
        self.endpoints.clear();
        self.peers.retain(|_, p| p.state.is_live());
        self.start_search();
    }

    fn seen(&mut self, sighting: Sighting) {
        match sighting {
            Sighting::Found(list) => list.into_iter().for_each(|d| self.found(d)),
            Sighting::Lost(service) => self.lost(&service),
        }
    }

    pub fn found(&mut self, device: Found) {
        let id = device.device_id.clone();
        if id == self.store.saved.id {
            return;
        }
        let paired = self.is_paired(&id);
        let strangers = self
            .peers
            .values()
            .filter(|p| !p.paired && !p.state.is_live());
        if !paired && !self.peers.contains_key(&id) && strangers.count() >= MAX_FOUND {
            return;
        }
        let known = self.store.paired();
        let known = known.into_iter().find(|p| p.id == id).cloned();
        self.endpoints.found(device.clone());
        let best = self.endpoints.first(&id).cloned().unwrap_or(device.clone());
        let now = self.now;
        let peer = self.peers.entry(id.clone()).or_insert_with(|| Peer {
            id,
            since: now,
            ..Default::default()
        });
        peer.paired = paired;
        peer.name = known
            .as_ref()
            .map(|k| k.name.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or(device.name);
        if peer.name.is_empty() {
            peer.name.clone_from(&peer.id);
        }
        if let Some(known) = &known {
            peer.model.clone_from(&known.model);
        }
        if peer.state != PeerState::Connected {
            let known = known.map_or(DeviceKind::Unknown, |k| k.kind());
            peer.kind = known.or(device.kind);
        }
        if !peer.state.is_live() {
            (peer.host, peer.port, peer.service) = (best.host, best.port, best.service);
            if !matches!(
                peer.state,
                PeerState::OtherAccount | PeerState::UnknownAccount
            ) {
                peer.state = PeerState::Found;
            }
        }
    }

    fn lost(&mut self, service: &str) {
        self.endpoints.lost(service);
        let gone: Vec<String> = self
            .peers
            .values()
            .filter(|p| p.service == service && !p.service.is_empty())
            .map(|p| p.id.clone())
            .collect();
        for id in gone {
            let other = self.endpoints.first(&id).cloned();
            let Some(peer) = self.peers.get_mut(&id) else {
                continue;
            };
            if peer.state.is_live() {
                peer.service.clear();
            } else if let Some(other) = other {
                (peer.host, peer.port, peer.service) = (other.host, other.port, other.service);
            } else {
                self.peers.remove(&id);
            }
        }
    }

    // ---- Collegarsi ----

    /// Chiede di abbinarsi a un dispositivo trovato, o si ricollega.
    pub fn pair(&mut self, id: &str) {
        if self
            .peers
            .get(id)
            .is_some_and(|p| !p.state.is_live() && p.port != 0)
        {
            self.retry.reset(id);
            self.dial(id, true);
        }
    }

    pub fn connect_to(&mut self, host: String, port: u16) {
        let busy = |p: &Peer| p.host == host && p.port == port && p.state.is_live();
        if self.server.is_none() || self.peers.values().any(busy) {
            return;
        }
        self.direct_failed = false;
        let key = format!("direct:{host}:{port}");
        let peer = Peer {
            id: key.clone(),
            name: host.clone(),
            host,
            port,
            since: self.now,
            ..Default::default()
        };
        self.peers.insert(key.clone(), peer);
        self.dial(&key, true);
    }

    fn dial(&mut self, key: &str, may_pair: bool) {
        if self.server.is_none() || (!may_pair && !self.retry.begin(key, self.now)) {
            return;
        }
        let full = self.conns.len() >= MAX_LINKS;
        let Some(peer) = self.peers.get_mut(key) else {
            return;
        };
        if full {
            peer.state = PeerState::Failed;
            return self.retry.failed(key, self.now);
        }
        peer.state = PeerState::Connecting;
        let conn = Conn {
            key: key.into(),
            host: peer.host.clone(),
            port: peer.port,
            service: peer.service.clone(),
            incoming: false,
            guest: None,
            direct: key.starts_with("direct:"),
            may_pair,
            link: None,
            handle: None,
            outbox: VecDeque::new(),
            sending: false,
            tried: Vec::new(),
        };
        self.last_id += 1;
        socket::dial(self.last_id, &conn.host, conn.port, self.jobs.clone());
        self.conns.insert(self.last_id, conn);
    }

    fn incoming(&mut self, stream: TcpStream, ip: IpAddr) {
        if self.server.is_none() || self.conns.len() >= MAX_LINKS || !self.admission.enter(ip) {
            return;
        }
        self.last_id += 1;
        let conn = Conn {
            key: String::new(),
            host: ip.to_string(),
            port: 0,
            service: String::new(),
            incoming: true,
            guest: Some(ip),
            direct: false,
            may_pair: true,
            link: None,
            handle: None,
            outbox: VecDeque::new(),
            sending: false,
            tried: Vec::new(),
        };
        self.conns.insert(self.last_id, conn);
        socket::accept(self.last_id, stream, self.jobs.clone());
    }

    fn opened(&mut self, id: u64, result: Result<Handle, String>) {
        let Some(conn) = self.conns.get_mut(&id) else {
            return;
        };
        let Ok(handle) = result else {
            // Un dispositivo ha più indirizzi e non tutti si raggiungono: si prova il prossimo.
            conn.tried.push((conn.host.clone(), conn.port));
            if !conn.direct {
                self.endpoints.failed(&conn.key, &conn.host, conn.port);
                if let Some(next) = self.endpoints.first(&conn.key).filter(|n| !conn.tried.contains(&(n.host.clone(), n.port))) {
                    (conn.host, conn.port, conn.service) = (next.host.clone(), next.port, next.service.clone());
                    return socket::dial(id, &conn.host, conn.port, self.jobs.clone());
                }
            }
            return self.close(id, false, false);
        };
        let expected = (!conn.incoming && !conn.direct).then(|| conn.key.clone());
        conn.link = Some(Link::new(
            conn.incoming,
            &self.store.saved.id,
            self.account.clone(),
            expected,
            conn.may_pair,
            self.now,
        ));
        conn.handle = Some(handle);
        conn.flush();
        if let Some(peer) = self.peers.get_mut(&conn.key) {
            peer.state = PeerState::Pairing;
        }
    }

    fn text(&mut self, id: u64, text: &str) {
        let store = &self.store;
        let Some(conn) = self.conns.get_mut(&id) else {
            return;
        };
        let Some(link) = &mut conn.link else { return };
        let steps = link.receive(text, |peer| store.secret(peer));
        conn.flush();
        match steps {
            Ok(steps) => self.follow(id, steps),
            Err(_) => self.close(id, false, false),
        }
    }

    fn follow(&mut self, id: u64, steps: Vec<Step>) {
        for step in steps {
            let Some(peer) = self.conns.get(&id).and_then(Conn::peer).map(str::to_owned) else {
                return;
            };
            match step {
                Step::Known => self.known(id, &peer),
                Step::Code { code, ask } => {
                    let name = self.name_of(&peer);
                    self.requests.retain(|r| r.device != peer);
                    self.requests.push(Request {
                        id,
                        device: peer,
                        name,
                        code,
                        needs_answer: ask,
                    });
                }
                Step::Save(secret) => {
                    let name = self.name_of(&peer);
                    let saved = self.store.pair(&peer, &name, &secret);
                    let Some(link) = self.conns.get_mut(&id).and_then(|c| c.link.as_mut()) else {
                        return;
                    };
                    if saved.is_ok() {
                        let steps = link.saved();
                        self.flush(id);
                        self.follow(id, steps);
                    } else {
                        link.refuse(Refusal::Storage);
                        self.flush(id);
                        return self.close(id, false, false);
                    }
                }
                Step::Connected => self.connected(id, &peer),
                Step::Info(info) => self.described(&peer, &info),
                Step::Playback(message) => self.remote.message(&peer, *message),
                Step::Refused(why) => {
                    if let Some(p) = self.peers.get_mut(&peer) {
                        p.state = match why {
                            Refusal::OtherAccount => PeerState::OtherAccount,
                            Refusal::UnknownAccount => PeerState::UnknownAccount,
                            _ => PeerState::Failed,
                        };
                    }
                    return self.close(id, false, false);
                }
                Step::Bye => return self.close(id, true, false),
            }
        }
    }

    fn flush(&mut self, id: u64) {
        if let Some(conn) = self.conns.get_mut(&id) {
            conn.flush();
        }
    }

    fn name_of(&self, id: &str) -> String {
        self.peers
            .get(id)
            .map(|p| p.name.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| id.into())
    }

    /// Ora si sa con chi si parla: un dispositivo solo, un collegamento solo.
    fn known(&mut self, id: u64, peer: &str) {
        if let Some(conn) = self.conns.get_mut(&id) {
            let direct = conn
                .direct
                .then(|| std::mem::replace(&mut conn.key, peer.into()));
            conn.key = peer.into();
            if let Some(key) = direct {
                self.peers.remove(&key);
            }
        }
        if self.is_duplicate(id, peer) {
            return;
        }
        let Some(conn) = self.conns.get_mut(&id) else {
            return;
        };
        let now = self.now;
        let entry = self.peers.entry(peer.into()).or_insert_with(|| Peer {
            id: peer.into(),
            name: peer.into(),
            since: now,
            ..Default::default()
        });
        if entry.state != PeerState::Connected {
            entry.state = PeerState::Pairing;
        }
        if entry.host.is_empty() {
            (entry.host, entry.port) = (conn.host.clone(), conn.port);
        }
        let saved = self.store.secret(peer);
        entry.paired = saved.is_some();
        if let Some(link) = &mut conn.link {
            link.identify(saved);
        }
        conn.flush();
    }

    /// Tutti e due devono tenere lo stesso: quello entrato nel dispositivo con il codice più grande.
    fn is_duplicate(&mut self, id: u64, peer: &str) -> bool {
        let prefer_incoming = self.store.saved.id.as_str() > peer;
        let same = |c: &&Conn| c.peer() == Some(peer);
        let any_connected = self.conns.values().filter(same).any(Conn::is_connected);
        let mut list: Vec<(bool, String, u64)> = self
            .conns
            .iter()
            .filter(|(_, c)| c.peer() == Some(peer) && (!any_connected || c.is_connected()))
            .map(|(i, c)| {
                let transcript = c.link.as_ref().and_then(|l| l.transcript);
                let text = transcript.map_or(String::new(), |t| crate::crypto::encode(&t));
                (c.incoming != prefer_incoming, text, *i)
            })
            .collect();
        list.sort();
        let Some(winner) = list.first().map(|w| w.2) else {
            return false;
        };
        let losers: Vec<u64> = self
            .conns
            .iter()
            .filter(|(i, c)| c.peer() == Some(peer) && **i != winner)
            .map(|(i, _)| *i)
            .collect();
        let lost = losers.contains(&id);
        losers.into_iter().for_each(|i| self.close(i, true, false));
        lost
    }

    fn connected(&mut self, id: u64, peer: &str) {
        if self.is_duplicate(id, peer) {
            return;
        }
        let info = self.info();
        let Some(conn) = self.conns.get_mut(&id) else {
            return;
        };
        if let Some(ip) = conn.guest.take() {
            self.admission.leave(ip);
        }
        if let Some(link) = &mut conn.link {
            link.send_info(&info);
        }
        conn.flush();
        self.requests.retain(|r| r.id != id);
        self.retry.reset(peer);
        self.endpoints.proven(Found {
            service: conn.service.clone(),
            device_id: peer.into(),
            host: conn.host.clone(),
            port: conn.port,
            ..Default::default()
        });
        if let Some(entry) = self.peers.get_mut(peer) {
            (entry.state, entry.paired) = (PeerState::Connected, true);
            entry.host.clone_from(&conn.host);
        }
        self.update_default();
    }

    fn described(&mut self, peer: &str, info: &DeviceInfo) {
        let name = Some(net::clean_name(&info.device_name)).filter(|n| !n.is_empty());
        let name = name.unwrap_or_else(|| peer.into());
        let model = net::clean_name(&info.model);
        let kind = DeviceKind::from_name(&info.device_type);
        self.store
            .describe(peer, &name, &model, kind);
        if let Some(entry) = self.peers.get_mut(peer) {
            (entry.name, entry.model) = (name, model);
            entry.kind = kind.or(entry.kind);
        }
        if info.playback_version == PLAYBACK_VERSION {
            let abilities = Abilities {
                clock: info.supports_playback_clock,
                pitch: info.supports_playback_pitch,
            };
            self.remote.peer_connected(peer, abilities);
        } else {
            self.remote.peer_lost(peer, true);
        }
    }

    pub fn answer(&mut self, request: u64, yes: bool) {
        let known = self.requests.iter().any(|r| r.id == request);
        let Some(conn) = self.conns.get_mut(&request).filter(|_| known) else {
            return;
        };
        let Some(link) = &mut conn.link else { return };
        if yes {
            let steps = link.approve();
            conn.flush();
            self.follow(request, steps);
        } else {
            link.refuse(Refusal::Rejected);
            conn.flush();
            self.close(request, false, false);
        }
    }

    pub fn forget(&mut self, device: &str) {
        self.store.forget(device, None);
        let ids: Vec<u64> = self
            .conns
            .iter()
            .filter(|(_, c)| c.peer() == Some(device))
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            self.close(id, true, true);
        }
        if self.store.saved.default.as_deref() == Some(device) {
            self.set_default(None);
        }
        self.retry.reset(device);
        if let Some(peer) = self.peers.get_mut(device) {
            peer.paired = false;
        }
        self.update_default();
    }

    /// Chiude un collegamento. `intentional` se è una scelta e non un guasto.
    fn close(&mut self, id: u64, intentional: bool, bye: bool) {
        let Some(mut conn) = self.conns.remove(&id) else {
            return;
        };
        let connected = conn.is_connected();
        if let Some(link) = conn.link.as_mut().filter(|_| bye) {
            link.say_bye();
        }
        conn.flush();
        if let Some(ip) = conn.guest.take() {
            self.admission.leave(ip);
        }
        self.requests.retain(|r| r.id != id);
        if conn.direct && !connected && !intentional {
            self.direct_failed = true;
        }
        let peer = conn.peer().unwrap_or(&conn.key).to_owned();
        if let Some(secret) = conn.link.as_ref().and_then(Link::unconfirmed) {
            self.store.forget(&peer, Some(&secret));
        }
        if peer.is_empty() || self.conns.values().any(|c| c.key == peer) {
            return;
        }
        if !connected {
            self.endpoints.failed(&peer, &conn.host, conn.port);
            if !conn.may_pair && !intentional {
                self.retry.failed(&peer, self.now);
            }
        }
        self.retry.cancel(&peer);
        self.remote.peer_lost(&peer, intentional);
        let best = self.endpoints.first(&peer).cloned();
        let paired = self.is_paired(&peer);
        let Some(entry) = self.peers.get_mut(&peer) else {
            return;
        };
        entry.paired = paired;
        let Some(best) = best else {
            // Non si sa più dove trovarlo.
            self.peers.remove(&peer);
            return;
        };
        (entry.host, entry.port, entry.service) = (best.host, best.port, best.service);
        let keep = match entry.state {
            PeerState::UnknownAccount => true,
            PeerState::OtherAccount => !paired,
            _ => false,
        };
        if !keep {
            entry.state = if intentional {
                PeerState::Found
            } else if !connected && conn.may_pair && !conn.incoming {
                // L'ha chiesto qualcuno con un tocco: deve vedere che non è andata.
                PeerState::Failed
            } else {
                PeerState::Disconnected
            };
        }
    }

    // ---- Il giro ----

    pub fn on(&mut self, message: Msg) {
        match message {
            Msg::Do(job) => job(self),
            Msg::Seen(generation, sighting) => {
                if generation == self.generation {
                    self.seen(sighting);
                }
            }
            Msg::Incoming(stream, ip) => self.incoming(stream, ip),
            Msg::Opened(id, result) => self.opened(id, result),
            Msg::Text(id, text) => self.text(id, &text),
            Msg::Sent(id) => {
                let Some(conn) = self.conns.get_mut(&id) else {
                    return;
                };
                conn.sending = false;
                if !conn.pump() {
                    self.close(id, false, false);
                }
            }
            Msg::Closed(id) => self.close(id, false, false),
            Msg::Quit => {}
        }
    }

    /// Consegna i messaggi preparati per gli altri dispositivi.
    fn deliver(&mut self) {
        // Chiudere un collegamento può prepararne altri.
        while !self.remote.out.is_empty() {
            for (peer, message) in std::mem::take(&mut self.remote.out) {
                let ready = |c: &Conn| {
                    c.peer() == Some(&peer) && c.link.as_ref().is_some_and(|l| l.playback)
                };
                let Some((id, conn)) = self.conns.iter_mut().find(|(_, c)| ready(c)) else {
                    continue;
                };
                let id = *id;
                if conn
                    .outbox
                    .back()
                    .is_some_and(|last| message.replaces(last))
                {
                    conn.outbox.pop_back();
                }
                conn.outbox.push_back(message);
                if conn.outbox.len() > MAX_OUTBOX || !conn.pump() {
                    self.close(id, false, false);
                }
            }
        }
    }

    pub fn tick(&mut self) {
        let expired: Vec<u64> = self
            .conns
            .iter()
            .filter(|(_, c)| c.link.as_ref().is_some_and(Link::is_expired))
            .map(|(id, _)| *id)
            .collect();
        for id in expired {
            self.close(id, false, false);
        }
        if self.server.is_some() {
            self.auto_connect();
            if self.now >= self.next_ping {
                self.next_ping = self.now + PING;
                self.beat();
            }
        }
        self.remote.tick();
        self.deliver();
        self.count_use();
        self.publish();
    }

    /// Ogni cinque secondi: rete cambiata, dispositivi spariti, collegamenti morti.
    fn beat(&mut self) {
        let addresses = net::addresses();
        if addresses != self.addresses {
            self.addresses = addresses;
            self.retry.clear();
            self.rescan.reset(self.now);
            self.search_again();
        }
        let state = |id: &str| self.peers.get(id).map(|p| p.state);
        let missing: HashSet<String> = self
            .store
            .paired()
            .iter()
            .filter(|p| state(&p.id) != Some(PeerState::Connected))
            .map(|p| p.id.clone())
            .collect();
        if self.search && self.rescan.is_due(self.now, missing, self.search_failed) {
            self.search_again();
        }
        for conn in self.conns.values_mut() {
            if let Some(link) = &mut conn.link {
                link.ping();
            }
            conn.flush();
        }
        self.remote.discover();
    }

    fn auto_connect(&mut self) {
        let due: Vec<String> = self
            .peers
            .values()
            .filter(|p| {
                let idle = matches!(
                    p.state,
                    PeerState::Found | PeerState::Disconnected | PeerState::Failed | PeerState::UnknownAccount
                );
                let turn = self.store.saved.id < p.id || self.now - p.since >= YIELD;
                idle && p.paired && p.port != 0 && turn && self.retry.is_due(&p.id, self.now)
            })
            .map(|p| p.id.clone())
            .collect();
        for id in due {
            self.dial(&id, false);
        }
    }

    /// Conta quante volte si usa ogni dispositivo, per metterli in ordine.
    fn count_use(&mut self) {
        let status = self.remote.status();
        let members: HashSet<String> = status
            .controllers
            .into_iter()
            .chain(status.target)
            .filter(|d| *d != self.store.saved.id)
            .collect();
        for device in members.difference(&self.members) {
            self.store.used(device);
        }
        self.members = members;
    }

    /// Quanto si può dormire prima che ci sia qualcosa da fare.
    pub fn next_wait(&self) -> i64 {
        if self.remote.is_active() {
            200
        } else if !self.conns.is_empty() || !self.peers.is_empty() {
            1_000
        } else if self.server.is_some() {
            PING
        } else {
            3_600_000
        }
    }

    pub fn publish(&self) {
        let saved = &self.store.saved;
        let port = self.server.as_ref().map_or(0, |s| s.port);
        let state = State {
            enabled: saved.enabled,
            port,
            address: self.addresses.first().map(|ip| match ip {
                IpAddr::V4(ip) => format!("{ip}:{port}"),
                IpAddr::V6(ip) => format!("[{ip}]:{port}"),
            }),
            server_failed: self.server_failed,
            search_failed: self.search_failed,
            direct_failed: self.direct_failed,
            id: saved.id.clone(),
            name: saved.name.clone(),
            account: self.account.clone(),
            peers: self.peers.values().cloned().collect(),
            requests: self.requests.clone(),
            paired: self
                .store
                .paired()
                .into_iter()
                .map(|p| PairedDevice {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    model: p.model.clone(),
                    kind: p.kind(),
                })
                .collect(),
            default: saved.default.clone(),
            playback: self.remote.status(),
        };
        let mut shared = self.shared.lock().unwrap();
        if **shared != state {
            *shared = Arc::new(state);
        }
    }
}

/// Il nome di questo dispositivo in rete.
pub fn host_name() -> String {
    #[cfg(windows)]
    let name = kalulu_windows::computer_name();
    // Su Android il nome non si legge: lo scrive l'app all'avvio.
    #[cfg(unix)]
    let name = if cfg!(any(target_os = "android", target_os = "ios")) { std::env::var("HOSTNAME") } else { std::fs::read_to_string("/proc/sys/kernel/hostname").map_err(|_| std::env::VarError::NotPresent) };
    let name = name.unwrap_or_default();
    let name = net::clean_name(&name);
    if name.is_empty() {
        "Kalulu".into()
    } else {
        name
    }
}
