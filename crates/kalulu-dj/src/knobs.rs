//! Le manopole di un canale: le stesse per la console dal vivo e per lo spartito di un remix.

use crate::color::Color;
use crate::mix::{BLOCK, Effects, Frame, NEUTRAL, Params};
use crate::parts::PARTS;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Knob {
    /// Da 0 a 1,5; 1 è com'è.
    Volume,
    /// Da -1, tutto ovattato, a 1, solo gli alti; 0 è spento.
    Filter,
    /// Bassi, medi e alti in dB, da -40 a 6.
    Low,
    Mid,
    High,
    /// Da 0 a 1: l'eco a tempo.
    Echo,
    /// Da 0 a 1: la stanza, senza bassi.
    Reverb,
    /// Da 0 a 1, un giro ogni quattro battute.
    Flanger,
    Phaser,
    /// Le parti separate, da 0 a 1,5.
    Drums,
    Bass,
    Other,
    Voice,
}

impl Knob {
    pub const ALL: [Knob; 13] = [
        Knob::Volume, Knob::Filter, Knob::Low, Knob::Mid, Knob::High, Knob::Echo, Knob::Reverb, Knob::Flanger, Knob::Phaser, Knob::Drums,
        Knob::Bass, Knob::Other, Knob::Voice,
    ];

    /// Dove sta quando non si tocca.
    pub fn rest(self) -> f64 {
        match self {
            Knob::Filter | Knob::Low | Knob::Mid | Knob::High | Knob::Echo | Knob::Reverb | Knob::Flanger | Knob::Phaser => 0.0,
            _ => 1.0,
        }
    }

    pub fn limit(self, v: f64) -> f64 {
        let v = if v.is_finite() { v } else { self.rest() };
        match self {
            Knob::Filter => v.clamp(-1.0, 1.0),
            Knob::Low | Knob::Mid | Knob::High => v.clamp(-40.0, 6.0),
            Knob::Echo | Knob::Reverb | Knob::Flanger | Knob::Phaser => v.clamp(0.0, 1.0),
            _ => v.clamp(0.0, 1.5),
        }
    }

    pub fn is_part(self) -> bool {
        self as usize >= Knob::Drums as usize
    }
}

/// Una curva disegnata punto per punto: battito e valore. Tra un punto e l'altro è dritta.
pub type Line = Vec<[f64; 2]>;

/// Il valore di una curva a un battito.
pub(crate) fn along(line: &[[f64; 2]], beat: f64) -> Option<f64> {
    let first = line.first()?;
    if beat <= first[0] {
        return Some(first[1]);
    }
    let next = line.iter().position(|p| p[0] > beat);
    let Some(i) = next else { return line.last().map(|p| p[1]) };
    let (a, b) = (line[i - 1], line[i]);
    Some(a[1] + (b[1] - a[1]) * (beat - a[0]) / (b[0] - a[0]).max(1e-9))
}

/// Dove sta ogni manopola.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Levels(pub [f64; Knob::ALL.len()]);

impl Default for Levels {
    fn default() -> Self {
        Self(Knob::ALL.map(Knob::rest))
    }
}

impl Levels {
    pub fn get(&self, knob: Knob) -> f64 {
        self.0[knob as usize]
    }

    pub fn set(&mut self, knob: Knob, v: f64) {
        self.0[knob as usize] = knob.limit(v);
    }

    pub fn parts(&self) -> [f32; PARTS] {
        [Knob::Drums, Knob::Bass, Knob::Other, Knob::Voice].map(|k| self.get(k) as f32)
    }

    /// Le parti sono tutte al loro posto: il brano com'è.
    pub fn whole(&self) -> bool {
        self.parts().iter().all(|v| (v - 1.0).abs() < 1e-3)
    }

    /// Volume, filtri ed eco non fanno niente.
    pub fn plain(&self) -> bool {
        Knob::ALL.iter().filter(|k| !k.is_part()).all(|k| (self.get(*k) - k.rest()).abs() < 1e-4)
    }
}

