//! Una cassa Sendspin: Kalulu fa il suo server e le manda il brano già decodificato, a pezzi con l'ora a cui suonarli.
//! Portato da Meld 1.1.0, `cast/sendspin/SendspinPlayerSession.kt` (GPL-3.0).

use super::audio::{Encoder, Format, Pcm};
use super::clock::now_us;
use super::keys::Category;
use super::pairing::Pairing;
use super::wire::{self, Channel, Fields, Incoming, Message, Socket, activation, encode, wait_for};
use super::{Asker, Fault, Keys, Problem, Target, Track, clip, local_name, spawn, wrong};
use crate::session::{Media, Now, Session, volume_percent};
use kalulu_player::Cue;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const PLAYER: &str = "player@v1";
const METADATA: &str = "metadata@v1";
const CONTROLLER: &str = "controller@v1";
const AUDIO: u8 = 4;
const CHUNK_HEADER: usize = 13;
const MAX_LEAD_MS: i64 = 10_000;
const MAX_AHEAD_US: i64 = 30_000_000;
const START_MARGIN_US: i64 = 100_000;
const SETUP: Duration = Duration::from_secs(30);
const AVAILABLE: Duration = Duration::from_secs(8);
/// Di solito il brano dopo arriva subito e continua lo stesso flusso.
const IDLE_US: i64 = 10_000_000;

/// Che cosa sa fare la cassa.
#[derive(Clone)]
struct Hello {
    formats: Vec<Format>,
    capacity: usize,
    methods: Value,
    allows_unpaired: bool,
    /// I ruoli che si usano, tutti offerti da lei.
    roles: Vec<&'static str>,
}

impl Hello {
    fn read(payload: &Value) -> Result<Self, Fault> {
        let offered = payload.texts("supported_roles")?;
        let player = payload.object("player@v1_support")?.filter(|_| offered.contains(&PLAYER));
        let player = player.ok_or(Problem::Unsupported)?;
        let mut formats = Vec::new();
        for format in player["supported_formats"].as_array().ok_or_else(wrong)? {
            formats.extend(Format::read(format)?);
        }
        let capacity = player.number("buffer_capacity")?.max(0) as usize;
        formats.retain(|f| f.fits(capacity, CHUNK_HEADER));
        Ok(Self {
            formats,
            capacity,
            methods: payload.object("supported_pair_methods")?.ok_or_else(wrong)?.clone(),
            allows_unpaired: match payload.object("unpaired_access")? {
                Some(access) => access.flag("enabled")?,
                None => false,
            },
            roles: [PLAYER, METADATA, CONTROLLER].into_iter().filter(|r| offered.contains(r)).collect(),
        })
    }
}

#[derive(Clone, PartialEq)]
struct Status {
    available: bool,
    volume: Option<i64>,
    muted: bool,
    output_delay_us: i64,
    lead_us: i64,
    commands: Vec<String>,
    preferred: Option<Format>,
}

/// Quello che è già partito: la cassa non può tenerne più di tanto (sezione 14.5).
#[derive(Default)]
struct Sent {
    capacity: usize,
    chunks: VecDeque<(i64, usize)>,
}

impl Sent {
    /// Quanto aspettare prima che ci stiano altri `size` byte.
    fn wait_for(&mut self, size: usize, delay_us: i64, now: i64) -> i64 {
        while self.chunks.front().is_some_and(|c| c.0 <= now) {
            self.chunks.pop_front();
        }
        let held = || self.chunks.iter().filter(|c| c.0 - delay_us > now);
        let mut excess = (held().map(|c| c.1).sum::<usize>() + size) as i64 - self.capacity as i64;
        if excess <= 0 {
            return 0;
        }
        for (ends, bytes) in held() {
            excess -= *bytes as i64;
            if excess <= 0 {
                return ends - delay_us - now;
            }
        }
        0
    }
}

#[derive(Default)]
struct State {
    fault: Option<Fault>,
    hello: Option<Hello>,
    status: Option<Status>,
    /// Finita la presentazione: da qui la cassa non può più andare con un altro.
    connected: bool,
    track: Option<Track>,
    playing: bool,
    ended: bool,
    /// Dov'era quando si è fermata.
    position_ms: u64,
    /// L'ora a cui si sente `position_ms`; `None` mentre si prepara.
    anchor_us: Option<i64>,
    /// Cresce ogni volta che si ferma o si ricomincia: chi mandava il pezzo di prima smette.
    turn: u64,
    stream_open: bool,
    declares_playback: bool,
    active: Option<Format>,
    sent: Sent,
}

