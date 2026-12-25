//! Manda gli ascolti ai servizi collegati. Senza rete li conserva e riprova più tardi.

use kalulu_lang::tr;
use crate::http::{Error, Kind, agent};
use crate::lastfm::{Keys, LastFm};
use crate::{listenbrainz, teal};
use kalulu_data::Data;
use kalulu_youtube::pages::Song;
use serde::{Deserialize, Serialize};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use ureq::Agent;

/// Quello che si racconta di un brano. La durata è in secondi.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listen {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration: Option<u32>,
}

impl From<&Song> for Listen {
    fn from(song: &Song) -> Self {
        Self {
            title: song.title.clone(),
            artist: song
                .artists
                .first()
                .map(|a| a.name.clone())
                .unwrap_or_default(),
            album: song.album.as_ref().map(|a| a.name.clone()),
            duration: song.duration,
        }
    }
}

/// Un servizio collegato, da salvare nelle impostazioni.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Service {
    LastFm {
        name: String,
        session: String,
    },
    /// Anche Sonosphere, con il suo indirizzo.
    ListenBrainz {
        name: String,
        root: String,
        token: String,
    },
    Teal {
        session: teal::Session,
        password: String,
    },
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub service: Service,
    pub enabled: bool,
    /// Dice anche cosa si sta ascoltando adesso.
    pub now_playing: bool,
    /// L'accesso non vale più: gli ascolti aspettano che lo si rifaccia.
    #[serde(default)]
    pub expired: bool,
}

impl Account {
    pub fn new(service: Service) -> Self {
        Self {
            service,
            enabled: true,
            now_playing: true,
            expired: false,
        }
    }

    /// Distingue servizio e utente, senza la chiave.
    pub fn id(&self) -> String {
        match &self.service {
            Service::LastFm { name, .. } => format!("lastfm:{name}"),
            Service::ListenBrainz { name, root, .. } => format!("listenbrainz:{root}:{name}"),
            Service::Teal { session, .. } => format!("teal:{}", session.did),
        }
    }
}

impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(
            f,
            "Account({}, enabled: {}, expired: {})",
            self.id(),
            self.enabled,
            self.expired
        )
    }
}

/// Dopo quanto un ascolto conta.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    /// Secondi: i brani più corti non contano.
    pub min_duration: u32,
    pub percent: f32,
    pub max_delay: u32,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            min_duration: 30,
            percent: 0.5,
            max_delay: 180,
        }
    }
}

