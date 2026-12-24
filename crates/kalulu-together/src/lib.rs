//! Ascolto insieme. [`Together`] vive in un thread suo, segue o guida il player e racconta tutto con [`Event`].

mod core;
pub mod protocol;
pub mod rules;
mod socket;
mod wire;

pub use crate::core::{Connection, Event, Notice, Options, Playback, Request, Role, Server, State, Suggestion};
pub use protocol::{Room, Track, User};
pub use rules::{DEFAULT_SERVER, invitation, is_allowed_server, room_code};

use crate::core::{Core, Msg};
use kalulu_data::Data;
use kalulu_player::Player;
use kalulu_player::player::{Asked, Status};
use kalulu_youtube::pages::Song;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Ogni quanto si guarda il player mentre si è in una stanza.
const TICK: Duration = Duration::from_millis(50);

impl Playback for Player {
    fn now(&self) -> core::Now {
        let (state, position) = (self.state(), self.position());
        let entry = state.queue.current();
        core::Now {
            key: entry.map_or(0, |e| e.key),
            song: entry.map(|e| e.song.clone()),
            playing: state.playing,
            audible: state.status == Status::Playing,
            ready: match &state.status {
                Status::Playing | Status::Paused => Some(true),
                Status::Failed(_) => None,
                _ => Some(false),
            },
            position_ms: position.ms as i64,
            duration_ms: state.duration_ms as i64,
            volume: state.volume,
            queue: state.queue.clone(),
            title: state.title.clone(),
            choice: state.choice,
        }
    }
    fn enter(&self, guest: Option<Sender<Asked>>) {
        self.enter_room(guest);
    }
    fn leave(&self) {
        self.leave_room();
    }
    fn load(&self, songs: Vec<Song>, title: Option<String>, choice: Option<u64>) -> bool {
        self.room_load(songs, title, choice)
    }
    fn set_upcoming(&self, songs: Vec<Song>) {
        self.room_upcoming(songs);
    }
    fn set_title(&self, title: Option<String>) {
        self.room_title(title);
    }
    fn set_playing(&self, playing: bool) {
        self.room_playing(playing);
    }
    fn seek(&self, ms: i64) {
        self.room_seek(ms.max(0) as u64);
    }
    fn skip(&self, forward: bool) {
        self.room_skip(forward);
    }
    fn set_speed(&self, speed: f64) {
        self.room_speed(speed);
    }
    fn set_volume(&self, volume: f32) {
        Player::set_volume(self, volume);
    }
}

/// Copiarlo costa poco: tutte le copie comandano la stessa stanza.
#[derive(Clone)]
pub struct Together {
    jobs: Sender<Msg>,
    state: Arc<Mutex<Arc<State>>>,
}

impl Together {
    /// Se c'era una stanza aperta alla chiusura, ci rientra da solo.
    pub fn new(player: impl Playback + 'static, data: Data) -> (Self, Receiver<Event>) {
        let (jobs, messages) = channel();
        let (events, receiver) = channel();
        let start = Instant::now();
        let clock = move || start.elapsed().as_millis() as i64;
        let core = Core::new(
            Box::new(player),
            data,
            jobs.clone(),
            events,
            Box::new(clock),
        );
        let state = core.shared.clone();
        std::thread::Builder::new()
            .name("kalulu-insieme".into())
            .spawn(move || run(core, &messages))
            .expect("impossibile creare un thread");
        (Self { jobs, state }, receiver)
    }

    fn act(&self, job: impl FnOnce(&mut Core) + Send + 'static) {
        self.jobs.send(Msg::Do(Box::new(job))).ok();
    }

    pub fn state(&self) -> Arc<State> {
        self.state.lock().unwrap().clone()
    }

    /// Cambia nome, server, approvazioni automatiche e persone bloccate. Cambiare server fa uscire dalla stanza.
    pub fn set_options(&self, options: Options) {
        self.act(|c| c.set_options(options));
    }

    pub fn create(&self) {
        self.act(|c| c.request(Request::Create));
    }

    /// Serve il codice o l'invito. Falso se non è valido.
    pub fn join(&self, code: &str) -> bool {
        let code = room_code(code);
        let valid = code.is_some();
        self.act(|c| {
            code.into_iter()
                .for_each(|code| c.request(Request::Join { code, sent: false }))
        });
        valid
    }

    pub fn cancel_request(&self) {
        self.act(Core::cancel_request);
    }

    pub fn leave(&self) {
        self.act(Core::leave);
    }

    /// Riprova dopo che il collegamento è stato dato per perso.
    pub fn reconnect(&self) {
        self.act(Core::retry_connection);
    }

    /// Riprova il brano della stanza che non si è caricato.
    pub fn retry_song(&self) {
        self.act(Core::retry_song);
    }

    /// Risponde a chi chiede di entrare.
    pub fn answer_join(&self, user: &str, accept: bool) {
        let user = user.to_string();
        self.act(move |c| c.answer_join(&user, accept, None));
    }

    pub fn answer_suggestion(&self, id: &str, accept: bool) {
        let id = id.to_string();
        self.act(move |c| c.answer_suggestion(&id, accept));
    }

    /// Da ospite: propone un brano a chi guida.
    pub fn suggest(&self, songs: Vec<Song>) {
        self.act(move |c| c.suggest(&songs));
    }

    pub fn make_host(&self, user: &str) {
        let user = user.to_string();
        self.act(move |c| c.make_host(&user));
    }

    pub fn kick(&self, user: &str) {
        let user = user.to_string();
        self.act(move |c| c.kick(&user, None));
    }

    /// Non lo fa più entrare; se è nella stanza lo manda via.
    pub fn block(&self, name: &str) {
        let name = name.to_string();
        self.act(move |c| c.block(&name));
    }
}

fn run(mut core: Core, messages: &Receiver<Msg>) {
    core.connect();
    loop {
        let wait = if core.is_busy() {
            TICK
        } else {
            Duration::from_secs(3600)
        };
        match messages.recv_timeout(wait) {
            // L'ultimo messaggio arriva quando `Together` non c'è più.
            Ok(Msg::Closed) | Err(RecvTimeoutError::Disconnected) => return core.close(),
            Ok(message) => core.on(message),
            Err(RecvTimeoutError::Timeout) => {}
        }
        core.tick();
        core.publish_state();
    }
}

impl Drop for Together {
    fn drop(&mut self) {
        // Lo stato lo tengono le copie e il thread: con due riferimenti questa è l'ultima copia.
        if Arc::strong_count(&self.state) == 2 {
            self.jobs.send(Msg::Closed).ok();
        }
    }
}