impl State {
    fn duration(&self) -> u64 {
        self.track.as_ref().map_or(0, |t| t.duration_ms)
    }

    fn position(&self) -> u64 {
        let gone = match self.anchor_us {
            Some(at) if self.playing => (now_us() - at).max(0) as u64 / 1000,
            _ => 0,
        };
        let position = self.position_ms + gone;
        if self.duration() > 0 { position.min(self.duration()) } else { position }
    }

    fn delay_us(&self) -> i64 {
        self.status.as_ref().map_or(0, |s| s.output_delay_us)
    }

    fn has_role(&self, role: &str) -> bool {
        self.hello.as_ref().is_some_and(|h| h.roles.contains(&role))
    }

    fn can(&self, command: &str) -> bool {
        self.status.as_ref().is_some_and(|s| s.commands.iter().any(|c| c == command))
    }

    fn volume(&self) -> f32 {
        match &self.status {
            Some(s) if s.muted => 0.0,
            Some(s) => s.volume.unwrap_or(100) as f32 / 100.0,
            None => 1.0,
        }
    }

    fn format(&self) -> Result<Format, Fault> {
        let hello = self.hello.as_ref().ok_or_else(wrong)?;
        let preferred = self.status.as_ref().and_then(|s| s.preferred.clone()).filter(|f| hello.formats.contains(f));
        Ok(preferred.or_else(|| hello.formats.first().cloned()).ok_or(Problem::Unsupported)?)
    }
}

struct Inner {
    channel: Arc<Channel>,
    name: String,
    group: String,
    state: Mutex<State>,
    changed: Condvar,
}

pub struct Speaker {
    inner: Arc<Inner>,
    next: Option<Track>,
    now: Now,
}

impl Speaker {
    pub fn connect(target: &Target, keys: &Keys, asker: &Asker) -> Result<Self, Fault> {
        let socket = Socket::connect(target.to, target.path)?;
        let (channel, incoming) = wire::as_server(socket, keys.server(), |id| keys.speaker(id))?;
        let inner = Arc::new(Inner {
            channel,
            name: target.name.into(),
            group: encode(&crate::random::<32>()),
            state: Mutex::default(),
            changed: Condvar::new(),
        });
        let pairing = inner.listen(incoming);
        // Da qui in poi, se qualcosa va storto si saluta e si chiude.
        let mut speaker = Self { inner, next: None, now: Now::default() };
        speaker.set_up(keys, asker, &pairing)?;
        speaker.refresh();
        Ok(speaker)
    }

    fn set_up(&self, keys: &Keys, asker: &Asker, pairing: &Receiver<Message>) -> Result<(), Fault> {
        let (inner, channel) = (&self.inner, &self.inner.channel);
        // Una cassa che legge il codice ad alta voce sceglie da qui la lingua.
        channel.say("server/hello", json!({"name": local_name(), "languages": [kalulu_lang::chosen()]}))?;
        let hello = inner.wait(SETUP, asker, |s| s.hello.clone())?.ok_or_else(wrong)?;
        if hello.formats.is_empty() {
            return Err(Problem::Unsupported.into());
        }
        // Dire subito che si suona fa lasciare alla cassa un server che la tiene solo collegata.
        let activate = activation(&["playback"], Some(&hello.roles), None);
        let is_paired = channel.psk().category == Category::LongTerm;
        if is_paired || (hello.allows_unpaired && keys.speaker(&channel.peer).is_none()) {
            channel.say("server/activate", activate)?;
        } else {
            let alive = || inner.state.lock().unwrap().fault.map_or(Ok(()), Err);
            let since = Instant::now();
            let psk = Pairing { channel, messages: pairing, asker, methods: &hello.methods, index: 0, since, alive: &alive }.run()?;
            keys.pair_speaker(&channel.peer, &psk);
            channel.rekey(psk, &activate)?;
        }
        {
            let mut state = inner.state.lock().unwrap();
            state.declares_playback = true;
            inner.say_group(false)?;
        }
        inner.wait(SETUP, asker, |s| s.status.as_ref().map(|_| ()))?.ok_or_else(wrong)?;
        // Certe casse si dicono occupate finché il loro orologio non segue il nostro.
        let free = |s: &State| s.status.as_ref().filter(|s| s.available).map(|_| ());
        inner.wait(AVAILABLE, asker, free)?.ok_or(Problem::TakenOver)?;
        inner.state.lock().unwrap().connected = true;
        Ok(())
    }

