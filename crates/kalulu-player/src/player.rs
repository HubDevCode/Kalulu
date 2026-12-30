//! Il player: tiene insieme coda, brani aperti e motore. La grafica usa solo questo.

mod console;
pub use console::{Booth, Remixing, write_wav};

use kalulu_lang::tr;
use crate::decoder::RATE;
use crate::engine::{self, Deck, Engine, Heard, Next};
use crate::equalizer::{Equalizer, Spectrum};
use crate::gain::{Loudness, normalization, same_album};
use crate::library::{Library, More, OpenError, Opened};
use crate::output::Output;
use crate::queue::{Entry, Queue, Removal};
use crate::recovery::Recovery;
use crate::sleep::{SleepTimer, Until};
use crate::speaker::{Cue, Speaker, SpeakerEvent};
use crate::split::{self, Splitter};
use crate::track::Track;
use kalulu_dj::{ANALYSIS_RATE, Analysis, Mode, Parts, Pick, Style, Transition};
use kalulu_youtube::pages::Song;
use kalulu_youtube::{Failure, Tracking};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

const TICK: Duration = Duration::from_millis(500);
/// Quando manca meno di così si prepara il prossimo, anche se questo sta ancora scaricando.
const PREPARE_MS: u64 = 30_000;
/// Il prossimo si prepara prima se questo è già tutto qui e lo si sta davvero ascoltando.
const SETTLED_MS: u64 = 5_000;
/// Un errore così vicino alla fine è solo la fine.
const END_TOLERANCE_MS: u64 = 2_000;
const RESTART_MS: u64 = 3_000;
/// Brani che restano quando si chiede la pagina dopo.
const LOW_QUEUE: usize = 5;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Nessuna transizione, dissolvenza o mix da DJ.
    pub transition: kalulu_dj::Settings,
    /// Premendo avanti il brano sfuma nel prossimo, da qualunque punto; per quanti secondi, e solo se lo si
    /// è ascoltato almeno per tanti.
    pub skip_fade: bool,
    pub skip_fade_length: f64,
    pub skip_fade_after: f64,
    /// I brani dello stesso album si attaccano senza transizione.
    pub gapless_albums: bool,
    /// `None` lascia il volume originale.
    pub loudness: Option<Loudness>,
    /// A coda finita continua con brani simili.
    pub autoplay: bool,
    pub skip_on_error: bool,
    /// Accorcia i silenzi dentro ai brani.
    pub skip_silence: bool,
    /// Con `skip_silence`, salta avanti di quindici secondi dopo due di silenzio.
    pub skip_silence_instant: bool,
    pub no_duplicates: bool,
    /// Da 0,5 a 2.
    pub speed: f64,
    /// Con `linked_pitch` segue la velocità, come su un disco.
    pub pitch: f64,
    pub linked_pitch: bool,
    pub equalizer: Equalizer,
    /// In pausa, cambiare brano non fa ripartire la musica.
    pub keep_paused: bool,
    /// Il casuale resta acceso anche per la coda dopo.
    pub keep_shuffle: bool,
    /// Casuale e ripetizione si ritrovano al prossimo avvio.
    pub remember_order: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            transition: Default::default(),
            skip_fade: true,
            skip_fade_length: 4.0,
            skip_fade_after: 20.0,
            gapless_albums: true,
            loudness: Some(Loudness::default()),
            autoplay: true,
            skip_on_error: false,
            skip_silence: false,
            skip_silence_instant: false,
            no_duplicates: false,
            speed: 1.0,
            pitch: 1.0,
            linked_pitch: false,
            equalizer: Default::default(),
            keep_paused: false,
            keep_shuffle: false,
            remember_order: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Status {
    #[default]
    Stopped,
    Loading,
    Playing,
    Paused,
    Buffering,
    Reconnecting,
    Failed(String),
}

/// Tutto quello che la grafica deve sapere, tranne la posizione che cambia di continuo.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub status: Status,
    /// Chi ascolta vuole sentire musica, anche se in questo momento si sta caricando.
    pub playing: bool,
    pub queue: Arc<Queue>,
    pub song: Option<Song>,
    pub duration_ms: u64,
    /// Una diretta: niente durata e niente salti.
    pub live: bool,
    /// Formato e bitrate di quello che si sente, per la schermata dei dettagli.
    pub quality: Option<(String, u32)>,
    pub repeat: Repeat,
    pub volume: f32,
    pub sleep: Option<Until>,
    /// Fonte che deve ancora finire di riempire la coda.
    pub source: Option<u64>,
    /// Da dove viene la coda, per esempio il nome della playlist.
    pub title: Option<String>,
    pub speed: f64,
    /// Cambia ogni volta che chi ascolta sceglie qualcosa, ma non se il cambio arriva da una stanza.
    pub choice: u64,
    /// Comanda qualcun altro: vedi [`Player::enter_room`].
    pub locked: bool,
    /// Si ascolta insieme ad altri, da ospite o da chi guida.
    pub in_room: bool,
    /// Finiti i brani, la coda va avanti da sola.
    pub endless: bool,
    pub pitch: f64,
}

/// Dove siamo adesso.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Position {
    pub ms: u64,
    pub duration_ms: u64,
    /// Parte scaricata, da 0 a 1.
    pub loaded: f64,
    /// Punto della transizione in corso, da 0 a 1.
    pub mix: Option<f32>,
    pub sleep_left: Option<Duration>,
}

#[derive(Debug, Clone)]
pub enum Event {
    State(Arc<State>),
    /// È cominciato un brano nuovo.
    Started {
        song: Song,
        tracking: Option<Tracking>,
        /// Client e formato con cui è stato aperto, per il resoconto a YouTube.
        profile: Option<String>,
        itag: u32,
    },
    /// Si è smesso di ascoltare un brano: per cronologia, statistiche e scrobbling.
    Listened {
        song: Song,
        started: SystemTime,
        heard_ms: u64,
        duration_ms: u64,
        tracking: Option<Tracking>,
    },
    /// È arrivata un'analisi o è cambiato il passaggio al prossimo brano.
    Dj,
}

/// Da dove arrivano i brani dopo quelli dati.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Continuation {
    /// Resto di un album o di una playlist.
    List(String),
    /// Resto di una radio.
    Radio(String),
    /// I brani li porta qualcun altro con [`Player::feed`]: finché non ha finito non si chiedono consigli.
    Source(u64),
}

/// La sessione da ritrovare al prossimo avvio.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub queue: Queue,
    pub position_ms: u64,
    pub repeat: Repeat,
    pub more: Option<Continuation>,
    pub title: Option<String>,
}

/// Una coda decisa su un altro dispositivo, per [`Player::adopt`].
#[derive(Debug, Clone, Default)]
pub struct Adopted {
    /// I brani come si vedono, e se sono consigli.
    pub songs: Vec<(Song, bool)>,
    /// Il posto di ognuno nell'ordine di partenza.
    pub places: Vec<usize>,
    pub current: Option<usize>,
    pub shuffled: bool,
    pub title: Option<String>,
    pub playing: bool,
    pub position_ms: u64,
    /// Il brano attuale è lo stesso ascolto di prima: non si ricomincia.
    pub keep: bool,
}

/// Brani che un ospite voleva ascoltare, e da quale cominciare.
pub type Asked = (Vec<Song>, usize);

/// L'ascolto insieme ad altri.
struct Room {
    speed: f64,
    /// Un ospite non comanda: quello che sceglie finisce qui.
    guest: Option<Sender<Asked>>,
}

type Job = Box<dyn FnOnce(&mut Core) + Send>;

/// A che punto sono voce e base separate per il prossimo mix.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Separation {
    /// Spente, o questo mix non le usa.
    #[default]
    Unused,
    Working,
    Ready,
    Failed(String),
}

/// Che cosa sta facendo il DJ dietro le quinte.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DjStatus {
    pub separation: Separation,
    /// Ascolta i prossimi brani per trovare quello che sta meglio.
    pub choosing: bool,
    /// Brano che il DJ ha fatto passare avanti.
    pub brought: Option<String>,
}

/// Copiarlo costa poco: tutte le copie comandano lo stesso player.
#[derive(Clone)]
pub struct Player {
    jobs: Sender<Job>,
    shared: Arc<Shared>,
}

struct Shared {
    engine: Engine,
    /// Chi suona al posto del motore.
    speaker: Mutex<Option<Arc<dyn Speaker>>>,
    library: Arc<dyn Library>,
    analyses: Mutex<HashMap<String, Arc<Analysis>>>,
    transition: Mutex<Option<Transition>>,
    dj: Mutex<DjStatus>,
    /// Lo stato delle parti separate per la console.
    stems: Mutex<Separation>,
    state: Mutex<Arc<State>>,
    /// Posizione quando il motore non sta suonando il brano attuale.
    resume_ms: AtomicU64,
    /// Numero del brano attuale nel motore.
    deck: AtomicU64,
    opened: Mutex<Option<Arc<Opened>>>,
    sleep_left: Mutex<Option<Duration>>,
    listeners: Mutex<Vec<Sender<Event>>>,
}

impl Shared {
    /// L'apparecchio che suona i brani da solo, al posto del motore.
    fn speaker(&self) -> Option<Arc<dyn Speaker>> {
        self.attached().filter(|s| !s.takes_sound())
    }

    /// L'apparecchio da cui esce la musica, in un modo o nell'altro.
    fn attached(&self) -> Option<Arc<dyn Speaker>> {
        self.speaker.lock().unwrap().clone()
    }

    fn stop_sound(&self) {
        self.engine.stop();
        if let Some(speaker) = self.speaker() {
            speaker.stop();
        }
    }

    /// Silenzio finché il prossimo brano non è pronto.
    fn hold_sound(&self) {
        self.engine.stop();
        if let Some(speaker) = self.speaker() {
            speaker.hold();
        }
    }

    fn play_sound(&self, playing: bool) {
        match self.speaker() {
            Some(speaker) => speaker.set_playing(playing),
            None => self.engine.set_playing(playing),
        }
    }

    fn position_ms(&self) -> u64 {
        if let Some(speaker) = self.speaker() {
            let deck = self.deck.load(Relaxed);
            return match speaker.heard() {
                Some((key, ms)) if key == deck => ms,
                _ => self.resume_ms.load(Relaxed),
            };
        }
        let heard = self.engine.heard();
        if heard.key == Some(self.deck.load(Relaxed)) {
            heard.position_ms
        } else {
            self.resume_ms.load(Relaxed)
        }
    }

    /// Dalla memoria, o dal disco se il brano è già stato analizzato.
    fn analysis(&self, id: &str) -> Option<Arc<Analysis>> {
        if let Some(known) = self.analyses.lock().unwrap().get(id) {
            return Some(known.clone());
        }
        let analysis = Arc::new(self.library.analysis(id)?);
        self.remember(id, analysis.clone());
        Some(analysis)
    }

    fn remember(&self, id: &str, analysis: Arc<Analysis>) {
        let mut all = self.analyses.lock().unwrap();
        if all.len() >= 64 {
            all.clear();
        }
        all.insert(id.into(), analysis);
    }

    fn set_transition(&self, new: Option<Transition>) {
        let mut transition = self.transition.lock().unwrap();
        if *transition != new {
            *transition = new;
            drop(transition);
            self.emit(&Event::Dj);
        }
    }

    fn set_dj(&self, change: impl FnOnce(&mut DjStatus)) {
        let mut status = self.dj.lock().unwrap();
        let before = status.clone();
        change(&mut status);
        let changed = *status != before;
        drop(status);
        if changed {
            self.emit(&Event::Dj);
        }
    }

    fn emit(&self, event: &Event) {
        self.listeners
            .lock()
            .unwrap()
            .retain(|l| l.send(event.clone()).is_ok());
    }
}

impl Player {
    pub fn new(library: Arc<dyn Library>, output: Box<dyn Output>, settings: Settings) -> Self {
        let (engine, events) = Engine::start(output);
        let shared = Arc::new(Shared {
            engine,
            speaker: Mutex::default(),
            library: library.clone(),
            analyses: Mutex::default(),
            transition: Mutex::default(),
            dj: Mutex::default(),
            stems: Mutex::default(),
            state: Mutex::new(Arc::new(State {
                volume: 1.0,
                ..Default::default()
            })),
            resume_ms: AtomicU64::new(0),
            deck: AtomicU64::new(0),
            opened: Mutex::new(None),
            sleep_left: Mutex::new(None),
            listeners: Mutex::new(Vec::new()),
        });
        let (jobs, receiver) = channel::<Job>();
        let mut core = Core {
            library,
            jobs: jobs.clone(),
            shared: shared.clone(),
            chosen: settings.clone(),
            settings: Settings::default(),
            room: None,
            title: None,
            choice: 0,
            queue: Queue::default(),
            queue_changed: true,
            repeat: Repeat::Off,
            volume: 1.0,
            playing: false,
            status: Status::Stopped,
            current: None,
            next: None,
            next_failed: None,
            serial: 0,
            recovery: Recovery::default(),
            retry_at: None,
            more: None,
            fetching: false,
            fetch_failed: None,
            edits: HashMap::new(),
            splitter: None,
            split: None,
            scouted: None,
            silent: HashSet::new(),
            recommended: VecDeque::new(),
            sleep: None,
            listening: None,
            speaker_volume: None,
            booth: console::Desk::default(),
        };
        core.apply(settings);
        let forward = jobs.clone();
        let spawn = |name: &str, f: Box<dyn FnOnce() + Send>| {
            std::thread::Builder::new()
                .name(name.into())
                .spawn(f)
                .expect("impossibile creare un thread");
        };
        spawn("kalulu-player", Box::new(move || core.run(receiver)));
        spawn(
            "kalulu-eventi",
            Box::new(move || {
                for event in events {
                    if forward.send(Box::new(move |c| c.on_engine(event))).is_err() {
                        return;
                    }
                }
            }),
        );
        Self { jobs, shared }
    }

