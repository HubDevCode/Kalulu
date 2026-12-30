//! Apparecchi finti su questo computer: scaricano davvero il brano e rispondono come quelli veri.
//! In `prove/` ci sono un certificato e una chiave fatti apposta, che non servono ad altro.

use crate::*;
use kalulu_player::cache::Meta;
use kalulu_player::library::{Library, More, OpenError};
use kalulu_player::{Settings, Silent, Status};
use kalulu_youtube::pages::Song;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::AtomicBool;

/// Brani finti: il codice dice che file sono, "opus" non lo sanno suonare tutti.
struct Shelf {
    dir: tempfile::TempDir,
}

impl Library for Shelf {
    fn open(&self, song: &Song, _: &HashSet<String>) -> Result<Opened, OpenError> {
        let path = self.dir.path().join(&song.id);
        std::fs::write(&path, wav(60)).unwrap();
        let kind = if song.id == "opus" {
            "audio/webm"
        } else {
            "audio/wav"
        };
        let meta = Meta {
            duration_ms: 60_000,
            mime_type: kind.into(),
            ..Default::default()
        };
        let body = Body::File(path);
        Ok(Opened { meta, body })
    }
    fn radio(&self, _: &Song) -> Result<More, OpenError> {
        Ok(More::default())
    }
    fn radio_more(&self, _: &str) -> Result<More, OpenError> {
        Ok(More::default())
    }
    fn list_more(&self, _: &str) -> Result<More, OpenError> {
        Ok(More::default())
    }
}

/// Un file WAV a 8000 Hz, con un tono.
fn wav(seconds: u32) -> Vec<u8> {
    let len = seconds * 8000;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + len).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend(8000u32.to_le_bytes());
    out.extend(8000u32.to_le_bytes());
    out.extend(b"\x01\0\x08\0data");
    out.extend(len.to_le_bytes());
    out.extend((0..len).map(|i| if i / 20 % 2 == 0 { 100 } else { 156 }));
    out
}

pub struct Scene {
    pub player: Player,
    pub caster: Caster,
}

pub fn scene(ids: &str) -> Scene {
    let dir = tempfile::tempdir().unwrap();
    let settings = Settings {
        autoplay: false,
        ..Default::default()
    };
    let output = Box::new(Silent::new(1.0, false));
    let player = Player::new(Arc::new(Shelf { dir }), output, settings);
    let songs = ids.split(' ').map(|id| Song {
        id: id.into(),
        title: format!("Titolo di {id}"),
        ..Default::default()
    });
    player.play(songs.collect(), 0, None);
    let caster = Caster::new(player.clone(), 0, None);
    let scene = Scene { player, caster };
    scene.wait("suona qui", |s| s.player.state().status == Status::Playing);
    scene
}

