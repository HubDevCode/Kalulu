use crate::{
    console::{Console, Grid},
    edit::{Curves, Effect, EqCurve, VolumeCurve},
    limit::Limiter,
    parts::{PARTS, Part, Parted, VOICE},
    plan::{Style, Transition},
    stretch::Stretch,
};
use std::f64::consts::{FRAC_PI_2, PI};

/// Un istante di audio stereo.
pub type Frame = [f32; 2];

/// Da dove un piatto legge l'audio.
pub trait Source {
    /// Riempie `out` e dice quanti istanti ha scritto; meno di `out.len()` vuol dire fine brano.
    fn read(&mut self, out: &mut [Frame]) -> usize;
}

/// Audio già tutto in memoria.
pub struct VecSource {
    frames: Vec<Frame>,
    pos: usize,
}

impl VecSource {
    pub fn new(frames: Vec<Frame>) -> Self {
        Self { frames, pos: 0 }
    }
}

impl Source for VecSource {
    fn read(&mut self, out: &mut [Frame]) -> usize {
        let n = out.len().min(self.frames.len() - self.pos);
        out[..n].copy_from_slice(&self.frames[self.pos..self.pos + n]);
        self.pos += n;
        n
    }
}

/// Ogni quanti istanti si aggiornano volume e filtri.
pub(crate) const BLOCK: usize = 64;

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    LowShelf(f64),
    Peak(f64),
    HighShelf(f64),
    HighPass,
    LowPass,
}

#[derive(Default)]
struct Biquad {
    coeffs: Option<[f64; 5]>,
    x: [[f64; 2]; 2],
    y: [[f64; 2]; 2],
}