impl Rules {
    fn threshold(&self, listen: &Listen) -> Option<Duration> {
        let duration = listen
            .duration
            .filter(|d| *d > 0 && *d >= self.min_duration)?;
        let part = Duration::from_secs_f32(duration as f32 * self.percent.clamp(0.0, 1.0));
        Some(part.min(Duration::from_secs(self.max_delay.into())))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Pending {
    account: String,
    listen: Listen,
    at: u64,
    attempts: u32,
    /// In millisecondi.
    next: u64,
}

const SPACE: &str = "scrobble";
const BASE_RETRY_MS: u64 = 30_000;
const MAX_RETRY_MS: u64 = 6 * 60 * 60 * 1000;

enum Message {
    Accounts(Vec<Account>, Rules),
    Update {
        song: Option<(String, Listen)>,
        playing: bool,
        again: bool,
        at: Instant,
    },
    Retry,
}

/// `true` se è andata; altrimenti cosa è successo.
type Send = Box<dyn FnMut(&Account, &Listen, When) -> Result<(), Error> + std::marker::Send>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    /// Quanto manca alla fine.
    Now(Duration),
    At(u64),
}

struct Current {
    id: String,
    listen: Listen,
    started: u64,
    played: Duration,
    since: Option<Instant>,
    sent: bool,
}

impl Current {
    fn count(&mut self, now: Instant) {
        if let Some(since) = &mut self.since {
            self.played += now.saturating_duration_since(*since);
            *since = now.max(*since);
        }
    }
}

struct Worker {
    data: Data,
    send: Send,
    expired: Sender<String>,
    accounts: Vec<Account>,
    rules: Rules,
    current: Option<Current>,
    number: u64,
    /// Fino a quando lasciare in pace un servizio.
    quiet: Vec<(String, Instant)>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

impl Worker {
    fn run(mut self, messages: &Receiver<Message>) {
        loop {
            match messages.recv_timeout(self.wait()) {
                Ok(message) => self.handle(message),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.check(Instant::now());
            self.flush();
        }
    }

    fn active(&self) -> impl Iterator<Item = &Account> {
        self.accounts.iter().filter(|a| a.enabled)
    }

    fn pending(&self) -> Vec<(String, Pending)> {
        let mut all: Vec<(String, Pending)> = self.data.all(SPACE).unwrap_or_default();
        all.retain(|(_, p)| self.active().any(|a| !a.expired && a.id() == p.account));
        all.sort_by_key(|(_, p)| p.at);
        all
    }

    /// Quanto dormire: fino alla soglia del brano o al prossimo tentativo.
    fn wait(&self) -> Duration {
        let threshold = self
            .current
            .as_ref()
            .filter(|c| c.since.is_some() && !c.sent)
            .and_then(|c| {
                let left = self.rules.threshold(&c.listen)?.saturating_sub(c.played);
                Some(left + Duration::from_millis(5))
            });
        let now = now_ms();
        let retry = self
            .pending()
            .iter()
            .map(|(_, p)| p.next.saturating_sub(now))
            .min();
        let retry = retry.map(|ms| Duration::from_millis(ms.max(1000)));
        threshold
            .into_iter()
            .chain(retry)
            .min()
            .unwrap_or(Duration::from_secs(3600))
    }

    fn handle(&mut self, message: Message) {
        match message {
            Message::Accounts(accounts, rules) => {
                self.accounts = accounts;
                self.rules = rules;
                self.quiet.clear();
                // Gli ascolti di un account scollegato non servono più.
                let ids: Vec<String> = self.accounts.iter().map(Account::id).collect();
                for (key, pending) in self.data.all::<Pending>(SPACE).unwrap_or_default() {
                    if !ids.contains(&pending.account) {
                        self.data.delete(SPACE, Some(&key)).ok();
                    }
                }
            }
            Message::Retry => {
                self.quiet.clear();
                for (key, pending) in self.pending() {
                    self.data
                        .put(SPACE, &key, &Pending { next: 0, ..pending })
                        .ok();
                }
            }
            Message::Update {
                song,
                playing,
                again,
                at,
            } => {
                self.check(at);
                let same = |c: &Current| song.as_ref().is_some_and(|s| s.0 == c.id);
                if again || !self.current.as_ref().is_some_and(same) {
                    self.current = None;
                }
                let Some((id, listen)) = song else { return };
                let current = match &mut self.current {
                    Some(current) => {
                        if listen.duration.is_some() {
                            current.listen = listen;
                        }
                        current
                    }
                    None if playing => {
                        let started = now_ms() / 1000;
                        self.current.insert(Current {
                            id,
                            listen,
                            started,
                            played: Duration::ZERO,
                            since: None,
                            sent: false,
                        })
                    }
                    None => return,
                };
                let resumed = playing && current.since.is_none();
                current.since = playing.then_some(at);
                if resumed {
                    self.say_now();
                }
            }
        }
    }

    fn say_now(&mut self) {
        let Some(current) = &self.current else { return };
        let total = Duration::from_secs(current.listen.duration.unwrap_or(0).into());
        let (listen, when) = (
            current.listen.clone(),
            When::Now(total.saturating_sub(current.played)),
        );
        let accounts: Vec<Account> = self
            .active()
            .filter(|a| a.now_playing && !a.expired)
            .cloned()
            .collect();
        for account in accounts {
            if let Err(error) = (self.send)(&account, &listen, when) {
                self.failed(&account, &error);
            }
        }
    }

    fn check(&mut self, now: Instant) {
        let Some(current) = &mut self.current else {
            return;
        };
        current.count(now);
        let reached = self
            .rules
            .threshold(&current.listen)
            .is_some_and(|t| current.played >= t);
        if current.sent || !reached {
            return;
        }
        current.sent = true;
        let (listen, at) = (current.listen.clone(), current.started);
        let accounts: Vec<String> = self.active().map(Account::id).collect();
        for account in accounts {
            self.number += 1;
            let key = format!("{at}:{}:{}", now_ms(), self.number);
            let pending = Pending {
                account,
                listen: listen.clone(),
                at,
                attempts: 0,
                next: 0,
            };
            self.data.put(SPACE, &key, &pending).ok();
        }
    }

    /// Un accesso scaduto si segnala una volta sola.
    fn failed(&mut self, account: &Account, error: &Error) -> bool {
        // Solo l'errore 9 di Last.fm vuol dire davvero che la sessione è scaduta.
        let expired = error.code == Some(9);
        if expired && let Some(known) = self.accounts.iter_mut().find(|a| a.id() == account.id()) {
            known.expired = true;
            self.expired.send(account.id()).ok();
        }
        expired
    }

    fn flush(&mut self) {
        let now = Instant::now();
        self.quiet.retain(|(_, until)| *until > now);
        for (key, pending) in self.pending() {
            let account = self
                .active()
                .find(|a| a.id() == pending.account && !a.expired)
                .cloned();
            let Some(account) = account.filter(|a| !self.quiet.iter().any(|q| q.0 == a.id()))
            else {
                continue;
            };
            if pending.next > now_ms() {
                continue;
            }
            match (self.send)(&account, &pending.listen, When::At(pending.at)) {
                Ok(()) => {
                    self.data.delete(SPACE, Some(&key)).ok();
                    if pending.attempts > 0 {
                        self.quiet
                            .push((account.id(), Instant::now() + Duration::from_secs(1)));
                    }
                }
                Err(error) if self.failed(&account, &error) => {}
                Err(error) if error.kind != Kind::Retry => {
                    drop(self.data.delete(SPACE, Some(&key)))
                }
                Err(error) => {
                    let attempts = pending.attempts + 1;
                    let backoff = (BASE_RETRY_MS << (attempts - 1).min(10)).min(MAX_RETRY_MS)
                        + pending.at % 10 * 1000;
                    let wait = backoff.max(error.retry_after.map_or(0, |d| d.as_millis() as u64));
                    self.data
                        .put(
                            SPACE,
                            &key,
                            &Pending {
                                attempts,
                                next: now_ms() + wait,
                                ..pending
                            },
                        )
                        .ok();
                    self.quiet.push((
                        account.id(),
                        Instant::now() + Duration::from_millis(BASE_RETRY_MS),
                    ));
                }
            }
        }
    }
}

/// Conta il tempo ascoltato davvero e manda gli ascolti in un altro thread.
pub struct Scrobbler {
    messages: Sender<Message>,
    agent: Agent,
    lastfm: Arc<Mutex<LastFm>>,
}

impl Scrobbler {
    /// Il ricevitore dice quali account hanno l'accesso scaduto.
    pub fn new(data: Data, keys: Keys) -> (Self, Receiver<String>) {
        let agent = agent();
        let lastfm = Arc::new(Mutex::new(LastFm::new(keys)));
        let token = teal::Token::default();
        let (web, fm) = (agent.clone(), lastfm.clone());
        let send: Send = Box::new(
            move |account, listen, when| match (&account.service, when) {
                (Service::LastFm { session, .. }, when) => {
                    let lastfm = fm.lock().unwrap().clone();
                    match when {
                        When::Now(_) => lastfm.now_playing(session, listen),
                        When::At(at) => lastfm.scrobble(session, listen, at),
                    }
                }
                (Service::ListenBrainz { root, token, .. }, when) => {
                    let at = if let When::At(at) = when {
                        Some(at)
                    } else {
                        None
                    };
                    listenbrainz::submit(&web, root, token, listen, at)
                }
                (Service::Teal { session, password }, When::Now(left)) => {
                    teal::now_playing(&web, &token, session, password, listen, left)
                }
                (Service::Teal { session, password }, When::At(at)) => {
                    teal::scrobble(&web, &token, session, password, listen, at)
                }
            },
        );
        let (messages, expired) = start(data, send);
        (
            Self {
                messages,
                agent,
                lastfm,
            },
            expired,
        )
    }

