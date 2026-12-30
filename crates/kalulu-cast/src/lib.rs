//! La musica su TV e casse di rete. [`Caster`] cerca gli apparecchi e, una volta scelto uno, prende il
//! posto dell'uscita audio del player: coda, pausa, salti e volume si comandano sempre dal [`Player`].

mod discovery;
mod dlna;
mod fcast;
mod google;
mod proxy;
mod sendspin;
mod session;
mod wire;

use discovery::Discovery;
use kalulu_player::library::Body;
use kalulu_player::{Cue, Opened, Player, Speaker, SpeakerEvent, Tap};
use proxy::Proxy;
pub use sendspin::Prompt;
use sendspin::{Asker, Fault, Keys, Target};
use session::{Media, Now, Session};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Sempre la stessa porta, così si può aprire nel firewall.
pub const DEFAULT_PORT: u16 = 57643;
const POLL: Duration = Duration::from_millis(100);
/// Se entro questo tempo l'apparecchio non chiede il brano, di solito è colpa del firewall.
const REACH: Duration = Duration::from_secs(15);
const RETRY: Duration = Duration::from_secs(1);
/// Quanto si aspetta che l'apparecchio ubbidisca prima di credere a quello che dice.
const OBEY: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Protocol {
    Fcast,
    GoogleCast,
    Dlna,
    Sonos,
    /// Una cassa.
    Sendspin,
    /// Music Assistant e simili.
    SendspinServer,
}

impl Protocol {
    fn name(self) -> &'static str {
        match self {
            Self::Fcast => "fcast",
            Self::GoogleCast => "google_cast",
            Self::Dlna => "dlna",
            Self::Sonos => "sonos",
            Self::Sendspin => "sendspin",
            Self::SendspinServer => "sendspin_server",
        }
    }

    fn is_sendspin(self) -> bool {
        matches!(self, Self::Sendspin | Self::SendspinServer)
    }

    fn needs_common_format(self) -> bool {
        matches!(self, Self::Dlna | Self::Sonos)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub protocol: Protocol,
    pub host: IpAddr,
    pub port: u16,
    /// Dove si legge la descrizione, per DLNA e Sonos; il percorso, per Sendspin.
    pub description: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Connection {
    #[default]
    Off,
    Connecting,
    On,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Non c'è niente da far sentire.
    NoMusic,
    /// Insieme ad altri si ascolta solo da qui.
    InRoom,
    ConnectionFailed,
    /// Questo brano l'apparecchio non lo sa suonare, o è una diretta.
    Unsupported,
    /// L'apparecchio ha smesso di rispondere o non riesce a suonare.
    PlaybackFailed,
    /// Un altro programma usa la porta da cui si trasmette.
    PortBusy,
    /// L'apparecchio non riesce a scaricare il brano da qui: di solito è il firewall.
    Unreachable,
    /// La cassa suona per qualcun altro.
    TakenOver,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub searching: bool,
    pub devices: Vec<Device>,
    pub connection: Connection,
    pub device: Option<Device>,
    pub problem: Option<Problem>,
    /// Quello che deve fare chi ascolta per collegarsi a `device`.
    pub prompt: Option<Prompt>,
}

enum Msg {
    Connect(Box<Device>),
    /// Vero se la musica deve tornare qui.
    Disconnect(bool),
    Load(Box<Cue>),
    Tune(Box<Tap>),
    Playing(bool),
    Seek(u64),
    Volume(f32),
    Hold,
    Stop,
    Quit,
}

struct Shared {
    state: Mutex<Arc<State>>,
    heard: Mutex<Option<(u64, Now)>>,
    /// Cresce a ogni brano o cambio di apparecchio: chi aspettava il precedente si ferma.
    wanted: AtomicU64,
    /// La risposta a [`State::prompt`].
    answer: Mutex<Option<String>>,
}

impl Shared {
    fn change(&self, change: impl FnOnce(&mut State)) {
        let mut state = self.state.lock().unwrap();
        let mut new = (**state).clone();
        change(&mut new);
        if **state != new {
            *state = Arc::new(new);
        }
    }
}

/// Lasciandolo cadere la musica torna sul computer.
pub struct Caster {
    jobs: Sender<(u64, Msg)>,
    shared: Arc<Shared>,
    search: Mutex<Option<Discovery>>,
}

impl Caster {
    /// `port` è quella da cui gli apparecchi scaricano i brani, di solito [`DEFAULT_PORT`]; 0 per una qualsiasi.
    /// `keys` è il file con i segreti di Sendspin.
    pub fn new(player: Player, port: u16, keys: Option<PathBuf>) -> Self {
        let (jobs, messages) = channel();
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            heard: Mutex::default(),
            wanted: AtomicU64::new(0),
            answer: Mutex::default(),
        });
        let worker = Worker {
            player,
            port,
            jobs: jobs.clone(),
            shared: shared.clone(),
            link: None,
            file: keys,
            keys: None,
        };
        std::thread::Builder::new()
            .name("kalulu-cast".into())
            .spawn(move || worker.run(&messages))
            .expect("impossibile creare un thread");
        Self {
            jobs,
            shared,
            search: Mutex::default(),
        }
    }

    pub fn state(&self) -> Arc<State> {
        self.shared.state.lock().unwrap().clone()
    }

    /// Da accendere solo mentre si guarda l'elenco.
    pub fn search(&self, on: bool) {
        let mut search = self.search.lock().unwrap();
        if on == search.is_some() {
            return;
        }
        *search = None;
        self.shared
            .change(|s| (s.searching, s.devices) = (on, vec![]));
        if on {
            let shared = self.shared.clone();
            *search = Some(Discovery::start(move |devices| {
                shared.change(|s| s.devices = devices);
            }));
        }
    }

    pub fn connect(&self, device: &Device) {
        self.send(Msg::Connect(Box::new(device.clone())));
    }

    /// Ferma l'apparecchio e riprende qui dallo stesso punto.
    pub fn disconnect(&self) {
        self.send(Msg::Disconnect(true));
    }

    /// Quello che chi ascolta ha scritto per [`State::prompt`]. Per lasciar stare c'è [`Caster::disconnect`].
    pub fn answer(&self, text: &str) {
        *self.shared.answer.lock().unwrap() = Some(text.into());
    }

    /// Toglie l'invito a scegliere l'ingresso, che non aspetta risposta.
    pub fn dismiss_prompt(&self) {
        self.shared.change(|s| {
            s.prompt.take_if(|p| *p == Prompt::ChooseInput);
        });
    }

    pub fn clear_problem(&self) {
        self.shared.change(|s| s.problem = None);
    }

    fn send(&self, message: Msg) {
        let id = self.shared.wanted.fetch_add(1, Relaxed) + 1;
        self.jobs.send((id, message)).ok();
    }
}