    fn refresh(&mut self) {
        let state = self.inner.state.lock().unwrap();
        self.now = Now {
            playing: state.playing,
            buffering: state.playing && state.anchor_us.is_none_or(|at| now_us() < at),
            position_ms: state.position(),
            at: Instant::now(),
            duration_ms: state.duration(),
            volume: state.volume(),
            ended: state.ended,
        };
    }

    /// Fa una cosa sullo stato e aggiorna quello che si racconta.
    fn act(&mut self, act: impl FnOnce(&Arc<Inner>, &mut State) -> Result<(), Fault>) -> io::Result<()> {
        let done = act(&self.inner, &mut self.inner.state.lock().unwrap());
        self.refresh();
        Ok(done?)
    }
}

impl Inner {
    /// Un thread legge e uno risponde: così un cambio di chiave non blocca chi legge.
    fn listen(self: &Arc<Self>, mut incoming: Incoming) -> Receiver<Message> {
        let (messages, received) = channel::<Message>();
        let (pairing, for_pairing) = channel();
        let inner = self.clone();
        spawn("legge", move || {
            loop {
                match incoming.next() {
                    Ok(m) if m.is_pairing() => drop(pairing.send(m)),
                    Ok(m) => drop(messages.send(m)),
                    Err(fault) => return inner.fail(fault),
                }
            }
        });
        let inner = self.clone();
        spawn("cassa", move || {
            for message in received {
                if let Err(fault) = inner.on(&message) {
                    return inner.fail(fault);
                }
            }
        });
        for_pairing
    }

    fn fail(&self, fault: Fault) {
        let mut state = self.state.lock().unwrap();
        state.fault.get_or_insert(fault);
        state.turn += 1;
        drop(state);
        self.changed.notify_all();
        self.channel.close();
    }

    fn wait<T>(&self, time: Duration, asker: &Asker, ready: impl FnMut(&State) -> Option<T>) -> Result<Option<T>, Fault> {
        let since = Instant::now();
        let check = |s: &State| s.fault.map_or_else(|| asker.check(since), Err);
        wait_for(&self.state, &self.changed, time, check, ready)
    }

    fn on(self: &Arc<Self>, message: &Message) -> Result<(), Fault> {
        let payload = &message.payload;
        match message.kind.as_str() {
            "client/hello" => {
                let hello = Hello::read(payload)?;
                self.state.lock().unwrap().hello.get_or_insert(hello);
            }
            "client/time" => {
                let sent = payload.number("client_transmitted")?;
                self.channel.say_at("server/time", |now| {
                    json!({"client_transmitted": sent, "server_received": message.at, "server_transmitted": now})
                })?;
            }
            "client/state" => self.on_status(payload)?,
            "client/command" => {
                if let Some(command) = payload.object("controller")? {
                    self.on_command(command)?;
                }
            }
            "client/goodbye" => {
                return Err(match payload.text("reason")? {
                    "another_server" | "concurrent_attempt" => Problem::TakenOver.into(),
                    _ => wrong(),
                });
            }
            _ => {}
        }
        self.changed.notify_all();
        Ok(())
    }

    fn on_status(self: &Arc<Self>, payload: &Value) -> Result<(), Fault> {
        let mut guard = self.state.lock().unwrap();
        let state = &mut *guard;
        let available = payload.flag("available")?;
        let before = state.status.clone();
        let status = match (payload.object("player")?, &before) {
            (Some(player), _) => {
                let ms = |key, max| player.number(key).map(|n| n.clamp(0, max) * 1000);
                Status {
                    available,
                    volume: if player.has("volume") { Some(player.number("volume")?.clamp(0, 100)) } else { None },
                    muted: player.has("muted") && player.flag("muted")?,
                    output_delay_us: ms("output_delay_ms", 5000)?,
                    lead_us: ms("required_lead_time_ms", MAX_LEAD_MS)?.max(ms("min_buffer_ms", MAX_LEAD_MS)?),
                    commands: player.texts("supported_commands")?.into_iter().map(String::from).collect(),
                    preferred: match player.object("format")? {
                        Some(format) => Format::read(format)?,
                        None => None,
                    },
                }
            }
            (None, Some(before)) => Status { available, ..before.clone() },
            (None, None) => return Ok(()),
        };
        state.status = Some(status.clone());
        if state.connected && !available {
            return Err(Problem::TakenOver.into());
        }
        let Some(before) = before else {
            self.say_metadata(state, now_us(), state.position_ms, false)?;
            return self.say_controller(state);
        };
        if (before.volume, before.muted, &before.commands) != (status.volume, status.muted, &status.commands) {
            self.say_controller(state)?;
        }
        if before.preferred != status.preferred && state.stream_open && state.active.as_ref() != Some(&state.format()?) {
            let position = state.position();
            self.start(state, position)?;
        }
        Ok(())
    }

