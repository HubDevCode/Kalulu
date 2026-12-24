//! Mostra su Discord cosa si ascolta, parlando con il programma aperto sullo stesso computer:
//! non serve nessun accesso. Serve il codice di un'app registrata su discord.com/developers.

use kalulu_youtube::pages::Song;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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

/// Nei testi si possono usare `{song.name}`, `{song.url}`, `{artist.name}`, `{artist.url}`,
/// `{album.name}`, `{album.url}` e `{song.id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub enabled: bool,
    pub application_id: String,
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
        let button = |label: &str, url: &str| Button {
            enabled: true,
            label: label.into(),
            url: url.into(),
        };
        Self {
            enabled: false,
            application_id: String::new(),
            artist_icon: true,
            advanced: false,
            kind: 2,
            name: String::new(),
            details: "{song.name}".into(),
            state: "{artist.name}".into(),
            album: "{album.name}".into(),
            buttons: [
                button("Ascolta su YouTube Music", "{song.url}"),
                Button {
                    enabled: false,
                    ..button("", "")
                },
            ],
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
    let artist_url = song
        .artists
        .first()
        .and_then(|a| a.id.as_ref())
        .map(|id| format!("https://music.youtube.com/channel/{id}"));
    let song_url = format!("https://music.youtube.com/watch?v={}", song.id);
    let album_id = song.album.as_ref().and_then(|a| a.id.as_ref());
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
    let mut out = json!({ "type": options.kind, "instance": false });
    let mut put = |key: &str, value: Option<String>| {
        if let Some(value) = value {
            out[key] = json!(value);
        }
    };
    put("name", field(&render(&options.name, song), 128));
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
    let buttons: Vec<Value> = texts.buttons.iter().filter_map(button).collect();
    if !buttons.is_empty() {
        out["buttons"] = json!(buttons);
    }
    out
}

fn sockets() -> Vec<PathBuf> {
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

fn connect(application: &str) -> Option<Channel<UnixStream>> {
    sockets().into_iter().find_map(|path| {
        let stream = UnixStream::connect(path).ok()?;
        stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
        stream
            .set_write_timeout(Some(Duration::from_secs(5)))
            .ok()?;
        Channel(stream).hello(application).ok()
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Off,
    /// Discord non è aperto, o il codice dell'app non è valido.
    Waiting,
    Connected,
}

enum Message {
    Options(Box<Options>),
    Playing(Option<Box<Playing>>),
}

pub struct Discord(Sender<Message>);

impl Discord {
    /// Il ricevitore dice quando cambia lo stato della connessione.
    pub fn new() -> (Self, Receiver<Status>) {
        let (sender, messages) = channel();
        let (status, changes) = channel();
        std::thread::spawn(move || run(&messages, &status));
        (Self(sender), changes)
    }

    pub fn set_options(&self, options: Options) {
        self.0.send(Message::Options(Box::new(options))).ok();
    }

    /// Da chiamare quando cambia il brano, si salta, o si mette in pausa.
    pub fn update(&self, playing: Option<Playing>) {
        self.0.send(Message::Playing(playing.map(Box::new))).ok();
    }
}

fn run(messages: &Receiver<Message>, status: &Sender<Status>) {
    let mut options = Options::default();
    let mut playing: Option<Playing> = None;
    let mut paused: Option<Instant> = None;
    let mut channel: Option<Channel<UnixStream>> = None;
    let (mut shown, mut dirty) = (None::<Value>, false);
    let (mut last_sent, mut last_try): (Option<Instant>, Option<Instant>) = (None, None);
    let (mut said, mut number) = (Status::Off, 0);
    loop {
        let on = options.enabled && !options.application_id.is_empty();
        let now = if !on {
            Status::Off
        } else if channel.is_some() {
            Status::Connected
        } else {
            Status::Waiting
        };
        if now != said {
            said = now;
            status.send(now).ok();
        }
        let left = |since: Option<Instant>, length: Duration| {
            since.map_or(Duration::ZERO, |s| length.saturating_sub(s.elapsed()))
        };
        let mut wait = Duration::from_secs(3600);
        if on && dirty {
            let pause = if channel.is_some() {
                left(last_sent, PAUSE)
            } else {
                left(last_try, Duration::from_secs(15))
            };
            wait = wait.min(pause);
        }
        if paused.is_some() {
            wait = wait.min(left(paused, PAUSED));
        }
        match messages.recv_timeout(wait) {
            Ok(Message::Options(new)) => {
                if new.application_id != options.application_id || !new.enabled {
                    channel = None;
                    shown = None;
                }
                options = *new;
                (dirty, last_try) = (true, None);
                continue;
            }
            Ok(Message::Playing(new)) => {
                let stopped = new.as_ref().is_some_and(|p| !p.playing && !p.loading);
                let same = new.as_ref().map(|p| &p.song.id) == playing.as_ref().map(|p| &p.song.id);
                paused = stopped.then(|| paused.filter(|_| same).unwrap_or_else(Instant::now));
                playing = new.map(|p| *p);
                dirty = true;
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if paused.is_some_and(|p| p.elapsed() >= PAUSED) {
            (playing, paused, dirty) = (None, None, true);
        }
        if !on || !dirty {
            continue;
        }
        if channel.is_none() {
            if left(last_try, Duration::from_secs(15)) > Duration::ZERO {
                continue;
            }
            last_try = Some(Instant::now());
            channel = connect(&options.application_id);
        }
        let Some(open) = &mut channel else { continue };
        if left(last_sent, PAUSE) > Duration::ZERO {
            continue;
        }
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let next = playing.as_ref().map(|p| activity(&options, p, now_ms));
        dirty = false;
        if similar(shown.as_ref(), next.as_ref()) {
            continue;
        }
        number += 1;
        last_sent = Some(Instant::now());
        match open.show(next.as_ref(), number) {
            Ok(()) => shown = next,
            Err(e) if e.kind() == io::ErrorKind::InvalidData => shown = next,
            Err(_) => (channel, shown, dirty) = (None, None, true),
        }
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
            title: "Brano".into(),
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
            (&json!("Brano"), &json!("Uno, Due"))
        );
        assert_eq!(
            shown["timestamps"],
            json!({ "start": 95_000, "end": 125_000 })
        );
        assert_eq!(
            shown["buttons"],
            json!([{ "label": "Ascolta su YouTube Music", "url": "https://music.youtube.com/watch?v=abc" }])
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
            (&json!("In pausa: Brano · Disco"), &json!("X\u{200b}"))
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
        let (ours, theirs) = UnixStream::pair().unwrap();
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
}