impl Drop for Caster {
    fn drop(&mut self) {
        self.send(Msg::Quit);
    }
}

/// Quello che il player vede dell'apparecchio.
struct Remote {
    jobs: Sender<(u64, Msg)>,
    shared: Arc<Shared>,
    common: bool,
    takes_sound: bool,
}

impl Remote {
    fn send(&self, message: Msg) {
        let id = self.shared.wanted.load(Relaxed);
        self.jobs.send((id, message)).ok();
    }
}

impl Speaker for Remote {
    fn takes_sound(&self) -> bool {
        self.takes_sound
    }
    fn tune(&self, tap: Tap) {
        self.send(Msg::Tune(Box::new(tap)));
    }
    fn needs_common_format(&self) -> bool {
        self.common
    }
    fn load(&self, cue: Cue) {
        let id = self.shared.wanted.fetch_add(1, Relaxed) + 1;
        self.jobs.send((id, Msg::Load(Box::new(cue)))).ok();
    }
    fn hold(&self) {
        self.send(Msg::Hold);
    }
    fn stop(&self) {
        self.send(Msg::Stop);
    }
    fn set_playing(&self, playing: bool) {
        self.send(Msg::Playing(playing));
    }
    fn seek(&self, ms: u64) {
        if let Some((_, now)) = &mut *self.shared.heard.lock().unwrap() {
            now.set_position(ms);
        }
        self.send(Msg::Seek(ms));
    }
    fn set_volume(&self, volume: f32) {
        self.send(Msg::Volume(volume));
    }
    fn heard(&self) -> Option<(u64, u64)> {
        let heard = self.shared.heard.lock().unwrap();
        heard.map(|(key, now)| (key, now.position()))
    }
    fn released(&self) {
        self.shared.wanted.fetch_add(1, Relaxed);
        self.send(Msg::Disconnect(false));
    }
}

