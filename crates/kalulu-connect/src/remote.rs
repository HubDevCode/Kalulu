//! Chi suona e chi comanda. Uno solo suona: gli altri seguono il suo stato e gli mandano i comandi.

use crate::playback::{
    Action, Command, Playback, RepeatMode, Snapshot, SyncError, SyncKind, SyncMessage, reduce,
};
use crate::wire::MAX_PLAYBACK;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

const TRANSFER_WAIT: i64 = 10_000;
const CLOCK_EVERY: i64 = 10_000;
/// Differenza oltre la quale chi suona corregge l'orologio degli altri.
const DRIFT: i64 = 300;
/// Quanto si aspetta un brano simile, quando si chiede il prossimo e la coda è finita.
const EXTEND_WAIT: i64 = 10_000;

/// Il player, visto da qui. Ogni comando deve essere già fatto quando la funzione ritorna.
pub trait Port: Send {
    fn snapshot(&mut self) -> Playback;
    /// Prende questo stato. Con `track` il brano ricomincia, con `seek` cambia solo il punto.
    fn apply(&mut self, playback: &Playback, change: Change);
    fn set_playing(&mut self, playing: bool);
    /// Il player lo comanda già qualcun altro, per esempio una stanza.
    fn is_blocked(&self) -> bool;
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Change {
    pub track: bool,
    pub seek: bool,
}

/// Che cosa sa fare l'altro dispositivo.
#[derive(Debug, Clone, Copy, Default)]
pub struct Abilities {
    pub clock: bool,
    pub pitch: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    /// Il dispositivo che suona, se l'ascolto è condiviso. Può essere questo.
    pub target: Option<String>,
    /// Suona un altro e da qui si comanda.
    pub following: bool,
    /// Si aspetta che l'altro prenda la musica.
    pub waiting: bool,
    pub controllers: Vec<String>,
    pub error: Option<SyncError>,
    /// Quello che suona l'altro, valido al momento `at`.
    pub playback: Option<Arc<Playback>>,
    pub at: i64,
    /// L'altro sa cambiare la tonalità.
    pub pitch: bool,
}

struct Waiting {
    until: i64,
    pull: bool,
}

pub struct Remote {
    port: Box<dyn Port>,
    local: String,
    peers: HashMap<String, Abilities>,
    default: Option<String>,
    now: i64,
    session: Option<String>,
    /// Il dispositivo che suona, se non è questo.
    target: Option<String>,
    controllers: BTreeSet<String>,
    state: Option<Snapshot>,
    /// Quando è arrivato lo stato di chi suona.
    anchor: i64,
    selection: (i64, Option<String>),
    waiting: Option<Waiting>,
    /// La musica va ripresa appena l'altro conferma di averla.
    pull_after: bool,
    confirmed: Option<String>,
    /// Chi ci aveva la musica quando si è rinunciato: il suo stato in ritardo non conta.
    ignored: HashSet<String>,
    pulled: HashMap<String, String>,
    /// «Prossimo» chiesto a coda finita: chi, quale brano e fino a quando aspettare.
    extending: Option<(String, i64, i64)>,
    last_clock: i64,
    last_legacy: i64,
    error: Option<SyncError>,
    pub out: Vec<(String, SyncMessage)>,
}

fn new_id() -> String {
    format!("{:x}:{:x}", fastrand::u64(..), fastrand::u64(..))
}

impl Remote {
    pub fn new(port: Box<dyn Port>, local: String) -> Self {
        Self {
            port,
            local,
            peers: HashMap::new(),
            default: None,
            now: 0,
            session: None,
            target: None,
            controllers: BTreeSet::new(),
            state: None,
            anchor: 0,
            selection: (0, None),
            waiting: None,
            pull_after: false,
            confirmed: None,
            ignored: HashSet::new(),
            pulled: HashMap::new(),
            extending: None,
            last_clock: 0,
            last_legacy: 0,
            error: None,
            out: Vec::new(),
        }
    }

    pub fn set_now(&mut self, now: i64) {
        self.now = now;
    }

    pub fn set_default(&mut self, device: Option<String>) {
        self.default = device;
    }

    pub fn is_active(&self) -> bool {
        self.session.is_some()
    }

