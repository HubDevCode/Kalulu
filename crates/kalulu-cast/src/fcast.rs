//! FCast, il protocollo aperto di FUTO.

use kalulu_lang::tr;
use crate::session::{Media, Now, Session, ended_near, invalid};
use crate::wire::Wire;
use serde_json::{Value, json};
use std::io;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

const VERSION: i64 = 3;
const MAX_PACKET: usize = 32_000;
const PING: Duration = Duration::from_secs(10);
/// Quanto si aspetta la versione: i ricevitori più vecchi non la dicono.
const HELLO: Duration = Duration::from_secs(3);
const ITEM_END: i64 = 1;

mod op {
    pub const PLAY: u8 = 1;
    pub const PAUSE: u8 = 2;
    pub const RESUME: u8 = 3;
    pub const STOP: u8 = 4;
    pub const SEEK: u8 = 5;
    pub const PLAYBACK_UPDATE: u8 = 6;
    pub const VOLUME_UPDATE: u8 = 7;
    pub const SET_VOLUME: u8 = 8;
    pub const PLAYBACK_ERROR: u8 = 9;
    pub const VERSION: u8 = 11;
    pub const PING: u8 = 12;
    pub const PONG: u8 = 13;
    pub const INITIAL: u8 = 14;
    pub const PLAY_UPDATE: u8 = 15;
    pub const SUBSCRIBE: u8 = 17;
    pub const EVENT: u8 = 19;
}

pub struct Fcast {
    wire: Wire,
    track: Tracking,
    next_ping: Instant,
}

/// Capisce quali notizie parlano del brano nuovo e quali ancora di quello di prima.
#[derive(Default)]
struct Tracking {
    now: Now,
    url: String,
    /// Dopo un brano nuovo le prime notizie possono essere vecchie.
    waiting: bool,
    start_ms: u64,
    /// Quando il ricevitore ha detto di aver cominciato questo brano.
    play_time: Option<i64>,
    stopped: bool,
}

impl Tracking {
    fn start(&mut self, media: &Media, position_ms: u64, playing: bool) {
        *self = Self {
            now: Now {
                buffering: true,
                ..Now::starting(media, position_ms, playing, self.now.volume)
            },
            url: media.url.clone(),
            waiting: true,
            start_ms: position_ms,
            ..Default::default()
        };
    }

    fn on_play(&mut self, payload: &Value) {
        let Some(time) = payload["generationTime"].as_i64() else {
            return;
        };
        if self.play_time.is_none_or(|t| time >= t) {
            let same = payload["playData"]["url"] == self.url.as_str();
            self.play_time = same.then_some(time);
        }
    }

    fn on_update(&mut self, payload: &Value) {
        if self.stopped {
            return;
        }
        let ms = |v: &Value| v.as_f64().map(|s| (s * 1000.0).max(0.0) as u64);
        let state = payload["state"].as_i64();
        let playing = state == Some(1);
        let reported = ms(&payload["time"]);
        let position = reported.unwrap_or_else(|| self.now.position());
        let duration = ms(&payload["duration"]).unwrap_or(self.now.duration_ms);
        let ended = self.now.ended
            || self.now.playing && state == Some(0) && ended_near(position, duration, 0);
        // La versione 3 può non dire la posizione: allora fa fede l'orario.
        let time = payload["generationTime"].as_i64();
        let after = self
            .play_time
            .zip(time)
            .map(|(play, update)| update >= play);
        if after == Some(false) {
            return;
        }
        if self.waiting {
            let placed = match reported {
                Some(ms) => ms.abs_diff(self.start_ms) <= 5_000,
                None => after == Some(true) && matches!(state, Some(1 | 2)),
            };
            let expected = self.now.duration_ms;
            let same = expected == 0 || duration == 0 || expected.abs_diff(duration) <= 1_500;
            if ended || !placed || !same {
                return;
            }
        }
        self.waiting = false;
        (self.now.playing, self.now.buffering) = (playing, false);
        (self.now.duration_ms, self.now.ended) = (duration, ended);
        self.now.set_position(position);
    }

    fn on_event(&mut self, payload: &Value) {
        let event = &payload["event"];
        let mine = event["type"] == ITEM_END && event["item"]["url"] == self.url.as_str();
        if mine && !self.stopped && !self.now.ended {
            (self.now.playing, self.now.buffering, self.now.ended) = (false, false, true);
            if self.now.duration_ms > 0 {
                self.now.set_position(self.now.duration_ms);
            }
        }
    }
}