    pub fn set_keys(&self, keys: Keys) {
        *self.lastfm.lock().unwrap() = LastFm::new(keys);
    }

    /// Da chiamare all'avvio e ogni volta che cambiano.
    pub fn set_accounts(&self, accounts: Vec<Account>, rules: Rules) {
        self.messages.send(Message::Accounts(accounts, rules)).ok();
    }

    /// Da chiamare quando cambia il brano o si mette in pausa. `again` è lo stesso brano da capo.
    pub fn update(&self, song: Option<&Song>, playing: bool, again: bool) {
        let song = song.map(|s| (s.id.clone(), Listen::from(s)));
        self.messages
            .send(Message::Update {
                song,
                playing,
                again,
                at: Instant::now(),
            })
            .ok();
    }

    /// È tornata la rete.
    pub fn retry(&self) {
        self.messages.send(Message::Retry).ok();
    }

    pub fn lastfm(&self) -> LastFm {
        self.lastfm.lock().unwrap().clone()
    }

    pub fn login_lastfm(&self, name: &str, password: &str) -> Result<Account, Error> {
        let (name, session) = self.lastfm().login(name, password)?;
        Ok(Account::new(Service::LastFm { name, session }))
    }

    /// `root` vuoto è ListenBrainz; [`listenbrainz::SONOSPHERE`] è Sonosphere.
    pub fn login_listenbrainz(&self, root: &str, token: &str) -> Result<Account, Error> {
        let root = listenbrainz::api_root(root)
            .ok_or_else(|| Error::new(Kind::Permanent, tr("invalid address")))?;
        let token = token.trim().to_string();
        let name = listenbrainz::user(&self.agent, &root, &token)?;
        Ok(Account::new(Service::ListenBrainz { name, root, token }))
    }

