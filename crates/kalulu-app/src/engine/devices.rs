//! La musica su altri dispositivi: altri Kalulu e Meld in casa, TV e casse.

use kalulu_lang::tr;
use super::*;
use kalulu_cast::{Connection, Problem, Prompt, Protocol};
use kalulu_connect::{Account, Action as Do, Command, Connect, DeviceKind, PeerState, Playback, RepeatMode, SyncError};
use kalulu_player::Queue;

/// I comandi di chi ascolta: vanno al player, o al dispositivo che suona al suo posto.
#[derive(Clone)]
pub(super) struct Deck {
    player: sound::Player,
    pub connect: Connect,
}

impl Deck {
    pub fn new(player: sound::Player, connect: Connect) -> Self {
        Self { player, connect }
    }

    /// Quello che suona l'altro dispositivo, se da qui si comanda.
    pub fn remote(&self) -> Option<Arc<Playback>> {
        let state = self.connect.state();
        state.playback.following.then(|| state.playback.playback.clone()).flatten()
    }

    /// Dove è arrivata la musica, qui o altrove.
    pub fn position(&self) -> sound::Position {
        match self.remote() {
            Some(playback) => sound::Position {
                ms: self.connect.position_ms().unwrap_or(0),
                duration_ms: playback.duration_ms.max(0) as u64,
                ..Default::default()
            },
            None => self.player.position(),
        }
    }

    /// Vero se il comando è andato altrove.
    fn send(&self, command: Command) -> bool {
        self.connect.state().enabled && self.connect.command(command)
    }

    pub fn play(&self, songs: Vec<yt::Song>, start: usize, more: Option<Continuation>) {
        if !self.send(Command::play(&songs, start, None, more.is_some())) {
            self.player.play(songs, start, more);
        }
    }

    pub fn play_radio(&self, song: yt::Song) {
        if !self.send(Command::radio(&song)) {
            self.player.play_radio(song);
        }
    }

    pub fn play_next(&self, songs: Vec<yt::Song>) {
        if !self.send(Command::add(&songs, true, false)) {
            self.player.play_next(songs);
        }
    }

    pub fn add_to_queue(&self, songs: Vec<yt::Song>) {
        if !self.send(Command::add(&songs, false, false)) {
            self.player.add_to_queue(songs);
        }
    }

    pub fn toggle(&self) {
        let playing = self.remote().is_some_and(|p| p.playing);
        if !self.send(if playing { Command::pause() } else { Command::new(Do::Play) }) {
            self.player.toggle();
        }
    }

    pub fn resume(&self) {
        if !self.send(Command::new(Do::Play)) {
            self.player.resume();
        }
    }

    #[cfg(target_os = "android")]
    pub fn pause(&self) {
        if !self.send(Command::pause()) {
            self.player.pause();
        }
    }

    pub fn next(&self) {
        if !self.send(Command::new(Do::Next)) {
            self.player.next();
        }
    }

    pub fn previous(&self) {
        if !self.send(Command::new(Do::Previous)) {
            self.player.previous();
        }
    }

    pub fn play_index(&self, index: usize) {
        if !self.send(Command::select(index)) {
            self.player.play_index(index);
        }
    }

    pub fn seek(&self, ms: u64) {
        if !self.send(Command::seek(ms)) {
            self.player.seek(ms);
        }
    }

    pub fn toggle_shuffle(&self) {
        if !self.send(Command::new(Do::Shuffle)) {
            self.player.toggle_shuffle();
        }
    }

    pub fn cycle_repeat(&self) {
        let next = match self.remote().map(|p| p.repeat_mode) {
            Some(RepeatMode::Off) => RepeatMode::All,
            Some(RepeatMode::All) => RepeatMode::One,
            _ => RepeatMode::Off,
        };
        if !self.send(Command::repeat(next)) {
            self.player.cycle_repeat();
        }
    }

    pub fn set_repeat(&self, repeat: Repeat) {
        let there = match repeat {
            Repeat::Off => RepeatMode::Off,
            Repeat::All => RepeatMode::All,
            Repeat::One => RepeatMode::One,
        };
        if !self.send(Command::repeat(there)) {
            self.player.set_repeat(repeat);
        }
    }

