//! Il polso della musica: quanto battono i bassi e quanto sono alte le frequenze, immagine per immagine.

use kalulu_player::RATE;
use rustfft::{FftPlanner, num_complex::Complex};
use std::f32::consts::TAU;

/// Immagini al secondo, qui e nei video.
pub(crate) const FPS: u32 = 30;
pub(crate) const BANDS: usize = 32;
const WINDOW: usize = 2048;

#[derive(Clone, Default)]
pub struct Pulse {
    beats: Vec<f32>,
    bands: Vec<[f32; BANDS]>,
}

impl Pulse {
    pub fn of(sound: &[[f32; 2]]) -> Self {
        let step = (RATE / FPS) as usize;
        let fft = FftPlanner::new().plan_fft_forward(WINDOW);
        let window: Vec<f32> = (0..WINDOW).map(|i| 0.5 - 0.5 * (i as f32 / WINDOW as f32 * TAU).cos()).collect();
        // Dai bassi agli acuti, a passi uguali per l'orecchio.
        let edge = |i: usize| ((45.0 * (260.0f32).powf(i as f32 / BANDS as f32)) / (RATE as f32 / WINDOW as f32)) as usize;
        let mut bands: Vec<[f32; BANDS]> = Vec::with_capacity(sound.len() / step + 1);
        let mut buffer = vec![Complex::new(0.0, 0.0); WINDOW];
        for from in (0..sound.len()).step_by(step) {
            for (i, to) in buffer.iter_mut().enumerate() {
                // La finestra sta a cavallo dell'istante: il colpo non si vede prima di sentirlo.
                let s = (from + i).checked_sub(WINDOW / 2).and_then(|at| sound.get(at)).map_or(0.0, |s| (s[0] + s[1]) * 0.5);
                *to = Complex::new(s * window[i], 0.0);
            }
            fft.process(&mut buffer);
            bands.push(std::array::from_fn(|b| {
                let (low, high) = (edge(b).max(1), edge(b + 1).max(edge(b).max(1) + 1));
                let power = buffer[low..high].iter().map(|c| c.norm()).fold(0.0, f32::max);
                // Gli acuti hanno meno forza ma si sentono: li si alza un po'.
                (power * (1.0 + b as f32 * 0.16)).max(1e-6).log10()
            }));
        }
        let top = bands.iter().flatten().copied().fold(-1.0, f32::max);
        let mut held = [0.0f32; BANDS];
        for frame in &mut bands {
            for (v, held) in frame.iter_mut().zip(&mut held) {
                // Sale subito e scende piano.
                let level = ((*v - top + 2.4) / 2.4).clamp(0.0, 1.0);
                *held = level.max(*held * 0.86);
                *v = *held;
            }
        }
        // Il colpo è quanto i bassi superano la loro media di poco prima.
        let low: Vec<f32> = bands.iter().map(|b| b[..6].iter().sum::<f32>() / 6.0).collect();
        let mut force = 0.0f32;
        let beats = (0..low.len())
            .map(|i| {
                let before = &low[i.saturating_sub(12)..=i];
                let mean = before.iter().sum::<f32>() / before.len() as f32;
                force = (force * 0.82).max(((low[i] - mean) * 5.0).clamp(0.0, 1.0));
                force
            })
            .collect();
        Self { beats, bands }
    }

    fn at(&self, t: f32) -> (usize, usize, f32) {
        let place = (t * FPS as f32).max(0.0);
        let last = self.beats.len().saturating_sub(1);
        ((place as usize).min(last), (place as usize + 1).min(last), place.fract())
    }

    /// Quanto batte dopo `t` secondi, da 0 a 1.
    pub fn beat(&self, t: f32) -> f32 {
        let (a, b, part) = self.at(t);
        self.beats.get(a).map_or(0.0, |v| v + (self.beats[b] - v) * part)
    }

    /// Le frequenze; senza musica un'onda piccola, così il disegno non resta piatto.
    pub(crate) fn bands(&self, t: f32) -> [f32; BANDS] {
        let (a, b, part) = self.at(t);
        match self.bands.get(a) {
            Some(one) => std::array::from_fn(|i| one[i] + (self.bands[b][i] - one[i]) * part),
            None => std::array::from_fn(|i| 0.3 + 0.2 * (t * 2.4 + i as f32 * 0.7).sin()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kick_is_felt_and_silence_is_not() {
        // Un colpo basso ogni mezzo secondo.
        let sound: Vec<[f32; 2]> = (0..RATE * 3)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let since = t % 0.5;
                [(TAU * 60.0 * t).sin() * (-since * 14.0).exp() * 0.8; 2]
            })
            .collect();
        let pulse = Pulse::of(&sound);
        let on = pulse.beat(1.55);
        let off = pulse.beat(1.46);
        assert!(on > 0.4 && on > off * 1.6, "{on} {off}");
        assert!(pulse.bands(1.0)[2] > pulse.bands(1.0)[28]);
        let calm = Pulse::of(&vec![[0.0; 2]; RATE as usize]);
        assert!(calm.beat(0.5) == 0.0);
        assert_eq!(Pulse::default().beat(3.0), 0.0);
    }
}
