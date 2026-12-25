//! Gli effetti sonori: ognuno segue ciò che si vede. Sono fruscii, colpi morbidi e schiocchi fatti di solo
//! rumore filtrato, senza note: così non stonano con nessuna canzone.

use crate::cards::{Answer, Card, RACE_END, SHELF_END, row_time};
use crate::motion::{GRAND, chance, emphasized, hump, mix, part, soft};
use crate::show::Passage;
use crate::tale::{Tale, thousands};
use std::f32::consts::{PI, TAU};

pub const RATE: f32 = 48_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sound {
    /// Un gran soffio che passa: la forma che si apre.
    Whoosh,
    /// Cinque lame, una dopo l'altra.
    Blades,
    /// Qualcosa che arriva da lontano e ti supera.
    Flyby,
    /// Una porta pesante, con il suo tonfo.
    Door,
    /// Un giro veloce nell'aria.
    Swish,
    /// Aria lenta, che accompagna.
    Air,
    /// Un vento basso che sale: il tunnel, la città.
    Rise,
    /// Lo scatto di una ruota dentata.
    Tick,
    /// Un foglio che gira.
    Paper,
    /// Una cosa pesante che si posa.
    Thud,
    /// Coriandoli: uno scoppio di carta e tanti pezzettini.
    Pop,
    /// La puntina che scende sul vinile.
    Needle,
}

impl Sound {
    pub const ALL: [Self; 12] =
        [Self::Whoosh, Self::Blades, Self::Flyby, Self::Door, Self::Swish, Self::Air, Self::Rise, Self::Tick, Self::Paper, Self::Thud, Self::Pop, Self::Needle];
}

/// Un effetto da far sentire: quando, quanto forte e da che parte (-1 sinistra, 1 destra).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cue {
    pub at: f32,
    pub sound: Sound,
    pub gain: f32,
    pub pan: f32,
}

impl Cue {
    pub fn new(at: f32, sound: Sound, gain: f32, pan: f32) -> Self {
        Self { at, sound, gain, pan }
    }

    /// Quanto va in ogni orecchio.
    pub fn sides(&self) -> [f32; 2] {
        let angle = (self.pan.clamp(-1.0, 1.0) + 1.0) * PI / 4.0;
        [angle.cos() * self.gain * 1.2, angle.sin() * self.gain * 1.2]
    }
}

/// La molla lunga arriva al suo posto dopo tanto.
const LAND: f32 = 0.52;

/// Gli istanti in cui una cosa che si muove passa per un numero intero, mai troppo fitti.
fn clicks(from: f32, to: f32, least: f32, of: impl Fn(f32) -> f32) -> Vec<f32> {
    let mut all: Vec<f32> = Vec::new();
    let mut before = of(from).floor();
    let mut t = from;
    while t < to {
        t += 1.0 / 240.0;
        let now = of(t).floor();
        if now != before && all.last().is_none_or(|last| t - last >= least) {
            all.push(t);
        }
        before = now;
    }
    all
}