    pub fn set_volume(&self, volume: f32) {
        if self.remote().is_none() || !self.send(Command::volume(volume)) {
            self.player.set_volume(volume);
        }
    }

    pub fn move_song(&self, from: usize, to: usize) {
        if !self.send(Command::move_song(from, to)) {
            self.player.move_song(from, to);
        }
    }

    /// Vero se il brano è stato tolto da un'altra parte.
    pub fn remove_elsewhere(&self, at: usize) -> bool {
        self.send(Command::remove([at]))
    }

    /// Chiude la musica, come Meld quando si butta giù il mini player.
    pub fn close(&self) {
        if !self.send(Command::new(Do::Clear)) {
            self.player.close();
        }
    }

    pub fn clear_upcoming(&self) {
        if !self.send(Command::new(Do::Clear)) {
            self.player.clear_upcoming();
        }
    }
}

/// Ciò che si ascolta, qui o altrove. Rifà il conto solo quando l'altro dice qualcosa di nuovo.
#[cfg(any(test, target_os = "android"))]
#[derive(Default)]
pub(super) struct Heard(Option<(Arc<Playback>, Arc<sound::State>)>);

#[cfg(any(test, target_os = "android"))]
impl Heard {
    /// Lo stato da mostrare, e vero se suona un altro dispositivo.
    pub fn now(&mut self, remote: Option<Arc<Playback>>, live: Arc<sound::State>) -> (Arc<sound::State>, bool) {
        let Some(playback) = remote else {
            self.0 = None;
            return (live, false);
        };
        if let Some((_, state)) = self.0.as_ref().filter(|(old, _)| Arc::ptr_eq(old, &playback)) {
            return (state.clone(), true);
        }
        let state = Arc::new(as_state(&playback, &live));
        self.0 = Some((playback, state.clone()));
        (state, true)
    }
}

/// Quello che suona l'altro, scritto come lo stato del player di qui.
fn as_state(playback: &Playback, live: &sound::State) -> sound::State {
    let songs: Vec<yt::Song> = playback.queue.displayed_items.iter().map(|t| t.song()).collect();
    let index = playback.queue.index().unwrap_or(0).min(songs.len().saturating_sub(1));
    let song = songs.get(index).cloned();
    let mut queue = Queue::default();
    if !songs.is_empty() {
        queue.set(songs, index);
    }
    sound::State {
        status: match playback.playback_error {
            Some(_) => Status::Failed(tr("It won't start on the other device").into()),
            None if !playback.ready => Status::Loading,
            None if playback.playing => Status::Playing,
            None => Status::Paused,
        },
        playing: playback.playing,
        queue: Arc::new(queue),
        song,
        duration_ms: playback.duration_ms.max(0) as u64,
        repeat: match playback.repeat_mode {
            RepeatMode::Off => Repeat::Off,
            RepeatMode::All => Repeat::All,
            RepeatMode::One => Repeat::One,
        },
        volume: playback.volume,
        title: playback.title.clone(),
        ..live.clone()
    }
}

pub(super) fn protocol(p: Protocol) -> &'static str {
    match p {
        Protocol::GoogleCast => "Google Cast",
        Protocol::Dlna => "DLNA",
        Protocol::Sonos => "Sonos",
        Protocol::Fcast => "FCast",
        Protocol::Sendspin => "Sendspin",
        Protocol::SendspinServer => tr("Sendspin server"),
    }
}

pub(super) fn trouble(problem: Problem) -> &'static str {
    match problem {
        Problem::NoMusic => tr("Play a song, then choose where to hear it"),
        Problem::InRoom => tr("While listening with others, music only plays from here"),
        Problem::ConnectionFailed => tr("Couldn't connect"),
        Problem::Unsupported => tr("This song can't be played there"),
        Problem::PlaybackFailed => tr("The device stopped responding"),
        Problem::PortBusy => tr("Another program is using the port I stream from"),
        Problem::Unreachable => tr("The device can't get the song: it's usually the firewall, port 57643"),
        Problem::TakenOver => tr("The speaker is busy with another player"),
    }
}

