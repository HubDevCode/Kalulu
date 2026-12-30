//! Ascolto che passa da un dispositivo all'altro nella rete di casa, compatibile con Metrolist e Meld.
//! [`Connect`] cerca gli altri, si abbina e fa sentire la musica dove si vuole, comandandola da qui.

mod core;
mod crypto;
mod discovery;
mod link;
mod net;
mod playback;
mod port;
mod remote;
mod socket;
mod store;
#[cfg_attr(windows, path = "wake/windows.rs")]
mod wake;
mod wire;

pub use crate::core::{PairedDevice, Peer, PeerState, Request, State};
pub use discovery::DeviceKind;
pub use link::Account;
pub use playback::{Action, Command, Playback, QueueState, RepeatMode, SyncError, Track};
pub use remote::{Change, Port, Status};
pub use crate::core::host_name;
pub use store::{read_secret, write_secret};

use crate::core::{Core, Msg};
use kalulu_player::Player;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Copiarlo costa poco: tutte le copie comandano la stessa cosa.
#[derive(Clone)]
pub struct Connect {
    jobs: Sender<Msg>,
    state: Arc<Mutex<Arc<State>>>,
    start: Instant,
}

impl Connect {
    /// `file` contiene i segreti degli abbinamenti. Se era acceso alla chiusura riparte da solo.
    pub fn new(player: Player, file: PathBuf, account: Account) -> Self {
        Self::with(Box::new(port::PlayerPort::new(player)), file, account, true)
    }

    fn with(port: Box<dyn Port>, file: PathBuf, account: Account, search: bool) -> Self {
        let (jobs, messages) = channel();
        let start = Instant::now();
        let sender = jobs.clone();
        let store = store::Store::open(file);
        let mut core = Core::new(port, store, account, search, start, sender);
        let state = core.shared.clone();
        std::thread::Builder::new()
            .name("kalulu-dispositivi".into())
            .spawn(move || {
                core.resume();
                run(core, &messages);
            })
            .expect("impossibile creare un thread");
        Self { jobs, state, start }
    }

    fn act(&self, job: impl FnOnce(&mut Core) + Send + 'static) {
        self.jobs.send(Msg::Do(Box::new(job))).ok();
    }

    pub fn state(&self) -> Arc<State> {
        self.state.lock().unwrap().clone()
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.act(move |c| c.set_enabled(enabled));
    }

    /// 0 per una porta qualsiasi, altrimenti da 1024 in su.
    pub fn set_port(&self, port: u16) {
        self.act(move |c| c.set_port(port));
    }

    /// Il nome che vedono gli altri; vuoto per quello del computer.
    pub fn set_name(&self, name: &str) {
        let name = name.to_owned();
        self.act(move |c| c.set_name(&name));
    }

    /// Fra due Kalulu l'account non conta; con Meld deve essere lo stesso e cambiandolo ci si scollega.
    pub fn set_account(&self, account: Account) {
        self.act(move |c| c.set_account(account));
    }

    /// La musica che si fa partire da qui comincia su questo dispositivo, quando c'è.
    pub fn set_default(&self, device: Option<String>) {
        self.act(move |c| c.set_default(device));
    }

    pub fn search_again(&self) {
        self.act(Core::search_again);
    }

    pub fn pair(&self, device: &str) {
        let device = device.to_owned();
        self.act(move |c| c.pair(&device));
    }

    /// Si collega a un indirizzo scritto a mano, come `192.168.1.5:4000`. Falso se non è valido.
    pub fn connect_to(&self, address: &str) -> bool {
        let endpoint = net::parse_endpoint(address);
        let valid = endpoint.is_some();
        if let Some((host, port)) = endpoint {
            self.act(move |c| c.connect_to(host, port));
        }
        valid
    }

    /// Risponde a un abbinamento dopo aver confrontato il codice.
    pub fn answer(&self, request: u64, yes: bool) {
        self.act(move |c| c.answer(request, yes));
    }

    pub fn forget(&self, device: &str) {
        let device = device.to_owned();
        self.act(move |c| c.forget(&device));
    }

    /// Sposta la musica su un altro dispositivo.
    pub fn play_on(&self, device: &str) {
        let device = device.to_owned();
        self.act(move |c| c.remote.transfer_to(&device));
    }

    /// Riporta la musica su questo computer.
    pub fn play_here(&self) {
        self.play_on(&self.state().id);
    }

    /// Smette di comandare o di farsi comandare. La musica resta dov'è.
    pub fn stop_sharing(&self) {
        self.act(|c| c.remote.stop());
    }

    /// Manda un comando a chi suona. Falso se suona questo computer: allora va dato al player.
    pub fn command(&self, command: Command) -> bool {
        let (sender, answer) = channel();
        self.act(move |c| {
            let taken = c.remote.command(command, None);
            c.publish();
            sender.send(taken).ok();
        });
        answer.recv().unwrap_or(false)
    }

    /// Dove è arrivato il brano che suona l'altro dispositivo.
    pub fn position_ms(&self) -> Option<u64> {
        let state = self.state();
        let playback = state.playback.playback.as_ref()?;
        let now = self.start.elapsed().as_millis() as i64;
        let position = remote::position_at(playback, state.playback.at, now);
        Some(position.max(0) as u64)
    }
}

fn run(mut core: Core, messages: &Receiver<Msg>) {
    loop {
        let wait = Duration::from_millis(core.next_wait() as u64);
        let message = messages.recv_timeout(wait);
        core.set_time();
        match message {
            // L'ultimo messaggio arriva quando `Connect` non c'è più.
            Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => return core.turn_off(),
            Ok(message) => core.on(message),
            Err(RecvTimeoutError::Timeout) => {}
        }
        core.tick();
    }
}

impl Drop for Connect {
    fn drop(&mut self) {
        // Lo stato lo tengono le copie e il thread: con due riferimenti questa è l'ultima copia.
        if Arc::strong_count(&self.state) == 2 {
            self.jobs.send(Msg::Quit).ok();
        }
    }
}

#[cfg(test)]
mod tests;
