//! La console: le mosse di un DJ sul brano che sta suonando, sempre a tempo.
//!
//! Il brano continua a dare i suoi battiti; una mossa comincia sull'istante preciso del battito scelto. Le mosse si
//! possono preparare prima, per tutta la serata: quando il brano arriva a quel punto partono da sole.

use crate::analysis::Analysis;
use crate::cues::{Kind, sections};
use crate::knobs::{Channel, Knob, Levels};
use crate::mix::{BLOCK, Frame};
use crate::parts::{PARTS, Parts};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Il pezzo più lungo che si può ripetere, in secondi.
const LONGEST: f64 = 40.0;
/// Quanto si ricorda di quello già suonato, per tornare indietro.
const MEMORY: f64 = 5.0;
/// Istanti in cui un pezzo sfuma nell'altro: niente schiocchi.
const SEAM: usize = 240;

/// I battiti di un brano, in secondi.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    /// Il primo battito forte.
    pub first: f64,
    pub period: f64,
}

impl Grid {
    pub fn of(a: &Analysis) -> Option<Self> {
        (a.bpm > 0.0).then(|| {
            let bar = 4.0 * a.beat_period();
            let mut first = a.beat_at(a.downbeat_phase);
            first -= ((first - a.first_sound) / bar).floor().max(0.0) * bar;
            Self { first, period: a.beat_period() }
        })
    }

    /// Battiti dal primo forte; negativi prima.
    pub fn beat(&self, seconds: f64) -> f64 {
        (seconds - self.first) / self.period
    }

    pub fn seconds(&self, beat: f64) -> f64 {
        self.first + beat * self.period
    }

    /// La battuta, contando da 1 come fa un DJ.
    pub fn bar(&self, seconds: f64) -> i64 {
        (self.beat(seconds) / 4.0).floor() as i64 + 1
    }
}

