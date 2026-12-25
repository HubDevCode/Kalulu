//! Mostra su Discord cosa si ascolta. Con l'account collegato parla col server, come Meld; senza,
//! con il programma di Discord aperto sullo stesso computer.

use kalulu_lang::tr;
mod account;
mod login;

pub use account::User;
pub use login::{Attempt, Problem, RETURN, Tokens};

use kalulu_youtube::elsewhere;
use kalulu_youtube::pages::Song;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{self, Read, Write};
#[cfg(windows)]
use kalulu_windows::pipe::Stream;
#[cfg(unix)]
use std::os::unix::net::UnixStream as Stream;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// L'applicazione registrata su discord.com con cui si mostra lo stato. Il codice è pubblico.
pub const APPLICATION: &str = "1585677389633953834";
/// Discord accetta solo pulsanti `https://`: questa pagina apre `kalulu://`, o scarica Kalulu se manca.
const PAGE: &str = "https://kalulu.vercel.app/ascolta/";
/// Discord accetta cinque aggiornamenti ogni venti secondi.
const PAUSE: Duration = Duration::from_secs(4);
/// In pausa lo stato resta ancora un po', poi sparisce.
const PAUSED: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Button {
    pub enabled: bool,
    pub label: String,
    pub url: String,
}

/// Dove porta un pulsante già pronto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listen {
    YouTube,
    Kalulu,
    Both,
    Nowhere,
}

impl Listen {
    pub const ALL: [Self; 4] = [Self::YouTube, Self::Kalulu, Self::Both, Self::Nowhere];

    pub fn buttons(self) -> [Button; 2] {
        let button = |label: &str, url: &str| Button { enabled: !label.is_empty(), label: label.into(), url: url.into() };
        let (youtube, kalulu) = (button("Listen on YouTube Music", "{song.url}"), button("Listen on Kalulu", "{kalulu.url}"));
        let none = button("", "");
        match self {
            Self::YouTube => [youtube, none],
            Self::Kalulu => [kalulu, none],
            Self::Both => [kalulu, youtube],
            Self::Nowhere => [none.clone(), none],
        }
    }
}

/// Nei testi si possono usare `{song.name}`, `{song.url}`, `{artist.name}`, `{artist.url}`,
/// `{album.name}`, `{album.url}`, `{song.id}` e `{kalulu.url}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub enabled: bool,
    pub artist_icon: bool,
    /// Usa i testi scelti dall'utente invece di quelli normali.
    pub advanced: bool,
    /// 0 gioca, 2 ascolta, 3 guarda, 5 gareggia.
    pub kind: u8,
    pub name: String,
    pub details: String,
    pub state: String,
    pub album: String,
    pub buttons: [Button; 2],
}