    /// Un comando dato dai tasti della cassa.
    fn on_command(self: &Arc<Self>, command: &Value) -> Result<(), Fault> {
        let state = &mut *self.state.lock().unwrap();
        if !state.has_role(CONTROLLER) {
            return Ok(());
        }
        let duration = state.duration() as i64;
        match command.text("command")? {
            "play" => self.play(state),
            "pause" | "stop" => self.pause(state),
            "seek" => match command.number("position_ms")? {
                to if (0..=duration).contains(&to) => self.seek(state, to as u64),
                _ => Ok(()),
            },
            "seek_relative" => {
                let to = state.position() as i64 + command.number("offset_ms")?;
                self.seek(state, to.clamp(0, duration) as u64)
            }
            "volume" => self.set_volume(state, command.number("volume")?.clamp(0, 100)),
            "mute" => self.mute(state, command.flag("mute")?),
            _ => Ok(()),
        }
    }

    fn play(self: &Arc<Self>, state: &mut State) -> Result<(), Fault> {
        if state.track.is_none() || (state.playing && state.stream_open) {
            return Ok(());
        }
        let position = if state.ended { 0 } else { state.position() };
        (state.playing, state.ended) = (true, false);
        self.start(state, position)
    }

    fn pause(&self, state: &mut State) -> Result<(), Fault> {
        let position = state.position();
        state.turn += 1;
        (state.playing, state.position_ms, state.anchor_us) = (false, position, None);
        self.close_stream(state)?;
        self.say_metadata(state, now_us(), position, false)
    }

    fn seek(self: &Arc<Self>, state: &mut State, ms: u64) -> Result<(), Fault> {
        state.turn += 1;
        (state.position_ms, state.anchor_us, state.ended) = (ms, None, false);
        if state.playing { self.start(state, ms) } else { self.say_metadata(state, now_us(), ms, false) }
    }

    fn set_volume(&self, state: &mut State, percent: i64) -> Result<(), Fault> {
        if state.can("volume") {
            self.channel.say("server/command", json!({"player": {"command": "volume", "volume": percent}}))?;
            state.status.as_mut().expect("lo sa fare").volume = Some(percent);
            self.say_controller(state)?;
        }
        Ok(())
    }

    fn mute(&self, state: &mut State, mute: bool) -> Result<(), Fault> {
        if state.can("mute") {
            self.channel.say("server/command", json!({"player": {"command": "mute", "mute": mute}}))?;
            state.status.as_mut().expect("lo sa fare").muted = mute;
            self.say_controller(state)?;
        }
        Ok(())
    }

    /// Ricomincia a mandare il brano da `position`.
    fn start(self: &Arc<Self>, state: &mut State, position: u64) -> Result<(), Fault> {
        let Some(track) = state.track.clone() else { return Ok(()) };
        let encoder = Encoder::new(state.format()?);
        state.turn += 1;
        (state.position_ms, state.anchor_us) = (position, None);
        if state.stream_open {
            self.channel.say_at("stream/clear", |now| json!({"server_transmitted": now, "roles": ["player"]}))?;
        }
        state.sent = Sent { capacity: state.hello.as_ref().map_or(0, |h| h.capacity), chunks: VecDeque::new() };
        let (inner, turn) = (self.clone(), state.turn);
        spawn("suono", move || {
            if let Err(fault) = inner.pump(turn, &track, encoder, position)
                && inner.state.lock().unwrap().turn == turn
            {
                inner.fail(fault);
            }
        });
        Ok(())
    }

    fn open_stream(&self, state: &mut State, encoder: &Encoder) -> Result<(), Fault> {
        if state.stream_open && state.active.as_ref() == Some(&encoder.format) {
            return Ok(());
        }
        if !state.declares_playback {
            state.declares_playback = true;
            self.channel.say("server/activate", activation(&["playback"], None, None))?;
        }
        if !state.stream_open {
            self.say_group(true)?;
        }
        self.channel.say_at("stream/start", |now| json!({"server_transmitted": now, "player": encoder.describe()}))?;
        (state.stream_open, state.active) = (true, Some(encoder.format.clone()));
        Ok(())
    }