    pub fn is_following(&self) -> bool {
        self.target.is_some()
    }

    pub fn status(&self) -> Status {
        let following = self.is_following();
        let state = self.state.as_ref().filter(|_| following);
        let target = self.target.clone();
        Status {
            pitch: target
                .as_ref()
                .is_some_and(|t| self.peers.get(t).is_some_and(|a| a.pitch)),
            target: target.or_else(|| self.session.as_ref().map(|_| self.local.clone())),
            following,
            waiting: self.waiting.is_some(),
            controllers: self.controllers.iter().cloned().collect(),
            error: self.error,
            playback: state.map(|s| Arc::new(s.playback.clone())),
            at: self.anchor,
        }
    }

    // ---- Spedire ----

    fn send(&mut self, peer: &str, message: SyncMessage) -> bool {
        let known = self.peers.contains_key(peer);
        if known {
            self.out.push((peer.into(), message));
        }
        known
    }

    fn send_checked(&mut self, peer: &str, mut message: SyncMessage) {
        let tells = matches!(message.kind, SyncKind::State | SyncKind::Update);
        if tells && self.selection.0 != 0 && self.selection.1.as_deref() != Some(peer) {
            message.selection_revision = self.selection.0;
        }
        if !self.send(peer, message) {
            self.error = Some(SyncError::Unavailable);
        }
    }

    fn send_error(&mut self, peer: &str, error: SyncError) {
        let message = SyncMessage {
            error: Some(error),
            ..self.about(SyncKind::Error)
        };
        self.send(peer, message);
    }

    fn command_error(&mut self, sender: &str, error: SyncError) {
        if sender == self.local {
            self.error = Some(error);
        } else {
            self.send_error(sender, error);
        }
    }

    /// Un messaggio sulla sessione di adesso.
    fn about(&self, kind: SyncKind) -> SyncMessage {
        SyncMessage {
            session_id: self.session.clone(),
            ..SyncMessage::new(kind)
        }
    }

    fn release(&mut self, peer: &str, pause: bool) {
        let message = SyncMessage {
            pause,
            ..self.about(SyncKind::Release)
        };
        self.send(peer, message);
    }

    fn position(&self, state: &Snapshot) -> i64 {
        let anchor = if self.is_following() {
            self.anchor
        } else {
            state.anchor_time_ms
        };
        position_at(&state.playback, anchor, self.now)
    }

    fn state_message(&self) -> Option<SyncMessage> {
        let mut snapshot = self.state.clone()?;
        snapshot.playback.position_ms = self.position(&snapshot);
        snapshot.anchor_time_ms = self.now;
        Some(SyncMessage {
            queue_state_id: snapshot.queue_state_id.clone(),
            snapshot: Some(snapshot),
            ..self.about(SyncKind::State)
        })
    }

    fn send_state(&mut self, peer: &str) {
        if let Some(message) = self.state_message() {
            self.send_checked(peer, message);
        }
    }

    fn broadcast_state(&mut self) {
        for peer in self.controllers.clone() {
            self.send_state(&peer);
        }
    }

    /// `legacy`: solo a chi non sa far andare avanti l'orologio da sé.
    fn broadcast_update(&mut self, seek: bool, track: bool, legacy: bool) {
        let Some(state) = &self.state else { return };
        let playback = &state.playback;
        let message = SyncMessage {
            revision: state.revision,
            queue_revision: state.queue_revision,
            track_revision: state.track_revision,
            index: playback.queue.current_index,
            position_ms: self.position(state),
            duration_ms: playback.duration_ms,
            playing: playback.playing,
            speed: playback.speed,
            pitch: playback.pitch,
            volume: playback.volume,
            repeat_mode: playback.repeat_mode,
            seek,
            ready: playback.ready,
            can_extend_queue: playback.can_extend_queue,
            playback_error: playback.playback_error,
            queue_state_id: state.queue_state_id.clone(),
            ..self.about(SyncKind::Update)
        };
        self.last_legacy = self.now;
        if !legacy {
            self.last_clock = self.now;
        }
        for peer in self.controllers.clone() {
            let clock = self.peers.get(&peer).is_some_and(|a| a.clock);
            if track && !clock {
                self.send_state(&peer);
            } else if !legacy || !clock {
                self.send_checked(&peer, message.clone());
            }
        }
    }