impl Fcast {
    pub fn connect(to: SocketAddr) -> io::Result<Self> {
        let mut fcast = Self {
            wire: Wire::connect(to, false, false, MAX_PACKET)?,
            track: Tracking::default(),
            next_ping: Instant::now() + PING,
        };
        fcast.send(op::VERSION, Some(json!({"version": VERSION})))?;
        let start = Instant::now();
        let mut version = 1;
        while start.elapsed() < HELLO {
            match fcast.read()? {
                Some((op::VERSION, payload)) => {
                    version = payload["version"].as_i64().unwrap_or(1);
                    break;
                }
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        if version >= 3 {
            let hello = json!({
                "displayName": "Kalulu",
                "appName": "Kalulu",
                "appVersion": env!("CARGO_PKG_VERSION"),
            });
            fcast.send(op::INITIAL, Some(hello))?;
            let events = json!({"event": {"type": ITEM_END}});
            fcast.send(op::SUBSCRIBE, Some(events))?;
        }
        Ok(fcast)
    }

    fn send(&mut self, code: u8, body: Option<Value>) -> io::Result<()> {
        let mut packet = vec![code];
        packet.extend(body.map(|b| b.to_string()).unwrap_or_default().bytes());
        self.wire.send(&packet)
    }

    fn read(&mut self) -> io::Result<Option<(u8, Value)>> {
        if Instant::now() >= self.next_ping {
            self.next_ping = Instant::now() + PING;
            self.send(op::PING, None)?;
        }
        let Some(packet) = self.wire.next()? else {
            return Ok(None);
        };
        let (code, body) = packet
            .split_first()
            .ok_or_else(|| invalid("pacchetto vuoto"))?;
        let payload = serde_json::from_slice(body).unwrap_or_default();
        match *code {
            op::PLAY_UPDATE => self.track.on_play(&payload),
            op::PLAYBACK_UPDATE => self.track.on_update(&payload),
            op::EVENT => self.track.on_event(&payload),
            op::VOLUME_UPDATE => {
                if let Some(volume) = payload["volume"].as_f64() {
                    self.track.now.volume = (volume as f32).clamp(0.0, 1.0);
                }
            }
            op::PLAYBACK_ERROR => {
                self.wire.alive = false;
                return Err(io::Error::other(tr("the device can't play it")));
            }
            op::PING => self.send(op::PONG, None)?,
            _ => {}
        }
        Ok(Some((*code, payload)))
    }
}

impl Session for Fcast {
    fn load(
        &mut self,
        media: &Media,
        position_ms: u64,
        playing: bool,
        _: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        self.track.start(media, position_ms, playing);
        let mut metadata = json!({"type": 0, "title": media.title});
        if let Some(cover) = &media.cover {
            metadata["thumbnailUrl"] = cover.as_str().into();
        }
        let play = json!({
            "container": media.mime,
            "url": media.url,
            "time": position_ms as f64 / 1000.0,
            "speed": 1.0,
            "metadata": metadata,
        });
        self.send(op::PLAY, Some(play))?;
        if playing {
            Ok(())
        } else {
            self.send(op::PAUSE, None)
        }
    }

    fn set_playing(&mut self, playing: bool) -> io::Result<()> {
        self.send(if playing { op::RESUME } else { op::PAUSE }, None)
    }

    fn seek(&mut self, ms: u64) -> io::Result<()> {
        if self.track.waiting {
            self.track.start_ms = ms;
        }
        self.track.now.set_position(ms);
        self.send(op::SEEK, Some(json!({"time": ms as f64 / 1000.0})))
    }

    fn set_volume(&mut self, volume: f32) -> io::Result<()> {
        self.send(op::SET_VOLUME, Some(json!({"volume": f64::from(volume)})))
    }

    fn stop(&mut self) -> io::Result<()> {
        self.track.stopped = true;
        (self.track.now.playing, self.track.now.buffering) = (false, false);
        self.send(op::STOP, None)
    }

    fn poll(&mut self) -> io::Result<()> {
        while self.read()?.is_some() {}
        Ok(())
    }

    fn now(&self) -> &Now {
        &self.track.now
    }

    fn is_alive(&self) -> bool {
        self.wire.alive
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracking() -> Tracking {
        let mut track = Tracking::default();
        let media = Media {
            url: "http://due".into(),
            duration_ms: 200_000,
            ..Default::default()
        };
        track.start(&media, 0, true);
        track
    }

    #[test]
    fn ignora_le_notizie_del_brano_di_prima() {
        let mut t = tracking();
        t.on_update(&json!({"state": 0, "time": 199.0, "duration": 200.0}));
        assert!(t.waiting && !t.now.ended);
        t.on_update(&json!({"state": 1, "time": 50.0, "duration": 200.0}));
        t.on_update(&json!({"state": 1, "time": 0.5, "duration": 120.0}));
        t.on_update(&json!({"state": 1}));
        assert!(t.waiting && t.now.buffering);
        t.on_update(&json!({"state": 1, "time": 0.5, "duration": 200.4}));
        assert!(!t.waiting && t.now.playing && !t.now.buffering);
        assert_eq!((t.now.position_ms, t.now.duration_ms), (500, 200_400));
        t.on_update(&json!({"state": 0, "time": 200.0}));
        assert!(t.now.ended && !t.now.playing);
    }

    #[test]
    fn senza_posizione_fa_fede_l_orario() {
        let mut t = tracking();
        t.on_play(&json!({"generationTime": 10, "playData": {"url": "http://uno"}}));
        t.on_update(&json!({"state": 1, "generationTime": 11}));
        assert!(t.waiting);
        t.on_play(&json!({"generationTime": 20, "playData": {"url": "http://due"}}));
        t.on_update(&json!({"state": 1, "generationTime": 19}));
        assert!(t.waiting);
        t.on_update(&json!({"state": 1, "generationTime": 21}));
        assert!(!t.waiting);
    }

    #[test]
    fn la_fine_vale_solo_per_il_brano_attuale() {
        let end = |url: &str| json!({"event": {"type": 1, "item": {"url": url}}});
        let mut t = tracking();
        t.on_event(&end("http://uno"));
        assert!(!t.now.ended);
        t.on_event(&end("http://due"));
        assert!(t.now.ended && t.now.position_ms == 200_000);
        let mut t = tracking();
        t.stopped = true;
        t.on_event(&end("http://due"));
        assert!(!t.now.ended);
    }
}