/// Quello che si deve fare per collegarsi a `name`, da mostrare.
fn pairing(prompt: Option<&Prompt>, name: &str) -> Pairing {
    let made = |kind: &str| Pairing { kind: kind.into(), name: name.into(), ..Default::default() };
    match prompt {
        None => Pairing::default(),
        Some(Prompt::Wait(text)) => Pairing { text: text.as_deref().unwrap_or_default().into(), ..made("wait") },
        Some(&Prompt::Code { digits, printed, rejected }) => Pairing { digits: digits as i32, printed, rejected, ..made("code") },
        Some(&Prompt::Token { rejected }) => Pairing { rejected, ..made("token") },
        Some(Prompt::ShowToken(text)) => Pairing { text: text.into(), ..made("show-token") },
        Some(Prompt::ShowCode(text)) => Pairing { text: text.into(), ..made("show-code") },
        Some(Prompt::ChooseInput) => made("input"),
    }
}

fn refused(error: SyncError) -> &'static str {
    match error {
        SyncError::Conflict => tr("Another device is already in control"),
        SyncError::UnshareableQueue => tr("The queue has files that are only here"),
        SyncError::NotAllowed => tr("The other device doesn't allow it"),
        SyncError::StaleQueue => tr("The queue has changed meanwhile: try again"),
        SyncError::TooLarge => tr("The queue is too long"),
        SyncError::Unavailable | SyncError::InvalidMessage => tr("The other device isn't responding"),
    }
}

pub(super) fn connect(app: &App) {
    let devices = app.global::<Devices>();
    devices.on_watch(|| {
        with(|e| {
            e.caster.clear_problem();
            e.caster.search(true);
            if e.deck.connect.state().enabled {
                e.deck.connect.search_again();
            }
            e.show_devices();
        })
    });
    devices.on_set_enabled(|on| with(|e| e.deck.connect.set_enabled(on)));
    devices.on_here(|| {
        with(|e| {
            if e.caster.state().connection != Connection::Off {
                e.caster.disconnect();
            }
            if e.deck.remote().is_some() {
                e.deck.connect.play_here();
            }
        })
    });
    devices.on_choose(|id| {
        with(|e| {
            let state = e.deck.connect.state();
            match state.peers.iter().find(|p| p.id == id.as_str()) {
                Some(p) if p.state == PeerState::Connected => {
                    if e.caster.state().connection != Connection::Off {
                        e.caster.disconnect();
                    }
                    e.deck.connect.play_on(&id)
                }
                Some(_) => e.deck.connect.pair(&id),
                None => e.toast(tr("Open it on the other device first")),
            }
        })
    });
    devices.on_cast(|id| {
        with(|e| {
            let state = e.caster.state();
            if state.device.as_ref().is_some_and(|d| d.id == id.as_str()) {
                e.caster.disconnect();
            } else if let Some(device) = state.devices.iter().find(|d| d.id == id.as_str()) {
                e.caster.clear_problem();
                e.caster.connect(device);
            }
        })
    });
    devices.on_forget(|id| with(|e| e.deck.connect.forget(&id)));
    devices.on_answer(|id, yes| {
        with(|e| {
            if let Ok(id) = id.parse() {
                e.deck.connect.answer(id, yes);
            }
        })
    });
    devices.on_send_code(|code| with(|e| e.caster.answer(code.trim())));
    devices.on_copy_code(|| {
        with(|e| {
            if let Some(Prompt::ShowToken(code) | Prompt::ShowCode(code)) = &e.caster.state().prompt {
                e.copy(code, tr("Code copied"));
            }
        })
    });
    devices.on_stop_pairing(|| {
        with(|e| match e.caster.state().prompt {
            Some(Prompt::ChooseInput) => e.caster.dismiss_prompt(),
            Some(_) => e.caster.disconnect(),
            None => {}
        })
    });
    devices.on_connect_to(|address| {
        with(|e| {
            if !e.deck.connect.connect_to(address.trim()) {
                e.toast(tr("Write the address like 192.168.1.5:4000"));
            }
        })
    });
}

impl Engine {
    pub(super) fn position(&self) -> sound::Position {
        self.deck.position()
    }