    // ---- Dispositivi ----

    pub fn peer_connected(&mut self, peer: &str, abilities: Abilities) {
        self.peers.insert(peer.into(), abilities);
    }

    pub fn peer_lost(&mut self, peer: &str, intentional: bool) {
        self.peers.remove(peer);
        if self.target.as_deref() == Some(peer) {
            self.end(true, (!intentional).then_some(SyncError::Unavailable));
        } else if self.controllers.remove(peer) && self.controllers.is_empty() {
            self.end(false, None);
        }
    }

    /// Chiede a chi è collegato se sta suonando, per poterlo comandare da qui.
    pub fn discover(&mut self) {
        if self.is_active() || self.peers.is_empty() || self.port.is_blocked() {
            return;
        }
        if self.port.snapshot().playing {
            return;
        }
        for peer in self.peers.keys().cloned().collect::<Vec<_>>() {
            let message = SyncMessage {
                auto: true,
                ..SyncMessage::new(SyncKind::Attach)
            };
            self.send(&peer, message);
        }
    }

    pub fn stop(&mut self) {
        if let Some(target) = self.target.clone() {
            self.release(&target, false);
        }
        for peer in self.controllers.clone() {
            self.release(&peer, false);
        }
        let pause = self.is_following();
        self.end(pause, None);
        self.ignored.clear();
        self.pulled.clear();
    }

    // ---- Comandi da qui ----

    /// Falso se il comando riguarda il player di questo computer. `revision` è la coda che si vedeva.
    pub fn command(&mut self, command: Command, revision: Option<i64>) -> bool {
        if let Some(target) = self.target.clone() {
            self.send_command(&target, command, revision);
            return true;
        }
        self.session.is_none() && self.start_on_default(&command)
    }

    fn send_command(&mut self, target: &str, mut command: Command, revision: Option<i64>) {
        let Some(state) = &self.state else {
            // La coda dell'altro non è ancora arrivata: solo i comandi che non la usano.
            if command.uses_places() {
                self.error = Some(SyncError::StaleQueue);
                return;
            }
            let message = SyncMessage {
                command: Some(command),
                ..self.about(SyncKind::Command)
            };
            return self.send_checked(target, message);
        };
        let queue_revision = revision.unwrap_or(state.queue_revision);
        if command.uses_places() && queue_revision != state.queue_revision {
            self.error = Some(SyncError::StaleQueue);
            return self.ask_state(target);
        }
        let can_pitch = self.peers.get(target).is_some_and(|a| a.pitch);
        if command.action == Action::Pitch && !can_pitch {
            self.error = Some(SyncError::NotAllowed);
            return;
        }
        if command.action == Action::Seek {
            // Il punto scelto vale per il brano che si vedeva.
            command
                .expected_track_revision
                .get_or_insert(state.track_revision);
        }
        let message = SyncMessage {
            command: Some(command),
            queue_revision,
            ..self.about(SyncKind::Command)
        };
        self.send_checked(target, message);
    }

    fn start_on_default(&mut self, command: &Command) -> bool {
        let Some(target) = self.default.clone() else {
            return false;
        };
        let starts = matches!(
            command.action,
            Action::Play | Action::Select | Action::ReplaceQueue
        );
        if !starts || !self.peers.contains_key(&target) || self.port.is_blocked() {
            return false;
        }
        let Some((next, _)) = reduce(&self.port.snapshot(), command) else {
            return false;
        };
        if !next.is_valid() || !next.is_shareable() {
            return false;
        }
        self.transfer(&target, Some(next));
        self.is_following()
    }

    /// Sposta la musica su un altro dispositivo, o la riporta qui.
    pub fn transfer_to(&mut self, device: &str) {
        self.error = None;
        if device == self.local {
            self.pull_back();
        } else {
            self.transfer(device, None);
        }
    }