    fn act(&self, job: impl FnOnce(&mut Core) + Send + 'static) {
        self.jobs.send(Box::new(job)).ok();
    }

    pub fn state(&self) -> Arc<State> {
        self.shared.state.lock().unwrap().clone()
    }

    pub fn position(&self) -> Position {
        let heard: Heard = self.shared.engine.heard();
        Position {
            ms: self.shared.position_ms(),
            duration_ms: self.state().duration_ms,
            loaded: self
                .shared
                .opened
                .lock()
                .unwrap()
                .as_ref()
                .map_or(0.0, |o| o.progress()),
            mix: heard.mix.map(|m| m.1),
            sleep_left: *self.shared.sleep_left.lock().unwrap(),
        }
    }

    /// Un effetto breve sopra a ciò che suona: `sides` è quanto va in ogni orecchio.
    pub fn effect(&self, sound: Arc<[[f32; 2]]>, sides: [f32; 2]) {
        self.shared.engine.effect(sound, sides);
    }

    /// Le frequenze della musica, da disegnare dietro all'equalizzatore.
    pub fn spectrum(&self) -> Arc<Spectrum> {
        self.shared.engine.spectrum().clone()
    }

    /// Tempo, tonalità ed energia di un brano, se è già stato analizzato.
    pub fn analysis(&self, song_id: &str) -> Option<Arc<Analysis>> {
        self.shared.analysis(song_id)
    }

    /// Come si passerà al prossimo brano. `None` se non è pronto o se si attacca senza mix.
    pub fn next_transition(&self) -> Option<Transition> {
        self.shared.transition.lock().unwrap().clone()
    }

    /// Falso se la musica la suona da solo un altro apparecchio: lì i brani non si possono mescolare.
    pub fn can_mix(&self) -> bool {
        self.shared.speaker().is_none()
    }

    pub fn dj_status(&self) -> DjStatus {
        self.shared.dj.lock().unwrap().clone()
    }

    /// Le transizioni scelte a mano: brano che esce, brano che entra e che cosa fare.
    pub fn set_edits(&self, edits: HashMap<(String, String), kalulu_dj::Edit>) {
        self.act(move |c| {
            c.edits = edits;
            c.plan();
        });
    }

    /// Accende o spegne la separazione di voce e base nei mix da DJ.
    pub fn set_splitter(&self, splitter: Option<Arc<dyn Splitter>>) {
        self.act(move |c| {
            c.splitter = splitter;
            c.split = None;
            c.plan();
        });
    }

    /// Cambia la transizione tra due brani; `None` la rende al DJ.
    pub fn set_edit(&self, from: &str, to: &str, edit: Option<kalulu_dj::Edit>) {
        let pair = (from.to_owned(), to.to_owned());
        self.act(move |c| {
            match edit {
                Some(edit) => c.edits.insert(pair, edit),
                None => c.edits.remove(&pair),
            };
            c.plan();
        });
    }

    /// Ogni ascoltatore riceve tutti gli eventi da adesso in poi.
    pub fn subscribe(&self) -> Receiver<Event> {
        let (sender, receiver) = channel();
        self.shared.listeners.lock().unwrap().push(sender);
        receiver
    }

    /// Un comando di chi ascolta: un ospite di una stanza non ne può dare.
    fn command(&self, job: impl FnOnce(&mut Core) + Send + 'static) {
        self.act(move |c| {
            if !c.is_guest() {
                job(c);
            }
        });
    }

    /// Ascolta questi brani a partire da `start`. `more` dice come continuare dopo l'ultimo.
    pub fn play(&self, songs: Vec<Song>, start: usize, more: Option<Continuation>) {
        self.act(move |c| {
            if let Some(Room {
                guest: Some(asked), ..
            }) = &c.room
            {
                asked.send((songs, start)).ok();
                return;
            }
            c.choose();
            let shuffled = c.settings.keep_shuffle && c.queue.is_shuffled();
            c.queue.set(songs, start);
            if shuffled {
                c.queue.toggle_shuffle();
            }
            c.more = more;
            c.title = None;
            c.queue_changed = true;
            c.load(0);
        });
    }

    /// Una coda chiesta da fuori: parte solo se `choice` è ancora uno di `expected`, perché nel frattempo
    /// chi ascolta può aver scelto altro. Restituisce il nuovo valore di `choice`.
    pub fn play_if(
        &self,
        songs: Vec<Song>,
        shuffle: bool,
        title: Option<String>,
        expected: Vec<u64>,
    ) -> Option<u64> {
        let (sender, answer) = channel();
        self.ask(move |c| {
            if songs.is_empty() || !expected.contains(&c.choice) {
                return false;
            }
            if let Some(Room {
                guest: Some(asked), ..
            }) = &c.room
            {
                asked.send((songs, 0)).ok();
                return sender.send(c.choice).is_ok();
            }
            c.choose();
            if shuffle {
                c.queue.set_shuffled(songs);
            } else {
                c.queue.set(songs, 0);
            }
            c.more = None;
            c.title = title;
            c.queue_changed = true;
            c.load(0);
            sender.send(c.choice).is_ok()
        });
        answer.try_recv().ok()
    }

    /// Aspetta che gli ordini dati finora siano eseguiti, per leggere uno stato aggiornato.
    pub fn settle(&self) {
        self.ask(|_| true);
    }

    /// Il nome della coda appena avviata.
    pub fn set_title(&self, title: Option<String>) {
        self.command(move |c| c.title = title);
    }

    /// Aspetta che il player abbia fatto `job`. Falso se il player non c'è più.
    fn ask(&self, job: impl FnOnce(&mut Core) -> bool + Send + 'static) -> bool {
        let (sender, answer) = channel();
        self.act(move |c| {
            let done = job(c);
            // Chi aspetta deve trovare lo stato già aggiornato.
            c.publish();
            sender.send(done).ok();
        });
        answer.recv().unwrap_or(false)
    }

    /// Comincia una coda che poi si riempie con [`Player::feed`]; ogni brano ha il suo posto nella lista. Falso se dopo `before` è partita un'altra coda.
    pub fn play_source(
        &self,
        source: u64,
        songs: Vec<(Song, usize)>,
        shuffle: bool,
        before: Arc<Queue>,
    ) -> bool {
        self.ask(move |c| {
            let now = c.queue.entries();
            let same = |e: &Entry| now.iter().any(|n| n.key == e.key);
            if !before.is_empty() && !now.is_empty() && !before.entries().iter().any(same) {
                return false;
            }
            if let Some(Room {
                guest: Some(asked), ..
            }) = &c.room
            {
                let songs = songs.into_iter().map(|(song, _)| song).collect();
                asked.send((songs, 0)).ok();
                return false;
            }
            c.choose();
            let shuffle = shuffle || c.settings.keep_shuffle && c.queue.is_shuffled();
            c.queue.start_source(source, songs, shuffle);
            c.more = Some(Continuation::Source(source));
            c.title = None;
            c.queue_changed = true;
            c.load(0);
            true
        })
    }

    /// Altri brani della fonte. Falso se intanto la coda è diventata un'altra.
    pub fn feed(&self, source: u64, songs: Vec<(Song, usize)>) -> bool {
        self.ask(move |c| {
            if c.more != Some(Continuation::Source(source)) || !c.queue.has_source(source) {
                return false;
            }
            let waiting = c.is_waiting();
            c.queue.feed(source, songs);
            c.queue_changed = true;
            if waiting {
                c.skip_next();
            }
            true
        })
    }

    /// I posti nella lista dei brani di una fonte ritrovata all'avvio, per chiave.
    pub fn set_places(&self, source: u64, places: HashMap<u64, usize>) {
        self.ask(move |c| {
            c.queue.set_places(source, &places);
            c.queue_changed = true;
            true
        });
    }

    /// La fonte ha finito: da qui in poi la coda va avanti come le altre.
    pub fn end_source(&self, source: u64) {
        self.act(move |c| {
            if c.more == Some(Continuation::Source(source)) {
                c.more = None;
                if c.is_waiting() {
                    c.skip_next();
                }
                if c.is_waiting() && !c.fetching {
                    c.stop_with(tr("There are no other songs").into());
                }
            }
        });
    }

    /// Ascolta un brano e poi quelli simili.
    pub fn play_radio(&self, song: Song) {
        self.play(vec![song], 0, None);
        self.command(|c| c.fetch_radio());
    }

    pub fn resume(&self) {
        self.command(|c| c.set_playing(true));
    }

    pub fn pause(&self) {
        self.command(|c| c.set_playing(false));
    }

    pub fn toggle(&self) {
        self.command(|c| c.set_playing(!c.playing));
    }

    pub fn next(&self) {
        self.command(|c| {
            c.choose();
            c.skip_next();
        });
    }

    /// Torna all'inizio del brano, o a quello prima se è appena cominciato.
    pub fn previous(&self) {
        self.command(|c| {
            let index = c.queue.current_index().unwrap_or(0);
            let last = c.queue.entries().len().saturating_sub(1);
            let previous = index
                .checked_sub(1)
                .or((c.repeat == Repeat::All && last > 0).then_some(last));
            match previous.filter(|_| c.shared.position_ms() <= RESTART_MS) {
                Some(index) => {
                    c.choose();
                    c.go_to(index);
                }
                None => c.seek(0),
            }
        });
    }

    pub fn play_index(&self, index: usize) {
        self.command(move |c| {
            c.choose();
            c.go_to(index);
        });
    }

    pub fn seek(&self, ms: u64) {
        self.command(move |c| c.seek(ms));
    }

    pub fn stop(&self) {
        self.command(|c| {
            c.finish_listening();
            c.shared.stop_sound();
            c.queue.clear();
            c.queue_changed = true;
            (c.current, c.next, c.more, c.playing, c.status) =
                (None, None, None, false, Status::Stopped);
            c.show_opened();
        });
    }

    pub fn set_volume(&self, volume: f32) {
        self.act(move |c| {
            let volume = volume.clamp(0.0, 1.0);
            match &mut c.speaker_volume {
                Some(speaker) => speaker.0 = volume,
                None => c.volume = volume,
            }
            c.sleep_check();
        });
    }

    pub fn set_repeat(&self, repeat: Repeat) {
        self.command(move |c| {
            c.repeat = repeat;
            c.drop_next();
        });
    }

    pub fn cycle_repeat(&self) {
        self.command(|c| {
            c.repeat = match c.repeat {
                Repeat::Off => Repeat::All,
                Repeat::All => Repeat::One,
                Repeat::One => Repeat::Off,
            };
            c.drop_next();
        });
    }

    pub fn toggle_shuffle(&self) {
        self.edit(|q| q.toggle_shuffle());
    }

    /// Cambia la coda. Se il brano attuale sparisce si passa a quello che ha preso il suo posto.
    fn edit(&self, change: impl FnOnce(&mut Queue) + Send + 'static) {
        self.command(move |c| c.edit(change));
    }

    pub fn play_next(&self, songs: Vec<Song>) {
        self.command(move |c| {
            let unique = c.settings.no_duplicates;
            c.enqueue(move |q| q.play_next(songs, unique));
        });
    }

    pub fn add_to_queue(&self, songs: Vec<Song>) {
        self.command(move |c| {
            let unique = c.settings.no_duplicates;
            c.enqueue(move |q| q.add(songs, unique));
        });
    }

    pub fn move_song(&self, from: usize, to: usize) {
        self.edit(move |q| q.move_to(from, to));
    }

    /// Toglie dei brani; con quello che arriva si può annullare.
    pub fn remove(&self, indices: Vec<usize>) -> Receiver<Removal> {
        let (sender, receiver) = channel();
        self.edit(move |q| drop(sender.send(q.remove(&indices))));
        receiver
    }

    pub fn restore(&self, removal: Removal) {
        self.edit(move |q| q.restore(removal));
    }

