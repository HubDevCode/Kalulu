//! Una cassa Sendspin: Kalulu fa il suo server e le manda il suono del motore, a pezzi con l'ora a cui suonarli.
//! Portato da Meld 1.1.0, `cast/sendspin/SendspinPlayerSession.kt` (GPL-3.0).

use super::audio::{BLOCK, CHUNK_MS, Encoder, Format, Frame, Shaper};
use super::clock::now_us;
use super::keys::Category;
use super::pairing::Pairing;
use super::wire::{self, Channel, Fields, Incoming, Message, Socket, activation, encode, wait_for};
use super::{Asker, Fault, Keys, Problem, Target, Track, clip, local_name, spawn, wrong};
use crate::session::{Now, Session, volume_percent};
use kalulu_player::{Position, RATE, SpeakerEvent, Status as Playback, Tap};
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
/// Quanto suono sta avanti nella cassa, oltre a quello che chiede lei: di più, e le mosse dal vivo arriverebbero tardi.
const AHEAD_US: i64 = 1_500_000;
const CHUNK_US: i64 = CHUNK_MS as i64 * 1000;
/// Di quanto può spostarsi il punto del brano prima di ridirlo.
const DRIFT_MS: i64 = 1500;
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
    /// Il punto del brano detto l'ultima volta, e a che ora.
    position_ms: u64,
    at_us: i64,
    asked: Vec<SpeakerEvent>,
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
        let gone = if self.playing { (now_us() - self.at_us).max(0) as u64 / 1000 } else { 0 };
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
        let mut speaker = Self { inner, now: Now::default() };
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
            volume: state.volume(),
            ..Default::default()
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
            self.say_metadata(state)?;
            return self.say_controller(state);
        };
        if (before.volume, before.muted, &before.commands) != (status.volume, status.muted, &status.commands) {
            self.say_controller(state)?;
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
        // Coda e salti li tiene il player: glieli si chiede.
        match command.text("command")? {
            "play" => state.asked.push(SpeakerEvent::Playing(true)),
            "pause" | "stop" => state.asked.push(SpeakerEvent::Playing(false)),
            "seek" => {
                let to = command.number("position_ms")?;
                if (0..=duration).contains(&to) {
                    state.asked.push(SpeakerEvent::Seek(to as u64));
                }
            }
            "seek_relative" => {
                let to = (state.position() as i64).saturating_add(command.number("offset_ms")?);
                state.asked.push(SpeakerEvent::Seek(to.clamp(0, duration) as u64));
            }
            "volume" => self.set_volume(state, command.number("volume")?.clamp(0, 100))?,
            "mute" => self.mute(state, command.flag("mute")?)?,
            _ => {}
        }
        Ok(())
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

    /// Manda il suono, un po' in anticipo, finché il rubinetto è aperto.
    fn pump(&self, tap: Tap) -> Result<(), Fault> {
        let mut pump = Pump { tap, encoder: None, shaper: Shaper::default(), next: None, sent: VecDeque::new(), back: VecDeque::new(), idle: None };
        while pump.tap.is_open() {
            let wait = {
                let mut state = self.state.lock().unwrap();
                if state.fault.is_some() {
                    return Ok(());
                }
                pump.step(self, &mut state)?
            };
            if wait > 0 {
                // Non di più: a una pausa o a un salto si deve ubbidire presto.
                std::thread::sleep(Duration::from_micros(wait.clamp(1000, 20_000) as u64));
            }
        }
        self.close_stream(&mut self.state.lock().unwrap())
    }

    fn say_group(&self, playing: bool) -> Result<(), Fault> {
        let state = if playing { "playing" } else { "stopped" };
        self.channel.say("group/update", json!({"playback_state": state, "group_id": self.group, "group_name": clip(&self.name, 64)}))
    }

    fn say_metadata(&self, state: &State) -> Result<(), Fault> {
        if state.status.is_none() || !state.has_role(METADATA) {
            return Ok(());
        }
        let mut metadata = json!({"timestamp": state.at_us});
        if let Some(track) = &state.track {
            metadata["title"] = clip(&track.title, 255).into();
            for (key, value) in [("artist", &track.artist), ("album", &track.album)] {
                if let Some(value) = value {
                    metadata[key] = clip(value, 255).into();
                }
            }
            let speed = if state.playing { 1000 } else { 0 };
            metadata["progress"] = json!({"track_progress": state.position_ms, "track_duration": track.duration_ms, "playback_speed": speed});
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

/// Un pezzo partito, con la musica che c'è dentro.
struct Piece {
    starts: i64,
    sound: Vec<Frame>,
}

/// Il lavoro di chi manda il suono alla cassa.
struct Pump {
    tap: Tap,
    encoder: Option<Encoder>,
    shaper: Shaper,
    /// A che ora comincia il prossimo pezzo; `None` se si deve ripartire.
    next: Option<i64>,
    /// Quelli che la cassa non ha ancora finito di suonare.
    sent: VecDeque<Piece>,
    /// Musica già presa dal motore e mai sentita, per una pausa: è la prima da rimandare.
    back: VecDeque<Frame>,
    /// Da quando non c'è musica da mandare.
    idle: Option<i64>,
}

impl Pump {
    /// Una mossa sola; dice fra quanti microsecondi fare la prossima.
    fn step(&mut self, inner: &Inner, state: &mut State) -> Result<i64, Fault> {
        let now = now_us();
        self.sent.retain(|p| p.starts + CHUNK_US > now);
        if self.tap.was_cut() {
            self.back.clear();
            self.sent.clear();
            self.restart(inner, state)?;
        }
        if !self.tap.is_playing() {
            if self.next.is_some() {
                self.take_back(now);
                self.next = None;
            }
            inner.close_stream(state)?;
            self.tap.set_delay(self.back.len());
            return Ok(20_000);
        }
        let format = state.format()?;
        if self.encoder.as_ref().is_none_or(|e| e.format != format) {
            self.take_back(now);
            self.restart(inner, state)?;
            self.encoder = Some(Encoder::new(format));
        }
        self.tap.set_delay(self.back.len() + self.sent.iter().map(|p| p.left(now)).sum::<usize>());
        let (lead, delay) = (state.status.as_ref().map_or(0, |s| s.lead_us), state.delay_us());
        let ready = self.back.len() + self.tap.ready();
        self.idle = if ready > 0 { None } else { self.idle.or(Some(now)) };
        // Finita la coda il flusso resta aperto ancora un po', se mai arriva altro.
        if self.idle.is_some_and(|since| now - since > IDLE_US) {
            self.next = None;
            inner.close_stream(state)?;
        }
        // Il primo pezzo, o la rete è rimasta indietro: si riparte con il margine che serve.
        let first = self.next.filter(|at| at - delay >= now);
        if first.is_none() && ready == 0 {
            return Ok(5000);
        }
        let starts = first.unwrap_or(now + lead + delay + START_MARGIN_US);
        let early = starts - delay - now;
        if early > lead + AHEAD_US {
            return Ok(early - lead - AHEAD_US);
        }
        // Il motore può essere un attimo in ritardo: il silenzio si manda solo se non c'è più tempo.
        if ready < BLOCK && early > lead.max(START_MARGIN_US) {
            return Ok(5000);
        }
        // Il più grande possibile: se ci sta quello ci sta anche questo.
        let encoder = self.encoder.as_mut().expect("appena fatto");
        let wait = state.sent.wait_for(encoder.format.max_chunk() + CHUNK_HEADER, delay, now);
        if wait > 0 {
            return Ok(wait);
        }
        let mut block = vec![[0.0; 2]; BLOCK];
        let old = self.back.len().min(BLOCK);
        for (to, from) in block.iter_mut().zip(self.back.drain(..old)) {
            *to = from;
        }
        let music = if old < BLOCK { old + self.tap.pull(&mut block[old..]) } else { old };
        let chunk = encoder.encode(&self.shaper.shape(&block, &encoder.format));
        inner.open_stream(state, encoder)?;
        state.sent.chunks.push_back((starts + CHUNK_US, chunk.len() + CHUNK_HEADER));
        inner.channel.binary(|now| {
            let ahead = (starts - now).clamp(0, u32::MAX.into()) as u32;
            [&[AUDIO], starts.to_be_bytes().as_slice(), &ahead.to_be_bytes(), &chunk].concat()
        })?;
        block.truncate(music);
        self.sent.push_back(Piece { starts, sound: block });
        self.next = Some(starts + CHUNK_US);
        Ok(0)
    }

    /// Riprende quello che è partito e non si è sentito.
    fn take_back(&mut self, now: i64) {
        let mut all: VecDeque<Frame> = self.sent.drain(..).flat_map(|p| p.sound[p.sound.len() - p.left(now)..].to_vec()).collect();
        all.append(&mut self.back);
        self.back = all;
    }

    /// La cassa butta quello che ha: si ricomincia da capo.
    fn restart(&mut self, inner: &Inner, state: &mut State) -> Result<(), Fault> {
        self.next = None;
        state.sent = Sent { capacity: state.hello.as_ref().map_or(0, |h| h.capacity), chunks: VecDeque::new() };
        if state.stream_open {
            inner.channel.say_at("stream/clear", |now| json!({"server_transmitted": now, "roles": ["player"]}))?;
        }
        Ok(())
    }
}

impl Piece {
    /// Quanti istanti di musica mancano ancora.
    fn left(&self, now: i64) -> usize {
        let gone = (now - self.starts).max(0) * i64::from(RATE) / 1_000_000;
        self.sound.len().saturating_sub(gone as usize)
    }
}

impl Session for Speaker {
    fn takes_sound(&self) -> bool {
        true
    }

    fn tune(&mut self, tap: Tap) {
        let inner = self.inner.clone();
        spawn("suono", move || {
            if let Err(fault) = inner.pump(tap) {
                inner.fail(fault);
            }
        });
    }

    fn follow(&mut self, player: &kalulu_player::State, position: Position) -> io::Result<()> {
        let track = player.song.as_ref().map(|s| Track::new(s, position.duration_ms));
        let playing = player.status == Playback::Playing;
        self.act(|inner, state| {
            let drift = position.ms as i64 - state.position() as i64;
            if state.track == track && state.playing == playing && drift.abs() < DRIFT_MS {
                return Ok(());
            }
            let longer = state.duration() != track.as_ref().map_or(0, |t| t.duration_ms);
            (state.track, state.playing, state.position_ms, state.at_us) = (track, playing, position.ms, now_us());
            inner.say_metadata(state)?;
            if longer { inner.say_controller(state) } else { Ok(()) }
        })
    }

    fn asked(&mut self) -> Vec<SpeakerEvent> {
        std::mem::take(&mut self.inner.state.lock().unwrap().asked)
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
            (state.track, state.playing) = (None, false);
            inner.close_stream(state)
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