    fn transfer(&mut self, device: &str, wanted: Option<Playback>) {
        if !self.peers.contains_key(device) {
            return self.error = Some(SyncError::Unavailable);
        }
        if self.port.is_blocked() {
            return self.error = Some(SyncError::NotAllowed);
        }
        self.pulled.remove(device);
        let previous = self.target.clone().filter(|t| t != device);
        let playback = match (&wanted, &self.state) {
            (Some(_), _) => wanted.unwrap_or_default(),
            // Seguendo un altro, la musica da spostare è la sua.
            (None, Some(state)) if self.is_following() => Playback {
                position_ms: self.position(state),
                ..state.playback.clone()
            },
            _ => self.port.snapshot(),
        };
        let session = new_id();
        if playback.queue.displayed_items.is_empty() {
            if let Some(previous) = previous {
                self.release(&previous, true);
            }
            self.follow(device, session, None);
            self.send(device, SyncMessage::new(SyncKind::Attach));
            return;
        }
        if !playback.is_valid() {
            return self.error = Some(SyncError::InvalidMessage);
        }
        if !playback.is_shareable() {
            return self.error = Some(SyncError::UnshareableQueue);
        }
        let snapshot = Snapshot {
            session_id: session.clone(),
            revision: 1,
            queue_revision: 1,
            track_revision: 1,
            playback,
            anchor_time_ms: self.now,
            queue_state_id: new_id(),
        };
        if !fits(&snapshot) {
            return self.error = Some(SyncError::TooLarge);
        }
        if let Some(previous) = previous {
            self.release(&previous, true);
        }
        self.follow(device, session, Some(snapshot.clone()));
        let message = SyncMessage {
            snapshot: Some(snapshot),
            ..self.about(SyncKind::Transfer)
        };
        self.send(device, message);
    }

    fn pull_back(&mut self) {
        let Some(target) = self.target.clone() else {
            return;
        };
        if self.port.is_blocked() {
            return self.error = Some(SyncError::NotAllowed);
        }
        if self.waiting.as_ref().is_some_and(|w| !w.pull) {
            // L'altro può tenere la sua sessione: prima si aspetta di sapere quale.
            self.pull_after = true;
            return;
        }
        let message = self.about(SyncKind::Pull);
        self.send(&target, message);
        self.wait(true);
    }

    fn wait(&mut self, pull: bool) {
        self.waiting = Some(Waiting {
            until: self.now + TRANSFER_WAIT,
            pull,
        });
    }

    fn follow(&mut self, device: &str, session: String, state: Option<Snapshot>) {
        if !self.is_following() {
            for peer in std::mem::take(&mut self.controllers) {
                self.release(&peer, false);
            }
        }
        self.ignored.remove(device);
        (self.pull_after, self.confirmed, self.extending) = (false, None, None);
        self.state = state;
        self.anchor = self.now;
        (self.session, self.target) = (Some(session), Some(device.into()));
        self.error = None;
        self.port.set_playing(false);
        self.wait(false);
    }

    /// Finisce l'ascolto condiviso. Chi seguiva si ritrova qui la coda, in pausa.
    fn end(&mut self, pause: bool, error: Option<SyncError>) {
        if let Some(target) = self.target.take() {
            if self.pull_after || self.waiting.as_ref().is_some_and(|w| !w.pull) {
                self.ignored.insert(target);
            }
            if let Some(state) = self.state.take() {
                let position_ms = position_at(&state.playback, self.anchor, self.now);
                let playback = Playback {
                    playing: false,
                    position_ms,
                    volume: self.port.snapshot().volume,
                    ..state.playback
                };
                let change = Change {
                    track: true,
                    seek: true,
                };
                self.port.apply(&playback, change);
            }
        } else if pause && self.session.is_some() {
            self.port.set_playing(false);
        }
        (self.session, self.state) = (None, None);
        (self.waiting, self.extending) = (None, None);
        (self.pull_after, self.confirmed) = (false, None);
        self.controllers.clear();
        self.selection = (0, None);
        self.error = error;
    }

    /// L'altro non ha risposto in tempo o ha detto di no.
    fn abort(&mut self, error: SyncError) {
        if self.waiting.as_ref().is_some_and(|w| w.pull) && !self.pull_after {
            self.waiting = None;
            self.error = Some(error);
            return;
        }
        if let (Some(target), Some(session)) = (self.target.clone(), self.confirmed.take()) {
            let message = SyncMessage {
                session_id: Some(session),
                pause: true,
                ..SyncMessage::new(SyncKind::Release)
            };
            self.send(&target, message);
        }
        self.end(true, Some(error));
    }