impl Default for Options {
    fn default() -> Self {
        Self {
            enabled: false,
            artist_icon: true,
            advanced: false,
            kind: 2,
            name: String::new(),
            details: "{song.name}".into(),
            state: "{artist.name}".into(),
            album: "{album.name}".into(),
            buttons: Listen::YouTube.buttons(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Playing {
    pub song: Song,
    pub artist_icon: Option<String>,
    pub position_ms: u64,
    pub duration_ms: Option<u64>,
    pub speed: f64,
    pub playing: bool,
    /// Sta caricando: non è una pausa.
    pub loading: bool,
}

fn render(template: &str, song: &Song) -> String {
    let artists: Vec<&str> = song.artists.iter().map(|a| a.name.as_str()).collect();
    let song_url = elsewhere::song_page(&song.id).unwrap_or_default();
    let artist_url = song
        .artists
        .first()
        .and_then(|a| a.id.as_ref())
        .map(|id| match elsewhere::is_chinese(id) {
            true => song_url.clone(),
            false => format!("https://music.youtube.com/channel/{id}"),
        });
    let album_id = song.album.as_ref().and_then(|a| a.id.as_ref());
    let album_id = album_id.filter(|id| !elsewhere::is_chinese(id));
    let album_url = album_id.map_or(song_url.clone(), |id| match id.starts_with("MPRE") {
        true => format!("https://music.youtube.com/browse/{id}"),
        false => format!("https://music.youtube.com/playlist?list={id}"),
    });
    let mut text = template.to_string();
    for (name, value) in [
        ("song.name", song.title.as_str()),
        ("song.title", &song.title),
        ("song.url", &song_url),
        ("song.id", &song.id),
        // Un Kalulu più vecchio non saprebbe aprirli.
        ("kalulu.url", &if elsewhere::is_chinese(&song.id) { song_url.clone() } else { format!("{PAGE}?v={}", song.id) }),
        ("video.id", &song.id),
        ("artist.name", &artists.join(", ")),
        ("artist.url", artist_url.as_deref().unwrap_or_default()),
        ("album.name", song.album.as_ref().map_or("", |a| &a.name)),
        ("album.url", &album_url),
    ] {
        text = text
            .replace(&format!("{{{name}}}"), value)
            .replace(&format!("{{{}}}", name.replace('.', "_")), value);
    }
    text
}

/// Lo stato come si vedrà, per l'anteprima.
pub fn preview(options: &Options, playing: &Playing) -> Value {
    activity(options, playing, 0)
}

/// Discord rifiuta i testi troppo lunghi, e quelli di una lettera sola.
fn field(text: &str, max: usize) -> Option<String> {
    let text = text.trim();
    let text = &text[..text.floor_char_boundary(max)];
    match text.chars().count() {
        0 => None,
        1 => Some(format!("{text}\u{200b}")),
        _ => Some(text.into()),
    }
}

fn activity(options: &Options, playing: &Playing, now_ms: u64) -> Value {
    let song = &playing.song;
    let plain = Options::default();
    let texts = if options.advanced { options } else { &plain };
    let or = |text: &str, other: &str| render(if text.is_empty() { other } else { text }, song);
    let details = or(&texts.details, &plain.details);
    let kind = if options.advanced { options.kind } else { plain.kind };
    let mut out = json!({ "type": kind, "instance": false });
    let mut put = |key: &str, value: Option<String>| {
        if let Some(value) = value {
            out[key] = json!(value);
        }
    };
    let name = Some(render(&options.name, song)).filter(|n| options.advanced && !n.trim().is_empty());
    put("name", field(name.as_deref().unwrap_or("Kalulu"), 128));
    put(
        "details",
        field(
            &if playing.playing || playing.loading {
                details
            } else {
                format!("In pausa: {details}")
            },
            128,
        ),
    );
    put("state", field(&or(&texts.state, &plain.state), 128));
    let mut assets = json!({});
    let image = |url: &Option<String>| {
        url.clone()
            .filter(|u| u.len() <= 256 && u.starts_with("https://"))
    };
    if let Some(cover) = image(&song.thumbnail) {
        assets["large_image"] = json!(cover);
        if let Some(album) = field(&or(&texts.album, &plain.album), 128) {
            assets["large_text"] = json!(album);
        }
    }
    if let Some(icon) = image(&playing.artist_icon).filter(|_| options.artist_icon) {
        assets["small_image"] = json!(icon);
        assets["small_text"] = json!(field(&render("{artist.name}", song), 128));
    }
    out["assets"] = assets;
    if playing.playing {
        let speed = playing.speed.max(0.1);
        let start = now_ms.saturating_sub((playing.position_ms as f64 / speed) as u64);
        out["timestamps"] = json!({ "start": start });
        if let Some(duration) = playing.duration_ms.filter(|d| *d > 0) {
            out["timestamps"]["end"] = json!(start + (duration as f64 / speed) as u64);
        }
    }
    let button = |b: &Button| {
        let url = render(&b.url, song);
        let good = b.enabled
            && url.len() <= 512
            && (url.starts_with("https://") || url.starts_with("http://"));
        Some(json!({ "label": field(&render(&b.label, song), 32).filter(|_| good)?, "url": url }))
    };
    // I pulsanti si scelgono anche senza la modalità avanzata.
    let buttons: Vec<Value> = options.buttons.iter().filter_map(button).collect();
    if !buttons.is_empty() {
        out["buttons"] = json!(buttons);
    }
    out
}

/// Quanto può metterci Discord a rispondere.
const ANSWER: Duration = Duration::from_secs(5);

/// Prova uno alla volta i posti dove può ascoltare Discord.
#[cfg(windows)]
fn streams() -> impl Iterator<Item = Stream> {
    (0..10).filter_map(|n| Stream::connect(&format!(r"\\.\pipe\discord-ipc-{n}"), ANSWER).ok())
}

/// Prova uno alla volta i posti dove può ascoltare Discord.
#[cfg(unix)]
fn streams() -> impl Iterator<Item = Stream> {
    sockets().into_iter().filter_map(|path| {
        let stream = Stream::connect(path).ok()?;
        stream.set_read_timeout(Some(ANSWER)).ok()?;
        stream.set_write_timeout(Some(ANSWER)).ok()?;
        Some(stream)
    })
}

#[cfg(unix)]
fn sockets() -> Vec<std::path::PathBuf> {
    use std::path::PathBuf;
    let base = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(|| "/tmp".into(), PathBuf::from);
    let folders = [
        "",
        "app/com.discordapp.Discord",
        "app/dev.vencord.Vesktop",
        "snap.discord",
    ];
    folders
        .iter()
        .flat_map(|f| (0..10).map(move |n| (f, n)))
        .map(|(f, n)| base.join(f).join(format!("discord-ipc-{n}")))
        .filter(|p| p.exists())
        .collect()
}

struct Channel<S>(S);

impl<S: Read + Write> Channel<S> {
    fn send(&mut self, kind: u32, body: &Value) -> io::Result<()> {
        let body = body.to_string();
        let mut frame = [kind.to_le_bytes(), (body.len() as u32).to_le_bytes()].concat();
        frame.extend(body.bytes());
        self.0.write_all(&frame)
    }

    fn receive(&mut self) -> io::Result<Value> {
        loop {
            let mut header = [0; 8];
            self.0.read_exact(&mut header)?;
            let number = |i: usize| {
                u32::from_le_bytes([header[i], header[i + 1], header[i + 2], header[i + 3]])
            };
            let mut body = vec![0; number(4).min(1 << 20) as usize];
            self.0.read_exact(&mut body)?;
            let body: Value = serde_json::from_slice(&body)?;
            match number(0) {
                3 => self.send(4, &body)?,
                2 => {
                    return Err(io::Error::other(
                        body["message"].as_str().unwrap_or("chiuso").to_string(),
                    ));
                }
                _ => return Ok(body),
            }
        }
    }

    fn hello(mut self, application: &str) -> io::Result<Self> {
        self.send(0, &json!({ "v": 1, "client_id": application }))?;
        let ready = self.receive()?;
        if ready["evt"] == "READY" {
            Ok(self)
        } else {
            Err(io::Error::other("accesso rifiutato"))
        }
    }

    fn show(&mut self, activity: Option<&Value>, number: u64) -> io::Result<()> {
        let args = json!({ "pid": std::process::id(), "activity": activity });
        self.send(
            1,
            &json!({ "cmd": "SET_ACTIVITY", "args": args, "nonce": number.to_string() }),
        )?;
        let answer = self.receive()?;
        match answer["evt"].as_str() {
            // La connessione resta buona: solo questo stato non piace.
            Some("ERROR") => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                answer["data"]["message"].to_string(),
            )),
            _ => Ok(()),
        }
    }
}

fn connect(application: &str) -> Option<Channel<Stream>> {
    streams().find_map(|stream| Channel(stream).hello(application).ok())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Off,
    /// Non c'è niente da mostrare, o Discord non risponde ancora.
    Waiting,
    Connected,
}

pub enum Event {
    Status(Status),
    /// Le chiavi sono cambiate: vanno salvate.
    Tokens(Tokens),
    User(User),
    Failed(Problem),
}

enum Order {
    Options(Box<Options>),
    Playing(Option<Box<Playing>>),
    Account(Option<Tokens>),
    Watch(bool),
    Refresh,
    Close(Sender<()>),
}

#[derive(Clone)]
pub struct Discord(Sender<Order>);

impl Discord {
    /// Il ricevitore dice che cosa succede al collegamento.
    pub fn new() -> (Self, Receiver<Event>) {
        let (sender, orders) = channel();
        let (events, changes) = channel();
        std::thread::Builder::new()
            .name("kalulu-discord".into())
            .spawn(move || run(&orders, events))
            .expect("impossibile creare un thread");
        (Self(sender), changes)
    }

    fn order(&self, order: Order) {
        self.0.send(order).ok();
    }

    pub fn set_options(&self, options: Options) {
        self.order(Order::Options(Box::new(options)));
    }

    /// Da chiamare quando cambia il brano, si salta, o si mette in pausa.
    pub fn update(&self, playing: Option<Playing>) {
        self.order(Order::Playing(playing.map(Box::new)));
    }

    /// Le chiavi dell'account collegato, o `None` per scollegarlo.
    pub fn set_account(&self, tokens: Option<Tokens>) {
        self.order(Order::Account(tokens));
    }

    /// Kalulu è davanti: senza musica si legge «Navigazione», come in Meld. Vale con l'account.
    pub fn set_watched(&self, watched: bool) {
        self.order(Order::Watch(watched));
    }

    /// Manda di nuovo lo stato, ricollegandosi se serve.
    pub fn refresh(&self) {
        self.order(Order::Refresh);
    }

    /// Toglie lo stato prima di chiudere il programma. Aspetta poco: la chiusura non deve notarsi.
    pub fn close(&self) {
        let (done, wait) = channel();
        self.order(Order::Close(done));
        wait.recv_timeout(Duration::from_millis(750)).ok();
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

struct Session {
    options: Options,
    /// Il brano e quando se n'è saputo: la posizione vale per quel momento.
    playing: Option<(Playing, u64)>,
    paused: Option<Instant>,
    watched: bool,
    account: account::Account,
    local: Local,
    events: Sender<Event>,
    said: Status,
}

fn run(orders: &Receiver<Order>, events: Sender<Event>) {
    let mut session = Session {
        options: Options::default(),
        playing: None,
        paused: None,
        watched: false,
        account: Default::default(),
        local: Default::default(),
        events,
        said: Status::Off,
    };
    loop {
        let wait = session.step();
        match orders.recv_timeout(wait) {
            Ok(order) => session.take(order),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return session.account.close(),
        }
        // Se ne arrivano tanti insieme conta come si finisce.
        while let Ok(order) = orders.try_recv() {
            session.take(order);
        }
    }
}

impl Session {
    fn take(&mut self, order: Order) {
        match order {
            Order::Options(new) => {
                if !new.enabled {
                    self.account.close();
                    self.local = Local::default();
                }
                self.options = *new;
                self.local.tried = None;
            }
            Order::Playing(new) => {
                let stopped = new.as_ref().is_some_and(|p| !p.playing && !p.loading);
                let same = new.as_ref().map(|p| &p.song.id) == self.playing.as_ref().map(|(p, _)| &p.song.id);
                self.paused = stopped.then(|| self.paused.filter(|_| same).unwrap_or_else(Instant::now));
                self.playing = new.map(|p| (*p, now_ms()));
                self.local.tried = None;
            }
            Order::Account(tokens) => {
                self.local = Local::default();
                self.account.sign_in(tokens);
            }
            Order::Watch(watched) => self.watched = watched,
            Order::Refresh => {
                self.account.start_over();
                self.local.shown = None;
                self.local.tried = None;
            }
            Order::Close(done) => {
                self.options.enabled = false;
                self.account.close();
                self.local = Local::default();
                done.send(()).ok();
            }
        }
    }

    /// Porta avanti il collegamento e dice quanto si può dormire.
    fn step(&mut self) -> Duration {
        let mut wait = LONG;
        let mut status = Status::Off;
        if self.options.enabled {
            let left = self.paused.map(|p| PAUSED.saturating_sub(p.elapsed()));
            let expired = left == Some(Duration::ZERO);
            let next = self.playing.as_ref().filter(|_| !expired).map(|(p, at)| activity(&self.options, p, *at));
            wait = left.filter(|_| !expired).unwrap_or(LONG);
            let own = if self.account.signed_in() {
                let browsing = (self.watched && self.playing.is_none()).then(|| json!({ "type": 0, "name": "Kalulu", "state": tr("Browsing") }));
                let own = self.account.step(next.or(browsing).as_ref(), self.watched, &self.events);
                status = self.account.status();
                own
            } else {
                let own = self.local.step(next);
                status = if self.local.channel.is_some() { Status::Connected } else { Status::Waiting };
                own
            };
            wait = wait.min(own);
        }
        if status != self.said {
            self.said = status;
            self.events.send(Event::Status(status)).ok();
        }
        wait
    }
}

const LONG: Duration = Duration::from_secs(3600);
/// Ogni quanto si cerca il programma di Discord.
const SEARCH: Duration = Duration::from_secs(15);

/// Il programma di Discord su questo computer.
#[derive(Default)]
struct Local {
    channel: Option<Channel<Stream>>,
    shown: Option<Value>,
    sent: Option<Instant>,
    tried: Option<Instant>,
    number: u64,
}

impl Local {
    fn step(&mut self, next: Option<Value>) -> Duration {
        let left = |since: Option<Instant>, length: Duration| since.map_or(Duration::ZERO, |s| length.saturating_sub(s.elapsed()));
        if similar(self.shown.as_ref(), next.as_ref()) {
            return LONG;
        }
        if self.channel.is_none() {
            let wait = left(self.tried, SEARCH);
            if wait > Duration::ZERO {
                return wait;
            }
            self.tried = Some(Instant::now());
            self.channel = connect(APPLICATION);
        }
        let Some(open) = &mut self.channel else { return SEARCH };
        let wait = left(self.sent, PAUSE);
        if wait > Duration::ZERO {
            return wait;
        }
        self.number += 1;
        self.sent = Some(Instant::now());
        match open.show(next.as_ref(), self.number) {
            Ok(()) => self.shown = next,
            Err(e) if e.kind() == io::ErrorKind::InvalidData => self.shown = next,
            Err(_) => {
                (self.channel, self.shown) = (None, None);
                return left(self.tried, SEARCH);
            }
        }
        LONG
    }
}

/// Uno spostamento sotto il secondo non merita un aggiornamento.
fn similar(a: Option<&Value>, b: Option<&Value>) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return a.is_none() && b.is_none();
    };
    let start = |v: &Value| v["timestamps"]["start"].as_u64();
    let near = match (start(a), start(b)) {
        (Some(a), Some(b)) => a.abs_diff(b) < 1000,
        (a, b) => a == b,
    };
    let rest = |v: &Value| {
        let mut v = v.clone();
        v["timestamps"] = Value::Null;
        v
    };
    near && rest(a) == rest(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalulu_youtube::pages::{AlbumRef, ArtistRef};

    fn playing() -> Playing {
        let song = Song {
            id: "abc".into(),
            title: "Song".into(),
            artists: vec![
                ArtistRef {
                    id: Some("UC1".into()),
                    name: "Uno".into(),
                },
                ArtistRef {
                    id: None,
                    name: "Due".into(),
                },
            ],
            album: Some(AlbumRef {
                id: Some("MPRE1".into()),
                name: "Disco".into(),
            }),
            thumbnail: Some("https://esempio.it/c.jpg".into()),
            ..Default::default()
        };
        Playing {
            song,
            artist_icon: None,
            position_ms: 10_000,
            duration_ms: Some(60_000),
            speed: 2.0,
            playing: true,
            loading: false,
        }
    }

    #[test]
    fn stato_mostrato() {
        let shown = activity(&Options::default(), &playing(), 100_000);
        assert_eq!(
            (&shown["details"], &shown["state"]),
            (&json!("Song"), &json!("Uno, Due"))
        );
        assert_eq!(
            shown["timestamps"],
            json!({ "start": 95_000, "end": 125_000 })
        );
        assert_eq!(
            shown["buttons"],
            json!([{ "label": "Listen on YouTube Music", "url": "https://music.youtube.com/watch?v=abc" }])
        );
        let advanced = Options {
            advanced: true,
            details: "{song_name} · {album.name}".into(),
            state: "X".into(),
            ..Default::default()
        };
        let paused = activity(
            &advanced,
            &Playing {
                playing: false,
                ..playing()
            },
            0,
        );
        assert_eq!(
            (&paused["details"], &paused["state"]),
            (&json!("In pausa: Song · Disco"), &json!("X\u{200b}"))
        );
        assert!(paused.get("timestamps").is_none());
        assert!(similar(
            Some(&shown),
            Some(&activity(&Options::default(), &playing(), 100_500))
        ));
        assert!(!similar(
            Some(&shown),
            Some(&activity(&Options::default(), &playing(), 110_000))
        ));
    }

    #[test]
    fn parla_con_discord() {
        #[cfg(unix)]
        let (ours, theirs) = Stream::pair().unwrap();
        #[cfg(windows)]
        let (ours, theirs) = {
            let name = format!(r"\\.\pipe\kalulu-prova-discord-{}", std::process::id());
            let mut listener = kalulu_windows::pipe::Listener::bind(&name).unwrap();
            let ours = Stream::connect(&name, ANSWER).unwrap();
            (ours, listener.accept(ANSWER).unwrap())
        };
        let fake = std::thread::spawn(move || {
            let mut discord = Channel(theirs);
            let hello = discord.receive().unwrap();
            discord.send(3, &json!({ "ping": 1 })).unwrap();
            discord.send(1, &json!({ "evt": "READY" })).unwrap();
            assert_eq!(discord.receive().unwrap()["ping"], 1);
            let set = discord.receive().unwrap();
            discord.send(1, &json!({ "evt": null })).unwrap();
            (hello, set)
        });
        let mut channel = Channel(ours).hello("42").unwrap();
        channel.show(Some(&json!({ "details": "a" })), 1).unwrap();
        let (hello, set) = fake.join().unwrap();
        assert_eq!(
            (&hello["client_id"], &set["cmd"]),
            (&json!("42"), &json!("SET_ACTIVITY"))
        );
        assert_eq!(set["args"]["activity"]["details"], "a");
    }

    #[test]
    fn the_button_can_open_kalulu() {
        let song = Song { id: "R93xV3v718s".into(), title: "Waves".into(), ..Default::default() };
        let playing = Playing { song, artist_icon: None, position_ms: 0, duration_ms: None, speed: 1.0, playing: true, loading: false };
        let shown = |listen: Listen| preview(&Options { buttons: listen.buttons(), ..Default::default() }, &playing)["buttons"].clone();
        let kalulu = json!({ "label": "Listen on Kalulu", "url": "https://kalulu.vercel.app/ascolta/?v=R93xV3v718s" });
        assert_eq!(shown(Listen::Kalulu), json!([kalulu]));
        assert_eq!(shown(Listen::Both)[0], kalulu);
        assert_eq!(shown(Listen::Both).as_array().unwrap().len(), 2);
        assert!(shown(Listen::Nowhere).is_null());
    }
}