/// Quando comincia una mossa.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    /// Il prossimo battito.
    #[default]
    Beat,
    /// L'inizio della prossima battuta.
    Bar,
    /// L'inizio del prossimo gruppo di quattro battute.
    Phrase,
    /// Una battuta precisa, da 1; con la virgola un battito dentro alla battuta (2.5 è il terzo).
    At(f64),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Move {
    /// Ripete `beats` battiti per `times` volte in tutto; poi il brano riprende da dove era.
    Loop { beats: f64, times: u32 },
    /// Ripete un pezzetto di `slice` battiti per `beats` battiti, mentre sotto il brano va avanti.
    Roll { beats: f64, slice: f64 },
    /// Il vinile che si ferma in `beats` battiti.
    Brake { beats: f64 },
    /// Il vinile tirato indietro.
    Spinback { beats: f64 },
    /// Acceso e spento ogni `slice` battiti.
    Gate { beats: f64, slice: f64 },
    /// Silenzio per `beats` battiti: il vuoto prima del drop.
    Cut { beats: f64 },
    /// Porta una manopola a `to` in `beats` battiti.
    Turn { knob: Knob, to: f64, #[serde(default)] beats: f64 },
    /// Salta all'inizio di una battuta, senza perdere il tempo.
    Jump { bar: i64 },
    /// Rimette tutte le manopole a posto.
    Reset { #[serde(default)] beats: f64 },
}

impl Move {
    fn uses_parts(&self) -> bool {
        matches!(self, Move::Turn { knob, .. } if knob.is_part())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cue {
    #[serde(default)]
    pub when: When,
    #[serde(flatten)]
    pub action: Move,
}

impl Cue {
    pub fn uses_parts(&self) -> bool {
        self.action.uses_parts()
    }

    /// Valori sensati, qualunque cosa abbia scritto chi chiede.
    pub fn checked(mut self) -> Result<Self, String> {
        let beats = |v: &mut f64, low: f64, high: f64| {
            if !v.is_finite() || *v < 0.0 {
                return Err("beats must be a positive number".to_owned());
            }
            *v = v.clamp(low, high);
            Ok(())
        };
        match &mut self.action {
            Move::Loop { beats: b, times } => {
                beats(b, 0.125, 64.0)?;
                *times = (*times).clamp(1, 64);
            }
            Move::Roll { beats: b, slice } | Move::Gate { beats: b, slice } => {
                beats(b, 0.125, 64.0)?;
                beats(slice, 1.0 / 32.0, 4.0)?;
            }
            Move::Brake { beats: b } | Move::Cut { beats: b } => beats(b, 0.125, 16.0)?,
            Move::Spinback { beats: b } => beats(b, 0.25, 4.0)?,
            Move::Turn { knob, to, beats: b } => {
                *to = knob.limit(*to);
                beats(b, 0.0, 256.0)?;
            }
            Move::Reset { beats: b } => beats(b, 0.0, 64.0)?,
            Move::Jump { bar } => *bar = (*bar).max(1),
        }
        Ok(self)
    }
}

/// Le parti separate di un pezzo del brano che suona.
#[derive(Clone)]
pub struct Stems {
    pub parts: Arc<Parts>,
    /// L'istante del brano da cui cominciano.
    pub from: u64,
}

impl Stems {
    pub fn covers(&self, at: u64) -> bool {
        (self.from..self.from + self.parts.len() as u64).contains(&at)
    }
}

/// Che cosa sta facendo la console, da raccontare.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Now {
    pub bar: i64,
    /// Da 1 a 4.
    pub beat: u8,
    pub levels: Levels,
    pub busy: Option<&'static str>,
    pub waiting: usize,
    pub stems: bool,
}

#[derive(Clone)]
struct Slide {
    knob: Knob,
    from: f64,
    to: f64,
    start: u64,
    length: u64,
}

enum Active {
    /// Si registra il giro; poi si ripete tenendo fermo il brano.
    Loop { tape: Vec<Frame>, length: usize, at: usize, left: u32, taping: bool },
    /// Il pezzetto si ripete e il brano scorre muto.
    Roll { tape: Vec<Frame>, slice: usize, done: usize, length: usize },
    /// `tape` è ciò che il brano dà intanto; si legge sempre più piano.
    Brake { tape: Vec<Frame>, done: usize, length: usize },
    Spinback { tape: Vec<Frame>, done: usize, length: usize },
    Gate { slice: usize, done: usize, length: usize },
    Cut { done: usize, length: usize },
}

impl Active {
    fn name(&self) -> &'static str {
        match self {
            Active::Loop { .. } => "loop",
            Active::Roll { .. } => "roll",
            Active::Brake { .. } => "brake",
            Active::Spinback { .. } => "spinback",
            Active::Gate { .. } => "gate",
            Active::Cut { .. } => "cut",
        }
    }
}

pub struct Console {
    rate: f64,
    grid: Option<Grid>,
    /// In ordine di istante.
    cues: Vec<(u64, Move)>,
    /// Quelle già scritte in battute, da ricalcolare se cambiano i battiti.
    planned: Vec<Cue>,
    stems: Option<Stems>,
    gain: f32,
    levels: Levels,
    slides: Vec<Slide>,
    active: Option<Active>,
    channel: Channel,
    history: Vec<Frame>,
    /// Quanto si sentono le parti al posto del brano intero.
    wet: f32,
    parts: [f32; PARTS],
    jump: Option<u64>,
    last: u64,
    leaving: bool,
}

impl Console {
    pub fn new(rate: u32) -> Self {
        let rate = f64::from(rate);
        Self {
            rate,
            grid: None,
            cues: Vec::new(),
            planned: Vec::new(),
            stems: None,
            gain: 1.0,
            levels: Levels::default(),
            slides: Vec::new(),
            active: None,
            channel: Channel::new(rate, 0.5),
            history: Vec::new(),
            wet: 0.0,
            parts: [1.0; PARTS],
            jump: None,
            last: 0,
            leaving: false,
        }
    }

    /// Un altro brano sul piatto: via le mosse di prima. `gain` è il volume con cui lo si legge.
    pub fn load(&mut self, grid: Option<Grid>, cues: Vec<Cue>, stems: Option<Stems>, gain: f32, at: u64) {
        *self = Self { rate: self.rate, ..Self::new(self.rate as u32) };
        self.gain = gain;
        self.stems = stems;
        self.set_grid(grid);
        self.plan(cues, at);
    }

    pub fn set_grid(&mut self, grid: Option<Grid>) {
        if self.grid != grid {
            self.grid = grid;
            self.channel = Channel::new(self.rate, grid.map_or(0.5, |g| g.period));
        }
    }

    pub fn set_stems(&mut self, stems: Option<Stems>) {
        self.stems = stems;
    }

    /// Le mosse preparate del brano, al posto di quelle di prima. Quelle già passate non contano.
    pub fn plan(&mut self, cues: Vec<Cue>, at: u64) {
        self.cues.clear();
        self.planned = cues.clone();
        for cue in cues {
            self.add(&cue, at);
        }
    }

    /// Una mossa adesso: parte al prossimo battito, battuta o frase.
    pub fn add(&mut self, cue: &Cue, at: u64) -> bool {
        let grid = self.grid.unwrap_or(Grid { first: 0.0, period: 0.5 });
        let beat = grid.beat(at as f64 / self.rate);
        let next = |every: f64| ((beat + 0.02) / every).ceil() * every;
        let target = match cue.when {
            When::Beat => next(1.0),
            When::Bar => next(4.0),
            When::Phrase => next(16.0),
            When::At(bar) => (bar - 1.0) * 4.0,
        };
        let frame = (grid.seconds(target) * self.rate).round();
        if frame < at as f64 {
            return false;
        }
        let frame = frame as u64;
        let place = self.cues.partition_point(|c| c.0 <= frame);
        self.cues.insert(place, (frame, cue.action.clone()));
        true
    }

    /// Lascia tutto: il brano torna com'è.
    pub fn release(&mut self) {
        self.cues.clear();
        self.active = None;
        self.slides.clear();
        self.levels = Levels::default();
    }

    /// Comincia un passaggio a un altro brano: le mosse finiscono e le manopole tornano a posto in un battito.
    pub fn leave(&mut self, out: &mut [Frame]) {
        if !self.leaving {
            self.leaving = true;
            self.cues.clear();
            self.active = None;
            self.start(Move::Reset { beats: 1.0 }, self.last);
        }
        self.finish(out, self.last);
        self.last += out.len() as u64;
    }

    /// Dopo un salto le mosse in corso non hanno più senso, quelle davanti sì.
    pub fn moved(&mut self, at: u64) {
        (self.active, self.jump) = (None, None);
        self.slides.clear();
        self.history.clear();
        self.levels = Levels::default();
        let planned = self.planned.clone();
        self.plan(planned, at);
    }

    /// Dopo un salto chiesto da una mossa: le manopole restano dove sono, e ciò che è già stato fatto non si rifà,
    /// o un salto indietro si ripeterebbe per sempre.
    pub fn jumped(&mut self) {
        self.active = None;
        for s in std::mem::take(&mut self.slides) {
            self.levels.set(s.knob, s.to);
        }
        self.history.clear();
    }

    /// Non sta facendo niente e non ha niente da fare: chi suona può ignorarla.
    pub fn idle(&self) -> bool {
        self.cues.is_empty() && self.active.is_none() && self.slides.is_empty() && self.levels == Levels::default() && self.wet == 0.0 && self.channel.ringing() == 0
    }

    /// Il punto a cui chi suona deve portare il brano, se una mossa lo chiede.
    pub fn take_jump(&mut self) -> Option<u64> {
        self.jump.take()
    }

    pub fn now(&self) -> Now {
        let grid = self.grid.unwrap_or(Grid { first: 0.0, period: 0.5 });
        let beat = grid.beat(self.last as f64 / self.rate);
        Now {
            bar: (beat / 4.0).floor() as i64 + 1,
            beat: beat.floor().rem_euclid(4.0) as u8 + 1,
            levels: self.levels,
            busy: self.active.as_ref().map(Active::name),
            waiting: self.cues.len(),
            stems: self.stems.as_ref().is_some_and(|s| s.covers(self.last)),
        }
    }

    fn frames(&self, beats: f64) -> usize {
        let period = self.grid.map_or(0.5, |g| g.period);
        ((beats * period * self.rate).round() as usize).max(1)
    }

    fn start(&mut self, action: Move, at: u64) {
        let limit = (LONGEST * self.rate) as usize;
        let period = self.grid.map_or(0.5, |g| g.period);
        match action {
            Move::Loop { beats, times } => {
                let length = self.frames(beats).min(limit);
                if times > 1 {
                    self.active = Some(Active::Loop { tape: Vec::with_capacity(length + SEAM), length, at: 0, left: times - 1, taping: true });
                }
            }
            Move::Roll { beats, slice } => {
                self.active = Some(Active::Roll { tape: Vec::new(), slice: self.frames(slice).min(limit), done: 0, length: self.frames(beats).min(limit) });
            }
            Move::Brake { beats } => self.active = Some(Active::Brake { tape: Vec::new(), done: 0, length: self.frames(beats).min(limit) }),
            Move::Spinback { beats } => {
                let tape = std::mem::take(&mut self.history);
                self.active = Some(Active::Spinback { tape, done: 0, length: self.frames(beats).min(limit) });
            }
            Move::Gate { beats, slice } => self.active = Some(Active::Gate { slice: self.frames(slice), done: 0, length: self.frames(beats) }),
            Move::Cut { beats } => self.active = Some(Active::Cut { done: 0, length: self.frames(beats) }),
            Move::Turn { knob, to, beats } => {
                self.slides.retain(|s| s.knob != knob);
                // Anche di colpo ci mette qualche millesimo.
                let length = ((beats * period).max(0.012) * self.rate) as u64;
                self.slides.push(Slide { knob, from: self.levels.get(knob), to, start: at, length });
            }
            Move::Reset { beats } => {
                let length = ((beats * period).max(0.012) * self.rate) as u64;
                self.slides = Knob::ALL.into_iter().filter(|k| self.levels.get(*k) != k.rest()).map(|knob| Slide { knob, from: self.levels.get(knob), to: knob.rest(), start: at, length }).collect();
            }
            Move::Jump { bar } => {
                let grid = self.grid.unwrap_or(Grid { first: 0.0, period: 0.5 });
                self.jump = Some((grid.seconds((bar - 1) as f64 * 4.0).max(0.0) * self.rate).round() as u64);
            }
        }
    }

    /// Finché tiene fermo il brano dà lui l'audio: `None` quando si torna a leggere.
    pub fn hold(&mut self, out: &mut [Frame]) -> Option<usize> {
        let Some(Active::Loop { tape, length, at, left, taping: false }) = &mut self.active else { return None };
        let mut n = 0;
        while n < out.len() && *left > 0 {
            let mut f = tape[*at];
            // L'inizio di ogni giro sfuma da quello che verrebbe dopo la fine.
            if let Some(after) = tape.get(*length + *at).filter(|_| *at < SEAM) {
                let k = (*at + 1) as f32 / SEAM as f32;
                f = std::array::from_fn(|c| after[c] * (1.0 - k) + f[c] * k);
            }
            out[n] = f;
            n += 1;
            *at += 1;
            if *at == *length {
                (*at, *left) = (0, *left - 1);
            }
        }
        if *left == 0 {
            self.active = None;
        }
        if n == 0 {
            return None;
        }
        self.finish(&mut out[..n], self.last);
        Some(n)
    }

    /// Quanti istanti si possono leggere prima che cominci la prossima mossa.
    pub fn until_next(&self, at: u64, most: usize) -> usize {
        self.cues.iter().map(|c| c.0).find(|&c| c > at).map_or(most, |c| ((c - at) as usize).min(most))
    }

    /// Lavora sull'audio letto dal brano a partire dall'istante `at`.
    pub fn process(&mut self, at: u64, out: &mut [Frame]) {
        while self.cues.first().is_some_and(|c| c.0 <= at) {
            let (frame, action) = self.cues.remove(0);
            // Una mossa saltata da un pezzo non si fa in ritardo.
            if at - frame <= (0.05 * self.rate) as u64 {
                self.start(action, at);
            }
        }
        self.last = at + out.len() as u64;
        self.blend(at, out);
        let keep = (MEMORY * self.rate) as usize;
        if self.history.len() > 2 * keep {
            self.history.drain(..self.history.len() - keep);
        }
        self.history.extend_from_slice(out);
        self.play(out);
        self.finish(out, at);
        if let Some(to) = &mut self.jump {
            // Questo pezzo si è già sentito: si arriva altrettanto più avanti, e il battito non si sposta.
            *to += out.len() as u64;
        }
    }

    /// Le parti separate al posto del brano intero, quando una non è al suo posto.
    fn blend(&mut self, at: u64, out: &mut [Frame]) {
        let Some(stems) = self.stems.clone() else { return };
        let step = 1.0 / (0.012 * self.rate as f32);
        for (i, f) in out.iter_mut().enumerate() {
            let now = at + i as u64;
            if i % BLOCK == 0 {
                self.slide(now);
            }
            let wanted = self.levels.parts();
            let split = !self.levels.whole();
            for (p, w) in self.parts.iter_mut().zip(wanted) {
                *p += (w - *p).clamp(-step, step);
            }
            let sum = now.checked_sub(stems.from).and_then(|i| stems.parts.blend(i as usize, &self.parts));
            let on = split && sum.is_some();
            self.wet = (self.wet + if on { step } else { -step }).clamp(0.0, 1.0);
            if let Some(sum) = sum.filter(|_| self.wet > 0.0) {
                *f = std::array::from_fn(|c| f[c] + (sum[c] * self.gain - f[c]) * self.wet);
            }
        }
    }

    fn play(&mut self, out: &mut [Frame]) {
        let Some(active) = &mut self.active else { return };
        let mut over = false;
        match active {
            Active::Loop { tape, length, taping, .. } => {
                // Un po' in più: serve a sfumare la fine nell'inizio.
                tape.extend_from_slice(out);
                if tape.len() >= *length {
                    *taping = false;
                }
            }
            Active::Roll { tape, slice, done, length } => {
                for f in out {
                    if tape.len() < *slice {
                        tape.push(*f);
                    } else {
                        let at = *done % *slice;
                        // Ogni ripetizione parte e finisce in un paio di millesimi.
                        let edge = (at.min(*slice - at) as f32 / 96.0).min(1.0);
                        *f = tape[at].map(|v| v * edge);
                    }
                    *done += 1;
                }
                over = done >= length;
            }
            Active::Brake { tape, done, length } => {
                tape.extend_from_slice(out);
                for f in out {
                    let t = *done as f64 / *length as f64;
                    // La velocità scende dritta da 1 a 0: lo spazio fatto è la sua somma.
                    let at = *done as f64 - t * *done as f64 / 2.0;
                    let speed = (1.0 - t).max(0.0);
                    *f = if t < 1.0 { between(tape, at).map(|v| v * (speed * 6.0).min(1.0) as f32) } else { [0.0; 2] };
                    *done += 1;
                }
                over = done >= length;
            }
            Active::Spinback { tape, done, length } => {
                for f in out {
                    let t = (*done as f64 / *length as f64).min(1.0);
                    // Parte di scatto e rallenta.
                    let back = *length as f64 * 2.4 * (t - t * t / 2.0);
                    let at = tape.len() as f64 - 2.0 - back;
                    let edge = ((1.0 - t) * 8.0).min(1.0) as f32;
                    *f = if at > 0.0 { between(tape, at).map(|v| v * edge) } else { [0.0; 2] };
                    *done += 1;
                }
                over = done >= length;
            }
            Active::Gate { slice, done, length } => {
                for f in out {
                    let at = *done % *slice;
                    let half = (*slice / 2).max(1);
                    let edge = if at < half { (at.min(half - at) as f32 / 64.0).min(1.0) } else { 0.0 };
                    *f = f.map(|v| v * edge);
                    *done += 1;
                }
                over = done >= length;
            }
            Active::Cut { done, length } => {
                for f in out {
                    // Si chiude in un paio di millesimi; riapre di colpo, sul battito.
                    *f = f.map(|v| v * (1.0 - *done as f32 / 96.0).max(0.0));
                    *done += 1;
                }
                over = done >= length;
            }
        }
        if over {
            self.active = None;
        }
    }

    fn slide(&mut self, at: u64) {
        for s in &self.slides {
            let t = (at.saturating_sub(s.start) as f64 / s.length.max(1) as f64).min(1.0);
            self.levels.set(s.knob, s.from + (s.to - s.from) * t);
        }
        self.slides.retain(|s| at < s.start + s.length);
    }

    fn finish(&mut self, out: &mut [Frame], at: u64) {
        for (i, block) in out.chunks_mut(BLOCK).enumerate() {
            self.slide(at + (i * BLOCK) as u64);
            self.channel.process(block, &self.levels);
        }
    }

    /// La mossa in corso finisce dopo tanti istanti: chi legge si ferma lì, così il ritorno cade a tempo.
    pub fn until_end(&self, most: usize) -> usize {
        let left = match &self.active {
            Some(Active::Loop { tape, length, taping: true, .. }) => length.saturating_sub(tape.len()),
            Some(Active::Roll { done, length, .. } | Active::Brake { done, length, .. } | Active::Spinback { done, length, .. } | Active::Gate { done, length, .. } | Active::Cut { done, length }) => length.saturating_sub(*done),
            _ => most,
        };
        left.clamp(1, most)
    }
}

/// Un punto tra due istanti.
fn between(tape: &[Frame], at: f64) -> Frame {
    let i = at as usize;
    let k = (at - i as f64) as f32;
    match (tape.get(i), tape.get(i + 1)) {
        (Some(a), Some(b)) => std::array::from_fn(|c| a[c] + (b[c] - a[c]) * k),
        (Some(a), None) => *a,
        _ => [0.0; 2],
    }
}

impl Cue {
    /// Rimette tutto a posto: è la fine di un momento.
    pub fn closes(&self) -> bool {
        match &self.action {
            Move::Reset { .. } => true,
            Move::Turn { knob: Knob::Filter, to, beats } => *to == 0.0 && *beats > 1.0,
            _ => false,
        }
    }
}

/// Il pilota automatico: le mosse che un DJ farebbe da solo su questo brano, solo dove la forma del brano le chiede.
/// `energy` va da 0, quasi niente, a 1.
pub fn direct(a: &Analysis, energy: f64, stems: bool) -> Vec<Cue> {
    let Some(grid) = Grid::of(a).filter(|_| a.beat_confidence >= 0.25) else { return Vec::new() };
    let energy = energy.clamp(0.0, 1.0);
    let all = sections(a);
    let mut out = Vec::new();
    let at = |bar: f64, action: Move| Cue { when: When::At(bar), action };
    let bar_of = |s: f64| (grid.beat(s) / 4.0).round() + 1.0;
    let mut last = f64::MIN;
    for (i, s) in all.iter().enumerate() {
        let (from, to) = (bar_of(s.start), bar_of(s.end));
        let before = i.checked_sub(1).map(|i| all[i].kind);
        // La salita verso un momento forte: si toglie peso, si rulla sempre più fitto, e al colpo torna tutto.
        if s.kind == Kind::Peak && before.is_some_and(|k| k != Kind::Peak) && from > 4.0 && from - last >= 12.0 {
            let rise = if energy > 0.6 { 4.0 } else { 2.0 };
            out.push(at(from - rise, Move::Turn { knob: Knob::Filter, to: 0.25 + 0.3 * energy, beats: rise * 4.0 - 0.5 }));
            if energy > 0.35 {
                out.push(at(from - 1.0, Move::Roll { beats: 2.0, slice: 0.5 }));
                out.push(at(from - 0.5, Move::Roll { beats: 1.0, slice: 0.25 }));
                out.push(at(from - 0.25, Move::Roll { beats: if energy > 0.7 { 0.5 } else { 1.0 }, slice: 0.125 }));
            }
            if energy > 0.7 {
                out.push(at(from - 0.125, Move::Cut { beats: 0.5 }));
            }
            out.push(at(from, Move::Reset { beats: 0.0 }));
            last = from;
        }
        // Un momento forte lungo: a metà la batteria sparisce per due battute e poi rientra.
        if stems && energy > 0.45 && s.kind == Kind::Peak && to - from >= 16.0 {
            let middle = from + ((to - from) / 2.0 / 4.0).floor() * 4.0;
            if middle - last >= 8.0 {
                out.push(at(middle - 2.0, Move::Turn { knob: Knob::Drums, to: 0.0, beats: 0.0 }));
                out.push(at(middle - 2.0, Move::Turn { knob: Knob::Echo, to: 0.35, beats: 4.0 }));
                out.push(at(middle, Move::Reset { beats: 0.0 }));
                last = middle;
            }
        }
        // Una strofa lunga si apre da un filtro chiuso.
        if energy > 0.25 && s.kind == Kind::Body && to - from >= 12.0 && from - last >= 8.0 && before == Some(Kind::Peak) {
            out.push(at(from, Move::Turn { knob: Knob::Filter, to: -0.35 - 0.2 * energy, beats: 0.5 }));
            out.push(at(from + 0.25, Move::Turn { knob: Knob::Filter, to: 0.0, beats: 14.0 }));
            last = from;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 1000;

    /// Un brano finto a 120 battiti: ogni istante vale il suo numero, così si vede da dove viene.
    struct Song {
        at: u64,
    }

    fn run(console: &mut Console, song: &mut Song, frames: usize) -> Vec<f32> {
        let mut out = Vec::new();
        while out.len() < frames {
            let mut block = [[0.0f32; 2]; 100];
            if let Some(n) = console.hold(&mut block) {
                out.extend(block[..n].iter().map(|f| f[0]));
                continue;
            }
            let n = console.until_end(console.until_next(song.at, 100));
            for (i, f) in block[..n].iter_mut().enumerate() {
                *f = [(song.at + i as u64) as f32; 2];
            }
            console.process(song.at, &mut block[..n]);
            song.at += n as u64;
            if let Some(to) = console.take_jump() {
                song.at = to;
                console.jumped();
            }
            out.extend(block[..n].iter().map(|f| f[0]));
        }
        out
    }

    fn deck(cues: Vec<Cue>) -> (Console, Song) {
        let mut console = Console::new(RATE);
        console.load(Some(Grid { first: 0.0, period: 0.5 }), cues, None, 1.0, 0);
        (console, Song { at: 0 })
    }

    #[test]
    fn a_loop_holds_the_song_and_comes_back_in_time() {
        let (mut c, mut s) = deck(vec![Cue { when: When::At(2.0), action: Move::Loop { beats: 2.0, times: 3 } }]);
        let out = run(&mut c, &mut s, 6000);
        // La seconda battuta comincia a 2000; due battiti sono 1000 istanti, per tre volte.
        assert_eq!((out[1999], out[2500], out[2999]), (1999.0, 2500.0, 2999.0));
        assert_eq!((out[3500], out[4500], out[4999]), (2500.0, 2500.0, 2999.0));
        assert_eq!((out[5000], out[5500]), (3000.0, 3500.0));
        assert!(c.idle());
    }

    #[test]
    fn a_roll_slips_the_song_goes_on_below() {
        let (mut c, mut s) = deck(vec![Cue { when: When::At(1.0), action: Move::Roll { beats: 4.0, slice: 0.5 } }]);
        let out = run(&mut c, &mut s, 3000);
        assert_eq!((out[125], out[375], out[2100]), (125.0, 125.0, 2100.0));
    }

    #[test]
    fn a_jump_keeps_the_beat_and_a_live_move_waits_for_it() {
        let (mut c, mut s) = deck(vec![]);
        run(&mut c, &mut s, 700);
        assert!(c.add(&Cue { when: When::Bar, action: Move::Jump { bar: 5 } }, s.at));
        assert_eq!(c.now().waiting, 1);
        let out = run(&mut c, &mut s, 1600);
        let here = out.iter().position(|v| *v >= 8000.0).expect("non è saltato");
        assert_eq!((out[here - 1] + 1.0) % 500.0, 100.0 % 500.0, "saltato fuori tempo: {}", out[here - 1]);
        assert!(!c.add(&Cue { when: When::At(1.0), action: Move::Reset { beats: 0.0 } }, s.at), "una battuta passata");
    }

    #[test]
    fn a_jump_back_happens_once() {
        let (mut c, mut s) = deck(vec![Cue { when: When::At(3.0), action: Move::Jump { bar: 2 } }, Cue { when: When::At(4.0), action: Move::Cut { beats: 1.0 } }]);
        let out = run(&mut c, &mut s, 9000);
        assert_eq!((out[3999], out[4100], out[5999], out[6000]), (3999.0, 2100.0, 3999.0, 4000.0));
        // Le mosse più avanti ci sono ancora: la quarta battuta adesso è due secondi dopo.
        assert_eq!((out[8300], out[8600]), (0.0, 6600.0));
    }

    #[test]
    fn brake_and_spinback_end_and_the_song_is_where_it_would_be() {
        for action in [Move::Brake { beats: 2.0 }, Move::Spinback { beats: 1.0 }, Move::Gate { beats: 2.0, slice: 0.5 }, Move::Cut { beats: 1.0 }] {
            let (mut c, mut s) = deck(vec![Cue { when: When::At(2.0), action }]);
            let out = run(&mut c, &mut s, 4000);
            assert_eq!(out[1900], 1900.0);
            assert_eq!(out[3600], 3600.0);
            assert!(out[2000..3000].iter().any(|v| (*v - 2500.0).abs() > 200.0));
        }
    }

    #[test]
    fn parts_go_down_and_come_back() {
        let tone = |v: f32| vec![[v; 2]; 8000];
        let mix: Vec<Frame> = tone(0.5);
        let parts = Parts::new(&mix, [tone(0.25), tone(0.1), tone(0.1)]);
        let mut c = Console::new(RATE);
        let cues = vec![
            Cue { when: When::At(2.0), action: Move::Turn { knob: Knob::Drums, to: 0.0, beats: 0.0 } },
            Cue { when: When::At(3.0), action: Move::Reset { beats: 0.0 } },
        ];
        assert!(cues[0].uses_parts() && !cues[1].uses_parts());
        c.load(Some(Grid { first: 0.0, period: 0.5 }), cues, Some(Stems { parts: Arc::new(parts), from: 0 }), 1.0, 0);
        let mut got = Vec::new();
        for at in (0..7000).step_by(50) {
            let mut block = [[0.5f32; 2]; 50];
            c.process(at, &mut block);
            got.push(block[49][0]);
        }
        let near = |v: f32, w: f32| (v - w).abs() < 0.01;
        assert!(near(got[30], 0.5) && near(got[60], 0.25) && near(got[120], 0.5), "{:?}", (got[30], got[60], got[120]));
    }

    #[test]
    fn cues_are_written_the_short_way() {
        let cue: Cue = serde_json::from_str(r#"{"when":{"at":17},"do":"roll","beats":4,"slice":0.25}"#).unwrap();
        assert_eq!(cue, Cue { when: When::At(17.0), action: Move::Roll { beats: 4.0, slice: 0.25 } });
        let cue: Cue = serde_json::from_str(r#"{"do":"turn","knob":"voice","to":0}"#).unwrap();
        assert_eq!((cue.when, cue.uses_parts()), (When::Beat, true));
        assert!(Cue { when: When::Beat, action: Move::Brake { beats: f64::NAN } }.checked().is_err());
    }
}