    // ---- Messaggi ----

    pub fn message(&mut self, peer: &str, message: SyncMessage) {
        if !self.peers.contains_key(peer) {
            return;
        }
        let following_peer = self.target.as_deref() == Some(peer);
        let same_session = message.session_id == self.session;
        match message.kind {
            SyncKind::Attach => self.on_attach(peer, message.auto),
            SyncKind::Transfer => self.on_transfer(peer, message),
            SyncKind::Pull => {
                if same_session && !self.is_following() && self.controllers.contains(peer) {
                    self.on_pull(peer);
                }
            }
            SyncKind::State => self.on_state(peer, message),
            SyncKind::Update => {
                if same_session && following_peer {
                    self.on_update(peer, &message);
                }
            }
            SyncKind::Command => {
                if same_session
                    && !self.is_following()
                    && self.controllers.contains(peer)
                    && let Some(command) = message.command
                {
                    self.run(peer, &command, message.queue_revision, true);
                }
            }
            SyncKind::Release if !same_session => {}
            SyncKind::Release => {
                if following_peer {
                    self.end(true, None);
                } else if self.controllers.remove(peer) {
                    if message.pause {
                        self.port.set_playing(false);
                    }
                    if self.controllers.is_empty() {
                        self.end(false, None);
                    }
                }
            }
            SyncKind::Error => {
                let error = message.error.unwrap_or(SyncError::Unavailable);
                if following_peer && self.waiting.is_some() {
                    self.abort(error);
                } else if following_peer || self.controllers.contains(peer) {
                    self.error = Some(error);
                }
            }
        }
    }

    fn ask_state(&mut self, peer: &str) {
        self.send_checked(peer, SyncMessage::new(SyncKind::Attach));
    }

    fn on_attach(&mut self, peer: &str, auto: bool) {
        if self.is_following() || self.port.is_blocked() {
            if !auto {
                self.send_error(peer, SyncError::NotAllowed);
            }
            return;
        }
        if self.state.is_none() {
            let playback = self.port.snapshot();
            if auto && (!playback.playing || playback.queue.displayed_items.is_empty()) {
                return;
            }
            let problem = if !playback.is_valid() {
                Some(SyncError::Unavailable)
            } else if !playback.is_shareable() {
                Some(SyncError::UnshareableQueue)
            } else {
                None
            };
            let snapshot = Snapshot {
                session_id: new_id(),
                revision: 1,
                queue_revision: 1,
                track_revision: 1,
                playback,
                anchor_time_ms: self.now,
                queue_state_id: new_id(),
            };
            let problem = problem.or((!fits(&snapshot)).then_some(SyncError::TooLarge));
            if let Some(problem) = problem {
                return self.send_error(peer, problem);
            }
            self.selection = (0, None);
            self.session = Some(snapshot.session_id.clone());
            self.state = Some(snapshot);
        }
        self.controllers.insert(peer.into());
        self.send_state(peer);
    }

    fn on_transfer(&mut self, peer: &str, message: SyncMessage) {
        let Some(snapshot) = message.snapshot else {
            return;
        };
        let good = !snapshot.session_id.is_empty()
            && snapshot.playback.is_valid()
            && snapshot.playback.is_shareable();
        if self.target.as_deref() == Some(peer) {
            let same = message.session_id == self.session
                && message.session_id == Some(snapshot.session_id.clone());
            if same && good {
                self.take_back(peer, snapshot);
            }
            return;
        }
        if self.port.is_blocked() {
            return self.send_error(peer, SyncError::NotAllowed);
        }
        if !good {
            return self.send_error(peer, SyncError::InvalidMessage);
        }
        if let Some(target) = self.target.clone() {
            self.release(&target, true);
            // La coda che arriva prende il posto di quella che si seguiva.
            self.state = None;
            self.end(false, None);
        }
        let old = self.state.take();
        let revision = |get: fn(&Snapshot) -> i64| old.as_ref().map_or(0, get) + 1;
        let adopted = Snapshot {
            session_id: old
                .as_ref()
                .map_or(snapshot.session_id, |o| o.session_id.clone()),
            revision: revision(|s| s.revision),
            queue_revision: revision(|s| s.queue_revision),
            track_revision: revision(|s| s.track_revision),
            anchor_time_ms: self.now,
            queue_state_id: new_id(),
            playback: Playback {
                volume: self.port.snapshot().volume,
                ..snapshot.playback
            },
        };
        self.selection = (adopted.revision, Some(peer.into()));
        self.session = Some(adopted.session_id.clone());
        self.controllers.insert(peer.into());
        self.error = None;
        let change = Change {
            track: true,
            seek: true,
        };
        self.port.apply(&adopted.playback, change);
        self.state = Some(adopted);
        self.broadcast_state();
    }