/// La colonna degli effetti di una scheda, con gli stessi tempi della sua scena.
pub fn cues(card: Card, tale: &Tale) -> Vec<Cue> {
    use Sound::*;
    let mut all: Vec<Cue> = Vec::new();
    let mut put = |at: f32, sound: Sound, gain: f32, pan: f32| all.push(Cue::new(at, sound, gain, pan));
    match card {
        Card::Open => {
            put(0.05, Rise, 0.8, 0.0);
            for i in 0..4 {
                put(0.25 + i as f32 * 0.13 + LAND, Thud, 0.8, -0.5 + i as f32 * 0.33);
            }
            // Il coniglio salta sulle cifre.
            put(2.5, Thud, 0.45, 0.0);
            put(2.44, Swish, 0.3, 0.0);
        }
        Card::Minutes => {
            let number = thousands(if tale.minutes > 0 { tale.minutes } else { tale.plays.into() });
            let digits: Vec<f32> = number.chars().filter_map(|c| c.to_digit(10)).map(|d| d as f32).collect();
            for (i, value) in digits.iter().enumerate() {
                let start = 0.35 + i as f32 * 0.16;
                let pan = if digits.len() > 1 { i as f32 / (digits.len() - 1) as f32 * 1.2 - 0.6 } else { 0.0 };
                // Ogni ruota scatta a ogni cifra che passa davanti.
                let turn = |t: f32| value - (1.0 - GRAND.at(t - start)) * (12.0 + 5.0 * i as f32) + 0.5;
                for at in clicks(start, start + 1.1, 0.034, turn) {
                    put(at, Tick, 0.28 + 0.12 * chance((at * 997.0) as u32), pan);
                }
                put(start + LAND + 0.02, Tick, 0.8, pan);
            }
            put(0.35 + (digits.len() - 1) as f32 * 0.16 + LAND + 0.05, Thud, 0.7, 0.0);
        }
        Card::First => {
            let month = tale.first.as_ref().map_or(0, |f| crate::tale::month_day(tale.year, f.1).0);
            let count = 12 - month;
            for i in 0..count {
                put(0.5 + i as f32 * 1.1 / count as f32, Paper, 0.55, 0.3 * (i as f32 % 2.0 - 0.5));
            }
            put(1.8, Swish, 0.6, 0.3);
            put(1.8 + LAND, Thud, 0.5, 0.2);
        }
        Card::Quiz => {
            for i in 0..4 {
                put(0.55 + i as f32 * 0.09, Swish, 0.35, if i % 2 == 0 { -0.5 } else { 0.5 });
            }
            // Il tempo stringe: un orologio, piano.
            for i in 0..8 {
                put(8.0 + i as f32 * 0.5, Tick, 0.25 + 0.05 * i as f32, if i % 2 == 0 { -0.2 } else { 0.2 });
            }
        }
        Card::TopSong => {
            put(0.1, Swish, 0.35, -0.3);
            put(0.85, Swish, 0.45, 0.3);
            put(1.3, Whoosh, 0.7, 0.0);
            put(1.45, Pop, 1.0, 0.0);
            put(2.45, Needle, 0.8, 0.35);
        }
        Card::Songs => {
            let count = tale.songs.len().min(5);
            for i in 0..count {
                let at = row_time(i, count);
                put(at, Swish, 0.45, -0.3);
                put(at + 0.3, Thud, 0.45 + 0.12 * (count - i) as f32 / count as f32, -0.3);
            }
            put(row_time(0, count) + 0.2, Pop, 0.75, -0.3);
        }
        Card::Race => {
            let (from, to) = tale.months;
            let at = |t: f32| soft(t, 0.9, RACE_END - 0.2) * (to - from) as f32 + 0.5;
            for at in clicks(0.9, RACE_END, 0.08, at) {
                put(at, Tick, 0.55, 0.4);
            }
            put(0.2, Air, 0.4, -0.2);
            put(RACE_END, Swish, 0.6, 0.3);
            put(RACE_END + 0.55, Pop, 0.9, 0.0);
        }
        Card::TopArtist => {
            put(0.1, Flyby, 0.6, 0.0);
            put(0.1 + LAND, Thud, 0.8, 0.0);
            // A ogni cambio di forma un soffio appena.
            for i in 1..5 {
                put(i as f32 * 1.7, Swish, 0.18, 0.4 * (i as f32 % 2.0 - 0.5));
            }
        }
        Card::World => {
            put(0.1, Air, 0.7, 0.0);
            for i in 0..9 {
                put(0.3 + i as f32 * 0.09, Swish, 0.16, chance(i * 7 + 3) * 1.4 - 0.7);
            }
        }
        Card::Back => {
            put(0.35, Flyby, 0.5, 0.7);
            put(1.15, Whoosh, 0.6, -0.5);
            put(1.94, Thud, 1.0, 0.0);
            put(2.0, Pop, 0.6, 0.0);
        }
        Card::Albums => {
            let count = tale.albums.len();
            for k in 0..count - 1 {
                put(1.12 + k as f32 * (SHELF_END - 1.5) / (count - 1) as f32, Paper, 0.6, 0.35);
            }
            put(SHELF_END - 0.1, Swish, 0.6, 0.0);
            put(SHELF_END + 0.05, Pop, 0.85, 0.0);
        }
        Card::City => {
            put(0.1, Rise, 0.7, 0.0);
            let months = tale.months.1 - tale.months.0 + 1;
            for i in 0..months {
                put(0.5 + i as f32 * 0.075, Tick, 0.3, chance(i as u32 + 60) - 0.5);
            }
            put(1.6, Swish, 0.5, 0.2);
            put(1.85, Thud, 0.7, 0.2);
        }
        Card::Streak => {
            let digits = tale.streak.map_or(1, |(a, b)| (b - a + 1).to_string().len());
            for i in 0..digits {
                put(0.2 + i as f32 * 0.12 + LAND, Thud, 0.8, i as f32 * 0.4 - 0.4);
            }
            // Il nastro fa due giri e mezzo.
            for i in 0..3 {
                put(0.7 + i as f32 * 0.62, Whoosh, 0.35, if i % 2 == 0 { -0.6 } else { 0.6 });
            }
        }
        Card::Moment => {
            for h in 0..24 {
                put(0.6 + h as f32 * 0.035, Tick, 0.16 + 0.2 * tale.hours[h] as f32 / tale.hours.iter().max().copied().unwrap_or(1).max(1) as f32, (h as f32 / 24.0 * TAU).sin() * 0.7);
            }
            put(0.95, Air, 0.6, 0.3);
        }
        Card::Age => {
            let steps = tale.age.map_or(1, |a| (tale.year - a.average).max(0).clamp(1, 11)) as f32;
            for (i, at) in clicks(0.2, 2.5, 0.07, |t| emphasized(part(t, 0.2, 2.5)) * steps).into_iter().enumerate() {
                put(at, Swish, 0.4, if i % 2 == 0 { -0.7 } else { 0.7 });
            }
            put(2.2 + LAND, Thud, 0.9, -0.2);
            put(2.32 + LAND, Thud, 0.8, 0.2);
            put(2.65, Pop, 0.7, 0.0);
        }
        Card::Persona => {
            put(0.1, Flyby, 0.5, 0.0);
            put(0.95, Swish, 0.8, 0.0);
            put(1.3, Pop, 0.9, 0.0);
        }
        Card::Summary => {
            for i in 0..6 {
                put(0.42 + i as f32 * 0.09, Thud, 0.4, if i % 2 == 0 { -0.4 } else { 0.4 });
            }
            put(0.95, Pop, 0.8, 0.0);
        }
    }
    all.sort_by(|a, b| a.at.total_cmp(&b.at));
    all
}