/// Il canale che esegue volume, filtri ed eco.
pub(crate) struct Channel {
    fx: Effects,
    color: Color,
    gain: f64,
    /// Istanti in cui l'eco deve ancora spegnersi.
    tail: usize,
    length: usize,
    idle: bool,
}

impl Channel {
    pub fn new(sr: f64, beat: f64) -> Self {
        let beat = if beat > 0.0 { beat } else { 0.5 };
        Self { fx: Effects::new(sr, beat), color: Color::new(sr, beat), gain: 1.0, tail: 0, length: (beat * 10.0 * sr) as usize, idle: true }
    }

    /// Quanto dura ancora ciò che eco e riverbero stanno ripetendo.
    pub fn ringing(&self) -> usize {
        self.tail.max(self.color.ringing())
    }

    /// `levels` vale per il pezzo dato, di al massimo [`BLOCK`] istanti.
    pub fn process(&mut self, frames: &mut [Frame], levels: &Levels) {
        debug_assert!(frames.len() <= BLOCK);
        let echo = levels.get(Knob::Echo);
        self.tail = if echo > 0.0 { self.length } else { self.tail.saturating_sub(frames.len()) };
        let plain = levels.plain() && self.ringing() == 0 && (self.gain - 1.0).abs() < 1e-6;
        if plain && self.idle {
            return;
        }
        self.idle = plain;
        let filter = levels.get(Knob::Filter);
        self.fx.set(Params {
            bass_db: levels.get(Knob::Low),
            mid_db: levels.get(Knob::Mid),
            treble_db: levels.get(Knob::High),
            high_pass: if filter > 0.005 { 20.0 * 200f64.powf(filter) } else { 0.0 },
            low_pass: if filter < -0.005 { 18_000.0 * 90f64.powf(filter) } else { 0.0 },
            echo_send: 0.8 * echo,
            echo_feedback: if self.tail > 0 { 0.55 } else { 0.0 },
            ..NEUTRAL
        });
        // Il volume agisce prima dell'eco: abbassandolo la coda resta.
        let (from, to) = (self.gain, levels.get(Knob::Volume));
        let n = frames.len().max(1) as f64;
        for (i, f) in frames.iter_mut().enumerate() {
            let g = (from + (to - from) * (i + 1) as f64 / n) as f32;
            *f = self.fx.process(f.map(|v| v * g)).map(|v| v as f32);
        }
        self.color.process(frames, levels.get(Knob::Reverb), levels.get(Knob::Flanger), levels.get(Knob::Phaser));
        self.gain = to;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_goes_straight_between_points() {
        let line = vec![[0.0, 0.0], [4.0, 1.0], [8.0, 0.5]];
        assert_eq!([-1.0, 2.0, 6.0, 99.0].map(|b| along(&line, b).unwrap()), [0.0, 0.5, 0.75, 0.5]);
        assert_eq!(along(&[], 1.0), None);
    }

    #[test]
    fn at_rest_it_touches_nothing_and_the_echo_outlives_the_song() {
        let mut channel = Channel::new(48_000.0, 0.5);
        let mut levels = Levels::default();
        let mut block = [[0.5f32, -0.5]; BLOCK];
        channel.process(&mut block, &levels);
        assert_eq!(block, [[0.5, -0.5]; BLOCK]);
        levels.set(Knob::Echo, 1.0);
        for _ in 0..400 {
            channel.process(&mut [[0.5, -0.5]; BLOCK], &levels);
        }
        levels.set(Knob::Echo, 0.0);
        levels.set(Knob::Volume, 0.0);
        let mut loud = 0.0f32;
        for _ in 0..200 {
            let mut block = [[0.5f32, -0.5]; BLOCK];
            channel.process(&mut block, &levels);
            loud = block.iter().fold(loud, |m, f| m.max(f[0].abs()));
        }
        assert!(loud > 0.05 && channel.ringing() > 0, "{loud}");
    }
}