struct Link {
    device: Device,
    session: Box<dyn Session>,
    /// Chi riceve il suono già pronto non scarica niente.
    proxy: Option<Proxy>,
    /// Il brano caricato, il suo indirizzo e da quando si aspetta che lo scarichi.
    key: Option<u64>,
    url: String,
    waiting_since: Option<Instant>,
    /// L'ultima cosa detta al player.
    told: Now,
    /// Play o pausa chiesti da qui, finché l'apparecchio non ubbidisce.
    asked: Option<(bool, Instant)>,
}

struct Worker {
    player: Player,
    port: u16,
    jobs: Sender<(u64, Msg)>,
    shared: Arc<Shared>,
    link: Option<Link>,
    file: Option<PathBuf>,
    /// Si leggono al primo apparecchio Sendspin.
    keys: Option<Arc<Keys>>,
}

impl Worker {
    fn run(mut self, messages: &Receiver<(u64, Msg)>) {
        loop {
            let wait = if self.link.is_some() {
                POLL
            } else {
                Duration::from_secs(3600)
            };
            match messages.recv_timeout(wait) {
                Ok((_, Msg::Quit)) => return self.disconnect(true, true, None),
                Ok((id, message)) => {
                    if let Err(e) = self.on(id, message)
                        && e.kind() != io::ErrorKind::Interrupted
                    {
                        self.lost();
                    }
                }
                Err(_) => {}
            }
            if let Some(link) = &mut self.link {
                match link.session.poll().and_then(|()| self.tell()) {
                    Ok(()) => {}
                    Err(_) => self.lost(),
                }
            }
        }
    }

    fn lost(&mut self) {
        let problem = self.link.as_ref().map_or(Problem::PlaybackFailed, |l| l.session.problem());
        self.disconnect(false, true, Some(problem));
    }

    fn on(&mut self, id: u64, message: Msg) -> io::Result<()> {
        let message = match message {
            Msg::Connect(device) => {
                if self.shared.wanted.load(Relaxed) == id {
                    self.connect(id, *device);
                }
                return Ok(());
            }
            Msg::Disconnect(resume) => {
                self.disconnect(true, resume, None);
                return Ok(());
            }
            other => other,
        };
        let Some(link) = &mut self.link else {
            return Ok(());
        };
        let session = &mut link.session;
        match message {
            Msg::Load(cue) => return self.load(id, *cue),
            Msg::Tune(tap) => session.tune(*tap),
            Msg::Playing(playing) => {
                // Il brano finito non si può fermare: il player lo ricarica se serve.
                if link.key.is_some() && !session.now().ended {
                    session.set_playing(playing)?;
                    link.asked = Some((playing, Instant::now()));
                }
            }
            Msg::Hold => {
                if session.now().playing {
                    session.set_playing(false)?;
                }
                link.key = None;
            }
            Msg::Stop => {
                link.key = None;
                session.stop()?;
            }
            Msg::Seek(ms) => session.seek(ms)?,
            Msg::Volume(volume) => {
                session.set_volume(volume)?;
                link.told.volume = volume;
            }
            _ => {}
        }
        Ok(())
    }

    fn connect(&mut self, id: u64, device: Device) {
        self.disconnect(true, true, None);
        let state = self.player.state();
        let problem = if state.in_room {
            Some(Problem::InRoom)
        } else if state.song.is_none() {
            Some(Problem::NoMusic)
        } else {
            None
        };
        if problem.is_some() {
            return self.shared.change(|s| s.problem = problem);
        }
        self.shared.change(|s| {
            (s.connection, s.device, s.problem) =
                (Connection::Connecting, Some(device.clone()), None);
        });
        let link = match self.open(id, device.clone()) {
            Ok(link) => link,
            Err(problem) => {
                return self.shared.change(|s| {
                    (s.connection, s.device, s.problem, s.prompt) = (Connection::Off, None, problem, None);
                });
            }
        };
        let (volume, takes_sound) = (link.session.now().volume, link.session.takes_sound());
        self.link = Some(link);
        *self.shared.heard.lock().unwrap() = None;
        self.shared.change(|s| s.connection = Connection::On);
        let remote = Remote {
            jobs: self.jobs.clone(),
            shared: self.shared.clone(),
            common: device.protocol.needs_common_format(),
            takes_sound,
        };
        if !self.player.attach_speaker(Arc::new(remote), volume) {
            self.disconnect(false, false, Some(Problem::NoMusic));
        }
    }