    fn close_stream(&self, state: &mut State) -> Result<(), Fault> {
        if state.stream_open {
            state.stream_open = false;
            self.channel.say("stream/end", json!({"roles": ["player"]}))?;
            self.say_group(false)?;
        }
        if state.declares_playback {
            state.declares_playback = false;
            self.channel.say("server/activate", activation(&[], None, None))?;
        }
        Ok(())
    }

    /// Manda il brano, in anticipo quanto la cassa può tenere, finché è il suo turno.
    fn pump(&self, turn: u64, track: &Track, mut encoder: Encoder, start_ms: u64) -> Result<(), Fault> {
        let (rate, count) = (i64::from(encoder.format.rate), encoder.format.frames());
        let mut pcm = Pcm::open(&track.opened, start_ms, encoder.format.rate)?;
        // `base` è l'ora dell'istante `base_frames`.
        let (mut frames, mut base, mut base_frames) = (0i64, 0i64, 0i64);
        while let Some(samples) = pcm.chunk(count)? {
            let chunk = encoder.encode(&samples);
            let size = chunk.len() + CHUNK_HEADER;
            let mut starts = base + (frames - base_frames) * 1_000_000 / rate;
            let mut state = loop {
                let mut state = self.state.lock().unwrap();
                if state.turn != turn {
                    return Ok(());
                }
                let (now, delay) = (now_us(), state.delay_us());
                let wait = state.sent.wait_for(size, delay, now).max(starts - now - MAX_AHEAD_US);
                if frames == 0 || wait <= 0 {
                    break state;
                }
                drop(state);
                // Non di più: se cambia brano si deve smettere presto.
                std::thread::sleep(Duration::from_micros(wait.clamp(1000, 100_000) as u64));
            };
            if frames == 0 {
                self.open_stream(&mut state, &encoder)?;
            }
            if starts - state.delay_us() < now_us() {
                // Il primo pezzo, o la rete è rimasta indietro: si riprende da dove si era interrotta.
                let lead = state.status.as_ref().map_or(0, |s| s.lead_us);
                starts = now_us() + lead + state.delay_us() + START_MARGIN_US;
                (base, base_frames) = (starts, frames);
                let position = start_ms + (frames * 1000 / rate) as u64;
                (state.position_ms, state.anchor_us) = (position, Some(starts));
                self.say_metadata(&state, starts, position, true)?;
            }
            state.sent.chunks.push_back((starts + count as i64 * 1_000_000 / rate, size));
            self.channel.binary(|now| {
                let mut message = Vec::with_capacity(size);
                message.push(AUDIO);
                message.extend(starts.to_be_bytes());
                message.extend(((starts - now).clamp(0, u32::MAX.into()) as u32).to_be_bytes());
                message.extend(chunk);
                message
            })?;
            frames += count as i64;
        }
        if !self.rest(turn, base + (frames - base_frames) * 1_000_000 / rate) {
            return Ok(());
        }
        {
            let state = &mut *self.state.lock().unwrap();
            if state.turn != turn {
                return Ok(());
            }
            (state.playing, state.ended, state.anchor_us) = (false, true, None);
            state.position_ms = state.duration();
        }
        if self.rest(turn, now_us() + IDLE_US) {
            let state = &mut *self.state.lock().unwrap();
            if state.turn == turn {
                self.close_stream(state)?;
            }
        }
        Ok(())
    }

    /// Aspetta quell'ora; falso se intanto il turno è finito.
    fn rest(&self, turn: u64, until: i64) -> bool {
        while self.state.lock().unwrap().turn == turn {
            let left = until - now_us();
            if left <= 0 {
                return true;
            }
            std::thread::sleep(Duration::from_micros(left.min(50_000) as u64));
        }
        false
    }

    fn say_group(&self, playing: bool) -> Result<(), Fault> {
        let state = if playing { "playing" } else { "stopped" };
        self.channel.say("group/update", json!({"playback_state": state, "group_id": self.group, "group_name": clip(&self.name, 64)}))
    }