impl Scene {
    pub fn wait(&self, what: &str, done: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            let state = (self.caster.state(), self.player.state().status.clone());
            assert!(
                start.elapsed() < Duration::from_secs(12),
                "{what}: {state:?}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn song(&self) -> String {
        self.player
            .state()
            .song
            .clone()
            .map_or_else(String::new, |s| s.id)
    }

    pub fn is_playing(&self) -> bool {
        self.player.state().status == Status::Playing
    }

    fn connect(&self, protocol: Protocol, port: u16) {
        self.caster.connect(&Device {
            id: "prova".into(),
            name: "Prova".into(),
            protocol,
            host: [127, 0, 0, 1].into(),
            port,
            description: Some(format!("http://127.0.0.1:{port}/descrizione.xml")),
        });
        self.wait("collegato", |s| {
            s.caster.state().connection != Connection::Connecting
        });
    }
}

/// Quello che l'apparecchio finto sta facendo.
#[derive(Default)]
struct Screen {
    url: String,
    title: String,
    bytes: usize,
    playing: bool,
    position: f64,
    volume: f64,
    /// Da raccontare: è finito, l'hanno spento, hanno cambiato volume…
    say: Vec<Value>,
    loads: u32,
}

type Shown = Arc<Mutex<Screen>>;

fn fetch(url: &str) -> usize {
    let mut response = ureq::get(url).call().unwrap();
    response.body_mut().read_to_vec().unwrap().len()
}

fn frame(stream: &mut impl Read, big: bool) -> Option<Vec<u8>> {
    let mut len = [0; 4];
    stream.read_exact(&mut len).ok()?;
    let len = if big {
        u32::from_be_bytes(len)
    } else {
        u32::from_le_bytes(len)
    };
    let mut body = vec![0; len as usize];
    stream.read_exact(&mut body).ok()?;
    Some(body)
}

// ---- FCast ----

fn fcast(shown: Shown) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut writer = stream.try_clone().unwrap();
        let told = shown.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(10));
                for value in std::mem::take(&mut told.lock().unwrap().say) {
                    let code = value["op"].as_u64().unwrap() as u8;
                    let body = value["body"].to_string();
                    let mut packet = (body.len() as u32 + 1).to_le_bytes().to_vec();
                    packet.push(code);
                    packet.extend(body.bytes());
                    if writer.write_all(&packet).is_err() {
                        return;
                    }
                }
            }
        });
        while let Some(packet) = frame(&mut stream, false) {
            let body: Value = serde_json::from_slice(&packet[1..]).unwrap_or_default();
            let mut s = shown.lock().unwrap();
            match packet[0] {
                11 => s.say.push(json!({"op": 11, "body": {"version": 3}})),
                1 => {
                    s.url = body["url"].as_str().unwrap().into();
                    s.title = body["metadata"]["title"].as_str().unwrap().into();
                    s.position = body["time"].as_f64().unwrap();
                    (s.playing, s.loads) = (true, s.loads + 1);
                    s.bytes = fetch(&s.url);
                }
                2 => s.playing = false,
                3 => s.playing = true,
                5 => s.position = body["time"].as_f64().unwrap(),
                8 => s.volume = body["volume"].as_f64().unwrap(),
                _ => continue,
            }
            if matches!(packet[0], 1..=5) {
                let state = if s.playing { 1 } else { 2 };
                let update = json!({"state": state, "time": s.position, "duration": 60.0});
                s.say.push(json!({"op": 6, "body": update}));
            }
        }
    });
    port
}

#[test]
fn la_coda_va_avanti_sull_apparecchio() {
    let shown = Shown::default();
    let s = scene("uno due");
    s.player.seek(20_000);
    s.connect(Protocol::Fcast, fcast(shown.clone()));
    s.wait("suona là", |s| {
        s.is_playing() && shown.lock().unwrap().loads == 1
    });
    {
        let shown = shown.lock().unwrap();
        assert!(shown.position >= 20.0 && shown.title == "Titolo di uno");
        assert_eq!(shown.bytes, 44 + 60 * 8000);
    }
    let position = s.player.position().ms;
    assert!((20_000..30_000).contains(&position), "{position}");

    s.player.pause();
    s.wait("pausa", |_| !shown.lock().unwrap().playing);
    s.player.seek(5_000);
    s.wait("salto", |_| shown.lock().unwrap().position == 5.0);
    s.player.set_volume(0.25);
    s.wait("volume", |_| shown.lock().unwrap().volume == 0.25);
    s.player.resume();
    s.wait("riprende", |s| {
        shown.lock().unwrap().playing && s.is_playing()
    });

    // Qualcuno usa il telecomando.
    let update =
        |state: i64| json!({"op": 6, "body": {"state": state, "time": 6.0, "duration": 60.0}});
    std::thread::sleep(Duration::from_millis(300));
    shown.lock().unwrap().say.push(update(2));
    s.wait("pausa di là", |s| !s.player.state().playing);
    shown.lock().unwrap().say.push(update(1));
    s.wait("riprende di là", |s| s.player.state().playing);
    shown
        .lock()
        .unwrap()
        .say
        .push(json!({"op": 7, "body": {"volume": 0.5}}));
    s.wait("volume di là", |s| s.player.state().volume == 0.5);

    let url = shown.lock().unwrap().url.clone();
    let end = json!({"event": {"type": 1, "item": {"url": url}}});
    shown
        .lock()
        .unwrap()
        .say
        .push(json!({"op": 19, "body": end}));
    s.wait("il prossimo", |s| {
        s.song() == "due" && s.is_playing() && shown.lock().unwrap().title == "Titolo di due"
    });
    // Il brano di prima non si può più scaricare.
    assert!(ureq::get(&url).call().is_err());

    s.player.seek(30_000);
    s.wait("salto", |_| shown.lock().unwrap().position == 30.0);
    s.caster.disconnect();
    s.wait("torna qui", |s| {
        s.caster.state().connection == Connection::Off && s.is_playing()
    });
    assert!(s.player.position().ms >= 30_000 && s.player.state().volume == 1.0);
    assert_eq!(s.caster.state().problem, None);
}