/// Dopo la risposta al quiz: il tocco, le copertine che cadono e, se è giusta, la festa.
pub fn answered(answer: Answer, right: usize) -> Vec<Cue> {
    let at = answer.at;
    let end = if answer.picked == Some(right) { Cue::new(at + 0.25, Sound::Pop, 1.0, 0.0) } else { Cue::new(at + 0.3, Sound::Thud, 0.9, 0.0) };
    vec![Cue::new(at, Sound::Tick, 1.0, 0.0), Cue::new(at + 0.15, Sound::Swish, 0.7, 0.0), end]
}

pub fn passage(passage: Passage, forward: bool) -> Cue {
    let sound = match passage {
        Passage::Reveal => Sound::Whoosh,
        Passage::Blades => Sound::Blades,
        Passage::Fly => Sound::Flyby,
        Passage::Door => Sound::Door,
    };
    Cue::new(0.0, sound, 0.75, if forward { 0.15 } else { -0.15 })
}

/// Un filtro che lascia passare una fascia di rumore, larga quanto si vuole.
#[derive(Default)]
struct Band {
    low: f32,
    band: f32,
}

impl Band {
    /// `(bassi, fascia, alti)`.
    fn step(&mut self, x: f32, center: f32, tight: f32) -> (f32, f32, f32) {
        let g = (PI * (center / RATE).min(0.45)).tan();
        let k = 1.0 / tight;
        let a = 1.0 / (1.0 + g * (g + k));
        let v3 = x - self.low;
        let v1 = a * self.band + a * g * v3;
        let v2 = self.low + g * v1;
        self.band = 2.0 * v1 - self.band;
        self.low = 2.0 * v2 - self.low;
        (v2, v1, x - k * v1 - v2)
    }
}