impl Biquad {
    fn set(&mut self, filter: Option<(Filter, f64)>, sr: f64) {
        self.coeffs = filter.map(|(kind, freq)| {
            let w = 2.0 * PI * freq.clamp(10.0, sr * 0.45) / sr;
            let (sin, cos) = w.sin_cos();
            let alpha = sin / (2.0 * 0.75);
            let (b, a) = match kind {
                Filter::HighPass => {
                    ([(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0], [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
                }
                Filter::LowPass => {
                    ([(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0], [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
                }
                Filter::Peak(db) => {
                    let g = 10f64.powf(db / 40.0);
                    // Largo circa due ottave e mezza: copre i medi tra i due scaffali.
                    let alpha = sin / (2.0 * 0.5);
                    ([1.0 + alpha * g, -2.0 * cos, 1.0 - alpha * g], [1.0 + alpha / g, -2.0 * cos, 1.0 - alpha / g])
                }
                Filter::HighShelf(db) => {
                    let g = 10f64.powf(db / 40.0);
                    let sq = g.sqrt() * sin * 2f64.sqrt();
                    let (p, m) = (g + 1.0, g - 1.0);
                    (
                        [g * (p + m * cos + sq), -2.0 * g * (m + p * cos), g * (p + m * cos - sq)],
                        [p - m * cos + sq, 2.0 * (m - p * cos), p - m * cos - sq],
                    )
                }
                Filter::LowShelf(db) => {
                    let g = 10f64.powf(db / 40.0);
                    let sq = g.sqrt() * sin * 2f64.sqrt();
                    let (p, m) = (g + 1.0, g - 1.0);
                    (
                        [g * (p - m * cos + sq), 2.0 * g * (m - p * cos), g * (p - m * cos - sq)],
                        [p + m * cos + sq, -2.0 * (m + p * cos), p + m * cos - sq],
                    )
                }
            };
            [b[0] / a[0], b[1] / a[0], b[2] / a[0], a[1] / a[0], a[2] / a[0]]
        });
    }

    fn process(&mut self, s: [f64; 2]) -> [f64; 2] {
        // Anche da spento tiene memoria del segnale, così accendersi non fa scattare un click.
        let out = match self.coeffs {
            None => s,
            Some([b0, b1, b2, a1, a2]) => std::array::from_fn(|c| {
                b0 * s[c] + b1 * self.x[0][c] + b2 * self.x[1][c] - a1 * self.y[0][c] - a2 * self.y[1][c]
            }),
        };
        self.x = [s, self.x[0]];
        self.y = [out, self.y[0]];
        out
    }
}

/// Stato di un piatto in un momento della transizione.
#[derive(Clone, Copy)]
pub(crate) struct Params {
    pub gain: f64,
    pub dry: f64,
    pub bass_db: f64,
    pub mid_db: f64,
    pub treble_db: f64,
    /// 0 = spento
    pub high_pass: f64,
    /// 0 = spento
    pub low_pass: f64,
    pub echo_send: f64,
    pub echo_feedback: f64,
}

pub(crate) const NEUTRAL: Params =
    Params { gain: 1.0, dry: 1.0, bass_db: 0.0, mid_db: 0.0, treble_db: 0.0, high_pass: 0.0, low_pass: 0.0, echo_send: 0.0, echo_feedback: 0.0 };

pub(crate) struct Effects {
    sr: f64,
    bass: Biquad,
    mid: Biquad,
    treble: Biquad,
    high: Biquad,
    low: Biquad,
    delay: Vec<[f64; 2]>,
    pos: usize,
    params: Params,
}

impl Effects {
    pub fn new(sr: f64, beat: f64) -> Self {
        // Un'eco di tre quarti di battito cade tra i colpi e suona musicale.
        let delay = vec![[0.0; 2]; (beat * 0.75 * sr) as usize];
        Self { sr, bass: Biquad::default(), mid: Biquad::default(), treble: Biquad::default(), high: Biquad::default(), low: Biquad::default(), delay, pos: 0, params: NEUTRAL }
    }

    pub fn set(&mut self, p: Params) {
        self.params = p;
        self.bass.set((p.bass_db.abs() > 0.05).then_some((Filter::LowShelf(p.bass_db), 180.0)), self.sr);
        self.mid.set((p.mid_db.abs() > 0.05).then_some((Filter::Peak(p.mid_db), 900.0)), self.sr);
        self.treble.set((p.treble_db.abs() > 0.05).then_some((Filter::HighShelf(p.treble_db), 3500.0)), self.sr);
        self.high.set((p.high_pass > 20.0).then_some((Filter::HighPass, p.high_pass)), self.sr);
        let open = p.low_pass <= 0.0 || p.low_pass >= 18_000.0;
        self.low.set((!open).then_some((Filter::LowPass, p.low_pass)), self.sr);
    }

    pub fn process(&mut self, s: Frame) -> [f64; 2] {
        let p = self.params;
        let s = self.treble.process(self.mid.process(self.bass.process(s.map(f64::from))));
        let s = self.low.process(self.high.process(s));
        let mut out = s.map(|v| v * p.dry);
        if !self.delay.is_empty() && (p.echo_send > 0.0 || p.echo_feedback > 0.0) {
            let d = self.delay[self.pos];
            out = [out[0] + d[0], out[1] + d[1]];
            // Ogni ripetizione scambia i canali.
            self.delay[self.pos] =
                [s[0] * p.echo_send + d[1] * p.echo_feedback, s[1] * p.echo_send + d[0] * p.echo_feedback];
            self.pos = (self.pos + 1) % self.delay.len();
        }
        out.map(|v| v * p.gain)
    }
}

enum Phase {
    /// Suona il brano che esce, fino al punto di mix.
    Before(usize),
    Mixing(usize),
    /// Il brano nuovo torna a velocità e volume normali.
    Settling(usize),
    After,
}

/// Suona il brano che esce, la transizione e poi quello che entra.
/// Il brano che entra va dato già posizionato su [`Transition::in_offset`].
pub struct Mixer<A, B> {
    decks: Decks<Parted<A>, Parted<B>>,
    limiter: Limiter,
    ended: bool,
}

impl<A: Source, B: Source> Mixer<A, B> {
    /// `until_mix` sono gli istanti che mancano al punto di mix nel brano che esce.
    pub fn new(plan: Transition, out: A, incoming: B, sample_rate: u32, until_mix: usize) -> Self {
        Self::with_parts(plan, (out, None), (incoming, None), sample_rate, until_mix, 0)
    }

    /// Come `new`, con le parti separate di ciascun brano, se ci sono.
    /// `late` sono gli istanti del brano che esce già passati dal punto di mix.
    pub fn with_parts(
        plan: Transition, (out, out_parts): (A, Option<Part>), (incoming, in_parts): (B, Option<Part>),
        sample_rate: u32, until_mix: usize, late: usize,
    ) -> Self {
        let out = Parted::new(out, out_parts, plan.clone(), 0, sample_rate, late as i64 - until_mix as i64);
        let incoming = Parted::new(incoming, in_parts, plan.clone(), 1, sample_rate, 0);
        Self { decks: Decks::new(plan, out, incoming, sample_rate, until_mix), limiter: Limiter::new(sample_rate), ended: false }
    }

    pub fn is_mixing(&self) -> bool {
        matches!(self.decks.phase, Phase::Mixing(_))
    }
}

impl<A: Source, B: Source> Source for Mixer<A, B> {
    fn read(&mut self, out: &mut [Frame]) -> usize {
        let mut block = [[0.0; 2]; BLOCK];
        for (i, frame) in out.iter_mut().enumerate() {
            while !self.ended && self.limiter.hungry() {
                let n = self.decks.read(&mut block);
                self.ended = n < BLOCK;
                let together = matches!(self.decks.phase, Phase::Mixing(_) | Phase::Settling(_));
                block[..n].iter().for_each(|&f| self.limiter.push(f, together));
            }
            match self.limiter.pop() {
                Some(f) => *frame = f,
                None => return i,
            }
        }
        out.len()
    }
}

/// I due piatti, prima del limitatore.
struct Decks<A, B> {
    plan: Transition,
    out: A,
    incoming: Stretch<B>,
    out_fx: Effects,
    in_fx: Effects,
    phase: Phase,
    total: usize,
    /// Istanti di silenzio prima del brano che entra.
    delay: usize,
    tail: usize,
    ramp: usize,
    in_gain: f64,
    out_ended: bool,
    out_buf: [Frame; BLOCK],
    /// Il tocco del pilota automatico, e su quale piatto.
    accent: Option<(usize, Box<Console>)>,
}

impl<A: Source, B: Source> Decks<A, B> {
    fn new(plan: Transition, out: A, incoming: B, sample_rate: u32, until_mix: usize) -> Self {
        let sr = f64::from(sample_rate);
        // Blocchi interi, così il risultato non dipende da quanto si legge alla volta.
        let blocks = |secs: f64| ((secs * sr) as usize).max(1).next_multiple_of(BLOCK);
        Self {
            incoming: Stretch::new(incoming, if plan.in_rate > 0.0 { plan.in_rate } else { 1.0 }, sample_rate),
            out_fx: Effects::new(sr, plan.beat),
            in_fx: Effects::new(sr, 0.0),
            phase: Phase::Before(until_mix),
            total: blocks(plan.length),
            delay: (plan.in_delay.max(0.0) * sr) as usize / BLOCK * BLOCK,
            tail: if plan.tail() > 0.0 { blocks(plan.tail()) } else { 0 },
            ramp: blocks(plan.ramp),
            in_gain: 10f64.powf(plan.in_gain_db.clamp(-9.0, 9.0) / 20.0),
            out_ended: false,
            out_buf: [[0.0; 2]; BLOCK],
            accent: plan.accent.as_ref().filter(|_| plan.beat > 0.0).map(|a| {
                let mut console = Console::new(sample_rate);
                console.load(Some(Grid { first: 0.0, period: plan.beat }), a.cues.clone(), None, 1.0, 0);
                (a.deck, Box::new(console))
            }),
            out,
            plan,
        }
    }

    fn mix_block(&mut self, frames: &mut [Frame], done: usize) {
        if done.is_multiple_of(BLOCK) {
            let (out, incoming) = params(&self.plan, self.in_gain, done as f64 / self.total as f64);
            self.out_fx.set(out);
            self.in_fx.set(incoming);
        }
        let n = if done < self.delay { 0 } else { self.incoming.read(frames) };
        frames[n..].fill([0.0; 2]);
        let buf = &mut self.out_buf[..frames.len()];
        let n = if self.out_ended { 0 } else { self.out.read(buf) };
        self.out_ended |= n < buf.len();
        buf[n..].fill([0.0; 2]);
        if let Some((deck, console)) = &mut self.accent {
            console.process(done as u64, if *deck == 0 { &mut *buf } else { &mut *frames });
        }
        for (f, o) in frames.iter_mut().zip(buf) {
            let (i, o) = (self.in_fx.process(*f), self.out_fx.process(*o));
            *f = [(i[0] + o[0]) as f32, (i[1] + o[1]) as f32];
        }
    }

    fn read(&mut self, out: &mut [Frame]) -> usize {
        let mut filled = 0;
        while filled < out.len() {
            let rest = &mut out[filled..];
            match self.phase {
                Phase::Before(0) => self.phase = Phase::Mixing(0),
                Phase::Before(left) => {
                    let n = rest.len().min(left);
                    let got = self.out.read(&mut rest[..n]);
                    self.out_ended = got < n;
                    self.phase = Phase::Before(if self.out_ended { 0 } else { left - n });
                    filled += got;
                }
                Phase::Mixing(done) if done >= self.total + self.tail => self.phase = Phase::Settling(0),
                Phase::Mixing(done) => {
                    // I blocchi seguono la transizione, non la grandezza chiesta da chi legge.
                    let n = rest.len().min(BLOCK - done % BLOCK);
                    self.mix_block(&mut rest[..n], done);
                    self.phase = Phase::Mixing(done + n);
                    filled += n;
                }
                Phase::Settling(done) => {
                    if done.is_multiple_of(BLOCK) {
                        let t = smooth(done as f64 / self.ramp as f64);
                        self.incoming.rate = self.plan.in_rate + (1.0 - self.plan.in_rate) * t;
                        self.in_fx.set(Params { gain: self.in_gain + (1.0 - self.in_gain) * t, ..NEUTRAL });
                    }
                    if done >= self.ramp {
                        self.incoming.release();
                        self.phase = Phase::After;
                        continue;
                    }
                    let n = rest.len().min(BLOCK - done % BLOCK);
                    let got = self.incoming.read(&mut rest[..n]);
                    // Ciò che resta di un'eco finisce qui.
                    if let Some((1, console)) = &mut self.accent
                        && !console.idle()
                    {
                        console.process((self.total + self.tail + done) as u64, &mut rest[..got]);
                    }
                    for f in &mut rest[..got] {
                        *f = self.in_fx.process(*f).map(|v| v as f32);
                    }
                    filled += got;
                    if got < n {
                        self.phase = Phase::After;
                        return filled;
                    }
                    self.phase = Phase::Settling(done + n);
                }
                Phase::After => return filled + self.incoming.read(rest),
            }
        }
        filled
    }
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Porta `t` da `[a, b]` a `[0, 1]`.
fn ramp(t: f64, a: f64, b: f64) -> f64 {
    if t >= b { 1.0 } else { ((t - a) / (b - a)).max(0.0) }
}

fn rise(t: f64) -> f64 {
    (FRAC_PI_2 * t).sin()
}

fn fall(t: f64) -> f64 {
    if t >= 1.0 { 0.0 } else { (FRAC_PI_2 * t).cos() }
}

/// Quanto si abbassa una banda passata all'altro brano.
const SWAP_DB: f64 = -26.0;

/// Le linee scelte a mano. `beat` è la parte di transizione che dura un battito.
fn drawn(c: Curves, beat: f64, k: f64, t: f64) -> (Params, Params) {
    let (mut out, mut inc) = (NEUTRAL, NEUTRAL);
    // Uno stacco netto dura un ottavo di battito: basta a non far scattare un click.
    let blink = (beat / 8.0).clamp(0.002, 0.05);
    let beat = beat.clamp(0.01, 0.25);
    (inc.gain, out.gain) = match c.volume {
        VolumeCurve::Smooth => (rise(smooth(t)), fall(smooth(t))),
        VolumeCurve::Linear => (t.min(1.0), 1.0 - t.min(1.0)),
        VolumeCurve::InThenOut => (ramp(t, 0.0, 0.5), 1.0 - ramp(t, 0.5, 1.0)),
        VolumeCurve::Overlap => (ramp(t, 0.0, blink), 1.0 - ramp(t, 1.0 - blink, 1.0)),
        VolumeCurve::Cut => (ramp(t, 0.5 - blink, 0.5), 1.0 - ramp(t, 0.5, 0.5 + blink)),
        VolumeCurve::EndCut => (ramp(t, 1.0 - blink, 1.0), 1.0 - ramp(t, 1.0 - blink, 1.0)),
    };
    let swap = |at: f64| smooth(ramp(t, at - beat / 2.0, at + beat / 2.0));
    // Quanto è già passato di bassi, medi e alti.
    let [bass, mid, treble] = match c.eq {
        EqCurve::None => [None; 3],
        EqCurve::CenterSwap => [Some(swap(0.5)), None, None],
        EqCurve::StartSwap => [Some(swap(beat / 2.0)), None, None],
        EqCurve::EndSwap => [Some(swap(1.0 - beat / 2.0)), None, None],
        EqCurve::GradualSwap => [Some(t.min(1.0)), None, None],
        EqCurve::AllBands => [Some(swap(0.75)), Some(swap(0.5)), Some(swap(0.25))],
    };
    let cut = |passed: Option<f64>| passed.map_or((0.0, 0.0), |p| (SWAP_DB * p * k, SWAP_DB * (1.0 - p) * k));
    (out.bass_db, inc.bass_db) = cut(bass);
    (out.mid_db, inc.mid_db) = cut(mid);
    (out.treble_db, inc.treble_db) = cut(treble);

    if matches!(c.effect, Effect::HighPassOut | Effect::Sweep) {
        out.high_pass = 20.0 * 120f64.powf(ramp(t, 0.1, 1.0) * k);
    }
    if matches!(c.effect, Effect::LowPassIn | Effect::Sweep) {
        inc.low_pass = 18_000.0 * 45f64.powf(-(1.0 - ramp(t, 0.0, 0.9)) * k);
    }
    if c.effect == Effect::LowPassOut {
        out.low_pass = 18_000.0 * 60f64.powf(-ramp(t, 0.1, 1.0) * k);
    }
    if c.effect == Effect::Echo {
        // Il volume agisce prima dell'eco, che così continua a suonare da sola.
        out.dry = out.gain;
        out.gain = 1.0;
        out.echo_send = 0.85 * k * out.dry * ramp(t, 0.5 - 2.0 * beat, 0.5 - beat);
        out.echo_feedback = 0.55;
    }
    (out, inc)
}

/// Le linee di un brano in un punto della transizione, da disegnare.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lane {
    /// Da 0 a 1, come le tre bande.
    pub volume: f64,
    pub bass: f64,
    pub mid: f64,
    pub treble: f64,
    /// Da -1 (tutto ovattato) a 1 (solo gli alti); 0 è spento. Per l'eco sale quando si sente.
    pub effect: f64,
    /// Voce e resto del brano, da 0 a 1; si muovono solo se le parti sono separate.
    pub voice: f64,
    pub base: f64,
}

/// Linee del brano che esce e di quello che entra a `t`, da 0 a 1. Sono quelle che si sentono davvero.
pub fn automation(plan: &Transition, t: f64) -> [Lane; 2] {
    let lane = |p: Params, parts: [f64; PARTS]| {
        let band = |db: f64| (1.0 + db / -SWAP_DB).clamp(0.0, 1.0);
        let octaves = |hz: f64| (hz / 20.0).max(1.0).ln() / (18_000f64 / 20.0).ln();
        let high = if p.high_pass > 20.0 { octaves(p.high_pass) } else { 0.0 };
        let low = if p.low_pass > 0.0 { 1.0 - octaves(p.low_pass) } else { 0.0 };
        Lane {
            volume: (p.gain * p.dry).clamp(0.0, 1.0),
            bass: band(p.bass_db),
            mid: band(p.mid_db),
            treble: band(p.treble_db),
            effect: (high - low + p.echo_send).clamp(-1.0, 1.0),
            voice: parts[VOICE],
            base: parts[..VOICE].iter().sum::<f64>() / VOICE as f64,
        }
    };
    let t = t.clamp(0.0, 1.0);
    let (out, inc) = params(plan, 1.0, t);
    let levels = if plan.parts { part_levels(plan, t) } else { [[1.0; PARTS]; 2] };
    [lane(out, levels[0]), lane(inc, levels[1])]
}

/// Quanto si sentono batteria, basso, strumenti e voce dei due brani al punto `t`.
pub(crate) fn part_levels(plan: &Transition, t: f64) -> [[f64; PARTS]; 2] {
    let beat = if plan.length > 0.0 { plan.beat / plan.length } else { 0.0 };
    let swap = |at: f64, beats: f64| smooth(ramp(t, at - beat * beats / 2.0, at + beat * beats / 2.0));
    match plan.style {
        Style::Drop => {
            // La base si ferma un battito prima, la voce tiene ancora mezza battuta sopra al brano nuovo.
            let cut = plan.in_delay / plan.length;
            let base = 1.0 - ramp(t, cut - beat, cut - beat * 0.9);
            let voice = 1.0 - smooth(ramp(t, cut + beat, cut + 3.0 * beat));
            [[base, base, base, voice], [1.0; PARTS]]
        }
        Style::Mashup => {
            let (new, old) = (smooth(ramp(t, 0.0, 0.2)), swap(0.25, 1.0));
            let voice = swap(0.75, 2.0);
            [[1.0 - old, 1.0 - old, 1.0 - smooth(ramp(t, 0.1, 0.25)), 1.0 - voice], [new, old, new, voice]]
        }
        // Mai due cantanti insieme: la voce nuova aspetta che finisca la vecchia.
        Style::Blend => {
            let (bass, voice) = (swap(0.5, 1.0), swap(0.5, 2.0));
            let rises = |from, to| smooth(ramp(t, from, to));
            // Se le tonalità stonano gli strumenti si danno il cambio: insieme restano solo le batterie.
            let (old, new) = if plan.clash { (rises(0.38, 0.5), rises(0.5, 0.62)) } else { (rises(0.6, 0.95), rises(0.0, 0.35)) };
            [[1.0 - rises(0.55, 0.8), 1.0 - bass, 1.0 - old, 1.0 - voice], [rises(0.12, 0.45), bass, new, voice]]
        }
        // La salita è di tutti e due; batteria piena, basso e voce nuovi arrivano insieme sul colpo.
        Style::Swap => {
            let hit = ramp(t, 1.0 - (beat / 8.0).clamp(0.0005, 0.02), 1.0);
            let stop = ramp(t, 1.0 - beat, 1.0 - beat * 0.9);
            let (bass, old) = (swap(0.5, 1.0), smooth(ramp(t, 0.5, 0.85)));
            let new = if plan.clash { smooth(ramp(t, 0.7, 0.95)) } else { smooth(ramp(t, 0.1, 0.6)) };
            let drums = 0.6 * smooth(ramp(t, 0.45, 0.9));
            [[1.0 - stop, 1.0 - bass, 1.0 - old, 1.0 - stop], [drums.max(hit), hit, new.max(hit), hit]]
        }
        _ => [[1.0; PARTS]; 2],
    }
}

/// I due piatti (uscita, entrata) al punto `t` della transizione; oltre 1 resta solo la coda dell'eco.
fn params(plan: &Transition, in_gain: f64, t: f64) -> (Params, Params) {
    let (mut out, mut inc) = (NEUTRAL, NEUTRAL);
    let beat = if plan.length > 0.0 { plan.beat / plan.length } else { 0.0 };
    let k = plan.intensity.clamp(0.0, 1.0);
    if let Some(curves) = plan.curves {
        let (out, mut inc) = drawn(curves, beat, k, t);
        inc.gain *= in_gain;
        return (out, inc);
    }
    match plan.style {
        Style::Blend if plan.parts => {
            // Il cambio lo fanno le parti, una alla volta: qui si smussano solo i bordi.
            inc.gain = rise(ramp(t, 0.0, 0.08));
            out.gain = fall(smooth(ramp(t, 0.9, 1.0)));
            out.high_pass = 20.0 + 280.0 * ramp(t, 0.6, 1.0) * k;
        }
        Style::Swap => {
            let blink = (beat / 8.0).clamp(0.0005, 0.02);
            let hit = ramp(t, 1.0 - blink, 1.0);
            // Un battito di vuoto prima del colpo: è quello che lo fa sembrare enorme.
            out.gain = 1.0 - ramp(t, 1.0 - beat, 1.0 - beat + blink);
            out.high_pass = 20.0 * 30f64.powf(ramp(t, 0.35, 1.0) * k);
            inc.gain = (0.85 * rise(smooth(ramp(t, 0.0, 0.6)))).max(hit);
            if !plan.parts {
                out.bass_db = SWAP_DB * smooth(ramp(t, 0.5 - beat / 2.0, 0.5 + beat / 2.0));
                inc.bass_db = SWAP_DB * (1.0 - hit);
            }
        }
        Style::Blend => {
            // Il nuovo sale senza bassi, a metà i bassi si scambiano, poi il vecchio esce.
            inc.gain = rise(smooth(ramp(t, 0.0, 0.45)));
            out.gain = fall(smooth(ramp(t, 0.55, 1.0)));
            let swap = if beat > 0.0 { smooth(ramp(t, 0.5 - beat / 2.0, 0.5 + beat / 2.0)) } else { t.min(1.0) };
            inc.bass_db = -26.0 * (1.0 - swap) * k;
            out.bass_db = -26.0 * swap * k;
            out.high_pass = 20.0 + 280.0 * ramp(t, 0.75, 1.0) * k;
        }
        Style::Filter => {
            out.high_pass = 20.0 + (20.0 * 120f64.powf(ramp(t, 0.0, 0.85)) - 20.0) * k;
            out.gain = fall(smooth(ramp(t, 0.6, 1.0)));
            let open = (400.0 * 45f64.powf(smooth(ramp(t, 0.2, 1.0)))).min(18_000.0);
            inc.low_pass = 18_000.0 - (18_000.0 - open) * k;
            inc.gain = rise(smooth(ramp(t, 0.0, 0.5)));
        }
        Style::Echo => {
            // Il vecchio si spegne in un'eco entro un battito, il nuovo attacca a metà.
            let end = beat.max(0.15);
            out.dry = 1.0 - smooth(ramp(t, 0.0, end));
            out.echo_send = 0.85 * (1.0 - ramp(t, end, end + beat)) * k;
            out.echo_feedback = 0.55;
            out.high_pass = 20.0 + 600.0 * ramp(t, 0.0, 1.0) * k;
            inc.gain = smooth(ramp(t, 0.49, 0.5));
        }
        Style::Drop => {
            // Sale il filtro, stacco, resta l'eco dell'ultima frase; il nuovo attacca pieno.
            let cut = plan.in_delay / plan.length;
            let blink = beat / 8.0;
            // Con le parti separate il volume segue la voce, che dura un po' di più.
            out.dry = if plan.parts {
                1.0 - ramp(t, cut + 3.0 * beat, cut + 3.0 * beat + blink)
            } else {
                1.0 - ramp(t, cut - beat, cut - beat + blink)
            };
            out.high_pass = 20.0 * 25f64.powf(ramp(t, 0.0, cut - beat) * k);
            let last = if plan.parts { cut + beat } else { cut - beat };
            out.echo_send = 0.5 * k * ramp(t, last - beat, last - beat / 2.0) * out.dry;
            out.echo_feedback = 0.5 * (1.0 - ramp(t, 0.8, 1.6));
            inc.gain = ramp(t, cut - blink / 4.0, cut);
        }
        Style::Mashup => {
            out.echo_send = 0.6 * k * ramp(t, 0.75 - 2.0 * beat, 0.75 - beat) * (1.0 - ramp(t, 0.75 + beat, 0.75 + 2.0 * beat));
            out.echo_feedback = 0.45;
            out.gain = 1.0 - smooth(ramp(t, 0.85, 1.0));
        }
        Style::Fade => {
            inc.gain = rise(t.min(1.0));
            out.gain = fall(t);
        }
    }
    inc.gain *= in_gain;
    (out, inc)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 8000;

    fn plan(style: Style) -> Transition {
        Transition {
            style, out_start: None, length: 4.0, in_offset: 0.0, in_rate: 1.0, ramp: 1.0,
            beat: 0.5, beats: 8, in_gain_db: 0.0, intensity: 1.0, curves: None, in_delay: 0.0, parts: false, clash: false, accent: None,
        }
    }

    fn tone(hz: f64, secs: f64) -> VecSource {
        let n = (secs * f64::from(SR)) as usize;
        VecSource::new((0..n).map(|i| [(0.3 * (2.0 * PI * hz * i as f64 / f64::from(SR)).sin()) as f32; 2]).collect())
    }

    fn render(mut m: impl Source, chunk: usize) -> Vec<Frame> {
        let mut all = Vec::new();
        let mut buf = vec![[0.0; 2]; chunk];
        loop {
            let n = m.read(&mut buf);
            all.extend_from_slice(&buf[..n]);
            if n < chunk {
                return all;
            }
        }
    }

    fn rms(x: &[Frame]) -> f64 {
        (x.iter().map(|f| f64::from(f[0]).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
    }

    #[test]
    fn la_durata_totale_torna_e_non_ci_sono_scatti() {
        for style in [Style::Fade, Style::Blend, Style::Filter, Style::Echo, Style::Swap] {
            let out = render(Mixer::new(plan(style), tone(300.0, 10.0), tone(440.0, 12.0), SR, 6 * SR as usize), 500);
            assert_eq!(out.len(), 18 * SR as usize, "{style:?}");
            assert!(out.iter().flatten().all(|v| v.is_finite() && v.abs() < 1.0), "{style:?}");
            let jump = out.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max);
            assert!(jump < 0.3, "{style:?}: scatto di {jump}");
        }
    }

    /// Due brani finti con un tono diverso per ogni parte.
    fn with_parts(style: Style, on: bool) -> (Vec<Frame>, Transition) {
        let p = Transition { parts: true, in_delay: if style == Style::Drop { 1.0 } else { 0.0 }, ..plan(style) };
        let sr = SR as usize;
        let part = |hz: f64, secs: f64| tone(hz, secs).frames.iter().map(|f| f.map(|v| v * 0.3)).collect::<Vec<Frame>>();
        let song = |base: f64, secs: f64, from: usize| {
            let all = [1.0, 1.7, 2.3, 3.1].map(|m| part(base * m, secs));
            let mix: Vec<Frame> = (0..all[0].len()).map(|i| std::array::from_fn(|c| all.iter().map(|p| p[i][c]).sum())).collect();
            let cut = |v: &Vec<Frame>| v[from..].to_vec();
            let parts = crate::Parts::new(&mix[from..], [cut(&all[0]), cut(&all[1]), cut(&all[3])]);
            (VecSource::new(mix), on.then(|| (std::sync::Arc::new(parts), 1.0)))
        };
        let mixer = Mixer::with_parts(p.clone(), song(200.0, 10.0, 6 * sr), song(330.0, 12.0, 0), SR, 6 * sr, 0);
        (render(mixer, 500), p)
    }

    #[test]
    fn le_parti_si_muovono_da_sole_e_senza_scatti() {
        for style in [Style::Drop, Style::Mashup, Style::Blend, Style::Swap] {
            let (out, p) = with_parts(style, true);
            let (whole, _) = with_parts(style, false);
            let sr = SR as usize;
            // Prima della transizione e alla fine il brano è identico a quello intero.
            assert_eq!(out[..5 * sr], whole[..5 * sr], "{style:?}");
            assert_eq!(out[out.len() - sr..], whole[whole.len() - sr..], "{style:?}");
            assert_ne!(out[7 * sr..8 * sr], whole[7 * sr..8 * sr], "{style:?}");
            let jump = out.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max);
            assert!(jump < 0.3, "{style:?}: scatto di {jump}");
            let [[.., first], [.., second]] = [part_levels(&p, 0.0)[0], part_levels(&p, 1.0)[1]];
            assert_eq!((first, second), (1.0, 1.0));
        }
        // Le due voci non si sovrappongono mai a volume pieno.
        let (_, p) = with_parts(Style::Mashup, true);
        assert!((0..=100).all(|i| part_levels(&p, f64::from(i) / 100.0).iter().map(|d| d[VOICE]).sum::<f64>() < 1.01));
        let half = part_levels(&p, 0.5);
        assert_eq!((half[0], half[1]), ([0.0, 0.0, 0.0, 1.0], [1.0, 1.0, 1.0, 0.0]));
    }

    #[test]
    fn mai_due_bassi_ne_due_strumenti_che_stonano() {
        for style in [Style::Blend, Style::Swap] {
            let p = Transition { parts: true, clash: true, ..plan(style) };
            for i in 0..=200 {
                let [a, b] = part_levels(&p, f64::from(i) / 200.0);
                assert!(a[1] + b[1] < 1.01, "{style:?} {i}: bassi");
                assert!(a[VOICE] + b[VOICE] < 1.01, "{style:?} {i}: voci");
                assert!(a[2].min(b[2]) < 0.2, "{style:?} {i}: strumenti");
            }
        }
    }

    #[test]
    fn nel_drop_c_e_un_vuoto_prima_dell_attacco() {
        let sr = SR as usize;
        let p = Transition { in_delay: 1.0, ..plan(Style::Drop) };
        let out = render(Mixer::new(p, tone(300.0, 10.0), tone(440.0, 12.0), SR, 6 * sr), 512);
        let level = |a: f64, b: f64| {
            let w = &out[(a * sr as f64) as usize..(b * sr as f64) as usize];
            (w.iter().map(|f| f[0] * f[0]).sum::<f32>() / w.len() as f32).sqrt()
        };
        assert!(level(6.7, 6.98) < 0.6 * level(5.0, 6.0) && level(7.05, 7.5) > 0.9 * level(5.0, 6.0));
    }

    /// Ogni combinazione di linee fatte a mano.
    fn all_curves() -> impl Iterator<Item = Curves> {
        use {Effect as F, EqCurve as Q, VolumeCurve as V};
        let volumes = [V::Smooth, V::Linear, V::InThenOut, V::Overlap, V::Cut, V::EndCut];
        let eqs = [Q::None, Q::CenterSwap, Q::StartSwap, Q::EndSwap, Q::GradualSwap, Q::AllBands];
        let effects = [F::None, F::HighPassOut, F::LowPassIn, F::Sweep, F::LowPassOut, F::Echo];
        volumes.into_iter().flat_map(move |volume| {
            eqs.into_iter().flat_map(move |eq| effects.into_iter().map(move |effect| Curves { volume, eq, effect }))
        })
    }

    #[test]
    fn le_linee_a_mano_cominciano_col_vecchio_e_finiscono_col_nuovo() {
        for c in all_curves() {
            let p = Transition { curves: Some(c), ..plan(Style::Blend) };
            let ([out, inc], [gone, stay]) = (automation(&p, 0.0), automation(&p, 1.0));
            assert!(out.volume > 0.99 && out.bass > 0.95 && inc.volume < 0.01, "{c:?}: {out:?} {inc:?}");
            let whole = |l: Lane| l.volume > 0.99 && l.bass > 0.99 && l.mid > 0.99 && l.treble > 0.99 && l.effect.abs() < 0.01;
            assert!(whole(stay) && gone.volume < 0.01, "{c:?}: {gone:?} {stay:?}");
        }
    }

    #[test]
    fn le_linee_a_mano_non_fanno_scatti() {
        for c in all_curves() {
            let style = if c.effect == Effect::Echo { Style::Echo } else { Style::Blend };
            let p = Transition { curves: Some(c), ..plan(style) };
            let out = render(Mixer::new(p, tone(300.0, 10.0), tone(440.0, 12.0), SR, 6 * SR as usize), 500);
            assert_eq!(out.len(), 18 * SR as usize, "{c:?}");
            assert!(out.iter().flatten().all(|v| v.is_finite() && v.abs() < 1.0), "{c:?}");
            let jump = out.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max);
            assert!(jump < 0.3, "{c:?}: scatto di {jump}");
        }
    }

    #[test]
    fn la_dissolvenza_tiene_il_volume() {
        let sr = SR as usize;
        let out = render(Mixer::new(plan(Style::Fade), tone(300.0, 10.0), tone(440.0, 12.0), SR, 6 * sr), 512);
        let (before, middle) = (rms(&out[sr..2 * sr]), rms(&out[15 * sr / 2..17 * sr / 2]));
        assert!((middle / before - 1.0).abs() < 0.05, "{before} → {middle}");
    }

    #[test]
    fn il_risultato_non_dipende_da_quanto_si_legge_alla_volta() {
        let make = || {
            let p = Transition { in_rate: 1.05, in_gain_db: 3.0, ..plan(Style::Blend) };
            Mixer::new(p, tone(300.0, 10.0), tone(440.0, 12.0), SR, 6 * SR as usize)
        };
        assert!(render(make(), 480) == render(make(), 777), "il risultato cambia");
    }

    #[test]
    fn la_velocita_cambia_ma_non_l_intonazione() {
        let sr = SR as usize;
        for (rate, length) in [(1.1, 25.55), (0.92, 26.36)] {
            let p = Transition { in_rate: rate, ..plan(Style::Blend) };
            let out = render(Mixer::new(p, tone(100.0, 10.0), tone(440.0, 20.0), SR, 6 * sr), 512);
            let hz = |x: &[Frame]| x.windows(2).filter(|w| w[0][0] < 0.0 && w[1][0] >= 0.0).count();
            // A mix quasi finito suona a un'altra velocità, dopo il ritorno a quella normale: sempre 440 Hz.
            for at in [9 * sr + sr / 2, 12 * sr] {
                assert!(hz(&out[at..at + sr]).abs_diff(440) <= 6, "{rate}: {} Hz", hz(&out[at..at + sr]));
            }
            // 4 s alla nuova velocità e 1 s di ritorno cambiano la durata del brano nuovo.
            assert!((out.len() as f64 / sr as f64 - length).abs() < 0.03, "{rate}: {}", out.len());
            let jump = out.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max);
            assert!(jump < 0.3, "{rate}: scatto di {jump}");
        }
    }

    #[test]
    fn due_brani_forti_non_distorcono() {
        let loud = |hz| {
            let mut t = tone(hz, 12.0);
            t.frames.iter_mut().for_each(|f| *f = f.map(|v| v * 3.2));
            t
        };
        let sr = SR as usize;
        let out = render(Mixer::new(plan(Style::Blend), loud(300.0), loud(440.0), SR, 6 * sr), 512);
        let peak = |x: &[Frame]| x.iter().map(|f| f[0].abs()).fold(0.0, f32::max);
        assert!(peak(&out[6 * sr..10 * sr]) <= crate::limit::CEILING + 1e-5);
        // Da solo il brano resta com'era.
        assert!(peak(&out[sr..5 * sr]) > 0.95);
    }
}