// ---- Google Cast ----

fn text(out: &mut Vec<u8>, field: u8, value: &str) {
    out.push(field << 3 | 2);
    let mut len = value.len();
    while len > 0x7f {
        out.push(len as u8 | 0x80);
        len >>= 7;
    }
    out.push(len as u8);
    out.extend(value.bytes());
}

/// Legge solo i campi di testo: qui sono sempre nell'ordine giusto.
fn fields(bytes: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let kind = bytes[at] & 7;
        at += 1;
        let (mut value, mut shift) = (0usize, 0);
        loop {
            let byte = bytes[at];
            at += 1;
            value |= usize::from(byte & 0x7f) << shift;
            shift += 7;
            if byte & 0x80 == 0 {
                break;
            }
        }
        if kind == 2 {
            out.push(String::from_utf8(bytes[at..at + value].to_vec()).unwrap());
            at += value;
        }
    }
    out
}

fn google(shown: Shown) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let certificate = include_bytes!("prove/certificato.der").to_vec().into();
    let key =
        rustls::pki_types::PrivatePkcs8KeyDer::from(include_bytes!("prove/chiave.der").to_vec());
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key.into())
        .unwrap();
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_millis(10)))
            .unwrap();
        let connection = rustls::ServerConnection::new(Arc::new(config)).unwrap();
        let mut stream = rustls::StreamOwned::new(connection, stream);
        let mut buffer = Vec::new();
        let mut running = false;
        loop {
            let mut chunk = [0; 4096];
            match stream.read(&mut chunk) {
                Ok(0) => return,
                Ok(n) => buffer.extend(&chunk[..n]),
                Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
                Err(_) => return,
            }
            let mut answers: Vec<(String, Value)> = Vec::new();
            for value in std::mem::take(&mut shown.lock().unwrap().say) {
                answers.push(("*".into(), value));
            }
            while buffer.len() >= 4 {
                let len = u32::from_be_bytes(buffer[..4].try_into().unwrap()) as usize;
                if buffer.len() < 4 + len {
                    break;
                }
                let message = fields(&buffer[4..4 + len]);
                buffer.drain(..4 + len);
                let body: Value = serde_json::from_str(&message[3]).unwrap();
                let mut s = shown.lock().unwrap();
                let apps = if running {
                    json!([{"appId": "CC1AD845", "transportId": "canale", "sessionId": "app"}])
                } else {
                    json!([])
                };
                let mut answer = match body["type"].as_str().unwrap() {
                    "GET_STATUS" if message[1] == "receiver-0" => {
                        json!({"type": "RECEIVER_STATUS", "status": {"applications": apps, "volume": {"level": 0.75}}})
                    }
                    "LAUNCH" => {
                        running = true;
                        json!({"type": "RECEIVER_STATUS", "status": {"applications":
                            [{"appId": "CC1AD845", "transportId": "canale", "sessionId": "app"}]}})
                    }
                    "LOAD" => {
                        assert_eq!(
                            (&*message[1], &body["sessionId"]),
                            ("canale", &json!("app"))
                        );
                        s.url = body["media"]["contentId"].as_str().unwrap().into();
                        s.title = body["media"]["metadata"]["title"].as_str().unwrap().into();
                        s.position = body["currentTime"].as_f64().unwrap();
                        s.loads += 1;
                        s.bytes = fetch(&s.url);
                        if s.title.ends_with("rotto") {
                            json!({"type": "LOAD_FAILED"})
                        } else {
                            json!({"type": "MEDIA_STATUS", "status": [{"mediaSessionId": s.loads,
                                "playerState": "PLAYING", "currentTime": s.position}]})
                        }
                    }
                    "PING" => json!({"type": "PONG"}),
                    _ => continue,
                };
                answer["requestId"] = body["requestId"].clone();
                answers.push((message[0].clone(), answer));
            }
            for (to, payload) in answers {
                let mut out = vec![8, 0];
                text(&mut out, 2, "receiver-0");
                text(&mut out, 3, &to);
                text(&mut out, 4, "urn:x-cast:prova");
                out.extend([40, 0]);
                text(&mut out, 6, &payload.to_string());
                stream.write_all(&(out.len() as u32).to_be_bytes()).unwrap();
                stream.write_all(&out).unwrap();
            }
        }
    });
    port
}