    /// L'altro ha restituito la musica.
    fn take_back(&mut self, peer: &str, snapshot: Snapshot) {
        if self.pull_after {
            self.pulled.insert(peer.into(), snapshot.session_id);
        }
        self.state = None;
        (self.waiting, self.pull_after) = (None, false);
        self.end(false, None);
        let playback = Playback {
            volume: self.port.snapshot().volume,
            ..snapshot.playback
        };
        let change = Change {
            track: true,
            seek: true,
        };
        self.port.apply(&playback, change);
    }

    fn on_pull(&mut self, peer: &str) {
        let Some(mut snapshot) = self.state.clone() else {
            return;
        };
        snapshot.playback.position_ms = self.position(&snapshot);
        let message = SyncMessage {
            snapshot: Some(snapshot),
            ..self.about(SyncKind::Transfer)
        };
        self.send(peer, message);
        self.controllers.remove(peer);
        for other in self.controllers.clone() {
            self.release(&other, false);
        }
        self.end(true, None);
    }

    fn on_state(&mut self, peer: &str, message: SyncMessage) {
        let Some(mut snapshot) = message.snapshot else {
            return;
        };
        let good = !snapshot.session_id.is_empty()
            && snapshot.playback.is_valid()
            && snapshot.playback.is_shareable();
        if !good {
            return self.send_error(peer, SyncError::InvalidMessage);
        }
        if self.pulled.get(peer) == Some(&snapshot.session_id) {
            return;
        }
        if !self.is_following() {
            let busy = self.is_active() || self.ignored.contains(peer) || self.port.is_blocked();
            if busy || self.port.snapshot().playing {
                return;
            }
            self.follow(peer, snapshot.session_id.clone(), None);
        }
        if self.target.as_deref() != Some(peer) {
            return;
        }
        if self.pull_after && self.waiting.as_ref().is_some_and(|w| w.pull) {
            return;
        }
        let old = self.state.as_ref();
        if old
            .is_some_and(|o| o.session_id == snapshot.session_id && snapshot.revision < o.revision)
        {
            return;
        }
        self.waiting = None;
        let clock = self.peers.get(peer).is_some_and(|a| a.clock);
        if !clock && snapshot.playback.playback_error.is_none() {
            snapshot.playback.ready = true;
        }
        self.error = snapshot.playback.playback_error;
        self.session = Some(snapshot.session_id.clone());
        self.state = Some(snapshot);
        self.anchor = self.now;
        if self.pull_after {
            self.confirmed.clone_from(&self.session);
            let message = self.about(SyncKind::Pull);
            self.send(peer, message);
            self.wait(true);
        }
    }

    fn on_update(&mut self, peer: &str, message: &SyncMessage) {
        let Some(state) = &self.state else {
            return self.ask_state(peer);
        };
        if message.revision < state.revision {
            return;
        }
        let clock = self.peers.get(peer).is_some_and(|a| a.clock);
        let missed = if clock {
            message.queue_state_id.is_empty() || message.queue_state_id != state.queue_state_id
        } else {
            message.track_revision != state.track_revision
                || message.index != state.playback.queue.current_index
        };
        if missed
            || message.queue_revision != state.queue_revision
            || message.track_revision < state.track_revision
        {
            return self.ask_state(peer);
        }
        let mut playback = Playback {
            position_ms: message.position_ms,
            duration_ms: message.duration_ms,
            playing: message.playing,
            speed: message.speed,
            pitch: message.pitch.or(state.playback.pitch),
            volume: message.volume,
            repeat_mode: message.repeat_mode,
            ready: message.ready,
            can_extend_queue: message.can_extend_queue,
            playback_error: message.playback_error,
            ..state.playback.clone()
        };
        playback.queue.current_index = message.index;
        if !playback.has_valid_numbers() {
            return self.send_error(peer, SyncError::InvalidMessage);
        }
        let old_error = state.playback.playback_error;
        self.state = Some(Snapshot {
            revision: message.revision,
            track_revision: message.track_revision,
            playback,
            ..state.clone()
        });
        self.anchor = self.now;
        self.update_error(old_error, message.playback_error);
    }