/// Fa un effetto, in due orecchie. `variant` ne cambia un po' la grana, così ripetuto non sembra una macchina.
pub fn render(sound: Sound, variant: u32) -> Vec<[f32; 2]> {
    use Sound::*;
    let long = match sound {
        Whoosh => 0.85,
        Blades => 0.62,
        Flyby => 0.75,
        Door => 0.9,
        Swish => 0.32,
        Air => 1.7,
        Rise => 1.5,
        Tick => 0.05,
        Paper => 0.17,
        Thud => 0.34,
        Pop => 1.1,
        Needle => 2.4,
    };
    let count = (long * RATE) as usize;
    let mut noise = 0x9e37_79b9u32 ^ (variant + 1).wrapping_mul(0x85eb_ca6b) ^ (sound as u32 + 7).wrapping_mul(0xc2b2_ae35);
    let mut white = move || {
        noise ^= noise << 13;
        noise ^= noise >> 17;
        noise ^= noise << 5;
        noise as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    let wobble = 0.92 + 0.16 * chance(variant * 5 + 11);
    // Due orecchie con un rumore diverso: suona largo.
    let mut bands: [[Band; 2]; 2] = Default::default();
    let mut grains = [0.0f32; 2];
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let t = i as f32 / RATE;
        let p = t / long;
        // Cinque lame a distanza uguale; i coriandoli e la polvere del vinile cadono a caso.
        let blade = (p * 5.0).fract();
        let grain = match sound {
            Pop => 260.0 * (-3.2 * t).exp() * part(t, 0.02, 0.06),
            Needle => 14.0 * part(t, 0.25, 0.4),
            _ => 0.0,
        };
        let mut frame = [0.0; 2];
        for (ear, value) in frame.iter_mut().enumerate() {
            let x = white();
            let [a, b] = &mut bands[ear];
            let hit = grain > 0.0 && (white() + 1.0) / 2.0 < grain / RATE;
            grains[ear] = grains[ear] * if sound == Pop { 0.985 } else { 0.96 } + if hit { 0.3 + 0.5 * white().abs() } else { 0.0 };
            *value = match sound {
                Whoosh => {
                    let center = mix(260.0, 1500.0, hump(p, 0.0, 0.95)) * wobble;
                    a.step(x, center, 0.9).1 * hump(p, 0.0, 1.0).powf(1.5)
                }
                Blades => a.step(x, 1900.0 * wobble, 0.8).1 * (1.0 - blade).powi(5) * part(blade, 0.0, 0.05) * (1.0 - p * 0.5),
                Flyby => {
                    let near = part(p, 0.0, 0.62);
                    a.step(x, mix(220.0, 2300.0, near * near) * wobble * mix(1.0, 0.45, part(p, 0.62, 1.0)), 0.9).1 * near.powi(3) * (1.0 - part(p, 0.62, 1.0)).powi(2)
                }
                Door => {
                    let air = a.step(x, mix(240.0, 620.0, hump(p, 0.0, 0.75)), 0.8).1 * hump(p, 0.0, 0.78).powf(1.6);
                    let hit = (t - 0.58).max(0.0);
                    air + b.step(x, 120.0, 0.7).0 * if hit > 0.0 { 5.0 * part(hit, 0.0, 0.004) * (-16.0 * hit).exp() } else { 0.0 }
                }
                Swish => a.step(x, mix(700.0, 2600.0, hump(p, 0.0, 0.9)) * wobble, 0.9).1 * hump(p, 0.0, 1.0).powi(2),
                Air => a.step(x, mix(300.0, 800.0, hump(p, 0.0, 1.0)), 0.6).1 * hump(p, 0.0, 1.0).powf(1.3),
                Rise => a.step(x, mix(90.0, 900.0, p * p), 0.7).1 * part(p, 0.0, 0.8).powi(2) * (1.0 - part(p, 0.86, 1.0)),
                Tick => a.step(x, 2100.0 * wobble, 1.1).1 * (-230.0 * t).exp() * part(t, 0.0, 0.0006) + b.step(x, 700.0, 0.8).1 * 0.7 * (-120.0 * t).exp() * part(t, 0.0, 0.0006),
                Paper => {
                    let grit = 0.7 + 0.3 * (p * 37.0 * wobble).sin();
                    a.step(x, mix(2600.0, 4200.0, p) * wobble, 0.7).1 * (hump(p, 0.0, 0.5) + 0.7 * hump(p, 0.4, 1.0)) * grit
                }
                Thud => b.step(a.step(x, 170.0 * wobble, 0.7).0, 240.0, 0.7).0 * (-13.0 * t).exp() * part(t, 0.0, 0.004),
                Pop => a.step(x, 1300.0 * wobble, 0.7).1 * (-34.0 * t).exp() * part(t, 0.0, 0.002) + b.step(x * grains[ear], 5200.0, 0.8).1 * 0.8,
                Needle => {
                    let drop = b.step(x, 150.0, 0.7).0 * 3.0 * (-26.0 * t).exp() * part(t, 0.0, 0.004);
                    let dust = a.step(x * grains[ear], 2600.0, 0.8).1 * 1.4 + x * 0.006 * part(t, 0.1, 0.5);
                    (drop + dust) * (1.0 - part(p, 0.6, 1.0))
                }
            };
        }
        // La coda finisce sempre in silenzio.
        let close = 1.0 - part(p, 0.93, 1.0);
        out.push(frame.map(|v| v * close));
    }
    let peak = out.iter().flatten().fold(1e-6f32, |a, v| a.max(v.abs()));
    // Quanto è forte ognuno al massimo: accompagnano, non coprono.
    let loud = match sound {
        Thud | Door => 0.3,
        Tick => 0.16,
        Air | Rise => 0.13,
        Needle => 0.12,
        Paper => 0.15,
        _ => 0.19,
    };
    out.iter_mut().flatten().for_each(|v| *v *= loud / peak);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_soft_and_ends_in_silence() {
        for sound in Sound::ALL {
            let all = render(sound, 1);
            let peak = all.iter().flatten().fold(0.0f32, |a, v| a.max(v.abs()));
            assert!(all.iter().flatten().all(|v| v.is_finite()) && (0.05..=0.31).contains(&peak), "{sound:?} {peak}");
            assert!(all.last().unwrap()[0].abs() < 1e-3 && all[0][0].abs() < 0.06, "{sound:?} fa uno scatto");
            assert_ne!(all, render(sound, 2), "{sound:?} si ripete uguale");
        }
    }

    /// Una nota si riconosce perché il suono somiglia a sé stesso un periodo dopo.
    #[test]
    fn no_sound_has_a_note() {
        for sound in Sound::ALL {
            let all: Vec<f32> = render(sound, 3).iter().map(|f| f[0]).collect();
            let loud = all.iter().enumerate().fold((0, 0.0f32), |a, (i, v)| if v.abs() > a.1 { (i, v.abs()) } else { a }).0;
            let from = loud.min(all.len().saturating_sub(4800));
            let piece = &all[from..(from + 4800).min(all.len())];
            // Da 80 a 1500 oscillazioni al secondo, tre periodi più in là: il rumore ha già dimenticato.
            let like = |lag: usize| {
                let (mut same, mut a, mut b) = (0.0, 1e-9, 1e-9);
                for i in 0..piece.len().saturating_sub(lag) {
                    same += piece[i] * piece[i + lag];
                    a += piece[i] * piece[i];
                    b += piece[i + lag] * piece[i + lag];
                }
                same / (a * b as f32).sqrt()
            };
            let most = (32..600).map(|lag| like(lag * 3)).fold(0.0f32, f32::max);
            assert!(most < 0.6, "{sound:?} {most}");
        }
    }

    #[test]
    fn the_counter_clicks_slow_down() {
        let all = clicks(0.0, 1.1, 0.0, |t| (1.0 - GRAND.at(t)) * -12.0);
        assert!(all.len() >= 12, "{}", all.len());
        assert!(all[1] - all[0] > 0.0 && all[11] - all[10] > all[6] - all[5]);
    }

    #[test]
    fn both_ears_hear_the_same_amount_in_the_middle() {
        let [l, r] = Cue::new(0.0, Sound::Tick, 1.0, 0.0).sides();
        assert!((l - r).abs() < 1e-6);
        let [l, r] = Cue::new(0.0, Sound::Tick, 1.0, 1.0).sides();
        assert!(l < 1e-6 && r > 1.0);
    }
}
