//! Google Cast: Chromecast, Google Home e TV con Cast dentro.

use kalulu_lang::tr;
use crate::session::{Media, Now, Session, abandoned, invalid};
use crate::wire::Wire;
use serde_json::{Value, json};
use std::io;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

const MAX_MESSAGE: usize = 512 << 10;
const RECEIVER: &str = "receiver-0";
/// Il ricevitore di Google che suona qualsiasi indirizzo.
const APP: &str = "CC1AD845";
const CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";
const HEARTBEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
const CONTROL: &str = "urn:x-cast:com.google.cast.receiver";
const MEDIA: &str = "urn:x-cast:com.google.cast.media";
const COMMAND: Duration = Duration::from_secs(8);
const LAUNCH: Duration = Duration::from_secs(12);
/// Prima di rispondere l'apparecchio scarica l'inizio del brano.
const LOAD: Duration = Duration::from_secs(25);
const PING: Duration = Duration::from_secs(5);
const STATUS: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Default, PartialEq)]
struct Message {
    source: String,
    destination: String,
    namespace: String,
    payload: String,
}

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value > 0x7f {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn read_varint(input: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for index in 0..10 {
        let (byte, rest) = input.split_first()?;
        *input = rest;
        if index == 9 && *byte > 1 {
            return None;
        }
        value |= u64::from(byte & 0x7f) << (index * 7);
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

impl Message {
    /// `CastMessage` in protobuf: versione, da chi, a chi, argomento, tipo e testo.
    fn encode(&self) -> Vec<u8> {
        let mut out = vec![1 << 3, 0];
        let mut text = |field: u8, value: &str| {
            out.push(field << 3 | 2);
            varint(&mut out, value.len() as u64);
            out.extend(value.as_bytes());
        };
        text(2, &self.source);
        text(3, &self.destination);
        text(4, &self.namespace);
        text(6, &self.payload);
        out.extend([5 << 3, 0]);
        out
    }

    fn decode(mut input: &[u8]) -> Option<Self> {
        let mut message = Self::default();
        let mut binary = false;
        while !input.is_empty() {
            let tag = read_varint(&mut input).filter(|t| (8..=u64::from(u32::MAX)).contains(t))?;
            match (tag >> 3, tag & 7) {
                (field, 0) => {
                    let value = read_varint(&mut input)?;
                    binary |= field == 5 && value != 0;
                }
                (field, 2) => {
                    let len = read_varint(&mut input)?;
                    let (bytes, rest) = input.split_at_checked(usize::try_from(len).ok()?)?;
                    input = rest;
                    let place = match field {
                        2 => &mut message.source,
                        3 => &mut message.destination,
                        4 => &mut message.namespace,
                        6 => &mut message.payload,
                        _ => continue,
                    };
                    *place = String::from_utf8_lossy(bytes).into_owned();
                }
                _ => return None,
            }
        }
        // I messaggi non di testo servono solo all'autenticazione, che qui non si usa.
        if binary {
            message.payload.clear();
        }
        Some(message)
    }
}

pub struct Google {
    wire: Wire,
    source: String,
    last_id: i64,
    transport: Option<String>,
    app_session: Option<String>,
    media_session: Option<i64>,
    /// Ascolti di prima: quello che dicono non conta più.
    old_sessions: Vec<i64>,
    loading: bool,
    /// Il ricevitore è stato chiuso, qui o da un altro telefono.
    app_closed: bool,
    now: Now,
    next_ping: Instant,
    next_status: Instant,
}

impl Google {
    pub fn connect(to: SocketAddr) -> io::Result<Self> {
        let wire = Wire::connect(to, true, true, MAX_MESSAGE)?;
        let id = u32::from_ne_bytes(crate::random());
        let mut google = Self {
            wire,
            source: format!("sender-{id}"),
            last_id: 0,
            transport: None,
            app_session: None,
            media_session: None,
            old_sessions: Vec::new(),
            loading: false,
            app_closed: false,
            now: Now::default(),
            next_ping: Instant::now() + PING,
            next_status: Instant::now() + STATUS,
        };
        google.open_channel(RECEIVER)?;
        let status = google.request(CONTROL, RECEIVER, json!({"type": "GET_STATUS"}), COMMAND)?;
        google.on_receiver(&status);
        Ok(google)
    }

    fn open_channel(&mut self, to: &str) -> io::Result<()> {
        self.send(CONNECTION, to, &json!({"type": "CONNECT", "origin": {}}))
    }

    fn send(&mut self, namespace: &str, to: &str, payload: &Value) -> io::Result<()> {
        let message = Message {
            source: self.source.clone(),
            destination: to.into(),
            namespace: namespace.into(),
            payload: payload.to_string(),
        };
        self.wire.send(&message.encode())
    }

    fn send_numbered(&mut self, namespace: &str, to: &str, mut payload: Value) -> io::Result<i64> {
        self.last_id += 1;
        payload["requestId"] = self.last_id.into();
        self.send(namespace, to, &payload)?;
        Ok(self.last_id)
    }

    /// Un comando per il brano che sta suonando.
    fn control(&mut self, mut payload: Value) -> io::Result<()> {
        let (Some(to), Some(media)) = (self.transport.clone(), self.media_session) else {
            return Ok(());
        };
        payload["mediaSessionId"] = media.into();
        self.send_numbered(MEDIA, &to, payload).map(drop)
    }

    fn request(
        &mut self,
        namespace: &str,
        to: &str,
        payload: Value,
        limit: Duration,
    ) -> io::Result<Value> {
        self.request_until(namespace, to, payload, limit, &|| false)
    }

    fn request_until(
        &mut self,
        namespace: &str,
        to: &str,
        payload: Value,
        limit: Duration,
        stop: &dyn Fn() -> bool,
    ) -> io::Result<Value> {
        let id = self.send_numbered(namespace, to, payload)?;
        self.wait(limit, stop, |v| v["requestId"] == id)
    }

    /// Continua a leggere finché non arriva quello che serve.
    fn wait(
        &mut self,
        limit: Duration,
        stop: &dyn Fn() -> bool,
        wanted: impl Fn(&Value) -> bool,
    ) -> io::Result<Value> {
        let start = Instant::now();
        loop {
            match self.read()? {
                Some(payload) if wanted(&payload) => return Ok(payload),
                Some(_) => continue,
                None => {}
            }
            if stop() {
                return Err(abandoned());
            }
            if start.elapsed() > limit {
                return Err(io::ErrorKind::TimedOut.into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Legge un messaggio e ne tiene conto.
    fn read(&mut self) -> io::Result<Option<Value>> {
        let now = Instant::now();
        if now >= self.next_ping {
            // Senza traffico il Wi-Fi chiude il collegamento.
            self.next_ping = now + PING;
            self.send(HEARTBEAT, RECEIVER, &json!({"type": "PING"}))?;
        }
        let Some(bytes) = self.wire.next()? else {
            return Ok(None);
        };
        let message = Message::decode(&bytes).ok_or_else(|| {
            self.wire.alive = false;
            invalid("messaggio illeggibile")
        })?;
        let payload: Value = serde_json::from_str(&message.payload).unwrap_or_default();
        match payload["type"].as_str().unwrap_or_default() {
            "PING" => self.send(HEARTBEAT, &message.source, &json!({"type": "PONG"}))?,
            "RECEIVER_STATUS" => self.on_receiver(&payload),
            "MEDIA_STATUS" if !self.loading => self.on_media(&payload)?,
            "CLOSE" if Some(&message.source) == self.transport.as_ref() => self.app_closed = true,
            _ => {}
        }
        Ok(Some(payload))
    }

    fn on_receiver(&mut self, payload: &Value) {
        let status = &payload["status"];
        if let Some(level) = status["volume"]["level"].as_f64() {
            self.now.volume = (level as f32).clamp(0.0, 1.0);
        }
        if status.is_object() && self.app_session.is_some() {
            let same = |a: &Value| a["sessionId"].as_str() == self.app_session.as_deref();
            let apps = status["applications"].as_array();
            self.app_closed = !apps.is_some_and(|a| a.iter().any(same));
        }
    }

    fn on_media(&mut self, payload: &Value) -> io::Result<()> {
        let status = &payload["status"][0];
        let Some(session) = status["mediaSessionId"]
            .as_i64()
            .filter(|s| !self.old_sessions.contains(s))
        else {
            return Ok(());
        };
        self.media_session = Some(session);
        let state = status["playerState"].as_str().unwrap_or_default();
        let reason = status["idleReason"].as_str().unwrap_or_default();
        if state == "IDLE" && reason == "ERROR" {
            return Err(io::Error::other(tr("the device can't play it")));
        }
        let ms = |v: &Value| v.as_f64().map(|s| (s * 1000.0).max(0.0) as u64);
        let position = ms(&status["currentTime"]).unwrap_or_else(|| self.now.position());
        self.now.playing = matches!(state, "PLAYING" | "BUFFERING" | "LOADING");
        self.now.buffering = matches!(state, "BUFFERING" | "LOADING");
        self.now.set_position(position);
        if let Some(duration) = ms(&status["media"]["duration"]) {
            self.now.duration_ms = duration;
        }
        self.now.ended = state == "IDLE" && reason == "FINISHED";
        Ok(())
    }

    fn find_app(payload: &Value) -> Option<(String, Option<String>)> {
        let apps = payload["status"]["applications"].as_array()?;
        let app = apps.iter().find(|a| a["appId"] == APP)?;
        let text = |key: &str| app[key].as_str().map(String::from);
        Some((text("transportId")?, text("sessionId")))
    }

    /// Usa il ricevitore già aperto o lo fa partire.
    fn open_app(&mut self, stop: &dyn Fn() -> bool) -> io::Result<String> {
        if let Some(transport) = self.transport.clone().filter(|_| !self.app_closed) {
            return Ok(transport);
        }
        (self.app_session, self.media_session) = (None, None);
        let status = json!({"type": "GET_STATUS"});
        let mut answer = self.request(CONTROL, RECEIVER, status, COMMAND)?;
        if Self::find_app(&answer).is_none() {
            let launch = json!({"type": "LAUNCH", "appId": APP});
            self.send_numbered(CONTROL, RECEIVER, launch)?;
            let started = |v: &Value| v["type"] == "LAUNCH_ERROR" || Self::find_app(v).is_some();
            answer = self.wait(LAUNCH, stop, started)?;
        }
        let (transport, session) =
            Self::find_app(&answer).ok_or_else(|| invalid(tr("the receiver won't start")))?;
        self.open_channel(&transport)?;
        (self.transport, self.app_session) = (Some(transport.clone()), session);
        self.app_closed = false;
        Ok(transport)
    }
}

fn describe(media: &Media) -> Value {
    let mut metadata = json!({"metadataType": 3, "title": media.title});
    if let Some(artist) = &media.artist {
        metadata["artist"] = artist.as_str().into();
    }
    if let Some(album) = &media.album {
        metadata["albumName"] = album.as_str().into();
    }
    if let Some(cover) = &media.cover {
        metadata["images"] = json!([{"url": cover}]);
    }
    let mut described = json!({
        "contentId": media.url,
        "streamType": "BUFFERED",
        "contentType": media.mime,
        "metadata": metadata,
    });
    if media.duration_ms > 0 {
        described["duration"] = (media.duration_ms as f64 / 1000.0).into();
    }
    described
}

impl Session for Google {
    fn load(
        &mut self,
        media: &Media,
        position_ms: u64,
        playing: bool,
        stop: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        self.old_sessions.extend(self.media_session.take());
        self.now = Now::starting(media, position_ms, playing, self.now.volume);
        let transport = self.open_app(stop)?;
        self.loading = true;
        let load = json!({
            "type": "LOAD",
            "sessionId": self.app_session,
            "media": describe(media),
            "autoplay": playing,
            "currentTime": position_ms as f64 / 1000.0,
        });
        let answer = self.request_until(MEDIA, &transport, load, LOAD, stop);
        self.loading = false;
        let answer = answer?;
        if answer["type"] != "MEDIA_STATUS" {
            return Err(invalid(tr("the device refused the song")));
        }
        self.next_status = Instant::now() + STATUS;
        self.on_media(&answer)
    }

    fn set_playing(&mut self, playing: bool) -> io::Result<()> {
        self.control(json!({"type": if playing { "PLAY" } else { "PAUSE" }}))
    }

    fn seek(&mut self, ms: u64) -> io::Result<()> {
        let resume = if self.now.playing {
            "PLAYBACK_START"
        } else {
            "PLAYBACK_PAUSE"
        };
        self.now.set_position(ms);
        let time = ms as f64 / 1000.0;
        self.control(json!({"type": "SEEK", "currentTime": time, "resumeState": resume}))
    }

    fn set_volume(&mut self, volume: f32) -> io::Result<()> {
        let level = f64::from(volume.clamp(0.0, 1.0));
        let payload = json!({"type": "SET_VOLUME", "volume": {"level": level}});
        self.send_numbered(CONTROL, RECEIVER, payload).map(drop)
    }

    fn stop(&mut self) -> io::Result<()> {
        self.control(json!({"type": "STOP"}))
    }

    fn poll(&mut self) -> io::Result<()> {
        while self.read()?.is_some() {}
        if self.app_closed && !self.now.ended {
            self.wire.alive = false;
            return Err(io::Error::other(tr("the receiver was closed")));
        }
        if Instant::now() >= self.next_status {
            self.next_status = Instant::now() + STATUS;
            let status = || json!({"type": "GET_STATUS"});
            if let Some(transport) = self.transport.clone().filter(|_| !self.app_closed) {
                self.send_numbered(MEDIA, &transport, status())?;
            }
            self.send_numbered(CONTROL, RECEIVER, status())?;
        }
        Ok(())
    }

    fn now(&self) -> &Now {
        &self.now
    }

    fn is_alive(&self) -> bool {
        self.wire.alive
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i_messaggi_tornano_uguali() {
        let message = Message {
            source: "sender-1".into(),
            destination: RECEIVER.into(),
            namespace: MEDIA.into(),
            payload: format!("{{\"titolo\":\"Perché {}\"}}", "è".repeat(200)),
        };
        assert_eq!(Message::decode(&message.encode()), Some(message));
    }

    #[test]
    fn legge_un_messaggio_vero_e_rifiuta_quelli_tagliati() {
        let bytes = [
            8, 0, 18, 1, b'a', 26, 1, b'b', 34, 1, b'n', 40, 0, 50, 2, b'{', b'}',
        ];
        let message = Message::decode(&bytes).unwrap();
        assert_eq!(
            (&*message.source, &*message.destination, &*message.payload),
            ("a", "b", "{}")
        );
        assert_eq!(Message::decode(&bytes[..bytes.len() - 1]), None);
        assert_eq!(Message::decode(&[0xff; 11]), None);
        // Uno binario non ha testo.
        let binary = [8, 0, 40, 1, 58, 2, 1, 2];
        assert_eq!(Message::decode(&binary).unwrap().payload, "");
    }

    #[test]
    fn descrive_il_brano() {
        let media = Media {
            url: "http://10.0.0.2/media/x.m4a".into(),
            mime: "audio/mp4".into(),
            title: "Title".into(),
            artist: Some("Artist".into()),
            album: Some("Album".into()),
            cover: Some("https://i/x.jpg".into()),
            duration_ms: 123_456,
            ..Default::default()
        };
        let described = describe(&media);
        assert_eq!(described["duration"], 123.456);
        assert_eq!(described["metadata"]["albumName"], "Album");
        assert_eq!(described["metadata"]["metadataType"], 3);
        assert_eq!(described["metadata"]["images"][0]["url"], "https://i/x.jpg");
    }
}
