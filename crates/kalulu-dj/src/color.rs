//! Gli effetti che danno colore: riverbero, flanger e phaser. Da spenti non toccano niente.

use std::f64::consts::PI;

/// Un ritardo che ripete e si smorza: otto insieme fanno la stanza.
struct Comb {
    line: Vec<f32>,
    at: usize,
    dull: f32,
}

impl Comb {
    fn process(&mut self, v: f32) -> f32 {
        let out = self.line[self.at];
        self.dull = out * 0.75 + self.dull * 0.25;
        self.line[self.at] = v + self.dull * 0.82;
        self.at = (self.at + 1) % self.line.len();
        out
    }
}

struct AllPass {
    line: Vec<f32>,
    at: usize,
}

impl AllPass {
    fn process(&mut self, v: f32) -> f32 {
        let old = self.line[self.at];
        self.line[self.at] = v + old * 0.5;
        self.at = (self.at + 1) % self.line.len();
        old - v
    }
}

/// La stanza di Schroeder e Moorer, con le misure di Freeverb. I bassi restano fuori, o impasterebbero la cassa.
struct Reverb {
    combs: [Vec<Comb>; 2],
    passes: [Vec<AllPass>; 2],
    low: f32,
    cut: f32,
}

impl Reverb {
    fn new(sr: f64) -> Self {
        const COMBS: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
        const PASSES: [usize; 4] = [556, 441, 341, 225];
        let size = |n: usize, side: usize| (((n + side * 23) as f64 * sr / 44_100.0) as usize).max(1);
        Self {
            combs: [0, 1].map(|s| COMBS.iter().map(|n| Comb { line: vec![0.0; size(*n, s)], at: 0, dull: 0.0 }).collect()),
            passes: [0, 1].map(|s| PASSES.iter().map(|n| AllPass { line: vec![0.0; size(*n, s)], at: 0 }).collect()),
            low: 0.0,
            cut: (1.0 - (-2.0 * PI * 250.0 / sr).exp()) as f32,
        }
    }

    fn process(&mut self, s: [f32; 2]) -> [f32; 2] {
        let mono = (s[0] + s[1]) * 0.5;
        self.low += self.cut * (mono - self.low);
        let v = (mono - self.low) * 0.05;
        std::array::from_fn(|c| {
            let sum = self.combs[c].iter_mut().map(|k| k.process(v)).sum::<f32>();
            self.passes[c].iter_mut().fold(sum, |v, p| p.process(v))
        })
    }
}

/// Il brano sommato a sé stesso in ritardo di pochi millesimi: il suono «a getto».
struct Flanger {
    line: Vec<[f32; 2]>,
    at: usize,
}

impl Flanger {
    fn process(&mut self, s: [f32; 2], sweep: f64, sr: f64) -> [f32; 2] {
        let delay = ((0.0006 + 0.0044 * sweep) * sr).max(1.0);
        let n = self.line.len();
        let (whole, k) = (delay as usize, delay.fract() as f32);
        let (a, b) = (self.line[(self.at + n - whole) % n], self.line[(self.at + n - whole - 1) % n]);
        let late: [f32; 2] = std::array::from_fn(|c| a[c] + (b[c] - a[c]) * k);
        self.line[self.at] = std::array::from_fn(|c| s[c] + late[c] * 0.45);
        self.at = (self.at + 1) % n;
        late
    }
}

/// Sei passaggi che spostano la fase: più morbido del flanger.
#[derive(Default)]
struct Phaser {
    memory: [[f32; 2]; 6],
    last: [f32; 2],
}

impl Phaser {
    fn process(&mut self, s: [f32; 2], k: f32) -> [f32; 2] {
        let mut v: [f32; 2] = std::array::from_fn(|c| s[c] + self.last[c] * 0.35);
        for m in &mut self.memory {
            for c in 0..2 {
                let out = m[c] - k * v[c];
                m[c] = v[c] + k * out;
                v[c] = out;
            }
        }
        self.last = v;
        v
    }
}

/// Quanto ci mette la stanza a tacere, in secondi.
const ROOM: f64 = 2.5;

pub(crate) struct Color {
    sr: f64,
    /// Istanti di un giro di flanger e phaser: sedici battiti, così il movimento segue la frase.
    turn: f64,
    clock: f64,
    reverb: Option<Box<Reverb>>,
    flanger: Option<Flanger>,
    phaser: Option<Phaser>,
    tail: usize,
}

impl Color {
    pub fn new(sr: f64, beat: f64) -> Self {
        Self { sr, turn: (16.0 * beat * sr).max(1.0), clock: 0.0, reverb: None, flanger: None, phaser: None, tail: 0 }
    }