    pub fn login_teal(&self, name: &str, password: &str) -> Result<Account, Error> {
        let session = teal::login(&self.agent, name, password)?;
        Ok(Account::new(Service::Teal {
            session,
            password: password.into(),
        }))
    }
}

fn start(data: Data, send: Send) -> (Sender<Message>, Receiver<String>) {
    let (messages, receiver) = channel();
    let (expired, out) = channel();
    let worker = Worker {
        data,
        send,
        expired,
        accounts: Vec::new(),
        rules: Rules::default(),
        current: None,
        number: 0,
        quiet: Vec::new(),
    };
    std::thread::spawn(move || worker.run(&receiver));
    (messages, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scene {
        messages: Sender<Message>,
        expired: Receiver<String>,
        sent: Receiver<(String, String, When)>,
        answer: Arc<Mutex<Result<(), Error>>>,
        data: Data,
    }

    fn scene(max_delay: u32) -> Scene {
        let data = Data::in_memory().unwrap();
        let answer = Arc::new(Mutex::new(Ok(())));
        let (out, sent) = channel();
        let reply = answer.clone();
        let send: Send = Box::new(move |account, listen, when| {
            out.send((account.id(), listen.title.clone(), when)).ok();
            reply.lock().unwrap().clone()
        });
        let (messages, expired) = start(data.clone(), send);
        let rules = Rules {
            max_delay,
            ..Default::default()
        };
        messages
            .send(Message::Accounts(vec![account()], rules))
            .unwrap();
        Scene {
            messages,
            expired,
            sent,
            answer,
            data,
        }
    }

    fn account() -> Account {
        Account::new(Service::LastFm {
            name: "prova".into(),
            session: "finta".into(),
        })
    }

    impl Scene {
        fn update(&self, id: &str, playing: bool) {
            let listen = Listen {
                title: id.into(),
                artist: "A".into(),
                album: None,
                duration: Some(200),
            };
            self.messages
                .send(Message::Update {
                    song: Some((id.into(), listen)),
                    playing,
                    again: false,
                    at: Instant::now(),
                })
                .unwrap();
        }

        fn next(&self) -> Option<(String, When)> {
            self.sent
                .recv_timeout(Duration::from_millis(400))
                .ok()
                .map(|s| (s.1, s.2))
        }

        fn saved(&self) -> Vec<(String, Pending)> {
            std::thread::sleep(Duration::from_millis(50));
            self.data.all(SPACE).unwrap()
        }
    }

    #[test]
    fn soglie() {
        let listen = |duration| Listen {
            duration,
            ..Default::default()
        };
        let after = |d| Rules::default().threshold(&listen(d)).map(|d| d.as_secs());
        assert_eq!(
            [
                after(Some(20)),
                after(None),
                after(Some(100)),
                after(Some(600))
            ],
            [None, None, Some(50), Some(180)]
        );
    }

    #[test]
    fn manda_una_volta_sola() {
        let s = scene(0);
        s.update("uno", true);
        assert!(matches!(s.next(), Some((t, When::Now(_))) if t == "uno"));
        assert!(matches!(s.next(), Some((t, When::At(_))) if t == "uno"));
        s.update("uno", false);
        s.update("uno", true);
        assert!(matches!(s.next(), Some((_, When::Now(_)))));
        assert_eq!(s.next(), None);
        assert!(s.saved().is_empty());
    }

    #[test]
    fn in_pausa_non_conta() {
        let s = scene(1);
        s.update("uno", true);
        s.next();
        s.update("uno", false);
        std::thread::sleep(Duration::from_millis(1100));
        assert_eq!(s.next(), None);
        s.update("due", true);
        assert!(matches!(s.next(), Some((t, When::Now(_))) if t == "due"));
    }

    #[test]
    fn conserva_quello_che_non_parte() {
        let s = scene(0);
        *s.answer.lock().unwrap() = Err(Error::new(Kind::Retry, "giù"));
        s.update("uno", true);
        s.next();
        s.next();
        let saved = s.saved();
        assert_eq!((saved.len(), saved[0].1.attempts), (1, 1));
        assert!(saved[0].1.next > now_ms() + 25_000);
        *s.answer.lock().unwrap() = Ok(());
        s.messages.send(Message::Retry).unwrap();
        assert!(matches!(s.next(), Some((_, When::At(_)))));
        assert!(s.saved().is_empty());
        // Scollegare un account butta i suoi ascolti; un accesso scaduto no.
        *s.answer.lock().unwrap() = Err(Error {
            code: Some(9),
            ..Error::new(Kind::SignedOut, "scaduta")
        });
        s.update("due", true);
        assert_eq!(
            s.expired.recv_timeout(Duration::from_secs(1)).unwrap(),
            "lastfm:prova"
        );
        assert_eq!(s.saved().len(), 1);
        s.messages
            .send(Message::Accounts(Vec::new(), Rules::default()))
            .unwrap();
        assert!(s.saved().is_empty());
    }

    #[test]
    fn non_stampa_le_chiavi() {
        assert!(!format!("{:?}", account()).contains("finta"));
        assert_eq!(
            listenbrainz::api_root(" https://mio.sito/1/ ").as_deref(),
            Some("https://mio.sito/1")
        );
        assert_eq!(
            (
                listenbrainz::api_root("ftp://x"),
                listenbrainz::api_root("").as_deref()
            ),
            (None, Some(listenbrainz::DEFAULT))
        );
    }
}