    fn update_error(&mut self, old: Option<SyncError>, new: Option<SyncError>) {
        if old != new && (new.is_some() || self.error == old) {
            self.error = new;
        }
    }

    // ---- Quando suona questo ----

    fn run(&mut self, sender: &str, command: &Command, queue_revision: i64, may_extend: bool) {
        self.observe();
        let Some(state) = self.state.clone() else {
            return;
        };
        let expected = command.expected_track_revision;
        if (command.uses_places() && queue_revision != state.queue_revision)
            || (command.action == Action::ReplaceCurrent && expected.is_none())
            || expected.is_some_and(|e| e != state.track_revision)
        {
            self.command_error(sender, SyncError::StaleQueue);
            return self.send_state(sender);
        }
        let base = Playback {
            position_ms: self.position(&state),
            ..state.playback.clone()
        };
        let Some((mut playback, track)) = reduce(&base, command) else {
            return self.command_error(sender, SyncError::InvalidMessage);
        };
        if track || command.action == Action::Play {
            playback.playback_error = None;
        }
        let queue = !playback.queue.is_same(&base.queue)
            || playback.explicit_radio_queue != base.explicit_radio_queue
            || playback.recommendations_locked != base.recommendations_locked;
        if queue && !playback.is_shareable() {
            return self.command_error(sender, SyncError::UnshareableQueue);
        }
        self.extending = None;
        let selects = track
            || matches!(
                command.action,
                Action::Next | Action::Previous | Action::ReplaceQueue
            );
        let mut updated = Snapshot {
            revision: state.revision + 1,
            queue_revision: state.queue_revision + i64::from(queue),
            track_revision: state.track_revision + i64::from(track),
            queue_state_id: if queue {
                new_id()
            } else {
                state.queue_state_id.clone()
            },
            anchor_time_ms: self.now,
            playback,
            session_id: state.session_id.clone(),
        };
        if queue && !fits(&updated) {
            return self.command_error(sender, SyncError::TooLarge);
        }
        if selects {
            self.selection = (updated.revision, Some(sender.into()));
        }
        let ended = command.action == Action::Next && !track;
        if ended && may_extend && base.can_extend_queue && !base.recommendations_locked {
            // Non c'è ancora un prossimo brano: si aspetta quello simile.
            updated.playback = base;
            self.extending = Some((sender.into(), state.track_revision, self.now + EXTEND_WAIT));
            self.state = Some(updated);
            return self.broadcast_update(false, false, false);
        }
        let seek = track || matches!(command.action, Action::Seek | Action::Previous);
        self.update_error(
            state.playback.playback_error,
            updated.playback.playback_error,
        );
        self.port.apply(&updated.playback, Change { track, seek });
        self.state = Some(updated);
        if queue {
            self.broadcast_state();
        } else {
            self.broadcast_update(seek, track, false);
        }
    }

