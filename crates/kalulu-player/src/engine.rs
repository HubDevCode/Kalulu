//! Il motore: prende i brani già aperti, li unisce e riempie l'uscita. Non sa niente di code o di rete.

use crate::decoder::{self, RATE};
use crate::equalizer::{Filters, Profile, Spectrum};
use crate::gain::limit;
use crate::output::{Output, Ring, Tap};
use crate::silence::Silence;
use crate::tempo::Stretch;
use crate::track::{Shelf, Track};
use kalulu_dj::{Console, Cue, Frame, Grid, Mixer, Parts, Playhead, Source, Stems, Style, Transition};
use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Istanti preparati alla volta.
const BLOCK: usize = 512;
/// Dopo tanto tempo in pausa si libera il dispositivo.
const IDLE: Duration = Duration::from_secs(5);

/// Un brano pronto. La chiave è quella del suo posto nella coda.
#[derive(Clone)]
pub struct Deck {
    pub key: u64,
    pub track: Arc<Track>,
}

pub struct Next {
    pub deck: Deck,
    /// `None` attacca il brano senza pause.
    pub transition: Option<Transition>,
    /// Parti separate dei due brani, se il piano le usa.
    pub parts: Option<[Arc<Parts>; 2]>,
    /// Appena è pronto, qualunque sia il punto del brano che esce: si è premuto avanti.
    pub now: bool,
}

enum Command {
    Play(Deck),
    Next(Option<Next>),
    /// Passa subito al brano preparato.
    Skip,
    Playing(bool),
    Seek(u64),
    Stop,
    StopAtEnd(bool),
    SkipSilence(bool, bool),
    Speed(f64, f64),
    Equalizer(Option<Profile>),
    /// Battiti, mosse preparate e parti separate di un posto.
    Score(u64, Score),
    Cue(Cue),
    Release,
    /// Il suono va da un'altra parte: il dispositivo di qui resta spento.
    Away(bool),
}

/// Quello che la console deve sapere di un brano prima che cominci.
#[derive(Clone, Default)]
pub struct Score {
    pub grid: Option<Grid>,
    pub cues: Vec<Cue>,
    pub stems: Option<Stems>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Da adesso si sente questo brano.
    Started(u64),
    /// Il brano è finito e non c'era niente dopo.
    Ended(u64),
    /// L'audio si è interrotto a questo punto, in millisecondi.
    Failed {
        key: u64,
        position_ms: u64,
        error: String,
        read: bool,
    },
    /// Manca l'audio: si aspetta la rete.
    Buffering(bool),
}

/// Quello che si sente in questo momento.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Heard {
    pub key: Option<u64>,
    pub position_ms: u64,
    /// Durante una transizione: brano che esce e punto da 0 a 1.
    pub mix: Option<(u64, f32)>,
}

#[derive(Clone, Copy)]
struct Mark {
    /// Istante dell'uscita da cui vale.
    at: u64,
    key: u64,
    position: u64,
    mix: Option<(u64, f32)>,
    speed: f64,
}

type Marks = Arc<Mutex<VecDeque<Mark>>>;

pub struct Engine {
    commands: Sender<Command>,
    ring: Arc<Ring>,
    marks: Marks,
    spectrum: Arc<Spectrum>,
    playhead: Arc<Mutex<Playhead>>,
}

impl Engine {
    pub fn start(output: Box<dyn Output>) -> (Self, Receiver<Event>) {
        let (commands, receiver) = channel();
        let (events, out) = channel();
        let marks = Marks::default();
        let ring = output.ring().clone();
        let spectrum = Arc::new(Spectrum::default());
        let playhead = Arc::<Mutex<Playhead>>::default();
        let worker = Worker {
            ring: ring.clone(),
            output,
            commands: receiver,
            events,
            marks: marks.clone(),
            source: Playing::Nothing,
            next: None,
            playing: false,
            buffering: false,
            starving: None,
            stop_at_end: false,
            silence: Silence::default(),
            loud: Vec::new(),
            stretch: None,
            filters: None,
            spectrum: spectrum.clone(),
            ready: Vec::new(),
            announced: None,
            finishing: None,
            paused_since: Some(Instant::now()),
            // L'iPhone toglie la parola alle altre app quando si accende l'uscita: solo se si suona davvero.
            active: !cfg!(target_os = "ios"),
            away: false,
            console: Console::new(RATE),
            scores: HashMap::new(),
            on_console: None,
            used: false,
            playhead: playhead.clone(),
        };
        std::thread::Builder::new()
            .name("kalulu-motore".into())
            .spawn(move || worker.run())
            .expect("impossibile creare un thread");
        (
            Self {
                commands,
                ring,
                marks,
                spectrum,
                playhead,
            },
            out,
        )
    }