fn status(session: u32, state: &str, reason: &str) -> Value {
    json!({"type": "MEDIA_STATUS", "status": [{"mediaSessionId": session,
        "playerState": state, "idleReason": reason, "currentTime": 7.0}]})
}

#[test]
fn chromecast_dal_lancio_a_quando_lo_spengono() {
    let shown = Shown::default();
    let s = scene("uno due tre");
    s.connect(Protocol::GoogleCast, google(shown.clone()));
    s.wait("suona là", |s| {
        s.is_playing() && shown.lock().unwrap().loads == 1
    });
    assert_eq!(s.player.state().volume, 0.75);
    assert_eq!(shown.lock().unwrap().bytes, 44 + 60 * 8000);
    shown
        .lock()
        .unwrap()
        .say
        .push(status(1, "IDLE", "FINISHED"));
    s.wait("il prossimo", |s| s.song() == "due" && s.is_playing());
    // Una notizia in ritardo del brano di prima non conta.
    shown
        .lock()
        .unwrap()
        .say
        .push(status(1, "IDLE", "FINISHED"));
    shown.lock().unwrap().say.push(status(2, "PLAYING", ""));
    s.wait("posizione", |s| {
        (7_000..9_000).contains(&s.player.position().ms)
    });
    assert_eq!(s.song(), "due");
    // Un altro telefono apre un'altra app: la musica continua qui.
    let gone =
        json!({"type": "RECEIVER_STATUS", "status": {"applications": [{"sessionId": "altra"}]}});
    shown.lock().unwrap().say.push(gone);
    s.wait("spento", |s| {
        s.caster.state().connection == Connection::Off && s.is_playing()
    });
    assert_eq!(s.caster.state().problem, Some(Problem::PlaybackFailed));
    assert!(s.song() == "due" && s.player.position().ms >= 7_000);
}

#[test]
fn un_brano_rifiutato_riporta_la_musica_qui() {
    let shown = Shown::default();
    let s = scene("rotto");
    s.connect(Protocol::GoogleCast, google(shown.clone()));
    s.wait("rifiutato", |s| {
        s.caster.state().problem == Some(Problem::PlaybackFailed) && s.is_playing()
    });
    assert_eq!(shown.lock().unwrap().loads, 2);
}

// ---- DLNA ----

/// Una TV che da ferma non salta, come le Samsung.
fn dlna(shown: Shown, simple: bool) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let transitioning = AtomicBool::new(false);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream: TcpStream = stream.unwrap();
            let mut input = BufReader::new(stream.try_clone().unwrap());
            let (mut action, mut len) = (String::new(), 0);
            loop {
                let mut line = String::new();
                input.read_line(&mut line).unwrap();
                let line = line.trim().to_lowercase();
                if line.is_empty() {
                    break;
                } else if let Some(name) = line.strip_prefix("soapaction:") {
                    action = name.rsplit('#').next().unwrap().replace('"', "");
                } else if let Some(n) = line.strip_prefix("content-length:") {
                    len = n.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; len];
            input.read_exact(&mut body).unwrap();
            let body = String::from_utf8(body).unwrap();
            let tag = |name: &str| {
                let start = body.split_once(&format!("<{name}>")).map(|p| p.1);
                start
                    .map_or("", |s| s.split_once("</").unwrap().0)
                    .to_owned()
            };
            let mut s = shown.lock().unwrap();
            let mut status = "200 OK";
            let answer = match action.as_str() {
                "" => "<root><device><friendlyName>TV</friendlyName><UDN>tv</UDN><service><serviceType>urn:x:service:AVTransport:1</serviceType><controlURL>/a</controlURL></service><service><serviceType>urn:x:service:RenderingControl:1</serviceType><controlURL>/r</controlURL></service></device></root>".into(),
                "setavtransporturi" if simple && body.contains("upnp:albumArtURI") | body.contains("DLNA.ORG_OP") => {
                    status = "500 No";
                    String::new()
                }
                "setavtransporturi" => {
                    (s.url, s.playing, s.position) = (tag("CurrentURI"), false, 0.0);
                    s.loads += 1;
                    s.bytes = fetch(&s.url);
                    "<r/>".into()
                }
                "play" => {
                    s.playing = true;
                    transitioning.store(true, Relaxed);
                    "<r/>".into()
                }
                "pause" => {
                    s.playing = false;
                    "<r/>".into()
                }
                "seek" if !s.playing => {
                    status = "500 No";
                    "<s:E xmlns:s='x'><errorCode>701</errorCode><errorDescription>Transition not available</errorDescription></s:E>".into()
                }
                "seek" => {
                    let time = tag("Target");
                    let mut parts = time.split(':').map(|p| p.parse::<f64>().unwrap());
                    s.position = parts.next().unwrap() * 3600.0 + parts.next().unwrap() * 60.0 + parts.next().unwrap();
                    "<r/>".into()
                }
                "gettransportinfo" => {
                    let state = if s.playing { "PLAYING" } else { "STOPPED" };
                    format!("<r><CurrentTransportState>{state}</CurrentTransportState><CurrentTransportStatus>OK</CurrentTransportStatus></r>")
                }
                "getpositioninfo" => format!(
                    "<r><RelTime>0:00:{:02}</RelTime><TrackDuration>0:01:00</TrackDuration><TrackURI>{}</TrackURI></r>",
                    s.position as u32, s.url
                ),
                "getvolume" => format!("<r><CurrentVolume>{}</CurrentVolume></r>", s.volume as u32),
                "setvolume" => {
                    s.volume = tag("DesiredVolume").parse().unwrap();
                    "<r/>".into()
                }
                _ => "<r/>".into(),
            };
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            )
            .unwrap();
        }
    });
    port
}