    /// Si ferma e svuota la coda.
    pub fn close(&self) {
        self.command(|c| {
            c.more = None;
            c.next = None;
            c.edit(Queue::clear);
        });
    }

    /// Lascia solo il brano attuale.
    pub fn clear_upcoming(&self) {
        self.command(|c| {
            c.more = None;
            c.edit(|q| q.replace_upcoming(Vec::new(), false));
        });
    }

    pub fn set_settings(&self, settings: Settings) {
        self.act(move |c| {
            c.chosen = settings;
            c.apply_chosen();
        });
    }

    // ---- Ascolto insieme e da un altro dispositivo ----

    /// Da qui la velocità la decide la stanza. Un ospite non comanda più il player: i brani che
    /// sceglie arrivano in `guest`, e la coda va avanti solo con i comandi `room_*`.
    pub fn enter_room(&self, guest: Option<Sender<Asked>>) {
        self.ask(move |c| {
            // In una stanza si resta allineati agli altri: un altro apparecchio non ci riesce.
            if let Some(speaker) = c.shared.attached() {
                let position = c.shared.position_ms();
                speaker.released();
                c.speaker_volume = None;
                c.move_sound(None, position);
            }
            c.room = Some(Room { speed: 1.0, guest });
            c.apply_chosen();
            true
        });
    }

    /// Da qui la musica esce da un altro apparecchio, al volume che ha adesso.
    /// Falso se non c'è niente in coda o si ascolta insieme ad altri.
    pub fn attach_speaker(&self, speaker: Arc<dyn Speaker>, volume: f32) -> bool {
        self.ask(move |c| {
            let ready = c.room.is_none() && c.queue.current().is_some();
            if ready {
                let position = c.shared.position_ms();
                c.speaker_volume = Some((volume, volume));
                c.move_sound(Some(speaker), position);
            }
            ready
        })
    }

    /// La musica torna sul computer, da questo punto.
    pub fn detach_speaker(&self, position_ms: u64, playing: bool) {
        self.ask(move |c| {
            if c.shared.attached().is_some() {
                c.speaker_volume = None;
                c.playing = playing && !c.queue.is_empty();
                c.move_sound(None, position_ms);
            }
            true
        });
    }

    pub fn speaker_event(&self, event: SpeakerEvent) {
        self.act(move |c| c.on_speaker(event));
    }

    pub fn leave_room(&self) {
        self.ask(|c| {
            c.room = None;
            c.apply_chosen();
            true
        });
    }

    /// Carica una coda in pausa. Falso se intanto chi ascolta ha scelto altro, cioè se `choice` è cambiato.
    pub fn room_load(&self, songs: Vec<Song>, title: Option<String>, choice: Option<u64>) -> bool {
        self.ask(move |c| {
            if choice.is_some_and(|choice| choice != c.choice) {
                return false;
            }
            c.queue.set(songs, 0);
            (c.more, c.title, c.playing) = (None, title, false);
            c.queue_changed = true;
            c.load(0);
            true
        })
    }

    /// Cambia i brani dopo quello attuale, tenendo pronto il prossimo se resta lui.
    pub fn room_upcoming(&self, songs: Vec<Song>) {
        self.ask(move |c| {
            c.more = None;
            c.edit(|q| q.set_upcoming(songs));
            true
        });
    }

    pub fn room_title(&self, title: Option<String>) {
        self.act(move |c| c.title = title);
    }

    pub fn room_playing(&self, playing: bool) {
        self.ask(move |c| {
            c.set_playing(playing);
            true
        });
    }

    pub fn room_seek(&self, ms: u64) {
        self.ask(move |c| {
            c.seek(ms);
            true
        });
    }

    pub fn room_skip(&self, forward: bool) {
        self.ask(move |c| {
            let index = c.queue.current_index().unwrap_or(0);
            match if forward {
                c.following(true)
            } else {
                index.checked_sub(1)
            } {
                Some(index) => c.go_to(index),
                None if !forward => c.seek(0),
                None => {}
            }
            true
        });
    }

    /// Un ritocco piccolo per restare allineati agli altri.
    pub fn room_speed(&self, speed: f64) {
        self.act(move |c| {
            if let Some(room) = &mut c.room
                && room.speed != speed
            {
                room.speed = speed;
                c.apply_chosen();
            }
        });
    }

    /// Prende la coda, il punto e lo stato decisi su un altro dispositivo. Aspetta che sia fatto.
    pub fn adopt(&self, wanted: Adopted) {
        self.ask(move |c| {
            c.choice += 1;
            let same = |c: &Core| c.queue.current().map(|e| e.song.id.clone());
            let keep = wanted.keep
                && c.current.is_some()
                && same(c)
                    == wanted
                        .current
                        .and_then(|i| Some(wanted.songs.get(i)?.0.id.clone()));
            let before = c.queue.current().map(|e| e.key);
            c.queue.arrange(
                wanted.songs,
                &wanted.places,
                wanted.current,
                wanted.shuffled,
                keep,
            );
            c.queue_changed = true;
            c.title = wanted.title;
            if !keep {
                c.more = None;
            }
            c.playing = wanted.playing && !c.queue.is_empty();
            if c.queue.is_empty() {
                c.finish_listening();
                c.shared.stop_sound();
                (c.current, c.next, c.status) = (None, None, Status::Stopped);
                c.show_opened();
            } else if !keep || c.queue.current().map(|e| e.key) != before {
                c.load(wanted.position_ms);
            } else {
                c.set_playing(wanted.playing);
            }
            true
        });
    }

    /// Velocità e tonalità scelte altrove, separate.
    pub fn set_tempo(&self, speed: f64, pitch: f64) {
        self.ask(move |c| {
            (c.chosen.speed, c.chosen.pitch) = (speed, pitch);
            c.chosen.linked_pitch = false;
            c.apply_chosen();
            true
        });
    }

    pub fn sleep(&self, until: Until, fade: bool) {
        self.act(move |c| {
            c.sleep = Some(SleepTimer::new(until, fade, Instant::now()));
            c.sleep_check();
        });
    }

    pub fn cancel_sleep(&self) {
        self.act(|c| c.cancel_sleep());
    }

    /// La sessione adesso, da salvare ogni tanto e alla chiusura.
    pub fn session(&self) -> Session {
        let (sender, receiver) = channel();
        self.act(move |c| {
            let position_ms = c.shared.position_ms();
            sender
                .send(Session {
                    queue: c.queue.clone(),
                    position_ms,
                    repeat: c.repeat,
                    more: c.more.clone(),
                    title: c.title.clone(),
                })
                .ok();
        });
        receiver.recv().unwrap_or_default()
    }

    /// Rimette la coda di prima, in pausa e senza ancora chiedere niente alla rete.
    pub fn restore_session(&self, session: Session) {
        self.act(move |c| {
            c.queue = session.queue.repaired();
            c.queue_changed = true;
            c.repeat = session.repeat;
            if !c.chosen.remember_order {
                c.repeat = Repeat::Off;
                if c.queue.is_shuffled() {
                    c.queue.toggle_shuffle();
                }
            }
            c.more = session.more;
            c.title = session.title;
            c.playing = false;
            c.current = None;
            c.shared.resume_ms.store(session.position_ms, Relaxed);
            c.status = if c.queue.is_empty() {
                Status::Stopped
            } else {
                Status::Paused
            };
        });
    }
}

/// Un posto nella coda che si sta aprendo o è pronto.
struct Slot {
    entry: Entry,
    /// Numero dell'apertura: una risposta vecchia non ne trova uno uguale.
    deck: u64,
    start_ms: u64,
    /// Il secondo da cui si sente da solo, se è entrato con un mix.
    entered: f64,
    loaded: Option<Loaded>,
}

struct Loaded {
    opened: Arc<Opened>,
    track: Arc<Track>,
    /// Già messo in cache e analizzato, o in corso.
    processed: bool,
}

/// Le parti separate per una transizione precisa.
struct Split {
    /// I due brani, i loro punti e la durata, in millesimi.
    key: (String, String, [i64; 3]),
    /// Prima di questo secondo non ci sarebbe stato il tempo di separarle.
    after: f64,
    cancelled: Arc<AtomicBool>,
    /// `None` finché ci si lavora, poi le parti o l'errore.
    result: Option<Result<[Arc<Parts>; 2], String>>,
}

impl Drop for Split {
    fn drop(&mut self) {
        self.cancelled.store(true, Relaxed);
    }
}

impl Slot {
    fn is_live(&self) -> bool {
        self.loaded.as_ref().is_some_and(|l| l.opened.is_live())
    }

    fn duration_ms(&self) -> u64 {
        if self.is_live() {
            return 0;
        }
        let known = u64::from(self.entry.song.duration.unwrap_or(0)) * 1000;
        let Some(loaded) = &self.loaded else {
            return known;
        };
        let meta = if loaded.opened.meta.duration_ms > 0 {
            loaded.opened.meta.duration_ms
        } else {
            known
        };
        match loaded.track.duration_ms() {
            // Certi file dicono il doppio della durata vera.
            Some(ms) if meta > 0 && ms.abs_diff(meta * 2) <= 2000.min(meta / 100) => meta,
            Some(ms) => ms,
            None => meta,
        }
    }
}

struct Listening {
    song: Song,
    started: SystemTime,
    heard_ms: u64,
    last_ms: u64,
    duration_ms: u64,
    tracking: Option<Tracking>,
}

struct Core {
    library: Arc<dyn Library>,
    jobs: Sender<Job>,
    shared: Arc<Shared>,
    /// Quelle scelte da chi ascolta.
    chosen: Settings,
    /// Quelle in uso: in una stanza alcune cambiano.
    settings: Settings,
    room: Option<Room>,
    title: Option<String>,
    choice: u64,
    queue: Queue,
    queue_changed: bool,
    repeat: Repeat,
    volume: f32,
    playing: bool,
    status: Status,
    current: Option<Slot>,
    next: Option<Slot>,
    /// Posto che non si è riusciti a preparare: si riprova solo quando tocca a lui.
    next_failed: Option<u64>,
    serial: u64,
    recovery: Recovery,
    retry_at: Option<Instant>,
    more: Option<Continuation>,
    fetching: bool,
    /// Brano per cui non sono arrivati consigli.
    fetch_failed: Option<u64>,
    /// Transizioni scelte a mano, per coppia di brani.
    edits: HashMap<(String, String), kalulu_dj::Edit>,
    /// Chi separa voce e base, se la funzione è accesa.
    splitter: Option<Arc<dyn Splitter>>,
    split: Option<Split>,
    /// Posto per cui si sono già ascoltati i prossimi brani.
    scouted: Option<u64>,
    /// Brani in cui nel punto del mix non canta nessuno.
    silent: HashSet<String>,
    /// Ultimi consigli dati, per non ripetersi.
    recommended: VecDeque<String>,
    sleep: Option<SleepTimer>,
    listening: Option<Listening>,
    /// Volume scelto per l'altro apparecchio e ultimo che gli si è chiesto.
    speaker_volume: Option<(f32, f32)>,
    /// Le mosse preparate per i brani.
    booth: console::Desk,
}

