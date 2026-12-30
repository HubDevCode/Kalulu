//! Un server Sendspin come Music Assistant: Kalulu è uno dei suoi ingressi dal vivo, e lui suona dove vuole.
//! Portato da Meld 1.1.0, `cast/sendspin/SendspinSourceSession.kt` (GPL-3.0).

use super::audio::{CHUNK_MS, Encoder, Format, Pcm};
use super::clock::{TimeFilter, now_us, sleep_until};
use super::curve;
use super::keys::{Category, Psk};
use super::noise::Key;
use super::pairing::{Agreed, Cpace, MAX_ROUNDS, NONCE_LABEL, PSK_LABEL, commitment, digits, session_id, token};
use super::wire::{self, Channel, Fields, Incoming, Message, Socket, encode, wait_for};
use super::{Asker, Fault, Keys, PATIENCE, Problem, Prompt, Target, Track, clip, local_name, spawn, wrong};
use crate::session::{Media, Now, Session};
use kalulu_player::Cue;
use serde_json::{Value, json};
use std::io;
use std::sync::mpsc::{Receiver, TryRecvError, channel, sync_channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const ROLE: &str = "source@v1";
const AUDIO: u8 = 12;
/// Due secondi già pronti.
const BUFFERED: usize = 100;
const BURST: usize = 8;
const MAX_LAG_US: i64 = 200_000;
/// Fra un brano e l'altro il segnale resta; dopo questo silenzio si dice che non c'è più.
const IDLE_US: i64 = 5_000_000;
/// Dal volume che si sente a quello dei campioni, come vuole il protocollo.
const LOUDNESS: f32 = 1.5;
const SETUP: Duration = Duration::from_secs(15);
const ATTEMPT: Duration = Duration::from_secs(120);
const REPLY: Duration = Duration::from_secs(2);
const REST: Duration = Duration::from_secs(8);
/// Un server che fa partire gli ingressi da solo ci mette meno.
const HINT: Duration = Duration::from_secs(3);

fn format() -> Format {
    Format { codec: "flac".into(), rate: 48_000, channels: 2, bits: 16 }
}

type Chunk = Result<Vec<[i16; 2]>, Fault>;

/// Il brano che entra. I pezzi finiscono quando finisce lui.
struct Feed {
    start_ms: u64,
    chunks: Receiver<Chunk>,
    played: u64,
}

/// L'ultimo tentativo di abbinamento cominciato dal server.
struct Attempt {
    dynamic: bool,
    index: u32,
    nonce: Key,
    psk: Psk,
    round: u32,
    code: Option<String>,
    agreed: Option<Agreed>,
    finalized: bool,
}

#[derive(Default)]
struct State {
    fault: Option<Fault>,
    connected: bool,
    /// Il server ha accettato questo ingresso.
    active: bool,
    playback: bool,
    clock: TimeFilter,

    /// Attivazioni per abbinarsi da quando valgono le chiavi `pairing_hash`.
    pairing_index: u32,
    pairing_hash: Option<Key>,
    /// Quante volte è stato provato un codice: un server non può andare a tentativi.
    rounds: u32,
    attempt: Option<Attempt>,

    track: Option<Track>,
    feed: Option<Feed>,
    playing: bool,
    buffering: bool,
    ended: bool,
    position_ms: u64,
    volume: Option<f32>,
    /// L'ultima cosa detta: c'è suono o no.
    signal: Option<bool>,
    signal_since: Option<Instant>,
    /// Il numero del flusso aperto; quello di prima si ferma.
    stream: Option<u64>,
    streams: u64,
}

struct Inner {
    channel: Arc<Channel>,
    keys: Arc<Keys>,
    asker: Asker,
    state: Mutex<State>,
    changed: Condvar,
}

pub struct Server {
    inner: Arc<Inner>,
    next: Option<Track>,
    now: Now,
}

impl Server {
    pub fn connect(target: &Target, keys: &Arc<Keys>, asker: &Asker) -> Result<Self, Fault> {
        let socket = Socket::connect(target.to, target.path)?;
        let known = keys.clone();
        let (channel, incoming) = wire::as_client(socket, keys.client(), move |server, id, category| {
            let psk = match category {
                "lt" => known.known_server(server)?,
                "pr" => known.pairing(),
                _ => Psk::sentinel(),
            };
            (psk.id() == id && psk.category.code() == category).then_some(psk)
        })?;
        let inner = Arc::new(Inner {
            channel,
            keys: keys.clone(),
            asker: asker.clone(),
            state: Mutex::default(),
            changed: Condvar::new(),
        });
        inner.listen(incoming);
        let mut server = Self { inner, next: None, now: Now::default() };
        let ready = server.set_up();
        server.inner.asker.clear();
        ready?;
        server.refresh();
        Ok(server)
    }

    fn set_up(&self) -> Result<(), Fault> {
        let inner = &self.inner;
        let is_active = |s: &State| s.active.then_some(());
        let paired = inner.channel.psk().category == Category::LongTerm;
        if !paired {
            // I server prendono ingressi solo da chi è abbinato, e cominciano loro.
            inner.show_token();
        }
        inner.wait(if paired { SETUP } else { PATIENCE }, is_active)?.ok_or_else(wrong)?;
        inner.asker.clear();
        inner.wait(SETUP, |s| s.clock.is_ready().then_some(()))?.ok_or_else(wrong)?;
        let state = &mut *inner.state.lock().unwrap();
        // Un ingresso parte quando il segnale compare: la prima volta ancora non deve esserci.
        inner.say_state(state, false)?;
        state.connected = true;
        Ok(())
    }

    fn refresh(&mut self) {
        let state = self.inner.state.lock().unwrap();
        self.now = Now {
            playing: state.playing,
            buffering: state.playing && state.buffering,
            position_ms: state.position(),
            at: Instant::now(),
            duration_ms: state.duration(),
            volume: state.volume.unwrap_or(1.0),
            ended: state.ended,
        };
    }

    fn act(&mut self, act: impl FnOnce(&Arc<Inner>, &mut State) -> Result<(), Fault>) -> io::Result<()> {
        let done = act(&self.inner, &mut self.inner.state.lock().unwrap());
        self.refresh();
        Ok(done?)
    }
}

impl State {
    fn duration(&self) -> u64 {
        self.track.as_ref().map_or(0, |t| t.duration_ms)
    }

    fn position(&self) -> u64 {
        let position = self.feed.as_ref().map_or(self.position_ms, |f| f.start_ms + f.played * CHUNK_MS);
        if self.duration() > 0 { position.min(self.duration()) } else { position }
    }
}

impl Inner {
    fn listen(self: &Arc<Self>, mut incoming: Incoming) {
        let (messages, received) = channel::<Message>();
        let (times, for_clock) = channel();
        let inner = self.clone();
        spawn("legge", move || {
            loop {
                match incoming.next() {
                    Ok(m) if m.kind == "server/time" => drop(times.send(m)),
                    Ok(m) => drop(messages.send(m)),
                    Err(fault) => return inner.fail(fault),
                }
            }
        });
        let inner = self.clone();
        spawn("server", move || {
            let mut for_clock = Some(for_clock);
            for message in received {
                if let Err(fault) = inner.on(&message, &mut for_clock) {
                    return inner.fail(fault);
                }
                inner.changed.notify_all();
            }
        });
    }

    fn fail(&self, fault: Fault) {
        let mut state = self.state.lock().unwrap();
        state.fault.get_or_insert(fault);
        (state.stream, state.feed) = (None, None);
        drop(state);
        self.changed.notify_all();
        self.channel.close();
    }

    fn wait<T>(&self, time: Duration, ready: impl FnMut(&State) -> Option<T>) -> Result<Option<T>, Fault> {
        let since = Instant::now();
        let check = |s: &State| s.fault.map_or_else(|| self.asker.check(since), Err);
        wait_for(&self.state, &self.changed, time, check, ready)
    }

    fn show_token(&self) {
        let token = token::write(&curve::public(&self.keys.client()), &self.keys.pairing().key);
        self.asker.show(Prompt::ShowToken(token));
    }

    fn on(self: &Arc<Self>, message: &Message, for_clock: &mut Option<Receiver<Message>>) -> Result<(), Fault> {
        let payload = &message.payload;
        let state = &mut *self.state.lock().unwrap();
        match message.kind.as_str() {
            "server/hello" => {
                let codecs = payload.object("source@v1_support")?.map(|s| s.texts("supported_codecs")).transpose()?;
                if !codecs.is_some_and(|c| c.contains(&"flac")) {
                    return Err(Problem::Unsupported.into());
                }
                self.say_hello()?;
            }
            "server/activate" => {
                self.on_activation(state, payload)?;
                if let Some(times) = for_clock.take() {
                    let inner = self.clone();
                    // Se si ferma è perché il collegamento è finito.
                    spawn("orologio", move || _ = inner.follow_clock(&times));
                }
            }
            "server/command" => {
                let Some(source) = payload.object("source")? else { return Ok(()) };
                if source.has("unsupported_format") && source.flag("unsupported_format")? {
                    return Err(Problem::Unsupported.into());
                }
                match source.text("command")? {
                    "start" => self.open_stream(state)?,
                    "stop" => self.stop_stream(state)?,
                    _ => {}
                }
            }
            "server/unpair" if self.channel.psk().category == Category::LongTerm => {
                self.keys.forget_server(&self.channel.peer);
                self.channel.say("client/goodbye", json!({"reason": "unpaired"}))?;
                return Err(wrong());
            }
            _ if message.is_pairing() => self.on_pairing(state, message)?,
            _ => {}
        }
        Ok(())
    }

    fn say_hello(&self) -> Result<(), Fault> {
        self.channel.say(
            "client/hello",
            json!({
                "name": local_name(),
                "device_info": {"product_name": "Kalulu", "software_version": clip(env!("CARGO_PKG_VERSION"), 64)},
                "supported_roles": [ROLE],
                "supported_pair_methods": {
                    "pairing_psk": {"locations": ["device"]},
                    "dynamic_pairing_code": {"out_channels": ["display"], "formats": ["digits"]},
                },
                "unpaired_access": {"enabled": false},
            }),
        )
    }

    fn on_activation(self: &Arc<Self>, state: &mut State, payload: &Value) -> Result<(), Fault> {
        let activities = payload.texts("activities")?;
        let has = |what| activities.contains(&what);
        let roles = if payload.has("active_roles") { Some(payload.texts("active_roles")?) } else { None };
        let any_role = roles.as_ref().is_some_and(|r| !r.is_empty());
        let paired = self.channel.psk().category == Category::LongTerm;
        if roles.iter().flatten().any(|r| *r != ROLE) || (paired && has("pairing")) {
            return self.refuse("unauthorized");
        }
        if !paired && (has("playback") || any_role) {
            return self.refuse("pairing_required");
        }
        state.playback = has("playback");
        self.end_attempt(state);
        let was_active = state.active;
        if roles.is_some() || !paired {
            state.active = paired && any_role;
        }
        if !was_active && state.active && state.connected {
            self.say_state(state, false)?;
            self.say_signal(state)?;
        }
        if !state.active || !state.playback {
            self.stop_stream(state)?;
        }
        if has("pairing") {
            self.start_pairing(state, payload.object("pairing")?.ok_or_else(wrong)?)?;
        }
        Ok(())
    }

    fn refuse(&self, reason: &str) -> Result<(), Fault> {
        self.channel.say("client/goodbye", json!({"reason": reason}))?;
        Err(wrong())
    }

    fn start_pairing(self: &Arc<Self>, state: &mut State, wanted: &Value) -> Result<(), Fault> {
        let hash = self.channel.hash();
        if state.pairing_hash != Some(hash) {
            (state.pairing_hash, state.pairing_index) = (Some(hash), 0);
        }
        state.pairing_index += 1;
        let index = state.pairing_index;
        let method = wanted.text("method")?;
        let dynamic = method == "dynamic_pairing_code" && wanted.text("format")? == "digits";
        let needs = if method == "pairing_psk" { Category::Pairing } else { Category::Sentinel };
        if (!dynamic && method != "pairing_psk") || self.channel.psk().category != needs {
            return self.abort(index, "method_not_supported");
        }
        if dynamic && state.rounds >= MAX_ROUNDS {
            return self.channel.say("client/pair-pending", json!({"pairing_index": index}));
        }
        let psk = Psk::new(crate::random(), Category::LongTerm);
        let nonce = crate::random();
        let mut init = json!({"pairing_index": index});
        if dynamic {
            init["commit_B"] = encode(&commitment(&nonce)).into();
        }
        self.channel.say("client/pair-init", init)?;
        if dynamic {
            let inner = Arc::downgrade(self);
            spawn("tentativo", move || {
                std::thread::sleep(ATTEMPT);
                let Some(inner) = inner.upgrade() else { return };
                let state = &mut *inner.state.lock().unwrap();
                let late = state.attempt.as_ref().is_some_and(|a| a.nonce == nonce && !a.finalized);
                if late && inner.abort(index, "attempt_timeout").is_ok() {
                    inner.end_attempt(state);
                }
            });
        } else {
            self.channel.say("client/pair-finalize", json!({"long_term_psk": encode(&psk.key)}))?;
        }
        state.attempt = Some(Attempt { dynamic, index, nonce, psk, round: 0, code: None, agreed: None, finalized: !dynamic });
        Ok(())
    }

    fn abort(&self, index: u32, reason: &str) -> Result<(), Fault> {
        self.channel.say("pair/abort", json!({"pairing_index": index, "reason": reason}))
    }

    fn end_attempt(&self, state: &mut State) {
        if state.attempt.take().is_some_and(|a| a.code.is_some()) && !state.active {
            self.show_token();
        }
    }

    fn on_pairing(&self, state: &mut State, message: &Message) -> Result<(), Fault> {
        if message.kind == "pair/abort" {
            self.end_attempt(state);
            return Ok(());
        }
        let (rounds, payload) = (&mut state.rounds, &message.payload);
        let Some(attempt) = &mut state.attempt else { return Ok(()) };
        let sid = |a: &Attempt| session_id(&self.channel.hash(), a.index, a.round);
        match message.kind.as_str() {
            "server/pair-init" => {
                if !attempt.dynamic || attempt.finalized {
                    return Err(wrong());
                }
                attempt.round += 1;
                *rounds += 1;
                attempt.agreed = None;
                let code = match &attempt.code {
                    Some(code) => code.clone(),
                    None => digits(&self.channel.hash(), &payload.bytes("nonce_A")?, &attempt.nonce),
                };
                attempt.code = Some(code.clone());
                self.asker.show(Prompt::ShowCode(code));
            }
            "server/pair-auth" => {
                let code = attempt.code.as_ref().filter(|_| attempt.agreed.is_none()).ok_or_else(wrong)?;
                let pace = Cpace::new(false, sid(attempt), code)?;
                attempt.agreed = Some(pace.agree(payload.bytes("pake_msg_1")?)?);
                self.channel.say("client/pair-auth", json!({"pake_msg_2": encode(&pace.share)}))?;
            }
            "server/pair-confirm" => {
                let agreed = attempt.agreed.as_ref().filter(|_| !attempt.finalized).ok_or_else(wrong)?;
                if !agreed.verify(&payload.bytes::<64>("server_kc")?) {
                    if *rounds < MAX_ROUNDS {
                        return self.channel.say("client/pair-retry", json!({}));
                    }
                    let index = attempt.index;
                    self.end_attempt(state);
                    return self.abort(index, "pairing_code_mismatch");
                }
                let sid = sid(attempt);
                let wrap = |label, value: &Key| encode(&self.channel.seal(&agreed.wrap_key(label, &sid), value));
                let confirm = json!({"client_kc": encode(&agreed.tag()), "wrapped_nonce_B": wrap(NONCE_LABEL, &attempt.nonce)});
                let last = json!({"wrapped_psk": wrap(PSK_LABEL, &attempt.psk.key)});
                attempt.finalized = true;
                self.channel.say("client/pair-confirm", confirm)?;
                self.channel.say("client/pair-finalize", last)?;
            }
            "server/pair-finalize" => {
                if !attempt.finalized {
                    return Err(wrong());
                }
                self.keys.pair_server(&self.channel.peer, &attempt.psk);
            }
            _ => {}
        }
        Ok(())
    }

    /// Misura l'orologio del server a raffiche, come chiede la sezione 9.
    fn follow_clock(&self, times: &Receiver<Message>) -> Result<(), Fault> {
        for round in 0.. {
            // La misura migliore è quella col viaggio più corto.
            let mut best: Option<(i64, i64, i64)> = None;
            let mut whole = true;
            for _ in 0..BURST {
                let mut asked = 0;
                self.channel.say_at("client/time", |now| {
                    asked = now;
                    json!({"client_transmitted": now})
                })?;
                let start = Instant::now();
                let answer = loop {
                    let left = REPLY.saturating_sub(start.elapsed());
                    match times.recv_timeout(left) {
                        // Una risposta in ritardo alla domanda di prima non conta.
                        Ok(m) if m.payload.number("client_transmitted")? != asked => {}
                        other => break other.ok(),
                    }
                };
                let Some(answer) = answer else {
                    whole = false;
                    break;
                };
                let (received, sent) = (answer.payload.number("server_received")?, answer.payload.number("server_transmitted")?);
                let error = ((answer.at - asked) - (sent - received)) / 2;
                let offset = ((received - asked) + (sent - answer.at)) / 2;
                if error > 0 && best.is_none_or(|b| error < b.1) {
                    best = Some((offset, error, answer.at));
                }
            }
            if let Some((offset, error, at)) = best.filter(|_| whole) {
                self.state.lock().unwrap().clock.update(offset, error, at);
                self.changed.notify_all();
            }
            std::thread::sleep(if round < 3 { Duration::from_secs(1) } else { REST });
        }
        Ok(())
    }

    fn say_state(&self, state: &mut State, signal: bool) -> Result<(), Fault> {
        state.signal = Some(signal);
        let signal = if signal { "present" } else { "absent" };
        self.channel.say("client/state", json!({"available": true, "source": {"signal": signal, "name": "Kalulu"}}))
    }

    fn say_signal(&self, state: &mut State) -> Result<(), Fault> {
        if state.signal != Some(state.playing) {
            self.say_state(state, state.playing)?;
        }
        state.signal_since = (state.playing && state.stream.is_none()).then(Instant::now);
        self.asker.clear_hint();
        Ok(())
    }

    /// Prepara il brano da `position`; quello di prima si ferma da solo quando non trova più chi lo prende.
    fn feed(&self, state: &mut State, position: u64) {
        state.feed = None;
        state.position_ms = position;
        let Some(track) = state.track.clone() else { return };
        let (sender, chunks) = sync_channel::<Chunk>(BUFFERED);
        spawn("brano", move || {
            let format = format();
            let read = || -> Result<(), Fault> {
                let mut pcm = Pcm::open(&track.opened, position, format.rate)?;
                while let Some(chunk) = pcm.chunk(format.frames())? {
                    if sender.send(Ok(chunk)).is_err() {
                        break;
                    }
                }
                Ok(())
            };
            if let Err(fault) = read() {
                sender.send(Err(fault)).ok();
            }
        });
        state.feed = Some(Feed { start_ms: position, chunks, played: 0 });
    }

    fn open_stream(self: &Arc<Self>, state: &mut State) -> Result<(), Fault> {
        if state.stream.is_some() || !state.active || !state.playback {
            return Ok(());
        }
        state.signal_since = None;
        self.asker.clear_hint();
        let encoder = Encoder::new(format());
        self.channel.say("client-stream/start", json!({"source": encoder.describe()}))?;
        state.streams += 1;
        let id = state.streams;
        state.stream = Some(id);
        let inner = self.clone();
        spawn("suono", move || {
            if let Err(fault) = inner.stream(id, encoder) {
                inner.fail(fault);
            }
        });
        Ok(())
    }

    fn stop_stream(&self, state: &mut State) -> Result<(), Fault> {
        if state.stream.take().is_none() {
            return Ok(());
        }
        self.channel.say("client-stream/end", json!({"roles": ["source"]}))?;
        // Il server ha smesso di suonare: qui è come una pausa.
        (state.playing, state.buffering) = (false, false);
        if state.signal == Some(true) {
            self.say_state(state, false)?;
        }
        Ok(())
    }

    /// Manda il brano in tempo reale, e silenzio quando è fermo, in arrivo o fra un brano e l'altro.
    fn stream(&self, id: u64, mut encoder: Encoder) -> Result<(), Fault> {
        let silence = vec![[0i16; 2]; encoder.format.frames()];
        let mut captured = now_us();
        let mut idle_since: Option<i64> = None;
        loop {
            {
                let state = &mut *self.state.lock().unwrap();
                if state.stream != Some(id) {
                    return Ok(());
                }
                let mut chunk = None;
                if let Some(feed) = state.feed.as_mut().filter(|_| state.playing) {
                    match feed.chunks.try_recv() {
                        Ok(next) => {
                            feed.played += 1;
                            chunk = Some(next?);
                            state.buffering = false;
                        }
                        Err(TryRecvError::Empty) => state.buffering = true,
                        Err(TryRecvError::Disconnected) => {
                            (state.playing, state.buffering, state.ended) = (false, false, true);
                            (state.feed, state.position_ms) = (None, state.duration());
                        }
                    }
                }
                let now = now_us();
                idle_since = if state.playing { None } else { idle_since.or(Some(now)) };
                if idle_since.is_some_and(|since| now - since > IDLE_US) && state.signal == Some(true) {
                    self.say_state(state, false)?;
                }
                // Dopo un intoppo si riparte da adesso, senza una raffica di suono vecchio.
                if now - captured > MAX_LAG_US {
                    captured = now;
                }
                let gain = state.volume.unwrap_or(1.0).powf(LOUDNESS);
                if let Some(chunk) = chunk.as_mut().filter(|_| gain < 1.0) {
                    chunk.as_flattened_mut().iter_mut().for_each(|s| *s = (f32::from(*s) * gain).round() as i16);
                }
                let at = state.clock.server_time(captured);
                let audio = encoder.encode(chunk.as_ref().unwrap_or(&silence));
                self.channel.binary(|_| [&[AUDIO], at.to_be_bytes().as_slice(), &audio].concat())?;
            }
            captured += CHUNK_MS as i64 * 1000;
            sleep_until(captured);
        }
    }
}

impl Session for Server {
    fn prepare(&mut self, cue: &Cue) {
        self.next = Some(Track::new(cue));
    }

    fn load(&mut self, _: &Media, position_ms: u64, playing: bool, _: &dyn Fn() -> bool) -> io::Result<()> {
        let next = self.next.clone();
        self.act(|inner, state| {
            state.track = next;
            (state.playing, state.buffering, state.ended) = (playing, playing, false);
            inner.feed(state, position_ms);
            inner.say_signal(state)
        })
    }

    fn set_playing(&mut self, playing: bool) -> io::Result<()> {
        self.act(|inner, state| {
            if !playing {
                (state.playing, state.buffering) = (false, false);
            } else if state.track.is_none() {
                return Ok(());
            } else {
                if state.ended {
                    inner.feed(state, 0);
                }
                (state.playing, state.buffering, state.ended) = (true, state.stream.is_none(), false);
            }
            inner.say_signal(state)
        })
    }

    fn seek(&mut self, ms: u64) -> io::Result<()> {
        self.act(|inner, state| {
            state.ended = false;
            inner.feed(state, ms);
            Ok(())
        })
    }

    /// Il server ha il suo volume: questo vale per il suono che gli si manda.
    fn set_volume(&mut self, volume: f32) -> io::Result<()> {
        self.act(|_, state| {
            state.volume = Some(volume.clamp(0.0, 1.0));
            Ok(())
        })
    }

    fn stop(&mut self) -> io::Result<()> {
        self.set_playing(false)?;
        self.act(|_, state| {
            (state.track, state.feed, state.position_ms) = (None, None, 0);
            Ok(())
        })
    }

    fn poll(&mut self) -> io::Result<()> {
        self.refresh();
        let mut state = self.inner.state.lock().unwrap();
        if state.signal_since.is_some_and(|since| since.elapsed() > HINT) {
            state.signal_since = None;
            self.inner.asker.show(Prompt::ChooseInput);
        }
        state.fault.map_or(Ok(()), |f| Err(f.into()))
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

impl Drop for Server {
    fn drop(&mut self) {
        let mut state = self.inner.state.lock().unwrap();
        (state.stream, state.feed) = (None, None);
        if state.fault.is_none() {
            self.inner.channel.say("client/goodbye", json!({"reason": "user_request"})).ok();
        }
        state.fault.get_or_insert(Fault::Cancelled);
        drop(state);
        self.inner.asker.clear_hint();
        self.inner.channel.close();
    }
}