    pub fn ringing(&self) -> usize {
        self.tail
    }

    /// I tre valori vanno da 0 a 1 e valgono per tutto il pezzo.
    pub fn process(&mut self, frames: &mut [[f32; 2]], reverb: f64, flanger: f64, phaser: f64) {
        self.tail = if reverb > 0.0 { (ROOM * self.sr) as usize } else { self.tail.saturating_sub(frames.len()) };
        if self.tail == 0 {
            self.reverb = None;
        }
        if flanger <= 0.0 {
            self.flanger = None;
        }
        if phaser <= 0.0 {
            self.phaser = None;
        }
        let moving = flanger > 0.0 || phaser > 0.0;
        if !moving {
            self.clock = 0.0;
        }
        if !moving && self.tail == 0 {
            return;
        }
        // Parte dal punto più alto e ci torna dopo un giro intero.
        let sweep = 0.5 + 0.5 * (2.0 * PI * self.clock / self.turn).cos();
        if flanger > 0.0 {
            let line = self.flanger.get_or_insert_with(|| Flanger { line: vec![[0.0; 2]; (0.006 * self.sr) as usize + 4], at: 0 });
            let wet = 0.7 * flanger as f32;
            for (i, f) in frames.iter_mut().enumerate() {
                let sweep = 0.5 + 0.5 * (2.0 * PI * (self.clock + i as f64) / self.turn).cos();
                let late = line.process(*f, sweep, self.sr);
                *f = std::array::from_fn(|c| (f[c] + late[c] * wet) / (1.0 + 0.6 * wet));
            }
        }
        if phaser > 0.0 {
            let stages = self.phaser.get_or_insert_with(Phaser::default);
            let hz = (250.0 * 14f64.powf(sweep)).min(self.sr * 0.4);
            let tan = (PI * hz / self.sr).tan();
            let k = ((1.0 - tan) / (1.0 + tan)) as f32;
            let wet = 0.8 * phaser as f32;
            for f in frames.iter_mut() {
                let turned = stages.process(*f, k);
                *f = std::array::from_fn(|c| (f[c] + turned[c] * wet) / (1.0 + 0.6 * wet));
            }
        }
        if self.tail > 0 {
            let sr = self.sr;
            let room = self.reverb.get_or_insert_with(|| Box::new(Reverb::new(sr)));
            // Tolto l'effetto, la stanza finisce di suonare da sola.
            let (send, dry) = (reverb as f32, 1.0 - 0.45 * reverb as f32);
            for f in frames.iter_mut() {
                let wet = room.process(f.map(|v| v * send));
                *f = std::array::from_fn(|c| f[c] * dry + wet[c]);
            }
        }
        self.clock += frames.len() as f64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    fn noise(n: usize) -> Vec<[f32; 2]> {
        let mut x = 1u32;
        (0..n)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                [((x >> 16) as f32 / 65_536.0 - 0.5) * 0.6; 2]
            })
            .collect()
    }

    fn rms(v: &[[f32; 2]]) -> f32 {
        (v.iter().map(|f| f[0] * f[0]).sum::<f32>() / v.len() as f32).sqrt()
    }

    #[test]
    fn at_rest_nothing_changes_and_at_full_the_volume_stays_sane() {
        let song = noise(96_000);
        for (r, f, p) in [(0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)] {
            let mut color = Color::new(SR, 0.5);
            let mut out = song.clone();
            out.chunks_mut(64).for_each(|b| color.process(b, r, f, p));
            if r + f + p == 0.0 {
                assert_eq!(out, song);
                continue;
            }
            let ratio = rms(&out[48_000..]) / rms(&song[48_000..]);
            assert!(out.iter().all(|f| f[0].is_finite()) && (0.6..1.6).contains(&ratio), "{r} {f} {p}: {ratio}");
            assert!(out != song);
        }
    }

    #[test]
    fn the_room_outlives_the_song_and_then_goes_silent() {
        let mut color = Color::new(SR, 0.5);
        noise(48_000).chunks_mut(64).for_each(|b| color.process(b, 1.0, 0.0, 0.0));
        let mut after = vec![[0.0f32; 2]; 48_000 * 3];
        after.chunks_mut(64).for_each(|b| color.process(b, 0.0, 0.0, 0.0));
        assert!(rms(&after[..9_600]) > 0.01, "{}", rms(&after[..9_600]));
        assert!(color.ringing() == 0 && rms(&after[48_000 * 5 / 2 - 2_000..]) < 0.002);
    }
}