    /// Il brano come si sente dall'ora `at`, che può essere più avanti.
    fn say_metadata(&self, state: &State, at: i64, position: u64, playing: bool) -> Result<(), Fault> {
        if state.status.is_none() || !state.has_role(METADATA) {
            return Ok(());
        }
        let mut metadata = json!({"timestamp": at});
        if let Some(track) = &state.track {
            metadata["title"] = clip(&track.title, 255).into();
            for (key, value) in [("artist", &track.artist), ("album", &track.album)] {
                if let Some(value) = value {
                    metadata[key] = clip(value, 255).into();
                }
            }
            let speed = if playing { 1000 } else { 0 };
            metadata["progress"] = json!({"track_progress": position, "track_duration": track.duration_ms, "playback_speed": speed});
        }
        self.channel.say("server/state", json!({"metadata": metadata}))
    }

    fn say_controller(&self, state: &State) -> Result<(), Fault> {
        let Some(status) = state.status.as_ref().filter(|_| state.has_role(CONTROLLER)) else { return Ok(()) };
        let mut commands = vec!["play", "pause", "stop", "seek_relative"];
        commands.extend(["volume", "mute"].into_iter().filter(|c| state.can(c)));
        let mut controller = json!({
            "volume": status.volume.filter(|_| state.can("volume")).unwrap_or(100),
            "muted": state.can("mute") && status.muted,
            "repeat": "off",
            "shuffle": false,
        });
        if state.duration() > 0 {
            commands.push("seek");
            controller["seek_max_ms"] = state.duration().into();
        }
        controller["supported_commands"] = json!(commands);
        self.channel.say("server/state", json!({"controller": controller}))
    }
}

impl Session for Speaker {
    fn prepare(&mut self, cue: &Cue) {
        self.next = Some(Track::new(cue));
    }

    fn load(&mut self, _: &Media, position_ms: u64, playing: bool, _: &dyn Fn() -> bool) -> io::Result<()> {
        let next = self.next.clone();
        self.act(|inner, state| {
            state.turn += 1;
            state.track = next;
            (state.playing, state.ended, state.position_ms, state.anchor_us) = (playing, false, position_ms, None);
            if playing {
                inner.start(state, position_ms)?;
            } else {
                inner.close_stream(state)?;
                inner.say_metadata(state, now_us(), position_ms, false)?;
            }
            inner.say_controller(state)
        })
    }

    fn set_playing(&mut self, playing: bool) -> io::Result<()> {
        self.act(|inner, state| if playing { inner.play(state) } else { inner.pause(state) })
    }

    fn seek(&mut self, ms: u64) -> io::Result<()> {
        self.act(|inner, state| inner.seek(state, ms))
    }

    fn set_volume(&mut self, volume: f32) -> io::Result<()> {
        self.act(|inner, state| {
            inner.set_volume(state, volume_percent(volume).into())?;
            let muted = state.status.as_ref().is_some_and(|s| s.muted);
            if volume > 0.0 && muted { inner.mute(state, false) } else { Ok(()) }
        })
    }

    fn stop(&mut self) -> io::Result<()> {
        self.act(|inner, state| {
            inner.pause(state)?;
            state.track = None;
            Ok(())
        })
    }

    fn poll(&mut self) -> io::Result<()> {
        self.refresh();
        let fault = self.inner.state.lock().unwrap().fault;
        fault.map_or(Ok(()), |f| Err(f.into()))
    }

    fn now(&self) -> &Now {
        &self.now
    }

    fn is_alive(&self) -> bool {
        self.inner.state.lock().unwrap().fault.is_none()
    }

    fn problem(&self) -> Problem {
        match self.inner.state.lock().unwrap().fault {
            Some(Fault::Of(problem)) => problem,
            _ => Problem::PlaybackFailed,
        }
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        let mut state = self.inner.state.lock().unwrap();
        state.turn += 1;
        if state.stream_open && state.fault.is_none() {
            self.inner.channel.say("stream/end", json!({})).ok();
        }
        state.fault.get_or_insert(Fault::Cancelled);
        drop(state);
        self.inner.channel.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_manda_piu_di_quanto_la_cassa_tiene() {
        let mut sent = Sent { capacity: 100, chunks: VecDeque::from([(1_000, 40), (2_000, 40)]) };
        assert_eq!(sent.wait_for(20, 0, 0), 0);
        assert_eq!(sent.wait_for(40, 0, 0), 1_000);
        // Il ritardo dell'uscita libera prima la memoria.
        assert_eq!(sent.wait_for(40, 300, 0), 700);
        assert_eq!(sent.wait_for(90, 0, 0), 2_000);
        assert_eq!(sent.wait_for(40, 0, 1_000), 0);
        assert_eq!(sent.chunks.len(), 1);
    }
}