#[test]
fn una_tv_dlna_che_salta_solo_mentre_suona() {
    let shown = Shown::default();
    shown.lock().unwrap().volume = 40.0;
    let s = scene("uno due opus");
    s.player.seek(20_000);
    s.connect(Protocol::Dlna, dlna(shown.clone(), true));
    s.wait("suona là", |s| {
        s.is_playing() && shown.lock().unwrap().position >= 20.0
    });
    assert_eq!(s.player.state().volume, 0.4);
    assert_eq!(shown.lock().unwrap().bytes, 44 + 60 * 8000);
    s.player.set_volume(0.29);
    s.wait("volume", |_| shown.lock().unwrap().volume == 29.0);
    // Vicino alla fine si ferma: è finito.
    shown.lock().unwrap().position = 59.0;
    s.wait("posizione", |s| s.player.position().ms >= 59_000);
    shown.lock().unwrap().playing = false;
    s.wait("il prossimo", |s| s.song() == "due" && s.is_playing());
    assert_eq!(shown.lock().unwrap().loads, 2);
    // Opus non lo sa suonare: si continua qui.
    s.player.next();
    s.wait("non va", |s| {
        s.caster.state().problem == Some(Problem::Unsupported)
    });
    s.wait("suona qui", |s| s.song() == "opus" && s.is_playing());
}

#[test]
fn in_pausa_il_salto_aspetta_che_suoni() {
    let shown = Shown::default();
    let s = scene("uno");
    s.player.seek(30_000);
    s.player.pause();
    s.wait("pausa", |s| s.player.state().status == Status::Paused);
    s.connect(Protocol::Dlna, dlna(shown.clone(), false));
    s.wait("caricato", |_| shown.lock().unwrap().loads == 1);
    std::thread::sleep(Duration::from_millis(200));
    assert!(!shown.lock().unwrap().playing);
    s.player.resume();
    s.wait("salta", |_| shown.lock().unwrap().position >= 30.0);
}

#[test]
fn senza_musica_o_in_una_stanza_non_si_trasmette() {
    let s = scene("uno");
    s.connect(Protocol::Fcast, 9);
    s.wait("non risponde", |s| {
        s.caster.state().problem == Some(Problem::ConnectionFailed)
    });
    assert!(s.is_playing());

    let shown = Shown::default();
    s.connect(Protocol::Fcast, fcast(shown.clone()));
    s.wait("suona là", |_| shown.lock().unwrap().loads == 1);
    s.player.enter_room(None);
    s.wait("torna qui", |s| {
        s.caster.state().connection == Connection::Off && s.is_playing()
    });
    s.connect(Protocol::Fcast, 9);
    s.wait("in stanza", |s| {
        s.caster.state().problem == Some(Problem::InRoom)
    });
    s.player.leave_room();
    s.player.stop();
    s.wait("fermo", |s| s.player.state().song.is_none());
    s.connect(Protocol::Fcast, 9);
    s.wait("niente", |s| {
        s.caster.state().problem == Some(Problem::NoMusic)
    });
}
