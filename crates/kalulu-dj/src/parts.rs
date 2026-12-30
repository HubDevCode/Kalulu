//! Batteria, basso, strumenti e voce separati, per alzarli e abbassarli uno per uno durante il mix.

use crate::mix::{Frame, Source, part_levels};
use crate::plan::Transition;
use std::sync::Arc;

/// Nell'ordine: batteria, basso, strumenti, voce.
pub const PARTS: usize = 4;
pub const VOICE: usize = 3;

/// Un pezzo di brano diviso nelle sue parti. Sommate fanno di nuovo il brano.
pub struct Parts {
    /// Il primo istante è quello in cui il brano entra nella transizione.
    frames: [Vec<[i16; 2]>; PARTS],
}

impl Parts {
    /// `mix` è il brano intero; `parts` sono batteria, basso e voce. Gli strumenti sono quello che resta.
    pub fn new(mix: &[Frame], [drums, bass, voice]: [Vec<Frame>; 3]) -> Self {
        let small = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0) as i16;
        let n = mix.len().min(drums.len()).min(bass.len()).min(voice.len());
        let other = (0..n).map(|i| std::array::from_fn(|c| small(mix[i][c] - drums[i][c] - bass[i][c] - voice[i][c])));
        let pack = |v: &[Frame]| v[..n].iter().map(|f| f.map(small)).collect();
        Self { frames: [pack(&drums), pack(&bass), other.collect(), pack(&voice)] }
    }

    /// Un istante con ogni parte al suo volume. Fuori dal pezzo separato non c'è niente.
    pub fn blend(&self, at: usize, levels: &[f32; PARTS]) -> Option<Frame> {
        (at < self.len()).then(|| std::array::from_fn(|c| (0..PARTS).map(|p| f32::from(self.frames[p][at][c]) / 32768.0 * levels[p]).sum()))
    }

    /// Quanto suona ogni parte tra i due istanti, in dBFS: dice quali vale la pena usare.
    pub fn loudness(&self, from: usize, to: usize) -> [f64; PARTS] {
        let to = to.min(self.len());
        let from = from.min(to);
        std::array::from_fn(|p| {
            // Uno ogni quattro basta per misurare.
            let part = self.frames[p][from..to].iter().step_by(4);
            let n = (part.len() * 2).max(1) as f64;
            10.0 * (part.flatten().map(|&v| (f64::from(v) / 32768.0).powi(2)).sum::<f64>() / n).max(1e-9).log10()
        })
    }

    pub fn len(&self) -> usize {
        self.frames[0].len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Quanta parte del tempo si canta tra i due istanti, da 0 a 1.
    pub fn sung(&self, from: usize, to: usize) -> f64 {
        const WINDOW: usize = 12_000;
        let to = to.min(self.len());
        let from = from.min(to);
        let power = |part: usize, at: usize| {
            let w = &self.frames[part][at..(at + WINDOW).min(to)];
            w.iter().flatten().map(|&v| (f64::from(v) / 32768.0).powi(2)).sum::<f64>() / (w.len() * 2) as f64
        };
        let windows: Vec<usize> = (from..to).step_by(WINDOW).collect();
        let sung = windows.iter().filter(|&&at| {
            let voice = power(VOICE, at);
            // Sopra i -36 dB e non sepolta sotto al resto.
            voice > 2.5e-4 && voice > 0.02 * (0..VOICE).map(|p| power(p, at)).sum::<f64>()
        });
        sung.count() as f64 / windows.len().max(1) as f64
    }
}

/// Le parti di un brano e il volume con cui lo si sta leggendo.
pub type Part = (Arc<Parts>, f32);

/// Un brano che durante la transizione si può ascoltare a parti. Fuori da lì passa intatto.
pub struct Parted<S> {
    inner: S,
    parts: Option<Arc<Parts>>,
    /// Volume con cui la sorgente legge il brano: le parti vanno alla pari.
    gain: f32,
    plan: Transition,
    /// 0 il brano che esce, 1 quello che entra.
    deck: usize,
    rate: f64,
    /// Istanti letti; negativo prima della transizione.
    at: i64,
    levels: [f32; PARTS],
    /// Da 0, il brano com'è, a 1, le parti sommate.
    wet: f32,
}

impl<S> Parted<S> {
    pub fn new(inner: S, parts: Option<Part>, plan: Transition, deck: usize, rate: u32, at: i64) -> Self {
        let (parts, gain) = parts.filter(|p| plan.parts && !p.0.is_empty()).unzip();
        Self { inner, parts, gain: gain.unwrap_or(1.0), plan, deck, rate: f64::from(rate), at, levels: [1.0; PARTS], wet: 0.0 }
    }

    fn wanted(&self) -> [f32; PARTS] {
        let seconds = self.at as f64 / self.rate;
        let t = if self.deck == 0 { seconds } else { self.plan.in_delay + seconds / self.plan.in_rate };
        part_levels(&self.plan, t / self.plan.length)[self.deck].map(|v| v as f32)
    }
}

impl<S: Source> Source for Parted<S> {
    fn read(&mut self, out: &mut [Frame]) -> usize {
        const BLOCK: usize = 64;
        let n = self.inner.read(out);
        let Some(parts) = self.parts.clone() else { return n };
        // Le parti seguono il brano con un passaggio di pochi millesimi, che non si sente.
        let step = 1.0 / (0.01 * self.rate as f32);
        for block in out[..n].chunks_mut(BLOCK) {
            let wanted = self.wanted();
            let split = wanted.iter().any(|v| *v < 0.999);
            for f in block {
                let at = usize::try_from(self.at).ok().filter(|&i| i < parts.len());
                self.at += 1;
                for (level, w) in self.levels.iter_mut().zip(wanted) {
                    *level += (w - *level).clamp(-step, step);
                }
                let Some(at) = at else {
                    // Finite le parti resta quello che si sentirebbe alla fine: tutto o niente.
                    let level = self.levels[VOICE].min(self.levels[0]);
                    let level = if self.at > 0 { level } else { 1.0 };
                    *f = f.map(|v| v * level);
                    continue;
                };
                self.wet = (self.wet + if split { step } else { -step }).clamp(0.0, 1.0);
                if self.wet > 0.0 {
                    let sum: Frame = std::array::from_fn(|c| {
                        (0..PARTS).map(|p| f32::from(parts.frames[p][at][c]) / 32768.0 * self.levels[p]).sum::<f32>() * self.gain
                    });
                    *f = std::array::from_fn(|c| f[c] + (sum[c] - f[c]) * self.wet);
                }
            }
        }
        if self.at > parts.len() as i64 && self.levels == [1.0; PARTS] {
            self.parts = None;
        }
        n
    }
}