    /// Dice agli altri dispositivi con quale account si è qui.
    pub(super) fn tell_account(&self) {
        let (youtube, connect) = (self.youtube.clone(), self.deck.connect.clone());
        if !youtube.is_authenticated() {
            return connect.set_account(Account::Anonymous);
        }
        connect.set_account(Account::Unresolved);
        std::thread::spawn(move || {
            if let Some(Some(id)) = log("account", youtube.account_id()) {
                connect.set_account(Account::Known(id));
            }
        });
    }

    /// Da chiamare spesso: se non è cambiato niente non costa.
    pub(super) fn show_devices(&self) {
        let (state, cast) = (self.deck.connect.state(), self.caster.state());
        let Some(app) = self.app.upgrade() else { return };
        // Le TV si cercano solo mentre si guarda l'elenco.
        let watched = app.global::<Nav>().get_dialog() == Dialog::Devices;
        let asked = self.look_around.get().is_some_and(|until| Instant::now() < until);
        if !watched && !asked && cast.searching {
            self.caster.search(false);
        }
        let seen = (state.clone(), cast.clone());
        let old = self.seen_devices.replace(Some(seen));
        if old.as_ref().is_some_and(|(s, c)| Arc::ptr_eq(s, &state) && Arc::ptr_eq(c, &cast)) {
            return;
        }
        let was = old.as_ref().and_then(|(s, _)| s.playback.following.then(|| s.playback.playback.clone()).flatten());
        match (&was, self.deck.remote()) {
            (Some(old), Some(new)) if Arc::ptr_eq(old, &new) => {}
            (_, Some(new)) => self.show_state(Arc::new(as_state(&new, &self.player.state()))),
            (Some(_), None) => self.show_state(self.player.state()),
            (None, None) => {}
        }
        // Una richiesta di abbinamento si deve vedere subito.
        let asked = |s: &kalulu_connect::State| s.requests.iter().filter(|r| r.needs_answer).count();
        let is_new = cast.prompt.is_some() && old.as_ref().is_none_or(|(_, c)| c.prompt != cast.prompt);
        if is_new || asked(&state) > old.as_ref().map_or(0, |(s, _)| asked(s)) {
            app.global::<Nav>().set_dialog(Dialog::Devices);
        }

        let target = state.playback.following.then(|| state.playback.target.clone()).flatten();
        let near = state.peers.iter().map(|p| Device {
            id: p.id.as_str().into(),
            name: if p.name.is_empty() { p.host.as_str().into() } else { p.name.as_str().into() },
            note: match p.state {
                _ if target.as_ref() == Some(&p.id) => tr("Music is playing here"),
                PeerState::Connected if state.playback.controllers.contains(&p.id) => if cfg!(target_os = "android") { tr("It's controlling this phone") } else { tr("It's controlling this computer") },
                PeerState::Connected => tr("Ready"),
                PeerState::Connecting | PeerState::Pairing => tr("Connecting…"),
                PeerState::OtherAccount => tr("Uses another account"),
                PeerState::UnknownAccount => tr("I don't know which account it uses yet"),
                PeerState::Failed => tr("Not responding"),
                PeerState::Found | PeerState::Disconnected if p.paired => tr("Tap to connect it"),
                PeerState::Found | PeerState::Disconnected => tr("Tap to pair it"),
            }
            .into(),
            kind: if matches!(p.kind, DeviceKind::Desktop | DeviceKind::Unknown) { 0 } else { 1 },
            active: target.as_ref() == Some(&p.id),
            busy: matches!(p.state, PeerState::Connecting | PeerState::Pairing),
            paired: p.paired,
        });
        // Quelli abbinati ma spenti si possono comunque dimenticare.
        let away = state.paired.iter().filter(|d| !state.peers.iter().any(|p| p.id == d.id)).map(|d| Device {
            id: d.id.as_str().into(),
            name: d.name.as_str().into(),
            note: tr("Not here right now").into(),
            kind: if d.kind == DeviceKind::Desktop { 0 } else { 1 },
            paired: true,
            ..Default::default()
        });
        let current = cast.device.as_ref().filter(|_| cast.connection != Connection::Off);
        let mut all: Vec<_> = cast.devices.iter().collect();
        all.extend(current.filter(|c| !cast.devices.iter().any(|d| d.id == c.id)));
        let casts = all.into_iter().map(|d| {
            let chosen = current.is_some_and(|c| c.id == d.id);
            Device {
                id: d.id.as_str().into(),
                name: d.name.as_str().into(),
                note: match cast.connection {
                    Connection::Connecting if chosen => tr("Connecting…"),
                    Connection::On if chosen => tr("Music is playing here"),
                    _ => protocol(d.protocol),
                }
                .into(),
                kind: 2,
                active: chosen && cast.connection == Connection::On,
                busy: chosen && cast.connection == Connection::Connecting,
                paired: false,
            }
        });
        let asking = state.requests.iter().map(|r| Asking {
            id: r.id.to_string().into(),
            name: r.name.as_str().into(),
            code: r.code.as_str().into(),
            waiting: !r.needs_answer,
        });
        let elsewhere = match (&target, current) {
            (Some(id), _) => state.peers.iter().find(|p| p.id == *id).map_or(tr("Other device"), |p| p.name.as_str()),
            (_, Some(d)) if cast.connection == Connection::On => d.name.as_str(),
            _ => "",
        };
        let problem = match (cast.problem, state.playback.error) {
            (Some(p), _) => trouble(p),
            (_, Some(e)) => refused(e),
            _ if state.server_failed => tr("Couldn't listen on the network: other devices can't connect"),
            _ if state.direct_failed => tr("Nobody answers at that address"),
            _ => "",
        };
        let devices = app.global::<Devices>();
        devices.set_enabled(state.enabled);
        devices.set_near(list(near.chain(away).collect()));
        devices.set_casts(list(casts.collect()));
        devices.set_asking(list(asking.collect()));
        devices.set_pairing(pairing(cast.prompt.as_ref(), cast.device.as_ref().map_or("", |d| &d.name)));
        devices.set_elsewhere(elsewhere.into());
        devices.set_address(state.address.as_deref().unwrap_or_default().into());
        devices.set_problem(problem.into());
        // Fuori dall'elenco un guaio si dice con un avviso.
        let before = old.map(|(_, c)| c.problem);
        if !watched && !problem.is_empty() && before != Some(cast.problem) {
            self.toast(problem);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalulu_connect::{QueueState, Track};

    #[test]
    fn the_other_device_looks_like_the_player() {
        let song = |id: &str| yt::Song { id: id.into(), title: id.into(), ..Default::default() };
        let queue = QueueState {
            displayed_items: Arc::new(vec![Track::new(&song("a"), false), Track::new(&song("b"), false)]),
            current_index: 1,
            ..Default::default()
        };
        let playback = Playback { queue, playing: true, ready: true, duration_ms: 90_000, volume: 0.5, repeat_mode: RepeatMode::One, ..Default::default() };
        let state = as_state(&playback, &sound::State::default());
        assert_eq!(state.song.unwrap().id, "b");
        assert_eq!((state.queue.entries().len(), state.queue.current_index()), (2, Some(1)));
        assert_eq!((state.status, state.repeat, state.duration_ms), (Status::Playing, Repeat::One, 90_000));
        // La notifica del telefono segue l'altro, e quando si stacca torna a ciò che c'è qui.
        let (mut heard, live) = (Heard::default(), Arc::new(sound::State::default()));
        let there = Arc::new(playback);
        let (first, remote) = heard.now(Some(there.clone()), live.clone());
        assert!(remote && first.playing && first.song.as_ref().is_some_and(|s| s.id == "b"));
        assert!(Arc::ptr_eq(&heard.now(Some(there.clone()), live.clone()).0, &first));
        let paused = Arc::new(Playback { playing: false, ..(*there).clone() });
        assert!(!heard.now(Some(paused), live.clone()).0.playing);
        assert!(matches!(heard.now(None, live.clone()), (state, false) if Arc::ptr_eq(&state, &live)));
        // Una coda vuota non deve rompere niente.
        assert!(as_state(&Playback::default(), &sound::State::default()).song.is_none());
    }
}