    fn send(&self, command: Command) {
        self.commands.send(command).ok();
    }

    /// Suona subito questo brano al posto di quello attuale.
    pub fn play(&self, deck: Deck) {
        self.send(Command::Play(deck));
    }

    pub fn set_next(&self, next: Option<Next>) {
        self.send(Command::Next(next));
    }

    pub fn skip(&self) {
        self.send(Command::Skip);
    }

    pub fn set_playing(&self, playing: bool) {
        // Subito, senza aspettare il motore.
        self.ring.set_playing(playing);
        self.send(Command::Playing(playing));
    }

    pub fn seek(&self, ms: u64) {
        self.send(Command::Seek(ms));
    }

    pub fn stop(&self) {
        self.send(Command::Stop);
    }

    /// Ferma tutto alla fine del brano, senza passare al prossimo.
    pub fn stop_at_end(&self, stop: bool) {
        self.send(Command::StopAtEnd(stop));
    }

    /// Accorcia i silenzi dentro ai brani; con `instant` quelli lunghi si saltano del tutto.
    pub fn skip_silence(&self, skip: bool, instant: bool) {
        self.send(Command::SkipSilence(skip, instant));
    }

    pub fn set_speed(&self, speed: f64, pitch: f64) {
        self.send(Command::Speed(speed, pitch));
    }

    pub fn set_equalizer(&self, profile: Option<Profile>) {
        self.send(Command::Equalizer(profile));
    }

    /// Che cosa farà la console su un brano, da quando comincia.
    pub fn set_score(&self, key: u64, score: Score) {
        self.send(Command::Score(key, score));
    }

    /// Una mossa sul brano che suona, al suo prossimo battito.
    pub fn cue(&self, cue: Cue) {
        self.send(Command::Cue(cue));
    }

    /// Via tutte le mosse in corso.
    pub fn release(&self) {
        self.send(Command::Release);
    }

    /// Dove sono le manopole e che cosa sta facendo la console.
    pub fn playhead(&self) -> Playhead {
        self.playhead.lock().unwrap().clone()
    }

    pub fn spectrum(&self) -> &Arc<Spectrum> {
        &self.spectrum
    }

    pub fn effect(&self, sound: Arc<[Frame]>, sides: Frame) {
        self.ring.effect(sound, sides);
    }

    /// Da adesso il suono si prende dal rubinetto e qui si tace, finché non si chiama [`Engine::come_back`].
    pub fn send_away(&self) -> Tap {
        self.send(Command::Away(true));
        self.ring.open_tap()
    }

    pub fn come_back(&self) {
        self.ring.close_tap();
        self.send(Command::Away(false));
    }

    pub fn set_volume(&self, volume: f32) {
        self.ring.set_volume(volume);
    }

    pub fn heard(&self) -> Heard {
        heard(&self.ring, &self.marks)
    }

    pub fn underruns(&self) -> u64 {
        self.ring
            .underruns
            .load(std::sync::atomic::Ordering::Relaxed)
    }
}

fn heard(ring: &Ring, marks: &Marks) -> Heard {
    let now = ring.heard();
    let mut marks = marks.lock().unwrap();
    while marks.get(1).is_some_and(|m| m.at <= now) {
        marks.pop_front();
    }
    marks.front().map_or_else(Heard::default, |m| Heard {
        key: Some(m.key),
        position_ms: (m.position
            + (now.saturating_sub(m.at).min(RATE as u64) as f64 * m.speed) as u64)
            * 1000
            / u64::from(RATE),
        mix: m.mix,
    })
}

enum Playing {
    Nothing,
    One(Deck),
    Mix(Box<Mix>),
}

struct Mix {
    mixer: Mixer<Shelf, Shelf>,
    out: Deck,
    incoming: Deck,
    plan: Transition,
    parts: Option<[Arc<Parts>; 2]>,
    /// Istanti scritti dal mixer e punti in cui comincia, finisce e si assesta.
    done: usize,
    start: usize,
    end: usize,
    settled: usize,
}