    /// Guarda che cosa è cambiato nel player di questo computer e lo racconta a chi comanda.
    fn observe(&mut self) {
        if self.is_following() {
            return;
        }
        let Some(state) = self.state.clone() else {
            return;
        };
        let old = &state.playback;
        let mut now = self.port.snapshot();
        // Il player queste cose non le sa: valgono quelle decise insieme.
        now.explicit_radio_queue = old.explicit_radio_queue;
        now.recommendations_locked = old.recommendations_locked;
        now.queue.recommendations_songs_only = old.queue.recommendations_songs_only;
        now.finite = old.finite;
        let queue = !now.queue.is_same(&old.queue);
        let id = |p: &Playback| p.queue.current().map(|t| t.id.clone());
        let track =
            now.queue.current_index != old.queue.current_index && !queue || id(&now) != id(old);
        if !now.has_valid_numbers()
            || (queue && !now.queue.displayed_items.iter().all(|t| !t.id.is_empty()))
        {
            return;
        }
        if (queue || track) && !now.is_shareable() {
            // Un file di questo computer: gli altri non possono seguirlo.
            for peer in self.controllers.clone() {
                self.send_error(&peer, SyncError::UnshareableQueue);
                self.release(&peer, false);
            }
            return self.end(false, Some(SyncError::UnshareableQueue));
        }
        let position = self.position(&state);
        let drift = now.playing && now.ready && (now.position_ms - position).abs() > DRIFT;
        let changed = queue
            || track
            || now.repeat_mode != old.repeat_mode
            || now.title != old.title
            || now.ready != old.ready
            || now.playing != old.playing
            || now.volume != old.volume
            || now.speed != old.speed
            || (old.pitch.is_some() && now.pitch != old.pitch)
            || now.can_extend_queue != old.can_extend_queue
            || now.playback_error != old.playback_error
            || (now.duration_ms > 0 && now.duration_ms != old.duration_ms)
            || (!now.playing && (now.position_ms - position).abs() > DRIFT);
        if !changed && !drift {
            return;
        }
        let title = now.title != old.title;
        let updated = Snapshot {
            revision: state.revision + 1,
            queue_revision: state.queue_revision + i64::from(queue),
            track_revision: state.track_revision + i64::from(track),
            queue_state_id: if queue {
                new_id()
            } else {
                state.queue_state_id.clone()
            },
            anchor_time_ms: self.now,
            playback: now,
            session_id: state.session_id.clone(),
        };
        if queue && !fits(&updated) {
            self.error = Some(SyncError::TooLarge);
            return;
        }
        self.update_error(old.playback_error, updated.playback.playback_error);
        self.state = Some(updated);
        if queue || title {
            self.broadcast_state();
        } else {
            self.broadcast_update(false, track, false);
        }
    }

    /// Da chiamare spesso mentre l'ascolto è condiviso.
    pub fn tick(&mut self) {
        if self.waiting.as_ref().is_some_and(|w| self.now >= w.until) {
            self.abort(SyncError::Unavailable);
        }
        if self.is_following() || self.state.is_none() {
            return;
        }
        self.observe();
        if let Some((sender, track, until)) = self.extending.clone() {
            let state = self.state.as_ref();
            let (same, more, revision) = state.map_or((false, false, 0), |s| {
                let queue = &s.playback.queue;
                let last = queue.displayed_items.len() as i64 - 1;
                (
                    s.track_revision == track,
                    queue.current_index < last || s.playback.repeat_mode == RepeatMode::All,
                    s.queue_revision,
                )
            });
            if !same {
                self.extending = None;
            } else if more || self.now >= until {
                self.extending = None;
                self.run(&sender, &Command::new(Action::Next), revision, false);
            }
        }
        if self.state.as_ref().is_some_and(|s| s.playback.playing) {
            if self.now - self.last_clock >= CLOCK_EVERY {
                self.broadcast_update(false, false, false);
            } else if self.now - self.last_legacy >= 1000 {
                self.broadcast_update(false, false, true);
            }
        }
    }
}

/// Dove è arrivato un ascolto che al momento `at` era nel punto scritto.
pub fn position_at(playback: &Playback, at: i64, now: i64) -> i64 {
    let elapsed = if playback.playing && playback.ready {
        (now - at).max(0)
    } else {
        0
    };
    let position = playback.position_ms + (elapsed as f64 * f64::from(playback.speed)) as i64;
    let end = if playback.duration_ms > 0 {
        playback.duration_ms
    } else {
        i64::MAX
    };
    position.clamp(0, end)
}

fn fits(snapshot: &Snapshot) -> bool {
    // Il resto del messaggio sta largamente in un kilobyte.
    serde_json::to_vec(snapshot).is_ok_and(|b| b.len() + 1024 <= MAX_PLAYBACK)
}
