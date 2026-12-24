//! Velocità e tonalità, ognuna senza toccare l'altra.

use crate::decoder::RATE;
use kalulu_dj::Frame;

pub const RANGE: (f64, f64) = (0.5, 2.0);
/// Lunghezza di ogni pezzo e quanto lo si può spostare per farlo combaciare: 20 e 10 ms.
const HOP: usize = RATE as usize / 50;
const SEARCH: usize = RATE as usize / 100;

/// Taglia l'audio a pezzi e li riattacca dove combaciano; per la tonalità lo rilegge più in fretta.
pub(crate) struct Stretch {
    speed: f64,
    pitch: f64,
    input: Vec<Frame>,
    /// Punto dell'audio in ingresso da cui prendere il prossimo pezzo.
    at: f64,
    tail: Vec<Frame>,
    stretched: Vec<Frame>,
    read: f64,
}

impl Stretch {
    /// `None` se non c'è niente da cambiare.
    pub fn new(speed: f64, pitch: f64) -> Option<Self> {
        let fix = |x: f64| {
            if x.is_finite() {
                x.clamp(RANGE.0, RANGE.1)
            } else {
                1.0
            }
        };
        let (speed, pitch) = (fix(speed), fix(pitch));
        let same = (speed - 1.0).abs() < 1e-3 && (pitch - 1.0).abs() < 1e-3;
        (!same).then(|| Self {
            speed,
            pitch,
            input: Vec::new(),
            at: SEARCH as f64,
            tail: Vec::new(),
            stretched: vec![[0.0; 2]],
            read: 1.0,
        })
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    pub fn pitch(&self) -> f64 {
        self.pitch
    }

    /// Istanti già presi ma non ancora usciti.
    pub fn pending(&self) -> u64 {
        self.input.len().saturating_sub(self.at as usize) as u64
    }

    pub fn push(&mut self, block: &[Frame], out: &mut Vec<Frame>) {
        self.input.extend_from_slice(block);
        let rate = self.speed / self.pitch;
        if (rate - 1.0).abs() < 1e-3 {
            // Velocità e tonalità insieme, come un disco: basta rileggere.
            self.stretched.append(&mut self.input);
            self.at = 0.0;
        } else {
            while self.at as usize + SEARCH + 2 * HOP <= self.input.len() {
                self.step(rate);
            }
        }
        self.resample(out);
    }

    /// Quello che resta alla fine della musica.
    pub fn finish(&mut self, out: &mut Vec<Frame>) {
        if self.pending() > 0 {
            self.push(&vec![[0.0; 2]; 2 * HOP + SEARCH], out);
        }
    }

    fn step(&mut self, rate: f64) {
        let ideal = self.at as usize;
        let start = if self.tail.is_empty() {
            ideal
        } else {
            self.best(ideal)
        };
        for i in 0..HOP {
            let new = self.input[start + i];
            let mix = i as f32 / HOP as f32;
            let old = self.tail.get(i).copied().unwrap_or(new);
            self.stretched
                .push([0, 1].map(|c| old[c] * (1.0 - mix) + new[c] * mix));
        }
        self.tail.clear();
        self.tail
            .extend_from_slice(&self.input[start + HOP..start + 2 * HOP]);
        self.at += HOP as f64 * rate;
        let old = (self.at as usize)
            .saturating_sub(SEARCH)
            .min(self.input.len());
        self.input.drain(..old);
        self.at -= old as f64;
    }

    /// Il punto vicino a `ideal` che continua meglio il pezzo precedente.
    fn best(&self, ideal: usize) -> usize {
        let score = |start: usize, step: usize| {
            let (mut dot, mut power) = (0f32, 1e-9f32);
            for i in (0..HOP).step_by(step) {
                let (a, b) = (self.tail[i], self.input[start + i]);
                let (a, b) = (a[0] + a[1], b[0] + b[1]);
                dot += a * b;
                power += b * b;
            }
            dot / power.sqrt()
        };
        let top = |points: &mut dyn Iterator<Item = usize>, step| {
            points
                .map(|p| (score(p, step), p))
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .map_or(ideal, |b| b.1)
        };
        let low = ideal.saturating_sub(SEARCH);
        let near = top(&mut (low..=ideal + SEARCH).step_by(4), 4);
        top(
            &mut (near.saturating_sub(3).max(low)..=(near + 3).min(ideal + SEARCH)),
            2,
        )
    }

    fn resample(&mut self, out: &mut Vec<Frame>) {
        while self.read as usize + 2 < self.stretched.len() {
            let i = self.read as usize;
            let t = (self.read - i as f64) as f32;
            let p = &self.stretched[i - 1..i + 3];
            out.push([0, 1].map(|c| {
                let (a, b, d, e) = (p[0][c], p[1][c], p[2][c], p[3][c]);
                b + 0.5
                    * t
                    * (d - a + t * (2.0 * a - 5.0 * b + 4.0 * d - e + t * (3.0 * (b - d) + e - a)))
            }));
            self.read += self.pitch;
        }
        let used = (self.read as usize - 1).min(self.stretched.len());
        self.stretched.drain(..used);
        self.read -= used as f64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Durata e frequenza di un suono puro dopo il cambio.
    fn measure(speed: f64, pitch: f64) -> (f64, f64) {
        let mut stretch = Stretch::new(speed, pitch).unwrap();
        let tone: Vec<Frame> = (0..RATE * 2)
            .map(|i| {
                [(f64::from(i) * 440.0 * std::f64::consts::TAU / f64::from(RATE)).sin() as f32
                    * 0.5; 2]
            })
            .collect();
        let mut out = Vec::new();
        tone.chunks(512).for_each(|b| stretch.push(b, &mut out));
        let step = out
            .windows(2)
            .map(|w| (w[1][0] - w[0][0]).abs())
            .fold(0.0, f32::max);
        assert!(step < 0.08, "schiocco: {step}");
        let part = &out[out.len() / 4..out.len() / 4 * 3];
        let ups = part
            .windows(2)
            .filter(|w| w[0][0] < 0.0 && w[1][0] >= 0.0)
            .count();
        (
            out.len() as f64 / f64::from(RATE),
            ups as f64 * f64::from(RATE) / part.len() as f64,
        )
    }

    #[test]
    fn velocita_e_tonalita_separate() {
        for (speed, pitch) in [
            (1.5, 1.0),
            (0.7, 1.0),
            (1.0, 1.25),
            (1.0, 0.8),
            (1.2, 1.2),
            (2.0, 0.5),
        ] {
            let (length, frequency) = measure(speed, pitch);
            assert!(
                (length * speed - 2.0).abs() < 0.12,
                "{speed} {pitch}: dura {length}"
            );
            assert!(
                (frequency / (440.0 * pitch) - 1.0).abs() < 0.015,
                "{speed} {pitch}: {frequency} Hz"
            );
        }
        assert!(Stretch::new(1.0, 1.0).is_none());
    }
}