struct Worker {
    ring: Arc<Ring>,
    output: Box<dyn Output>,
    commands: Receiver<Command>,
    events: Sender<Event>,
    marks: Marks,
    source: Playing,
    next: Option<Next>,
    playing: bool,
    buffering: bool,
    starving: Option<Instant>,
    stop_at_end: bool,
    silence: Silence,
    /// Quello che resta di un pezzo tolti i silenzi.
    loud: Vec<Frame>,
    stretch: Option<Stretch>,
    filters: Option<Filters>,
    spectrum: Arc<Spectrum>,
    /// Audio finito che non entrava ancora nell'anello.
    ready: Vec<Frame>,
    announced: Option<u64>,
    /// Brano finito di scrivere ma non ancora di suonare.
    finishing: Option<Event>,
    paused_since: Option<Instant>,
    active: bool,
    away: bool,
    console: Console,
    /// Le mosse dei prossimi brani, per posto.
    scores: HashMap<u64, Score>,
    /// Il posto su cui sta lavorando la console.
    on_console: Option<u64>,
    /// Finché nessuno la usa la console non costa niente.
    used: bool,
    playhead: Arc<Mutex<Playhead>>,
}

impl Worker {
    fn run(mut self) {
        loop {
            let wait = if self.playing && !matches!(self.source, Playing::Nothing)
                || self.finishing.is_some()
            {
                // Metà dell'anello: si sveglia una ventina di volte al secondo, o più spesso se manca l'audio.
                Duration::from_millis(if self.buffering || self.starving.is_some() {
                    10
                } else {
                    40
                })
            } else if self.active {
                IDLE
            } else {
                Duration::from_secs(3600)
            };
            match self.commands.recv_timeout(wait) {
                Ok(command) => {
                    self.handle(command);
                    while let Ok(command) = self.commands.try_recv() {
                        self.handle(command);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if self.playing {
                self.fill();
            }
            self.announce();
            if self.active && self.paused_since.is_some_and(|t| t.elapsed() >= IDLE) {
                self.set_active(false);
            }
        }
    }

    /// Mette il prossimo brano al punto da cui deve entrare, se non sta già suonando.
    fn accept(&mut self, next: Option<Next>) {
        let busy = match &self.source {
            Playing::One(deck) => Some(deck.key),
            Playing::Mix(mix) => Some(mix.incoming.key),
            Playing::Nothing => None,
        };
        if let Some(next) = &next {
            if busy == Some(next.deck.key) {
                return;
            }
            // Un piano rifatto nel frattempo non annulla il salto già chiesto.
            if !next.now && self.next.as_ref().is_some_and(|n| n.now && n.deck.key == next.deck.key) {
                return;
            }
            let start = next.transition.as_ref().map_or(0.0, |t| t.in_offset);
            next.deck.track.seek((start * 1000.0).round() as u64);
        }
        self.next = next;
    }

    fn set_active(&mut self, active: bool) {
        if self.active != active {
            self.active = active;
            self.output.set_active(active && !self.away);
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Play(deck) => {
                self.cut();
                self.next = None;
                self.source = Playing::One(deck);
            }
            Command::Next(next) => self.accept(next),
            Command::Skip => {
                if let Some(next) = self.next.take() {
                    self.cut();
                    if next.transition.is_some_and(|t| t.in_offset > 0.0) {
                        next.deck.track.seek(0);
                    }
                    self.source = Playing::One(next.deck);
                }
            }
            Command::Away(away) => {
                if self.away != away {
                    self.away = away;
                    self.output.set_active(self.active && !away);
                }
            }
            Command::Playing(playing) => {
                self.playing = playing;
                self.ring.set_playing(playing);
                self.paused_since = (!playing).then(Instant::now);
                if playing {
                    self.set_active(true);
                }
            }
            Command::Seek(ms) => {
                self.cut();
                if let Some(next) = &mut self.next {
                    next.now = false;
                }
                let deck = match std::mem::replace(&mut self.source, Playing::Nothing) {
                    Playing::One(deck) => Some(deck),
                    Playing::Mix(mix) if mix.done > mix.start => Some(mix.incoming),
                    // La transizione non è ancora partita: si rimette da parte.
                    Playing::Mix(mix) => {
                        self.accept(Some(Next {
                            deck: mix.incoming,
                            transition: Some(mix.plan),
                            parts: mix.parts,
                            now: false,
                        }));
                        Some(mix.out)
                    }
                    Playing::Nothing => None,
                };
                if let Some(deck) = deck {
                    deck.track.seek(ms);
                    if self.on_console == Some(deck.key) {
                        self.console.moved(deck.track.position());
                    }
                    self.mark(&deck, None);
                    self.source = Playing::One(deck);
                }
            }
            Command::Stop => {
                self.cut();
                self.next = None;
                self.source = Playing::Nothing;
                self.marks.lock().unwrap().clear();
                self.announced = None;
            }
            Command::StopAtEnd(stop) => self.stop_at_end = stop,
            Command::SkipSilence(skip, instant) => {
                (self.silence.enabled, self.silence.instant) = (skip, instant);
            }
            Command::Speed(speed, pitch) => {
                if let Some(old) = &mut self.stretch {
                    old.finish(&mut self.ready);
                }
                self.stretch = Stretch::new(speed, pitch);
            }
            Command::Score(key, score) => {
                self.used |= !score.cues.is_empty() || score.stems.is_some();
                if self.on_console == Some(key) {
                    let at = match &self.source {
                        Playing::One(deck) => deck.track.position(),
                        _ => 0,
                    };
                    self.console.set_grid(score.grid);
                    self.console.set_stems(score.stems.clone());
                    // Le mosse in corso restano: cambiano solo quelle ancora da fare.
                    if self.scores.get(&key).is_none_or(|old| old.cues != score.cues) {
                        self.console.plan(score.cues.clone(), at);
                    }
                }
                self.scores.insert(key, score);
                // Restano gli ultimi: i posti hanno numeri che crescono.
                while self.scores.len() > 4 {
                    let oldest = *self.scores.keys().min().expect("non è vuoto");
                    self.scores.remove(&oldest);
                }
            }
            Command::Cue(cue) => {
                self.used = true;
                if let Playing::One(deck) = &self.source {
                    let deck = deck.clone();
                    self.seat(&deck);
                    self.console.add(&cue, deck.track.position());
                }
            }
            Command::Release => {
                self.console.release();
                self.show_playhead();
            }
            Command::Equalizer(profile) => {
                let mut new = profile.as_ref().and_then(Filters::new);
                if let (Some(new), Some(old)) = (&mut new, self.filters.take()) {
                    new.follow(old);
                }
                self.filters = new;
            }
        }
    }

    /// Butta l'audio già pronto.
    fn cut(&mut self) {
        self.ring.flush();
        self.ready.clear();
        self.silence.reset();
        if let Some(old) = &self.stretch {
            self.stretch = Stretch::new(old.speed(), old.pitch());
        }
        self.finishing = None;
        self.starving = None;
        self.set_buffering(false);
    }

    fn set_buffering(&mut self, buffering: bool) {
        if self.buffering != buffering {
            self.buffering = buffering;
            self.events.send(Event::Buffering(buffering)).ok();
        }
    }

    fn mark(&self, deck: &Deck, mix: Option<(u64, f32)>) {
        let mark = Mark {
            at: self.ring.written(),
            key: deck.key,
            position: deck.track.position().saturating_sub(
                self.stretch.as_ref().map_or(0, Stretch::pending) + self.silence.pending(),
            ),
            mix,
            speed: self.stretch.as_ref().map_or(1.0, Stretch::speed),
        };
        let mut marks = self.marks.lock().unwrap();
        // Dopo un taglio i segni vecchi non valgono più.
        if self.ring.is_drained() {
            marks.clear();
        }
        marks.push_back(mark);
    }

    /// Dice quando un brano comincia o finisce davvero, cioè quando lo si sente.
    fn announce(&mut self) {
        if let Some(key) = heard(&self.ring, &self.marks)
            .key
            .filter(|k| Some(*k) != self.announced)
        {
            self.announced = Some(key);
            self.events.send(Event::Started(key)).ok();
        }
        if self.finishing.is_some() && self.ready.is_empty() && self.ring.is_drained() {
            self.events
                .send(self.finishing.take().expect("appena controllato"))
                .ok();
        }
    }

    fn fill(&mut self) {
        let mut block = [[0.0; 2]; BLOCK];
        while self.ring.space() >= BLOCK {
            if !self.ready.is_empty() {
                let n = self.ready.len().min(self.ring.space());
                self.ring.write(&self.ready[..n]);
                self.ready.drain(..n);
                continue;
            }
            match self.render(&mut block) {
                Some(0) => continue,
                Some(n) if self.silence.enabled || self.silence.pending() > 0 => {
                    self.pass(&block[..n]);
                }
                Some(n) => self.finish_block(&mut block[..n]),
                None => {
                    if matches!(self.source, Playing::Nothing) && self.silence.pending() > 0 {
                        self.pass(&[]);
                        continue;
                    }
                    if let (Playing::Nothing, Some(stretch)) = (&self.source, &mut self.stretch)
                        && stretch.pending() > 0
                    {
                        let (speed, pitch) = (stretch.speed(), stretch.pitch());
                        stretch.finish(&mut self.ready);
                        self.stretch = Stretch::new(speed, pitch);
                        continue;
                    }
                    // Prima di dire che manca l'audio si finisce quello pronto.
                    let starving = !matches!(self.source, Playing::Nothing) && self.ring.is_drained();
                    // Pochi istanti di attesa, come dopo un salto, non meritano un avviso.
                    let since = starving.then(|| *self.starving.get_or_insert_with(Instant::now));
                    self.starving = since;
                    self.set_buffering(
                        since.is_some_and(|t| t.elapsed() > Duration::from_millis(300)),
                    );
                    return;
                }
            }
        }
        self.starving = None;
        self.set_buffering(false);
    }

    /// Equalizzatore, velocità e tonalità; poi va all'uscita.
    fn finish_block(&mut self, block: &mut [Frame]) {
        if let Some(filters) = &mut self.filters {
            filters.process(block);
        }
        self.spectrum.hear(block, self.ring.waiting() + self.ready.len());
        match &mut self.stretch {
            Some(stretch) => stretch.push(block, &mut self.ready),
            // Un silenzio tenuto da parte può non entrare tutto insieme.
            None if block.len() > self.ring.space() => self.ready.extend_from_slice(block),
            None => self.ring.write(block),
        }
    }

    /// Toglie i silenzi e manda avanti il resto.
    fn pass(&mut self, block: &[Frame]) {
        let mut loud = std::mem::take(&mut self.loud);
        loud.clear();
        if let Playing::One(deck) = &self.source {
            self.silence.push(block, &mut loud);
            let track = &deck.track;
            let position = track.position() * 1000 / u64::from(RATE);
            if let Some(ms) = self.silence.jump(position, track.duration_ms()) {
                track.seek(ms);
                self.silence.reset();
            }
        } else {
            self.silence.finish(&mut loud);
            loud.extend(block);
        }
        self.finish_block(&mut loud);
        self.loud = loud;
    }

    /// Prepara un pezzo. `None` se non c'è niente di pronto, `Some(0)` se è cambiato brano.
    fn render(&mut self, block: &mut [Frame]) -> Option<usize> {
        self.start_mix();
        match &mut self.source {
            Playing::Nothing => None,
            Playing::One(deck) => {
                if !deck.track.ready(block.len()) {
                    return None;
                }
                let deck = deck.clone();
                if self.used {
                    return Some(self.perform(&deck, block));
                }
                self.mark(&deck, None);
                let n = (&*deck.track).read(block);
                if n < block.len() {
                    self.advance(&deck);
                }
                if deck.track.gain() > 1.0 {
                    block[..n].iter_mut().for_each(|f| *f = limit(*f));
                }
                Some(n)
            }
            Playing::Mix(mix) => {
                // Il brano che entra può scorrere più veloce del normale.
                let wanted = block.len() * 5 / 4 + 8;
                if !mix.incoming.track.ready(wanted)
                    || (mix.done < mix.end && !mix.out.track.ready(block.len()))
                {
                    return None;
                }
                let mixing = mix.done >= mix.start;
                let progress = (mix.done.saturating_sub(mix.start)) as f32
                    / (mix.end - mix.start).max(1) as f32;
                let progress = (mixing && progress < 1.0).then_some((mix.out.key, progress));
                let deck = if mixing {
                    mix.incoming.clone()
                } else {
                    mix.out.clone()
                };
                let n = mix.mixer.read(block);
                mix.done += n;
                if self.used {
                    // Nel passaggio comanda il mixer: la console rimette tutto a posto.
                    self.console.leave(&mut block[..n]);
                }
                let (settled, shifted) = (mix.done >= mix.settled, mix.plan.in_rate != 1.0);
                block[..n].iter_mut().for_each(|f| *f = limit(*f));
                self.mark(&deck, progress);
                if n < block.len() {
                    self.advance(&deck);
                } else if settled {
                    // Il mixer tiene da parte gli ultimi istanti letti per cambiare velocità.
                    if shifted {
                        deck.track.unread();
                    }
                    self.source = Playing::One(deck);
                }
                Some(n)
            }
        }
    }

    /// Mette sulla console il brano che suona, se non c'è già.
    fn seat(&mut self, deck: &Deck) {
        if self.on_console != Some(deck.key) {
            self.on_console = Some(deck.key);
            let score = self.scores.get(&deck.key).cloned().unwrap_or_default();
            self.console.load(score.grid, score.cues, score.stems, deck.track.gain(), deck.track.position());
        }
    }

    /// Come leggere il brano, ma passando dalle mani del DJ: ogni mossa comincia sull'istante preciso.
    fn perform(&mut self, deck: &Deck, block: &mut [Frame]) -> usize {
        self.seat(deck);
        if let Some(n) = self.console.hold(block) {
            // Il brano è fermo sul giro che si ripete.
            self.mark(deck, None);
            self.show_playhead();
            return n;
        }
        let at = deck.track.position();
        let most = self.console.until_end(self.console.until_next(at, block.len()));
        self.mark(deck, None);
        let n = (&*deck.track).read(&mut block[..most]);
        self.console.process(at, &mut block[..n]);
        block[..n].iter_mut().for_each(|f| *f = limit(*f));
        if let Some(to) = self.console.take_jump() {
            deck.track.seek(to * 1000 / u64::from(RATE));
            self.console.jumped();
        } else if n < most {
            self.advance(deck);
        }
        self.show_playhead();
        n
    }

    fn show_playhead(&self) {
        if let Ok(mut playhead) = self.playhead.try_lock() {
            *playhead = self.console.now();
        }
    }

    /// Comincia la transizione quando il punto di mix è abbastanza vicino.
    fn start_mix(&mut self) {
        let Playing::One(out) = &self.source else {
            return;
        };
        let Some(Next {
            deck,
            transition: Some(plan),
            parts,
            now,
        }) = &self.next
        else {
            return;
        };
        if self.stop_at_end && !now {
            return;
        }
        let frames = |secs: f64| (secs * f64::from(RATE)) as u64;
        let position = out.track.position();
        let known = out.track.duration_ms().map(|ms| ms * u64::from(RATE) / 1000);
        let Some(total) = known.or(now.then(|| position + frames(plan.length))) else {
            return;
        };
        let left = total.saturating_sub(position);
        let mix_at = if *now {
            position
        } else {
            plan.out_start.map_or_else(|| total.saturating_sub(frames(plan.length)), frames)
        };
        if mix_at > position + 4 * BLOCK as u64 {
            return;
        }
        // I primi istanti li legge già la costruzione del mixer.
        if !deck.track.ready(4 * BLOCK) || out.track.finished() {
            return;
        }
        let (mut plan, parts) = (plan.clone(), parts.clone().filter(|_| plan.parts));
        let late = position.saturating_sub(mix_at);
        // Si è saltati oltre un passaggio a metà brano: quello nuovo sta per arrivare.
        if late > frames(1.0) && left > frames(plan.length.max(30.0)) {
            return;
        }
        if late > frames(1.0) {
            // Si è saltati oltre il punto di mix: una dissolvenza con il tempo che resta.
            let length = (left as f64 / f64::from(RATE)).min(plan.length);
            if length < 1.0 {
                return;
            }
            plan = Transition {
                style: Style::Fade,
                length,
                in_rate: 1.0,
                curves: None,
                in_delay: 0.0,
                parts: false,
                accent: None,
                ..plan
            };
        }
        let until = mix_at.saturating_sub(position) as usize;
        let (deck, out) = (deck.clone(), out.clone());
        self.next = None;
        let start = until;
        let end = start + frames(plan.length + plan.tail()) as usize;
        self.source = Playing::Mix(Box::new(Mix {
            start,
            end,
            settled: end + frames(plan.ramp) as usize + BLOCK,
            done: 0,
            mixer: Mixer::with_parts(
                plan.clone(),
                (
                    Shelf(out.track.clone()),
                    parts.as_ref().map(|p| (p[0].clone(), out.track.gain())),
                ),
                (
                    Shelf(deck.track.clone()),
                    parts.as_ref().map(|p| (p[1].clone(), deck.track.gain())),
                ),
                RATE,
                until,
                late as usize,
            ),
            parts,
            plan,
            out,
            incoming: deck,
        }));
    }

    /// Il brano è finito: attacca il prossimo senza pause, o si ferma.
    fn advance(&mut self, done: &Deck) {
        let position_ms = done.track.position() * 1000 / u64::from(RATE);
        if let Some(error) = done.track.error() {
            let read = matches!(error, decoder::Error::Read(_));
            self.source = Playing::Nothing;
            self.finishing = Some(Event::Failed {
                key: done.key,
                position_ms,
                error: error.to_string(),
                read,
            });
            return;
        }
        match self.next.take().filter(|_| !self.stop_at_end) {
            Some(next) => self.source = Playing::One(next.deck),
            None => {
                self.source = Playing::Nothing;
                self.finishing = Some(Event::Ended(done.key));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::Silent;
    use crate::track::tests::{second_of, track, wav};
    use std::io::Cursor;

    fn deck(key: u64, seconds: u32) -> Deck {
        Deck {
            key,
            track: Arc::new(track(seconds, 0)),
        }
    }

    struct Scene {
        engine: Engine,
        events: Receiver<Event>,
        recording: Arc<Mutex<Vec<Frame>>>,
    }

    fn scene(speed: f64) -> Scene {
        let silent = Silent::new(speed, true);
        let recording = silent.recording();
        let (engine, events) = Engine::start(Box::new(silent));
        engine.set_playing(true);
        Scene {
            engine,
            events,
            recording,
        }
    }

    impl Scene {
        fn event(&self) -> Event {
            loop {
                match self
                    .events
                    .recv_timeout(Duration::from_secs(10))
                    .expect("nessun evento")
                {
                    Event::Buffering(_) => {}
                    event => return event,
                }
            }
        }

        /// L'audio suonato, senza i silenzi all'inizio e alla fine.
        fn sound(&self) -> Vec<Frame> {
            let all = self.recording.lock().unwrap();
            let loud = |f: &Frame| f[0].abs() > 1e-4;
            let (a, b) = (
                all.iter().position(loud).unwrap(),
                all.iter().rposition(loud).unwrap(),
            );
            all[a..=b].to_vec()
        }
    }

    #[test]
    fn attacca_i_brani_senza_pause() {
        let s = scene(2.0);
        s.engine.play(deck(1, 2));
        s.engine.set_next(Some(Next {
            deck: deck(2, 1),
            transition: None,
            parts: None,
            now: false,
        }));
        assert_eq!(
            [s.event(), s.event(), s.event()],
            [Event::Started(1), Event::Started(2), Event::Ended(2)]
        );
        let sound = s.sound();
        assert!(
            (sound.len() as i64 - 3 * 48_000).abs() < 600,
            "{}",
            sound.len()
        );
        // Dopo i 10 ms di apertura non c'è mai silenzio.
        assert!(
            sound[600..3 * 48_000 - 600].iter().all(|f| f[0] > 0.02),
            "buco tra i brani"
        );
        // Il vuoto dopo la fine può non essere ancora stato contato.
        assert!(s.engine.underruns() <= 1, "solo la fine");
    }

    #[test]
    fn dissolve_e_annuncia_al_punto_giusto() {
        let s = scene(2.0);
        let plan = kalulu_dj::plan(
            None,
            None,
            &kalulu_dj::Settings {
                mode: kalulu_dj::Mode::Crossfade,
                crossfade: 2.0,
                ..Default::default()
            },
        );
        s.engine.play(deck(1, 6));
        s.engine.set_next(Some(Next {
            deck: deck(2, 8),
            transition: plan,
            parts: None,
            now: false,
        }));
        assert_eq!(s.event(), Event::Started(1));
        assert_eq!(s.event(), Event::Started(2));
        let heard = s.engine.heard();
        assert!(
            heard.position_ms < 600 && heard.mix.is_some_and(|(k, p)| k == 1 && p < 0.4),
            "{heard:?}"
        );
        assert_eq!(s.event(), Event::Ended(2));
        let n = s.sound().len() as i64;
        assert!(
            (n - 12 * 48_000).abs() < 1000,
            "{n}, buchi {}",
            s.engine.underruns()
        );
    }

    #[test]
    fn suona_piu_in_fretta() {
        let s = scene(2.0);
        s.engine.set_speed(2.0, 1.0);
        s.engine.play(deck(1, 4));
        assert_eq!(s.event(), Event::Started(1));
        let began = Instant::now();
        assert_eq!(s.event(), Event::Ended(1));
        assert!(began.elapsed() < Duration::from_millis(1600));
        let seconds = s.sound().len() as f64 / f64::from(RATE);
        assert!((seconds - 2.0).abs() < 0.2, "{seconds}");
        let heard = s.engine.heard().position_ms;
        assert!((3700..4300).contains(&heard), "{heard}");
    }

    #[test]
    fn salta_e_mette_in_pausa() {
        let s = scene(1.0);
        s.engine.play(deck(1, 30));
        assert_eq!(s.event(), Event::Started(1));
        s.engine.seek(20_000);
        std::thread::sleep(Duration::from_millis(300));
        let heard = s.engine.heard();
        assert!((20_100..20_400).contains(&heard.position_ms), "{heard:?}");
        assert_eq!(second_of(*s.recording.lock().unwrap().last().unwrap()), 20);
        s.engine.set_playing(false);
        std::thread::sleep(Duration::from_millis(100));
        let paused = s.engine.heard();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(s.engine.heard(), paused);
        // Lo sfumare della pausa può lasciare un residuo che non si sente.
        let last = *s.recording.lock().unwrap().last().unwrap();
        assert!(last.iter().all(|x| x.abs() < 1e-6), "{last:?}");
        s.engine.set_playing(true);
        std::thread::sleep(Duration::from_millis(200));
        assert!(s.engine.heard().position_ms > paused.position_ms + 100);
    }

    #[test]
    fn passa_al_prossimo_a_comando_e_si_ferma_a_fine_brano() {
        let s = scene(2.0);
        s.engine.play(deck(1, 30));
        s.engine.set_next(Some(Next {
            deck: deck(2, 2),
            transition: None,
            parts: None,
            now: false,
        }));
        assert_eq!(s.event(), Event::Started(1));
        s.engine.skip();
        assert_eq!(s.event(), Event::Started(2));
        s.engine.set_next(Some(Next {
            deck: deck(3, 2),
            transition: None,
            parts: None,
            now: false,
        }));
        s.engine.stop_at_end(true);
        assert_eq!(s.event(), Event::Ended(2));
    }

    #[test]
    fn avanti_sfuma_da_qualunque_punto() {
        let s = scene(1.0);
        s.engine.play(deck(1, 30));
        assert_eq!(s.event(), Event::Started(1));
        s.engine.seek(12_000);
        std::thread::sleep(Duration::from_millis(200));
        let settings = kalulu_dj::Settings { mode: kalulu_dj::Mode::Crossfade, crossfade: 1.0, ..Default::default() };
        let transition = kalulu_dj::plan(None, None, &settings);
        // Vale anche se ci si doveva fermare a fine brano, e un piano rifatto subito dopo non lo annulla.
        s.engine.stop_at_end(true);
        let two = deck(2, 10);
        s.engine.set_next(Some(Next { deck: two.clone(), transition: transition.clone(), parts: None, now: true }));
        s.engine.set_next(Some(Next { deck: two, transition, parts: None, now: false }));
        assert_eq!(s.event(), Event::Started(2));
        let heard = s.engine.heard();
        assert!(heard.position_ms < 500 && heard.mix.is_some_and(|m| m.0 == 1), "{heard:?}");
        std::thread::sleep(Duration::from_millis(1300));
        let heard = s.engine.heard();
        assert!((900..2200).contains(&heard.position_ms) && heard.mix.is_none(), "{heard:?}");
    }

    #[test]
    fn un_brano_interrotto_dice_dove() {
        struct Cut(Cursor<Vec<u8>>);
        impl std::io::Read for Cut {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                let end = 2 * 48_000 * 4 + 44;
                if self.0.position() >= end {
                    Err(std::io::Error::other("rete caduta"))
                } else {
                    self.0.read(buf)
                }
            }
        }
        impl std::io::Seek for Cut {
            fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
                self.0.seek(to)
            }
        }
        let s = scene(2.0);
        let track = Track::new(Box::new(Cut(Cursor::new(wav(5)))), 0, 1.0, Box::new(|_| {}));
        s.engine.play(Deck {
            key: 9,
            track: Arc::new(track),
        });
        assert_eq!(s.event(), Event::Started(9));
        let Event::Failed {
            key: 9,
            position_ms,
            read: true,
            ..
        } = s.event()
        else {
            panic!()
        };
        assert!((1900..2400).contains(&position_ms), "{position_ms}");
    }
}