    /// `Err(None)` se chi ascolta ha lasciato stare.
    fn open(&mut self, id: u64, device: Device) -> Result<Link, Option<Problem>> {
        let failed = |_: io::Error| Some(Problem::ConnectionFailed);
        let proxy = if device.protocol.is_sendspin() {
            None
        } else {
            let started = Proxy::start(device.host, self.port).map_err(|e| match e.kind() {
                io::ErrorKind::AddrInUse => Problem::PortBusy,
                _ => Problem::ConnectionFailed,
            });
            Some(started?)
        };
        let to = SocketAddr::new(device.host, device.port);
        let session: Box<dyn Session> = match device.protocol {
            Protocol::GoogleCast => Box::new(google::Google::connect(to).map_err(failed)?),
            Protocol::Fcast => Box::new(fcast::Fcast::connect(to).map_err(failed)?),
            Protocol::Dlna | Protocol::Sonos => {
                let location = device.description.as_deref().unwrap_or_default();
                Box::new(dlna::Dlna::connect(location).map_err(failed)?)
            }
            Protocol::Sendspin | Protocol::SendspinServer => {
                let path = device.description.as_deref().unwrap_or(sendspin::DEFAULT_PATH);
                let target = Target { to, path, name: &device.name };
                let keys = self.keys.get_or_insert_with(|| Arc::new(Keys::open(self.file.take())));
                let asker = Asker { shared: self.shared.clone(), id };
                let lost = |fault| match fault {
                    Fault::Cancelled => None,
                    Fault::Of(problem) => Some(problem),
                };
                if device.protocol == Protocol::Sendspin {
                    Box::new(sendspin::Speaker::connect(&target, keys, &asker).map_err(lost)?)
                } else {
                    Box::new(sendspin::Server::connect(&target, keys, &asker).map_err(lost)?)
                }
            }
        };
        Ok(Link {
            device,
            told: *session.now(),
            session,
            proxy,
            key: None,
            url: String::new(),
            waiting_since: None,
            asked: None,
        })
    }

    fn load(&mut self, id: u64, cue: Cue) -> io::Result<()> {
        let Some(link) = &mut self.link else {
            return Ok(());
        };
        let shared = self.shared.clone();
        let superseded = move || shared.wanted.load(Relaxed) != id;
        if superseded() {
            return Ok(());
        }
        let Some(mut media) = media(&cue, link.device.protocol) else {
            self.disconnect(true, true, Some(Problem::Unsupported));
            return Ok(());
        };
        if let Some(proxy) = &mut link.proxy {
            media.url = proxy.add(cue.opened.clone(), media.len);
        }
        link.key = None;
        let starting = Now::starting(&media, cue.position_ms, cue.playing, link.told.volume);
        *self.shared.heard.lock().unwrap() = Some((cue.key, starting));
        let mut load = || {
            link.session
                .load(&media, cue.position_ms, cue.playing, &superseded)
        };
        let mut result = load();
        if result.is_err() && !superseded() && link.session.is_alive() {
            // Spesso la seconda volta lo stesso brano va.
            session::pause(RETRY, &superseded)?;
            result = link
                .session
                .load(&media, cue.position_ms, cue.playing, &superseded);
        }
        result?;
        if let Some(proxy) = &mut link.proxy {
            proxy.keep_only(&media.url);
        }
        (link.url, link.key) = (media.url, Some(cue.key));
        link.waiting_since = (cue.playing && link.proxy.is_some()).then(Instant::now);
        link.asked = Some((cue.playing, Instant::now()));
        link.told = Now {
            playing: cue.playing,
            buffering: cue.playing,
            ended: false,
            ..*link.session.now()
        };
        self.player.speaker_event(SpeakerEvent::Started(cue.key));
        if cue.playing {
            self.player.speaker_event(SpeakerEvent::Buffering(true));
        }
        Ok(())
    }