impl Core {
    fn run(mut self, jobs: Receiver<Job>) {
        loop {
            let busy = self.playing && self.current.is_some()
                || self.sleep.is_some()
                || self.retry_at.is_some();
            let wait = if busy {
                TICK
            } else {
                Duration::from_secs(3600)
            };
            match jobs.recv_timeout(wait) {
                Ok(job) => {
                    job(&mut self);
                    while let Ok(job) = jobs.try_recv() {
                        job(&mut self);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.tick();
            self.cue_up();
            self.publish();
        }
    }

    fn publish(&mut self) {
        if self.next.is_none() {
            self.shared.set_transition(None);
        }
        let mut state = self.shared.state.lock().unwrap();
        let queue = if self.queue_changed {
            Arc::new(self.queue.clone())
        } else {
            state.queue.clone()
        };
        self.queue_changed = false;
        let meta = self
            .current
            .as_ref()
            .and_then(|s| s.loaded.as_ref())
            .map(|l| &l.opened.meta);
        let live = self.current.as_ref().is_some_and(Slot::is_live);
        let song = self.queue.current().map(|e| e.song.clone());
        let new = State {
            live,
            status: self.status.clone(),
            playing: self.playing,
            duration_ms: self
                .current
                .as_ref()
                .map(Slot::duration_ms)
                .unwrap_or_else(|| {
                    song.as_ref()
                        .and_then(|s| s.duration)
                        .map_or(0, |s| u64::from(s) * 1000)
                }),
            song,
            quality: meta.map(|m| (m.mime_type.clone(), m.bitrate)),
            queue,
            repeat: self.repeat,
            volume: self.speaker_volume.map_or(self.volume, |v| v.0),
            sleep: self.sleep.as_ref().map(|s| s.until),
            source: match self.more {
                Some(Continuation::Source(source)) => Some(source),
                _ => None,
            },
            title: self.title.clone(),
            speed: self.settings.speed,
            choice: self.choice,
            locked: self.is_guest(),
            in_room: self.room.is_some(),
            endless: self.settings.autoplay || self.more.is_some(),
            pitch: if self.settings.linked_pitch {
                self.settings.speed
            } else {
                self.settings.pitch
            },
        };
        if **state != new {
            *state = Arc::new(new);
            let event = Event::State(state.clone());
            drop(state);
            self.shared.emit(&event);
        }
    }

    fn is_guest(&self) -> bool {
        self.room.as_ref().is_some_and(|r| r.guest.is_some())
    }

    /// Chi ascolta ha scelto un altro brano: di solito la musica riparte.
    fn choose(&mut self) {
        self.choice += 1;
        self.playing |= !self.settings.keep_paused || self.queue.is_empty();
    }

    fn show_opened(&self) {
        let opened = self
            .current
            .as_ref()
            .and_then(|s| s.loaded.as_ref())
            .map(|l| l.opened.clone());
        *self.shared.opened.lock().unwrap() = opened;
        self.shared
            .deck
            .store(self.current.as_ref().map_or(0, |s| s.deck), Relaxed);
    }

    // ---- Brano attuale ----

    fn go_to(&mut self, index: usize) {
        if self.queue.go_to(index).is_some() {
            self.queue_changed = true;
            self.load(0);
        }
    }

    /// Fa partire il posto attuale della coda, usando quello già preparato se è lui.
    fn load(&mut self, start_ms: u64) {
        self.finish_listening();
        self.retry_at = None;
        self.recovery.new_song();
        let Some(entry) = self.queue.current().cloned() else {
            self.shared.stop_sound();
            (self.current, self.next, self.playing, self.status) =
                (None, None, false, Status::Stopped);
            self.show_opened();
            return;
        };
        // Un episodio lasciato a metà riprende da lì.
        let start_ms = if start_ms == 0 { self.library.resume(&entry.song) } else { start_ms };
        match self.next.take().filter(|s| s.entry.key == entry.key) {
            Some(mut slot) => {
                slot.start_ms = start_ms;
                self.current = Some(slot);
                self.start_current();
            }
            None => self.open_current(entry, start_ms),
        }
    }

    /// Chiede di aprire il brano; nel frattempo c'è silenzio.
    fn open_current(&mut self, entry: Entry, start_ms: u64) {
        self.shared.hold_sound();
        self.current = Some(self.open(entry, start_ms));
        self.shared.resume_ms.store(start_ms, Relaxed);
        self.status = Status::Loading;
        self.show_opened();
    }

    fn open(&mut self, entry: Entry, start_ms: u64) -> Slot {
        self.serial += 1;
        let deck = self.serial;
        let (library, song, excluded) = (
            self.library.clone(),
            entry.song.clone(),
            self.recovery.excluded.clone(),
        );
        let speaker = self.shared.speaker();
        let common = speaker.is_some_and(|s| s.needs_common_format());
        self.background(
            move || match common {
                true => library.open_common(&song, &excluded),
                false => library.open(&song, &excluded),
            },
            move |c, result| c.on_opened(deck, result),
        );
        Slot {
            entry,
            deck,
            start_ms,
            entered: 0.0,
            loaded: None,
        }
    }

    /// Fa un lavoro lungo in un altro thread e poi ne usa il risultato qui.
    fn background<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut Core, T) + Send + 'static,
    ) {
        let jobs = self.jobs.clone();
        std::thread::Builder::new()
            .name("kalulu-lavoro".into())
            .spawn(move || {
                let result = work();
                jobs.send(Box::new(move |c| done(c, result))).ok();
            })
            .expect("impossibile creare un thread");
    }

    fn on_opened(&mut self, deck: u64, result: Result<Opened, OpenError>) {
        let is_current = self.current.as_ref().is_some_and(|s| s.deck == deck);
        if !is_current && self.next.as_ref().is_none_or(|s| s.deck != deck) {
            return;
        }
        let elsewhere = self.shared.speaker().is_some();
        let result = result.and_then(|opened| match opened.media() {
            Ok(media) => Ok((opened, media)),
            Err(e) => Err(OpenError::Refused(e.to_string())),
        });
        match result {
            Ok((opened, media)) => {
                let opened = Arc::new(opened);
                let slot = if is_current {
                    &mut self.current
                } else {
                    &mut self.next
                }
                .as_mut()
                .expect("trovato sopra");
                if opened.is_live() {
                    slot.start_ms = 0;
                }
                let gain = normalization(opened.meta.loudness_db, self.settings.loudness);
                // Finché il brano suona, lo scarico deve restare vivo: lo tiene chi lo decodifica.
                let keep = opened.clone();
                let hint = move |ms| {
                    if let crate::library::Body::Stream(audio) = &keep.body {
                        audio.download.seek_hint(ms);
                    }
                };
                let track = Arc::new(if elsewhere {
                    Track::empty()
                } else {
                    Track::new(media, slot.start_ms, gain, Box::new(hint))
                });
                if self.shared.analysis(&slot.entry.song.id).is_some() {
                    self.shared.emit(&Event::Dj);
                }
                slot.loaded = Some(Loaded {
                    opened,
                    track,
                    processed: false,
                });
                if is_current {
                    self.start_current()
                } else {
                    self.plan()
                }
            }
            Err(error) if is_current => {
                let position = self.current.as_ref().map_or(0, |s| s.start_ms);
                match error {
                    OpenError::Network => self.wait_network(position),
                    // La libreria ha già provato tutti i client: riaprire non serve.
                    OpenError::Refused(message) => self.fail(message),
                }
            }
            Err(_) => self.next_failed = self.next.take().map(|s| s.entry.key),
        }
    }

    /// Passa al motore il brano attuale, se è pronto.
    fn start_current(&mut self) {
        let Some(slot) = &self.current else { return };
        let engine = &self.shared.engine;
        if let (Some(loaded), Some(speaker)) = (&slot.loaded, self.shared.speaker()) {
            speaker.load(Cue {
                key: slot.deck,
                song: slot.entry.song.clone(),
                opened: loaded.opened.clone(),
                position_ms: slot.start_ms,
                duration_ms: slot.duration_ms(),
                playing: self.playing,
            });
            self.status = if self.playing {
                Status::Buffering
            } else {
                Status::Paused
            };
        } else if let Some(loaded) = &slot.loaded {
            if loaded.track.position() != slot.start_ms * u64::from(RATE) / 1000 {
                loaded.track.seek(slot.start_ms);
            }
            engine.play(Deck {
                key: slot.deck,
                track: loaded.track.clone(),
            });
            engine.set_playing(self.playing);
            self.status = if self.playing {
                Status::Playing
            } else {
                Status::Paused
            };
        } else {
            self.shared.hold_sound();
            self.status = Status::Loading;
        }
        self.shared.resume_ms.store(slot.start_ms, Relaxed);
        self.show_opened();
        self.plan();
    }

    fn set_playing(&mut self, playing: bool) {
        self.playing = playing && !self.queue.is_empty();
        if !self.playing {
            self.retry_at = None;
            self.shared.play_sound(false);
            if self.status != Status::Stopped {
                self.status = Status::Paused;
            }
            return;
        }
        let loaded = self.current.as_ref().is_some_and(|s| s.loaded.is_some());
        if loaded && !matches!(self.status, Status::Failed(_)) {
            self.shared.play_sound(true);
            self.status = Status::Playing;
        } else if self
            .current
            .as_ref()
            .is_none_or(|_| loaded || self.status != Status::Loading)
        {
            // Una coda ritrovata all'avvio, o un brano che si era fermato per un errore.
            self.load(self.shared.position_ms());
        }
    }

    fn seek(&mut self, ms: u64) {
        if self.current.as_ref().is_some_and(Slot::is_live) {
            return;
        }
        let duration = self.current.as_ref().map_or(0, Slot::duration_ms);
        let ms = if duration > 0 {
            ms.min(duration.saturating_sub(200))
        } else {
            ms
        };
        self.shared.resume_ms.store(ms, Relaxed);
        if let Some(slot) = &mut self.current {
            slot.start_ms = ms;
            if let Some(speaker) = self.shared.speaker().filter(|_| slot.loaded.is_some()) {
                speaker.seek(ms);
            } else if slot.loaded.is_some() {
                self.shared.engine.seek(ms);
            }
        }
        if let Some(listening) = &mut self.listening {
            listening.last_ms = ms;
        }
        // Un passaggio a metà brano potrebbe essere già alle spalle, o di nuovo possibile.
        self.plan();
    }

    fn skip_next(&mut self) {
        match self.following(true) {
            Some(index) if self.fade_to(index) => {}
            Some(index) => self.go_to(index),
            None if !self.queue.is_empty()
                && (self.settings.autoplay
                    || matches!(self.more, Some(Continuation::Source(_)))) =>
            {
                // Si passa al primo consiglio appena arriva.
                self.playing = true;
                self.shared.hold_sound();
                self.finish_listening();
                self.status = Status::Loading;
                self.fetch_radio();
            }
            None => {}
        }
    }

    /// Sfuma subito nel prossimo, se si vuole, se è già pronto e se questo si è ascoltato abbastanza.
    /// Il resto lo fa il motore, come in un passaggio normale: quando si sente il nuovo lo dice lui.
    fn fade_to(&mut self, index: usize) -> bool {
        let s = &self.settings;
        let heard = self.listening.as_ref().map_or(0.0, |l| l.heard_ms as f64 / 1000.0);
        let free = s.skip_fade
            && s.transition.mode != Mode::Off
            && self.playing
            && self.status == Status::Playing
            && self.room.is_none()
            && self.shared.speaker().is_none()
            && heard >= s.skip_fade_after;
        let (Some(current), Some(next), true) = (&self.current, &self.next, free) else {
            return false;
        };
        let (Some(playing), Some(loaded)) = (&current.loaded, &next.loaded) else {
            return false;
        };
        let wanted = self.queue.get(index).is_some_and(|e| e.key == next.entry.key);
        let left = current.duration_ms().saturating_sub(self.shared.position_ms()) as f64 / 1000.0;
        let length = s.skip_fade_length.min(left).min(next.duration_ms() as f64 / 2000.0);
        if !wanted
            || length < 1.0
            || !playing.opened.is_complete()
            || playing.opened.is_live()
            || loaded.opened.is_live()
            || self.library.resume(&next.entry.song) > 0
        {
            return false;
        }
        let analysis = |slot: &Slot| self.shared.analysis(&slot.entry.song.id);
        let settings = kalulu_dj::Settings {
            mode: Mode::Crossfade,
            crossfade: length,
            loudness_match: s.transition.loudness_match && s.loudness.is_none(),
            ..s.transition.clone()
        };
        let (a, b) = (analysis(current), analysis(next));
        let transition = kalulu_dj::plan(a.as_deref(), b.as_deref(), &settings);
        let deck = Deck {
            key: next.deck,
            track: loaded.track.clone(),
        };
        self.shared.set_transition(transition.clone());
        self.shared.engine.set_next(Some(Next {
            deck,
            transition,
            parts: None,
            now: true,
        }));
        true
    }

    /// Posto che viene dopo quello attuale. Il brano ripetuto conta solo quando finisce da sé.
    fn following(&self, manual: bool) -> Option<usize> {
        let index = self.queue.current_index()?;
        if self.repeat == Repeat::One && !manual {
            return Some(index);
        }
        let next = index + 1;
        if next < self.queue.entries().len() {
            Some(next)
        } else {
            (self.repeat == Repeat::All).then_some(0)
        }
    }

    // ---- Errori ----

    fn wait_network(&mut self, position_ms: u64) {
        self.shared.resume_ms.store(position_ms, Relaxed);
        match self.recovery.network_retry(Instant::now()) {
            Some(at) => {
                self.retry_at = Some(at);
                self.status = Status::Reconnecting;
            }
            None => self.stop_with(tr("No connection").into()),
        }
    }

    fn reopen(&mut self) {
        let position = self.shared.resume_ms.load(Relaxed);
        if let Some(entry) = self.queue.current().cloned() {
            let status = self.status.clone();
            self.open_current(entry, position);
            if status == Status::Reconnecting {
                self.status = status;
            }
        }
    }

    fn fail(&mut self, message: String) {
        let skip = self.settings.skip_on_error && self.playing && self.repeat != Repeat::One;
        match self.following(true).filter(|_| skip) {
            Some(index) if self.recovery.may_skip() => self.go_to(index),
            _ => self.stop_with(message),
        }
    }

    fn stop_with(&mut self, message: String) {
        self.shared.stop_sound();
        self.playing = false;
        self.status = Status::Failed(message);
    }

    // ---- Motore ----

    fn on_engine(&mut self, event: engine::Event) {
        // Quello che era rimasto da dire prima di passare a un altro apparecchio.
        if self.shared.speaker().is_none() {
            self.on_sound(event);
        }
    }

    fn on_speaker(&mut self, event: SpeakerEvent) {
        let Some(speaker) = self.shared.attached() else { return };
        if speaker.takes_sound() {
            // Qui suona il motore: contano solo i comandi dati da lì.
            match event {
                SpeakerEvent::Playing(playing) => return self.set_playing(playing),
                SpeakerEvent::Seek(ms) => return self.seek(ms),
                SpeakerEvent::Volume(_) => {}
                _ => return,
            }
        }
        match event {
            SpeakerEvent::Started(key) => self.on_sound(engine::Event::Started(key)),
            SpeakerEvent::Ended(key) => self.on_sound(engine::Event::Ended(key)),
            SpeakerEvent::Buffering(buffering) => {
                self.on_sound(engine::Event::Buffering(buffering));
            }
            SpeakerEvent::Playing(playing) if self.current.is_some() => {
                self.playing = playing;
                if !matches!(self.status, Status::Loading | Status::Failed(_)) {
                    self.status = if playing {
                        Status::Playing
                    } else {
                        Status::Paused
                    };
                }
            }
            SpeakerEvent::Playing(_) | SpeakerEvent::Seek(_) => {}
            SpeakerEvent::Volume(volume) => {
                // Mentre il timer sfuma il volume, quello che torna è già abbassato.
                let faded = self.sleep.is_some()
                    && self
                        .speaker_volume
                        .is_some_and(|(chosen, sent)| sent < chosen);
                if !faded {
                    self.speaker_volume = Some((volume, volume));
                }
            }
        }
    }

    /// Passa la musica a un altro apparecchio, o la riporta qui con `None`.
    fn move_sound(&mut self, to: Option<Arc<dyn Speaker>>, position_ms: u64) {
        self.drop_next();
        self.shared.engine.stop();
        *self.shared.speaker.lock().unwrap() = to.clone();
        match to.filter(|s| s.takes_sound()) {
            Some(speaker) => speaker.tune(self.shared.engine.send_away()),
            None => self.shared.engine.come_back(),
        }
        self.recovery.new_song();
        self.next_failed = None;
        self.shared.resume_ms.store(position_ms, Relaxed);
        // L'ascolto è sempre lo stesso: non si conta due volte.
        match self.queue.current().cloned() {
            Some(entry) => self.open_current(entry, position_ms),
            None => (self.current, self.status) = (None, Status::Stopped),
        }
    }

    fn on_sound(&mut self, event: engine::Event) {
        let current = self.current.as_ref().map(|s| s.deck);
        match event {
            engine::Event::Started(deck) => {
                if self.next.as_ref().is_some_and(|s| s.deck == deck) {
                    self.finish_listening();
                    let from = self.shared.transition.lock().unwrap().as_ref().map(Transition::in_end);
                    self.current = self.next.take();
                    if let Some(slot) = &mut self.current {
                        slot.entered = from.unwrap_or(0.0);
                    }
                    self.recovery.new_song();
                    let key = self.current.as_ref().map(|s| s.entry.key);
                    match key.and_then(|k| self.queue.index_of(k)) {
                        Some(index) => drop(self.queue.go_to(index)),
                        // Tolto dalla coda quando la transizione era già cominciata.
                        None => return self.load(0),
                    }
                    self.queue_changed = true;
                    self.show_opened();
                } else if current != Some(deck) {
                    return;
                }
                self.start_listening();
                if self.playing {
                    self.status = Status::Playing;
                }
            }
            engine::Event::Buffering(buffering) => {
                if self.playing && matches!(self.status, Status::Playing | Status::Buffering) {
                    self.status = if buffering {
                        Status::Buffering
                    } else {
                        Status::Playing
                    };
                }
            }
            engine::Event::Ended(deck) if current == Some(deck) => self.on_end(),
            engine::Event::Failed {
                key,
                position_ms,
                error,
                read,
            } if current == Some(key) => {
                self.on_failure(position_ms, error, read);
            }
            _ => {}
        }
    }

    fn on_end(&mut self) {
        let last_chosen = self.at_last_chosen();
        let sleeping = self
            .sleep
            .as_ref()
            .is_some_and(|s| s.check(Instant::now(), None, last_chosen).stop_at_end);
        let following = self.following(false);
        if sleeping {
            self.cancel_sleep();
            self.finish_listening();
            self.playing = false;
            self.shared.play_sound(false);
        }
        match following {
            Some(index) => self.go_to(index),
            None if self.playing
                && (self.settings.autoplay
                    || matches!(self.more, Some(Continuation::Source(_)))) =>
            {
                self.skip_next();
            }
            None => {
                self.finish_listening();
                self.playing = false;
                self.shared.play_sound(false);
                self.shared.resume_ms.store(0, Relaxed);
                self.current = None;
                self.show_opened();
                self.status = Status::Paused;
            }
        }
    }

    fn on_failure(&mut self, position_ms: u64, error: String, read: bool) {
        let Some(slot) = &self.current else { return };
        let duration = slot.duration_ms();
        if duration > 0 && position_ms + END_TOLERANCE_MS >= duration {
            return self.on_end();
        }
        let Some(loaded) = &slot.loaded else { return };
        let failure = loaded.opened.failure();
        self.library
            .failed(&slot.entry.song, &loaded.opened, failure.as_ref());
        let profile = loaded.opened.profile().map(String::from);
        self.shared.resume_ms.store(position_ms, Relaxed);
        if read && matches!(failure, Some(Failure::Network(_))) {
            return self.wait_network(position_ms);
        }
        if self.recovery.may_retry(Instant::now()) {
            self.recovery.excluded.extend(profile);
            self.reopen();
        } else {
            self.fail(error);
        }
    }

    // ---- Prossimo brano ----

    fn drop_next(&mut self) {
        if self.next.take().is_some() {
            self.shared.engine.set_next(None);
        }
    }

    /// Prepara il prossimo, se è ora e se è ancora quello giusto.
    fn prepare(&mut self) {
        let following = self
            .following(false)
            .and_then(|i| self.queue.get(i))
            .cloned();
        if let Some(slot) = &self.next {
            if following.as_ref().is_some_and(|e| e.key == slot.entry.key) {
                return;
            }
            self.drop_next();
        }
        let (Some(entry), Some(slot)) = (following, &self.current) else {
            return;
        };
        let Some(loaded) = slot.loaded.as_ref().filter(|_| self.playing) else {
            return;
        };
        if self.next_failed == Some(entry.key) {
            return;
        }
        let position = self.shared.position_ms();
        let left = slot.duration_ms().saturating_sub(position);
        let settled = position >= slot.start_ms + SETTLED_MS && loaded.opened.is_complete();
        if settled || slot.duration_ms() > 0 && left < PREPARE_MS + self.transition_ms() {
            self.next = Some(self.open(entry, 0));
        }
    }

    fn transition_ms(&self) -> u64 {
        let t = &self.settings.transition;
        let seconds = match t.mode {
            Mode::Off => 0.0,
            Mode::Crossfade => t.crossfade,
            Mode::Dj => t.mix_length,
        };
        (seconds * 1000.0) as u64
    }

    /// Decide come passare al prossimo e lo dice al motore. Si può rifare quando arrivano le analisi.
    fn plan(&mut self) {
        if self.shared.speaker().is_some() {
            return;
        }
        let (Some(current), Some(next)) = (&self.current, &self.next) else {
            return;
        };
        let (Some(playing), Some(loaded)) = (&current.loaded, &next.loaded) else {
            return;
        };
        let complete = playing.opened.is_complete() && loaded.opened.is_complete();
        let (a, b) = (&current.entry, &next.entry);
        let album = self.settings.gapless_albums && same_album(&a.song, &b.song);
        let edit = self.edits.get(&(a.song.id.clone(), b.song.id.clone()));
        let same_pair = |s: &&Split| s.key.0 == a.song.id && s.key.1 == b.song.id;
        // Separare le parti prende tempo: il punto scelto non si anticipa mentre ci si lavora.
        let known = self.split.as_ref().filter(same_pair).map(|s| s.after);
        let floor = known.unwrap_or(0.0);
        let now = self.shared.position_ms() as f64 / 1000.0;
        let decide = |parts: bool, after: f64| {
            if album && edit.is_none() || a.key == b.key {
                return None;
            }
            let analysis = |e: &Entry| self.shared.analysis(&e.song.id);
            let mut settings = self.settings.transition.clone();
            // Il volume è già pareggiato.
            settings.loudness_match &= self.settings.loudness.is_none();
            settings.parts = parts;
            settings.entered = current.entered;
            settings.after = after;
            settings.voice = !self.silent.contains(&a.song.id);
            let shortest = current.duration_ms().min(next.duration_ms()) as f64 / 1000.0;
            let (from, to) = (analysis(a), analysis(b));
            let (from, to) = (from.as_deref(), to.as_deref());
            match edit {
                Some(edit) => kalulu_dj::plan_edited(from, to, &settings, edit),
                None => kalulu_dj::plan(from, to, &settings),
            }
            .map(|t| Transition {
                in_delay: t.in_delay * (shortest / 2.0 / t.length).min(1.0),
                length: t.length.min(shortest / 2.0),
                ..t
            })
            .filter(|t| t.length > 0.0)
            .map(|t| {
                // Il tocco del pilota si decide sul passaggio definitivo: il punto e il modo restano quelli.
                let touch = self.booth.autopilot.filter(|_| settings.effects).zip(from.zip(to));
                let accent = touch.and_then(|(energy, (a, b))| kalulu_dj::accents(&t, a, b, energy));
                Transition { accent, ..t }
            })
        };
        let soon = now + 2.0;
        let (mut transition, mut parts, mut wanted) =
            (decide(self.splitter.is_some() && complete, soon.max(floor)), None, None);
        let mut separation = Separation::Unused;
        // Il tempo per separare i due pezzi, con un po' di margine.
        let needed = |t: &Transition| now + 12.0 + 2.2 * t.length;
        let mut after = floor;
        if let Some(t) = &transition
            && t.parts
            && known.is_none()
            && t.out_start.is_some_and(|at| at < needed(t))
        {
            after = needed(t);
            transition = decide(true, after);
        }
        if let Some(t) = transition.clone().filter(|t| t.parts) {
            let ms = |s: f64| (s * 1000.0).round() as i64;
            let at = [
                ms(t.out_start.unwrap_or(0.0)),
                ms(t.in_offset),
                ms(t.length),
            ];
            let key = (a.song.id.clone(), b.song.id.clone(), at);
            let same = self.split.as_ref().filter(|s| s.key == key);
            if let Some(Ok(ready)) = same.and_then(|s| s.result.as_ref()) {
                parts = Some(ready.clone());
                separation = Separation::Ready;
            } else {
                let failed = same.and_then(|s| s.result.as_ref()).and_then(|r| r.as_ref().err());
                separation = failed.map_or(Separation::Working, |e| Separation::Failed(e.clone()));
                // Finché le parti non ci sono si suona il mix che ne fa a meno, ma non prima dell'altro.
                let hold = t.out_start.filter(|_| failed.is_none()).unwrap_or(0.0) - t.length / 2.0;
                transition = decide(false, soon.max(hold));
                // Se sta per cambiare il prossimo brano il lavoro sarebbe sprecato.
                if same.is_none() && !self.shared.dj.lock().unwrap().choosing {
                    wanted = Some((key, t, playing.opened.clone(), loaded.opened.clone()));
                }
            }
        }
        let deck = Deck {
            key: next.deck,
            track: loaded.track.clone(),
        };
        self.shared.set_transition(transition.clone());
        self.shared.set_dj(|d| d.separation = separation);
        self.shared.engine.set_next(Some(Next {
            deck,
            transition,
            parts: parts.clone(),
            now: false,
        }));
        self.booth.next_parts = parts;
        if let Some((key, plan, out, incoming)) = wanted {
            self.start_split(key, after, plan, out, incoming);
        }
    }

    /// Separa voce e base attorno alla transizione; quando è pronta si rifà il piano.
    fn start_split(
        &mut self,
        key: (String, String, [i64; 3]),
        after: f64,
        plan: Transition,
        out: Arc<Opened>,
        incoming: Arc<Opened>,
    ) {
        let Some(splitter) = self.splitter.clone() else {
            return;
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        // Il lavoro di prima, se c'era, si ferma.
        self.split = Some(Split {
            key: key.clone(),
            after,
            cancelled: cancelled.clone(),
            result: None,
        });
        // Un'ultima regolazione a mano ne chiede tante di fila: si aspetta un attimo che finiscano.
        let work = move || {
            std::thread::sleep(Duration::from_millis(400));
            let go = || !cancelled.load(Relaxed);
            if !go() {
                return Err("annullato".into());
            }
            let parts = split::prepare(&*splitter, [&out, &incoming], &plan, &go)?;
            let quarter = (plan.length * f64::from(RATE) / 4.0) as usize;
            let mute = plan.style == Style::Mashup && parts[0].sung(quarter, 3 * quarter) < 0.35;
            Ok((parts, mute))
        };
        self.background(work, move |c, result: Result<_, String>| {
            let Some(split) = c.split.as_mut().filter(|s| s.key == key) else {
                return;
            };
            if let Err(e) = &result {
                eprintln!("voce e base: {e}");
            }
            if result.as_ref().is_ok_and(|r| r.1) {
                c.silent.insert(key.0.clone());
            }
            split.result = Some(result.map(|r| r.0));
            c.plan();
            c.shared.emit(&Event::Dj);
        });
    }

    /// Ascolta i prossimi brani e fa passare avanti quello che va più d'accordo con questo.
    fn scout(&mut self) {
        /// Quanti posti si guardano e quanti brani nuovi si scaricano per farlo.
        const WINDOW: usize = 8;
        const NEW: usize = 4;
        let dj = &self.settings.transition;
        let free = dj.mode == Mode::Dj
            && dj.pick != Pick::Never
            && self.playing
            && self.room.is_none()
            && self.repeat != Repeat::One
            && self.shared.speaker().is_none();
        let (Some(slot), true) = (&self.current, free) else {
            return;
        };
        let key = slot.entry.key;
        if self.scouted == Some(key)
            || self.next.as_ref().is_none_or(|n| n.loaded.is_none())
            || self.shared.analysis(&slot.entry.song.id).is_none()
        {
            return;
        }
        self.scouted = Some(key);
        let upcoming = self.queue.upcoming();
        let edited = upcoming.first().is_some_and(|e| {
            self.edits.contains_key(&(slot.entry.song.id.clone(), e.song.id.clone()))
        });
        let album = self.settings.gapless_albums
            && upcoming.first().is_some_and(|e| same_album(&slot.entry.song, &e.song));
        let shuffled = self.queue.is_shuffled();
        let all = dj.pick == Pick::Always;
        let songs: Vec<Song> = upcoming
            .iter()
            .take(WINDOW)
            .take_while(|e| all || shuffled || e.suggested)
            .filter(|e| !e.song.unavailable)
            .map(|e| e.song.clone())
            .collect();
        if edited || album && !shuffled || songs.len() < 2 {
            return;
        }
        let mut missing: Vec<Song> =
            songs.into_iter().filter(|s| self.shared.analysis(&s.id).is_none()).collect();
        // Il prossimo si sta già scaricando per conto suo.
        missing.retain(|s| self.next.as_ref().is_none_or(|n| n.entry.song.id != s.id));
        missing.truncate(NEW);
        self.shared.set_dj(|d| d.choosing = true);
        let (library, shared, deck) = (self.library.clone(), self.shared.clone(), slot.deck);
        let work = move || {
            let until = Instant::now() + Duration::from_secs(75);
            let go = || shared.deck.load(Relaxed) == deck && Instant::now() < until;
            for song in missing {
                if !go() {
                    break;
                }
                let Ok(opened) = library.open(&song, &HashSet::new()) else {
                    continue;
                };
                if opened.is_live() {
                    continue;
                }
                while !opened.is_complete() && opened.failure().is_none() && go() {
                    std::thread::sleep(Duration::from_millis(200));
                }
                if !opened.is_complete() {
                    continue;
                }
                library.keep(&song, &opened);
                let samples = opened
                    .media()
                    .ok()
                    .and_then(|m| crate::decoder::decode_mono(m, ANALYSIS_RATE as u32, &go).ok());
                // Un ascolto interrotto a metà non vale come analisi.
                if let Some(samples) = samples.filter(|_| go()) {
                    let analysis = kalulu_dj::analyze(&samples);
                    library.keep_analysis(&song.id, &analysis);
                    shared.remember(&song.id, Arc::new(analysis));
                }
            }
        };
        self.background(work, move |c, ()| {
            c.shared.set_dj(|d| d.choosing = false);
            c.bring_best(key);
            c.plan();
        });
    }

    fn bring_best(&mut self, key: u64) {
        /// Per scavalcare chi viene prima bisogna andare d'accordo parecchio di più.
        const BETTER: f64 = 0.08;
        let dj = &self.settings.transition;
        let Some(slot) = self.current.as_ref().filter(|s| s.entry.key == key) else {
            return;
        };
        let Some(playing) = self.shared.analysis(&slot.entry.song.id) else {
            return;
        };
        let position = self.shared.position_ms() as f64 / 1000.0;
        let mix_at = self.shared.transition.lock().unwrap().as_ref().and_then(|t| t.out_start);
        if mix_at.unwrap_or(playing.duration) < position + 20.0 {
            return;
        }
        let (all, shuffled) = (dj.pick == Pick::Always, self.queue.is_shuffled());
        let scores: Vec<Option<f64>> = self
            .queue
            .upcoming()
            .iter()
            .take(8)
            .take_while(|e| all || shuffled || e.suggested)
            .map(|e| {
                let other = self.shared.analysis(&e.song.id)?;
                Some(kalulu_dj::affinity(&playing, &other, dj))
            })
            .collect();
        let best = (0..scores.len())
            .filter(|&i| scores[i].is_some())
            .max_by(|&x, &y| scores[x].partial_cmp(&scores[y]).unwrap().then(y.cmp(&x)));
        let Some(best) = best.filter(|&i| i > 0 && scores[i] > Some(scores[0].unwrap_or(0.4) + BETTER))
        else {
            return;
        };
        let first = self.queue.current_index().map_or(0, |i| i + 1);
        let id = self.queue.get(first + best).map(|e| e.song.id.clone());
        self.edit(|q| q.bring(first + best, first));
        self.shared.set_dj(|d| d.brought = id);
        self.prepare();
    }

    /// Mette in cache e analizza i brani finiti di scaricare.
    fn process_complete(&mut self) {
        let transition = &self.settings.transition;
        let analyze = transition.mode == Mode::Dj
            || transition.mode == Mode::Crossfade && transition.skip_silence;
        let mut ready = Vec::new();
        for slot in [&mut self.current, &mut self.next].into_iter().flatten() {
            let Some(loaded) = slot
                .loaded
                .as_mut()
                .filter(|l| !l.processed && l.opened.is_complete())
            else {
                continue;
            };
            loaded.processed = true;
            ready.push((slot.entry.song.clone(), loaded.opened.clone()));
        }
        // Con le analisi già pronte il passaggio era deciso prima di avere l'audio intero: adesso le parti si possono separare.
        if !ready.is_empty() && self.splitter.is_some() && self.settings.transition.mode == Mode::Dj {
            self.plan();
        }
        for (song, opened) in ready {
            let analyze = analyze && self.shared.analysis(&song.id).is_none();
            let library = self.library.clone();
            let id = song.id.clone();
            let work = move || {
                library.keep(&song, &opened);
                let media = opened.media().ok().filter(|_| analyze)?;
                let samples =
                    crate::decoder::decode_mono(media, ANALYSIS_RATE as u32, || true).ok()?;
                let analysis = kalulu_dj::analyze(&samples);
                library.keep_analysis(&song.id, &analysis);
                Some(analysis)
            };
            self.background(work, move |c, analysis: Option<Analysis>| {
                if let Some(analysis) = analysis {
                    c.shared.remember(&id, Arc::new(analysis));
                    c.shared.emit(&Event::Dj);
                    c.plan();
                }
            });
        }
    }

    // ---- Coda ----

    fn edit(&mut self, change: impl FnOnce(&mut Queue)) {
        let before = self.queue.current().map(|e| e.key);
        change(&mut self.queue);
        self.queue_changed = true;
        if self.queue.current().map(|e| e.key) != before && before.is_some() {
            self.load(0);
        }
    }

    /// Come `edit`, ma se non c'era niente in coda comincia a suonare.
    fn enqueue(&mut self, change: impl FnOnce(&mut Queue)) {
        let empty = self.queue.is_empty();
        self.edit(change);
        if empty && !self.queue.is_empty() {
            self.playing = true;
            self.load(0);
        }
    }

    /// Chiede altri brani se ne restano pochi.
    fn refill(&mut self) {
        if self.fetching || self.queue.is_empty() || self.queue.upcoming().len() >= LOW_QUEUE {
            return;
        }
        let library = self.library.clone();
        match self.more.clone() {
            Some(Continuation::List(token)) => {
                self.fetching = true;
                self.background(move || library.list_more(&token), Self::on_list);
            }
            Some(Continuation::Radio(_)) if self.repeat == Repeat::Off => self.fetch_radio(),
            // I consigli si chiedono quando il brano è avviato, non appena si apre la coda.
            None if self.settings.autoplay
                && self.repeat == Repeat::Off
                && self.queue.upcoming().is_empty()
                && self.shared.position_ms() >= SETTLED_MS =>
            {
                self.fetch_radio();
            }
            _ => {}
        }
    }

    fn on_list(&mut self, result: Result<More, OpenError>) {
        self.fetching = false;
        let Ok(more) = result else { return };
        self.more = more.next.map(Continuation::List);
        self.queue.append(more.songs, false);
        self.queue_changed = true;
    }

    /// Aggiunge consigli in fondo alla coda, evitando i brani già sentiti o già consigliati.
    fn fetch_radio(&mut self) {
        let Some(seed) = self
            .queue
            .entries()
            .last()
            .cloned()
            .filter(|_| !self.fetching && !matches!(self.more, Some(Continuation::Source(_))))
        else {
            return;
        };
        if self.fetch_failed == Some(seed.key) && self.status != Status::Loading {
            return;
        }
        self.fetching = true;
        let library = self.library.clone();
        let mut token = match &self.more {
            Some(Continuation::Radio(token)) => Some(token.clone()),
            _ => None,
        };
        let queued: HashSet<String> = self
            .queue
            .entries()
            .iter()
            .map(|e| e.song.id.clone())
            .collect();
        let recent: HashSet<String> = self.recommended.iter().cloned().collect();
        let key = seed.key;
        let work = move || {
            // Consigli già dati ma non in coda: meglio di niente.
            let mut spare = Vec::new();
            for _ in 0..10 {
                let page = match &token {
                    Some(token) => library.radio_more(token)?,
                    None => library.radio(&seed.song)?,
                };
                let mut seen = queued.clone();
                let songs = page
                    .songs
                    .into_iter()
                    .filter(|s| !s.unavailable && seen.insert(s.id.clone()));
                let (known, fresh): (Vec<_>, Vec<_>) = songs.partition(|s| recent.contains(&s.id));
                if !fresh.is_empty() {
                    return Ok(More {
                        songs: fresh,
                        next: page.next,
                    });
                }
                if spare.is_empty() {
                    spare = known;
                }
                token = page.next;
                if token.is_none() {
                    break;
                }
            }
            Ok(More {
                songs: spare,
                next: token,
            })
        };
        self.background(work, move |c, result| c.on_radio(key, result));
    }

    /// La coda è finita e si aspetta il prossimo brano, che non è ancora arrivato.
    fn is_waiting(&self) -> bool {
        self.status == Status::Loading
            && self.listening.is_none()
            && self.queue.upcoming().is_empty()
            && self.current.as_ref().is_none_or(|s| s.loaded.is_some())
    }

    fn on_radio(&mut self, seed: u64, result: Result<More, OpenError>) {
        self.fetching = false;
        // Intanto potrebbe essere partita un'altra coda.
        if self.queue.entries().last().is_none_or(|e| e.key != seed) {
            return;
        }
        let waiting = self.is_waiting();
        match result {
            Ok(more) if !more.songs.is_empty() => {
                self.recommended
                    .extend(more.songs.iter().map(|s| s.id.clone()));
                let excess = self.recommended.len().saturating_sub(500);
                self.recommended.drain(..excess);
                self.more = more.next.map(Continuation::Radio);
                self.queue.append(more.songs, true);
                self.queue_changed = true;
                if waiting {
                    self.skip_next();
                }
            }
            result => {
                self.fetch_failed = Some(seed);
                self.more = None;
                if waiting {
                    let message = result
                        .err()
                        .map_or_else(|| tr("There are no other songs").into(), |e| e.to_string());
                    self.stop_with(message);
                }
            }
        }
    }

    // ---- Cose periodiche ----

    fn tick(&mut self) {
        if self.retry_at.is_some_and(|at| at <= Instant::now()) {
            self.retry_at = None;
            self.reopen();
        }
        self.sleep_check();
        if self.status == Status::Playing {
            self.count_listening();
        }
        self.process_complete();
        self.prepare();
        self.scout();
        if self.playing {
            self.refill();
        }
    }

    fn count_listening(&mut self) {
        let position = self.shared.position_ms();
        let duration = self.current.as_ref().map_or(0, Slot::duration_ms);
        let Some(listening) = &mut self.listening else {
            return;
        };
        listening.duration_ms = duration;
        // Un salto non è ascolto.
        let step = position.saturating_sub(listening.last_ms);
        if step < 5000 {
            listening.heard_ms += step;
        }
        listening.last_ms = position;
        self.recovery.progress(position);
    }

    fn start_listening(&mut self) {
        let Some(slot) = self.current.as_ref().filter(|_| self.listening.is_none()) else {
            return;
        };
        let opened = slot.loaded.as_ref().map(|l| &l.opened);
        let tracking = opened.and_then(|o| o.tracking()).cloned();
        let profile = opened.and_then(|o| o.profile()).map(String::from);
        let itag = opened.map_or(0, |o| o.meta.itag);
        let song = slot.entry.song.clone();
        self.listening = Some(Listening {
            song: song.clone(),
            started: SystemTime::now(),
            heard_ms: 0,
            last_ms: self.shared.position_ms(),
            duration_ms: slot.duration_ms(),
            tracking: tracking.clone(),
        });
        self.shared.emit(&Event::Started {
            song,
            tracking,
            profile,
            itag: itag.max(0) as u32,
        });
    }

    fn finish_listening(&mut self) {
        let Some(l) = self.listening.take() else {
            return;
        };
        let (song, started, heard_ms, duration_ms, tracking) =
            (l.song, l.started, l.heard_ms, l.duration_ms, l.tracking);
        self.shared.emit(&Event::Listened {
            song,
            started,
            heard_ms,
            duration_ms,
            tracking,
        });
    }

    /// Dopo il brano attuale ci sono solo consigli.
    fn at_last_chosen(&self) -> bool {
        self.queue.upcoming().iter().all(|e| e.suggested)
            && !matches!(
                self.more,
                Some(Continuation::List(_) | Continuation::Source(_))
            )
    }

    fn sleep_check(&mut self) {
        let mut gain = 1.0;
        let mut left = None;
        if let Some(timer) = &self.sleep {
            let duration = self.current.as_ref().map_or(0, Slot::duration_ms);
            let song_left = (duration > 0)
                .then(|| Duration::from_millis(duration.saturating_sub(self.shared.position_ms())));
            let action = timer.check(Instant::now(), song_left, self.at_last_chosen());
            (gain, left) = (action.gain, action.remaining);
            self.shared.engine.stop_at_end(action.stop_at_end);
            if action.pause {
                self.set_playing(false);
                return self.cancel_sleep();
            }
        }
        *self.shared.sleep_left.lock().unwrap() = left;
        // L'apparecchio ha il suo volume.
        let away = self.shared.attached().is_some_and(|s| s.takes_sound());
        self.shared.engine.set_volume(if away { 1.0 } else { self.volume * gain });
        if let (Some((chosen, sent)), Some(speaker)) =
            (&mut self.speaker_volume, self.shared.attached())
            && *sent != *chosen * gain
        {
            *sent = *chosen * gain;
            speaker.set_volume(*sent);
        }
    }

    fn cancel_sleep(&mut self) {
        self.sleep = None;
        self.shared.engine.stop_at_end(false);
        self.sleep_check();
    }

    fn apply_chosen(&mut self) {
        let mut settings = self.chosen.clone();
        if let Some(room) = &self.room {
            (settings.speed, settings.pitch, settings.linked_pitch) = (room.speed, 1.0, false);
            settings.autoplay &= room.guest.is_none();
        }
        self.apply(settings);
    }

    fn apply(&mut self, settings: Settings) {
        let speed = |s: &Settings| (s.speed, s.pitch, s.linked_pitch);
        let new_speed = speed(&settings) != speed(&self.settings);
        let new_equalizer = settings.equalizer != self.settings.equalizer;
        self.settings = settings;
        let (engine, settings) = (&self.shared.engine, &self.settings);
        engine.skip_silence(settings.skip_silence, settings.skip_silence_instant);
        if new_speed {
            let pitch = if settings.linked_pitch {
                settings.speed
            } else {
                settings.pitch
            };
            engine.set_speed(settings.speed, pitch);
        }
        if new_equalizer {
            engine.set_equalizer(
                settings
                    .equalizer
                    .enabled
                    .then(|| settings.equalizer.current.clone()),
            );
        }
        for loaded in [&self.current, &self.next]
            .into_iter()
            .flatten()
            .filter_map(|s| s.loaded.as_ref())
        {
            loaded.track.set_gain(normalization(
                loaded.opened.meta.loudness_db,
                self.settings.loudness,
            ));
        }
        for loaded in [&mut self.current, &mut self.next]
            .into_iter()
            .flatten()
            .filter_map(|s| s.loaded.as_mut())
        {
            // Con il mix da DJ servono le analisi che prima non si facevano.
            loaded.processed = false;
        }
        self.plan();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::Meta;
    use crate::library::Body;
    use crate::output::Silent;
    use crate::track::tests::wav;

    /// Brani finti su disco: il codice dice quanti secondi durano ("a3" dura tre secondi).
    struct Shelf {
        dir: tempfile::TempDir,
        offline: AtomicBool,
        opened: Mutex<Vec<String>>,
    }

    impl Library for Shelf {
        fn open(&self, song: &Song, _: &HashSet<String>) -> Result<Opened, OpenError> {
            self.opened.lock().unwrap().push(song.id.clone());
            if self.offline.load(Relaxed) {
                return Err(OpenError::Network);
            }
            let seconds = song.id[1..]
                .parse()
                .map_err(|_| OpenError::Refused("bloccato".into()))?;
            let path = self.dir.path().join(&song.id);
            std::fs::write(&path, wav(seconds)).unwrap();
            let meta = Meta {
                duration_ms: u64::from(seconds) * 1000,
                ..Default::default()
            };
            Ok(Opened {
                meta,
                body: Body::File(path),
            })
        }

        fn analysis(&self, id: &str) -> Option<Analysis> {
            // "m60" e "o60" vanno d'accordo, "n60" no.
            let (bpm, key) = match &id[..1] {
                "m" => (120.0, 0),
                "o" => (121.0, 0),
                "n" => (95.0, 6),
                _ => return None,
            };
            let duration = id[1..].parse().ok()?;
            Some(Analysis { duration, last_sound: duration, bpm, key, beat_confidence: 0.9, mean_energy: 0.8, ..Default::default() })
        }

        fn radio(&self, _: &Song) -> Result<More, OpenError> {
            Ok(More {
                songs: songs("a2 r2 s2"),
                next: None,
            })
        }

        fn radio_more(&self, _: &str) -> Result<More, OpenError> {
            Ok(More::default())
        }

        fn list_more(&self, token: &str) -> Result<More, OpenError> {
            assert_eq!(token, "pagina2");
            Ok(More {
                songs: songs("x2 y2"),
                next: None,
            })
        }
    }

    fn songs(ids: &str) -> Vec<Song> {
        ids.split(' ')
            .map(|id| Song {
                id: id.into(),
                title: id.into(),
                ..Default::default()
            })
            .collect()
    }

    struct Scene {
        player: Player,
        shelf: Arc<Shelf>,
        events: Receiver<Event>,
    }

    fn scene(settings: Settings) -> Scene {
        let dir = tempfile::tempdir().unwrap();
        let shelf = Arc::new(Shelf {
            dir,
            offline: AtomicBool::new(false),
            opened: Mutex::default(),
        });
        let player = Player::new(shelf.clone(), Box::new(Silent::new(2.0, false)), settings);
        let events = player.subscribe();
        Scene {
            player,
            shelf,
            events,
        }
    }

    fn quiet() -> Settings {
        Settings {
            autoplay: false,
            ..Default::default()
        }
    }

    impl Scene {
        fn started(&self) -> String {
            loop {
                match self
                    .events
                    .recv_timeout(Duration::from_secs(20))
                    .expect("nessun brano")
                {
                    Event::Started { song, .. } => return song.id,
                    _ => continue,
                }
            }
        }

        fn wait(&self, what: &str, done: impl Fn(&State) -> bool) {
            let start = Instant::now();
            while !done(&self.player.state()) {
                assert!(
                    start.elapsed() < Duration::from_secs(20),
                    "{what}: {:?}",
                    self.player.state().status
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    #[test]
    fn suona_la_coda_e_racconta_l_ascolto() {
        let s = scene(quiet());
        s.player.play(songs("a2 b3 c2"), 1, None);
        assert_eq!([s.started(), s.started()], ["b3", "c2"]);
        s.wait("fine", |st| !st.playing);
        assert_eq!(s.player.state().status, Status::Paused);
        assert_eq!(*s.shelf.opened.lock().unwrap(), ["b3", "c2"]);
        s.player.previous();
        s.wait("indietro", |st| {
            st.song.as_ref().is_some_and(|x| x.id == "b3")
        });
    }

    #[test]
    fn chiudendo_si_ferma_e_la_coda_si_svuota() {
        // Anche con la radio accesa: non deve ripartire da sola.
        let s = scene(Settings::default());
        s.player.play(songs("a60 b60"), 0, None);
        assert_eq!(s.started(), "a60");
        s.player.close();
        s.wait("chiuso", |st| st.song.is_none() && !st.playing && st.queue.is_empty());
        std::thread::sleep(Duration::from_millis(300));
        assert!(s.player.state().song.is_none(), "chiuso, riparte da solo");
        assert!(s.player.session().queue.is_empty());
        s.player.play(songs("c60"), 0, None);
        assert_eq!(s.started(), "c60");
    }

    #[test]
    fn prende_la_coda_da_un_altro_dispositivo() {
        let s = scene(quiet());
        s.player.play(songs("a60 b60"), 0, None);
        assert_eq!(s.started(), "a60");
        let shown = |ids| songs(ids).into_iter().map(|x| (x, false)).collect();
        s.player.adopt(Adopted {
            songs: shown("c60 a60"),
            places: vec![0, 1],
            current: Some(1),
            playing: true,
            keep: true,
            ..Default::default()
        });
        assert_eq!(s.player.state().queue.current_index(), Some(1));
        assert_eq!(*s.shelf.opened.lock().unwrap(), ["a60"]);
        s.player.adopt(Adopted {
            songs: shown("c60 a60"),
            places: vec![0, 1],
            current: Some(0),
            position_ms: 30_000,
            playing: true,
            ..Default::default()
        });
        assert_eq!(s.started(), "c60");
        assert!(s.player.position().ms >= 30_000);
    }

    #[test]
    fn conta_quanto_si_ascolta() {
        let s = scene(quiet());
        s.player.play(songs("a60"), 0, None);
        assert_eq!(s.started(), "a60");
        s.player.seek(56_000);
        let heard = loop {
            if let Event::Listened {
                heard_ms,
                duration_ms: 60_000,
                ..
            } = s.events.recv_timeout(Duration::from_secs(20)).unwrap()
            {
                break heard_ms;
            }
        };
        assert!((1500..6000).contains(&heard), "{heard}");
    }

    #[test]
    fn la_console_fa_le_mosse_preparate_e_quelle_dal_vivo() {
        use kalulu_dj::{Cue, Knob, Move, When};
        let s = scene(quiet());
        // Il brano finto è a circa 120: un giro di due battiti per venti volte lo tiene fermo parecchio.
        let hold = Cue { when: When::At(1.5), action: Move::Loop { beats: 2.0, times: 20 } };
        s.player.set_cues("a9", Some(vec![hold]));
        s.player.play(songs("a9 b9"), 0, None);
        s.started();
        let wait = |what: &str, done: &dyn Fn() -> bool| {
            let start = Instant::now();
            while !done() {
                assert!(start.elapsed() < Duration::from_secs(15), "{what}: {:?}", s.player.booth());
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        wait("il giro", &|| s.player.booth().playhead.busy == Some("loop"));
        s.player.release_console();
        wait("il brano libero", &|| s.player.booth().playhead.busy.is_none());
        s.player.cue(Cue { when: When::Beat, action: Move::Turn { knob: Knob::Filter, to: 0.5, beats: 0.0 } });
        wait("il filtro", &|| s.player.booth().playhead.levels.get(Knob::Filter) > 0.4);
        s.player.play_index(1);
        assert_eq!(s.started(), "b9");
        wait("le manopole a posto", &|| s.player.booth().playhead.levels == kalulu_dj::Levels::default());
    }

    #[test]
    fn la_coda_si_riordina_senza_perdere_niente() {
        let s = scene(quiet());
        s.player.play(songs("a9 b9 c9 d9 e9"), 0, None);
        s.started();
        let key = |id: &str| s.player.state().queue.entries().iter().find(|e| e.song.id == id).unwrap().key;
        s.player.arrange(1, vec![key("d9"), 999, key("b9")]);
        s.player.settle();
        let ids: Vec<String> = s.player.state().queue.entries().iter().map(|e| e.song.id.clone()).collect();
        assert_eq!(ids, ["a9", "d9", "b9", "c9", "e9"]);
    }

    #[test]
    fn un_remix_si_suona_e_si_salva() {
        use kalulu_dj::{Clip, Score};
        let s = scene(quiet());
        let clip = |song: &str, at: f64| Clip { song: song.into(), at, beats: 8.0, ..Default::default() };
        let score = Score { name: "prova".into(), bpm: 120.0, songs: [("a".into(), "a9".into()), ("b".into(), "b9".into())].into(), clips: vec![clip("a", 0.0), clip("b", 8.0)], ..Default::default() };
        let shelf = songs("a9 b9").into_iter().map(|s| (s.id.clone(), s)).collect();
        let (frames, report) = s.player.render_remix(&score, shelf, &|_| true).unwrap();
        assert!(report.seconds >= 8.0 && frames.iter().any(|f| f[0].abs() > 0.05), "{report:?}");
        let parts = Score { clips: vec![Clip { parts: vec![kalulu_dj::Knob::Voice], ..clip("a", 0.0) }], ..score.clone() };
        let shelf: HashMap<String, Song> = songs("a9 b9").into_iter().map(|s| (s.id.clone(), s)).collect();
        assert!(s.player.render_remix(&parts, shelf.clone(), &|_| true).unwrap_err().to_string().contains("parts are off"));
        assert_eq!(s.player.render_remix(&score, shelf, &|_| false).unwrap_err(), kalulu_dj::ScoreError::Cancelled);
    }

    #[test]
    fn dissolvenza_tra_i_brani() {
        let transition = kalulu_dj::Settings {
            mode: Mode::Crossfade,
            crossfade: 2.0,
            ..Default::default()
        };
        let s = scene(Settings {
            transition,
            ..quiet()
        });
        s.player.play(songs("a8 b8"), 0, None);
        assert_eq!(s.started(), "a8");
        // Può essere già pronta: il brano dopo si apre subito.
        while s.player.next_transition().is_none() {
            s.events.recv_timeout(Duration::from_secs(20)).unwrap();
        }
        assert_eq!(s.player.next_transition().unwrap().length, 2.0);
        assert_eq!(s.started(), "b8");
        assert!(s.player.position().mix.is_some());
    }

    #[test]
    fn avanti_sfuma_solo_dopo_un_po() {
        let skipped = |after: f64, mode: Mode| {
            let transition = kalulu_dj::Settings { mode, ..Default::default() };
            let s = scene(Settings { transition, skip_fade_length: 2.0, skip_fade_after: after, ..quiet() });
            s.player.play(songs("a60 b60"), 0, None);
            assert_eq!(s.started(), "a60");
            if mode == Mode::Off {
                std::thread::sleep(Duration::from_secs(2));
            } else {
                while s.player.next_transition().is_none() {
                    s.events.recv_timeout(Duration::from_secs(20)).unwrap();
                }
            }
            std::thread::sleep(Duration::from_secs(1));
            s.player.next();
            assert_eq!(s.started(), "b60");
            let mixing = s.player.position().mix.is_some();
            s.wait("la coda non va avanti", |st| st.queue.current_index() == Some(1));
            mixing
        };
        assert!(skipped(0.5, Mode::Crossfade), "non sfuma");
        assert!(skipped(0.5, Mode::Dj), "col DJ non sfuma");
        assert!(!skipped(600.0, Mode::Crossfade), "sfuma anche se si è ascoltato poco");
        assert!(!skipped(0.5, Mode::Off), "sfuma anche senza passaggi");
    }

    #[test]
    fn col_dj_i_brani_si_analizzano() {
        let transition = kalulu_dj::Settings {
            mode: Mode::Dj,
            ..Default::default()
        };
        let s = scene(Settings {
            transition,
            ..quiet()
        });
        s.player.play(songs("a9 b9"), 0, None);
        while s.player.analysis("a9").is_none() {
            s.events.recv_timeout(Duration::from_secs(20)).unwrap();
        }
        assert!((s.player.analysis("a9").unwrap().duration - 9.0).abs() < 0.2);
        assert!(s.player.analysis("zz").is_none());
    }

    #[test]
    fn il_dj_fa_passare_avanti_il_brano_affine() {
        let next = |pick, wait: bool| {
            let transition = kalulu_dj::Settings { mode: Mode::Dj, pick, ..Default::default() };
            let s = scene(Settings { transition, ..quiet() });
            s.player.play(songs("m60 n60 o60"), 0, None);
            let first = |state: &State| state.queue.upcoming()[0].song.id.clone();
            if wait {
                s.wait("nessuno scambio", |state| state.queue.upcoming().len() == 2 && first(state) == "o60");
                assert_eq!(s.player.dj_status().brought.as_deref(), Some("o60"));
            } else {
                while s.player.next_transition().is_none() {
                    s.events.recv_timeout(Duration::from_secs(20)).unwrap();
                }
                std::thread::sleep(Duration::from_millis(500));
            }
            first(&s.player.state())
        };
        assert_eq!(next(Pick::Always, true), "o60");
        // Una coda scelta a mano resta com'è.
        assert_eq!(next(Pick::Loose, false), "n60");
    }

    #[test]
    fn ripete_il_brano_e_la_coda() {
        let s = scene(quiet());
        s.player.set_repeat(Repeat::One);
        s.player.play(songs("a2 b2"), 0, None);
        assert_eq!([s.started(), s.started()], ["a2", "a2"]);
        s.player.set_repeat(Repeat::All);
        assert_eq!([s.started(), s.started()], ["b2", "a2"]);
    }

    #[test]
    fn a_coda_finita_continua_con_i_consigli() {
        let s = scene(Settings::default());
        s.player.play(songs("a2"), 0, None);
        assert_eq!([s.started(), s.started()], ["a2", "r2"]);
        let state = s.player.state();
        assert_eq!(
            state.queue.entries().len(),
            3,
            "il brano di partenza non si ripete"
        );
        assert!(state.queue.entries()[1].suggested);
    }

    #[test]
    fn carica_la_pagina_dopo_della_playlist() {
        let s = scene(quiet());
        s.player
            .play(songs("a30"), 0, Some(Continuation::List("pagina2".into())));
        s.wait("pagina", |st| st.queue.entries().len() == 3);
    }

    #[test]
    fn aspetta_i_brani_di_una_fonte() {
        let placed = |id: &str, place| vec![(songs(id).remove(0), place)];
        let s = scene(quiet());
        let before = s.player.state().queue.clone();
        assert!(s.player.play_source(9, placed("b2", 1), false, before.clone()));
        assert_eq!(s.started(), "b2");
        assert!(s.player.feed(9, placed("a2", 0)));
        s.wait("attesa del prossimo", |s| s.status == Status::Loading);
        assert!(s.player.feed(9, placed("c2", 2)));
        assert_eq!(s.started(), "c2");
        s.player.end_source(9);
        s.wait("fine", |s| s.status == Status::Paused && s.source.is_none());
        assert!(!s.player.feed(9, placed("d2", 3)));
        let old = s.player.state().queue.clone();
        s.player.play(songs("x9"), 0, None);
        assert!(!s.player.play_source(10, placed("d2", 3), false, old));
    }

    #[test]
    fn un_brano_bloccato_si_salta_solo_se_richiesto() {
        let s = scene(Settings {
            skip_on_error: true,
            ..quiet()
        });
        s.player.play(songs("rotto b2"), 0, None);
        assert_eq!(s.started(), "b2");
        s.player.set_settings(quiet());
        s.player.play(songs("rotto b2"), 0, None);
        s.wait("errore", |st| {
            st.status == Status::Failed("bloccato".into())
        });
        assert!(!s.player.state().playing);
    }

    #[test]
    fn aspetta_la_rete_e_riprende() {
        let s = scene(quiet());
        s.shelf.offline.store(true, Relaxed);
        s.player.play(songs("a30"), 0, None);
        s.wait("senza rete", |st| st.status == Status::Reconnecting);
        s.shelf.offline.store(false, Relaxed);
        assert_eq!(s.started(), "a30");
    }

    #[test]
    fn ritrova_la_sessione_in_pausa() {
        let s = scene(quiet());
        s.player.play(songs("a30 b30"), 1, None);
        assert_eq!(s.started(), "b30");
        s.player.seek(12_000);
        s.player.pause();
        s.wait("pausa", |st| st.status == Status::Paused);
        std::thread::sleep(Duration::from_millis(100));
        let session = s.player.session();
        assert!(
            (12_000..13_000).contains(&session.position_ms),
            "{}",
            session.position_ms
        );
        let json = serde_json::to_string(&session).unwrap();
        let t = scene(quiet());
        t.player
            .restore_session(serde_json::from_str(&json).unwrap());
        t.wait("coda", |st| st.queue.entries().len() == 2);
        assert!(t.shelf.opened.lock().unwrap().is_empty());
        assert_eq!(t.player.position().ms, session.position_ms);
        t.player.resume();
        assert_eq!(t.started(), "b30");
        assert!(t.player.position().ms >= session.position_ms);
    }

    #[test]
    fn togliere_il_brano_attuale_fa_partire_il_successivo() {
        let s = scene(quiet());
        s.player.play(songs("a30 b30"), 0, None);
        assert_eq!(s.started(), "a30");
        let removal = s.player.remove(vec![0]).recv().unwrap();
        assert_eq!(s.started(), "b30");
        s.player.restore(removal);
        s.wait("annulla", |st| {
            st.queue.entries().len() == 2 && st.queue.current_index() == Some(1)
        });
    }

    #[test]
    fn si_ferma_a_fine_brano_col_timer() {
        let s = scene(quiet());
        s.player.play(songs("a3 b3"), 0, None);
        s.player.sleep(Until::EndOfSong, true);
        assert_eq!(s.started(), "a3");
        s.wait("spento", |st| !st.playing && st.sleep.is_none());
        assert_eq!(s.player.state().song.as_ref().unwrap().id, "b3");
    }

    #[test]
    fn da_ospite_comanda_la_stanza() {
        let s = scene(quiet());
        let (asked, requests) = channel();
        s.player.enter_room(Some(asked));
        s.player.play(songs("a9 b9"), 1, None);
        assert_eq!(requests.recv().unwrap().1, 1);
        assert!(s.player.state().queue.is_empty());
        assert!(
            s.player
                .room_load(songs("a9 b9 c9"), Some("Party".into()), Some(0))
        );
        s.wait("caricato", |s| s.status == Status::Paused);
        s.player.resume();
        s.player.next();
        s.player.room_upcoming(songs("c9 d9"));
        let state = s.player.state();
        assert_eq!(state.song.as_ref().unwrap().id, "a9");
        assert_eq!(state.queue.upcoming().len(), 2);
        assert!(!state.playing && state.locked && state.title.as_deref() == Some("Party"));
        s.player.room_playing(true);
        s.wait("suona", |s| s.status == Status::Playing);
        s.player.leave_room();
        s.player.next();
        s.wait("dopo", |s| {
            s.song.as_ref().is_some_and(|s| s.id == "c9") && s.choice == 1
        });
        assert!(!s.player.room_load(songs("a9"), None, Some(0)));
    }

    #[test]
    fn coda_chiesta_da_fuori() {
        let s = scene(quiet());
        let first = s.player.state().choice;
        let title = Some("Lista".to_string());
        let play = |ids, shuffle, expected| {
            s.player
                .play_if(songs(ids), shuffle, title.clone(), vec![expected])
        };
        let second = play("a9 b9 c9 d9", true, first).unwrap();
        let state = s.player.state();
        assert!(state.queue.is_shuffled() && state.queue.current_index() == Some(0));
        assert_eq!((state.queue.entries().len(), &state.title), (4, &title));
        // Chi ascolta sceglie altro: la richiesta partita prima non vale più.
        s.player.play(songs("e9"), 0, None);
        assert_eq!(play("f9", false, second), None);
        assert_eq!(s.player.state().queue.entries().len(), 1);
        assert!(play("f9 g9", false, second + 1).is_some());
        assert!(!s.player.state().queue.is_shuffled());
        s.player.pause();
        s.player.settle();
        assert!(!s.player.state().playing);
    }

    #[test]
    fn in_pausa_e_casuale() {
        let keep = Settings {
            keep_paused: true,
            keep_shuffle: true,
            ..quiet()
        };
        let s = scene(keep.clone());
        s.player.play(songs("a9 b9 c9"), 0, None);
        s.wait("suona", |s| s.status == Status::Playing);
        s.player.pause();
        s.player.toggle_shuffle();
        s.player.play(songs("d9 e9"), 0, None);
        s.wait("in pausa", |s| {
            s.status == Status::Paused && s.song.as_ref().is_some_and(|s| s.id == "d9")
        });
        assert!(s.player.state().queue.is_shuffled());
        s.player.set_settings(Settings {
            keep_paused: false,
            remember_order: false,
            ..keep
        });
        s.player.next();
        s.wait("riparte", |s| s.status == Status::Playing);
        s.player.restore_session(s.player.session());
        s.wait("riaperta", |s| s.status == Status::Paused);
        assert!(!s.player.state().queue.is_shuffled());
    }
}