    /// Racconta al player quello che è cambiato.
    fn tell(&mut self) -> io::Result<()> {
        let Some(link) = &mut self.link else { return Ok(()) };
        let now = *link.session.now();
        let event = |e| self.player.speaker_event(e);
        if now.volume != link.told.volume {
            event(SpeakerEvent::Volume(now.volume));
        }
        if link.session.takes_sound() {
            link.told = now;
            link.session.asked().into_iter().for_each(event);
            return link.session.follow(&self.player.state(), self.player.position());
        }
        if link
            .asked
            .is_some_and(|(playing, at)| playing == now.playing || at.elapsed() > OBEY)
        {
            link.asked = None;
        }
        if let Some(key) = link.key {
            *self.shared.heard.lock().unwrap() = Some((key, now));
            if now.ended {
                link.key = None;
                event(SpeakerEvent::Ended(key));
            } else if link.asked.is_none() {
                if now.playing != link.told.playing {
                    event(SpeakerEvent::Playing(now.playing));
                }
                if now.playing && now.buffering != link.told.buffering {
                    event(SpeakerEvent::Buffering(now.buffering));
                }
            }
        }
        if link.asked.is_none() {
            link.told = now;
        } else {
            link.told.volume = now.volume;
        }
        let requested = link.proxy.as_ref().is_some_and(|p| p.is_requested(&link.url));
        let problem = self.shared.state.lock().unwrap().problem;
        if requested {
            link.waiting_since = None;
            if problem == Some(Problem::Unreachable) {
                self.shared.change(|s| s.problem = None);
            }
        } else if link.waiting_since.is_some_and(|t| t.elapsed() > REACH) {
            link.waiting_since = None;
            self.shared
                .change(|s| s.problem = Some(Problem::Unreachable));
        }
        Ok(())
    }

    /// `stop` per fermare anche l'apparecchio, `resume` per riprendere qui.
    fn disconnect(&mut self, stop: bool, resume: bool, problem: Option<Problem>) {
        let Some(mut link) = self.link.take() else {
            return;
        };
        let heard = self.shared.heard.lock().unwrap().take();
        if resume {
            // Prima di fermarsi: quello che dice dopo non conta.
            let position = heard.map_or_else(|| self.player.position().ms, |h| h.1.position());
            self.player
                .detach_speaker(position, self.player.state().playing);
        }
        if stop {
            link.session.stop().ok();
        }
        self.shared.change(|s| {
            (s.connection, s.device, s.problem, s.prompt) = (Connection::Off, None, problem, None);
        });
    }
}

/// `None` se l'apparecchio non lo può suonare.
fn media(cue: &Cue, protocol: Protocol) -> Option<Media> {
    let opened: &Opened = &cue.opened;
    let len = match &opened.body {
        Body::File(path) => path.metadata().ok()?.len(),
        Body::Stream(audio) => audio.download.len(),
        Body::Live(_) => return None,
    };
    let mime = opened.mime();
    let common = !protocol.needs_common_format() || opened.is_common_format();
    if len == 0 || mime.is_empty() || !common {
        return None;
    }
    let song = &cue.song;
    let artists: Vec<&str> = song.artists.iter().map(|a| a.name.as_str()).collect();
    let artists = artists.join(", ");
    let web = |url: &&String| url.starts_with("https://") || url.starts_with("http://");
    Some(Media {
        url: String::new(),
        mime,
        title: song.title.clone(),
        artist: Some(artists).filter(|a| !a.is_empty()),
        album: song.album.as_ref().map(|a| a.name.clone()),
        cover: song.thumbnail.as_ref().filter(web).cloned(),
        len,
        duration_ms: cue.duration_ms,
    })
}

fn random<const N: usize>() -> [u8; N] {
    use ring::rand::SecureRandom;
    let mut bytes = [0; N];
    ring::rand::SystemRandom::new()
        .fill(&mut bytes)
        .expect("il sistema non dà numeri casuali");
    bytes
}

#[cfg(test)]
mod tests;
