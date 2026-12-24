//! Equalizzatore parametrico: profili, filtri e limitatore, con i valori di Meld.

use crate::decoder::RATE;
use kalulu_dj::Frame;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::f64::consts::PI;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Instant;

pub const MAX_BANDS: usize = 20;
pub const MAX_BAND_DB: f64 = 30.0;
pub const BOOST_DB: (f64, f64) = (-12.0, 12.0);
pub const FREQUENCIES: (f64, f64) = (20.0, 20_000.0);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilterKind {
    #[default]
    Peak,
    LowShelf,
    HighShelf,
    LowPass,
    HighPass,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Band {
    pub frequency: f64,
    pub gain: f64,
    pub q: f64,
    #[serde(default)]
    pub kind: FilterKind,
    pub enabled: bool,
}

impl Band {
    fn new(frequency: f64, gain: f64, q: f64) -> Self {
        Self {
            frequency,
            gain,
            q,
            kind: FilterKind::Peak,
            enabled: true,
        }
    }

    pub fn has_gain(&self) -> bool {
        !matches!(self.kind, FilterKind::LowPass | FilterKind::HighPass)
    }

    fn is_flat(&self) -> bool {
        !self.enabled || (self.gain == 0.0 && self.has_gain())
    }

    fn coefficients(&self) -> [f64; 5] {
        let a = 10f64.powf(self.gain / 40.0);
        let w = 2.0 * PI * self.frequency / f64::from(RATE);
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * self.q);
        let shelf = 2.0 * a.sqrt() * alpha;
        let (up, down) = (a + 1.0, a - 1.0);
        let (b, a) = match self.kind {
            FilterKind::Peak => (
                [1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a],
                [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a],
            ),
            FilterKind::LowShelf => (
                [
                    a * (up - down * cos + shelf),
                    2.0 * a * (down - up * cos),
                    a * (up - down * cos - shelf),
                ],
                [
                    up + down * cos + shelf,
                    -2.0 * (down + up * cos),
                    up + down * cos - shelf,
                ],
            ),
            FilterKind::HighShelf => (
                [
                    a * (up + down * cos + shelf),
                    -2.0 * a * (down + up * cos),
                    a * (up + down * cos - shelf),
                ],
                [
                    up - down * cos + shelf,
                    2.0 * (down - up * cos),
                    up - down * cos - shelf,
                ],
            ),
            FilterKind::LowPass => (
                [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0],
                [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
            ),
            FilterKind::HighPass => (
                [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0],
                [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
            ),
        };
        [
            b[0] / a[0],
            b[1] / a[0],
            b[2] / a[0],
            a[1] / a[0],
            a[2] / a[0],
        ]
    }
}

/// `count` bande vuote distribuite in modo uniforme.
pub fn bands(count: usize) -> Vec<Band> {
    let ratio = (FREQUENCIES.1 / FREQUENCIES.0).powf(1.0 / count as f64);
    let q = ratio.sqrt() / (ratio - 1.0);
    (0..count)
        .map(|i| Band::new(FREQUENCIES.0 * ratio.powf(i as f64 + 0.5), 0.0, q))
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub bands: Vec<Band>,
    /// Volume prima dei filtri, scelto da chi ha fatto il profilo.
    pub preamp: f64,
    /// Volume scelto dall'utente.
    pub boost: f64,
}

/// I profili pronti: codice e guadagno delle dieci bande.
pub const PRESETS: [(&str, [f64; 10]); 11] = [
    ("flat", [0.0; 10]),
    (
        "commute",
        [-2.0, 0.0, 2.0, 1.5, 3.0, 4.0, 3.5, 2.5, 2.0, 1.5],
    ),
    ("bass", [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("treble", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0]),
    (
        "vocal",
        [-3.0, -2.0, -1.0, 0.0, 2.0, 3.0, 3.0, 1.0, 0.0, -1.0],
    ),
    ("pop", [1.5, 3.0, 3.5, 2.0, 0.0, -0.5, 1.0, 2.5, 3.5, 2.5]),
    (
        "rock",
        [4.0, 3.0, 1.0, -1.0, -2.0, -1.0, 1.0, 2.0, 3.0, 4.0],
    ),
    (
        "electronic",
        [5.0, 4.5, 2.5, 0.0, -1.0, 1.0, 1.5, 3.0, 4.5, 4.0],
    ),
    (
        "acoustic",
        [2.0, 2.5, 1.5, 0.0, 1.0, 2.0, 2.5, 2.5, 2.0, 1.5],
    ),
    (
        "loudness",
        [4.5, 3.5, 1.5, 0.0, -0.5, 0.0, 1.0, 2.0, 3.5, 4.5],
    ),
    (
        "v_shape",
        [5.0, 4.0, 2.0, 0.0, -2.0, -2.0, 0.0, 2.0, 4.0, 5.0],
    ),
];

pub fn preset(id: &str, name: &str) -> Option<Profile> {
    let gains = PRESETS.iter().find(|p| p.0 == id)?.1;
    let bands = bands(gains.len())
        .into_iter()
        .zip(gains)
        .map(|(b, gain)| Band { gain, ..b })
        .collect();
    Some(Profile {
        id: id.into(),
        name: name.into(),
        bands,
        ..Default::default()
    })
}

fn half_step(db: f64, (low, high): (f64, f64)) -> f64 {
    ((db * 2.0).round() / 2.0).clamp(low, high)
}

/// Quello che si salva: il profilo in uso, con le modifiche non ancora salvate, e quelli dell'utente.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Equalizer {
    pub enabled: bool,
    pub current: Profile,
    pub saved: Vec<Profile>,
}

impl Equalizer {
    /// Il profilo com'era prima delle modifiche.
    fn original(&self) -> Option<Profile> {
        let id = &self.current.id;
        preset(id, &self.current.name).or_else(|| self.saved.iter().find(|p| p.id == *id).cloned())
    }

    pub fn has_changes(&self) -> bool {
        self.original().as_ref() != Some(&self.current)
    }

    pub fn band_changed(&self, index: usize) -> bool {
        self.original().and_then(|p| p.bands.get(index).copied())
            != self.current.bands.get(index).copied()
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        if enabled && self.current.bands.is_empty() {
            self.choose_preset("flat", "flat");
        }
        self.enabled = enabled;
    }

    pub fn choose_preset(&mut self, id: &str, name: &str) {
        if let Some(profile) = preset(id, name) {
            self.current = profile;
            self.enabled = true;
        }
    }

    pub fn choose(&mut self, id: &str) {
        if let Some(profile) = self.saved.iter().find(|p| p.id == id) {
            self.current = profile.clone();
            self.enabled = true;
        }
    }

    pub fn delete(&mut self, id: &str) {
        self.saved.retain(|p| p.id != id);
        if self.current.id == id {
            self.current = Profile::default();
            self.enabled = false;
        }
    }

    fn new_id(&self) -> String {
        let number = |p: &Profile| {
            p.id.strip_prefix("custom_")
                .and_then(|n| n.parse::<u64>().ok())
        };
        format!(
            "custom_{}",
            self.saved.iter().filter_map(number).max().unwrap_or(0) + 1
        )
    }

    /// Salva le modifiche. Un profilo pronto, o `copy`, ne crea uno nuovo.
    pub fn save(&mut self, name: &str, copy: bool) {
        let at = self
            .saved
            .iter()
            .position(|p| p.id == self.current.id)
            .filter(|_| !copy);
        if self.current.bands.is_empty() {
            self.current.bands = bands(10);
        }
        self.current.name = name.trim().into();
        match at {
            Some(at) => drop(self.saved.remove(at)),
            None => self.current.id = self.new_id(),
        }
        self.saved.insert(0, self.current.clone());
    }

    /// Un file di Equalizer APO o AutoEq. `false` se non è valido.
    pub fn import(&mut self, file_name: &str, content: &str) -> bool {
        let Some((preamp, bands)) = parse(content) else {
            return false;
        };
        let name = file_name.rsplit_once('.').map_or(file_name, |n| n.0);
        let name = name.strip_suffix(" ParametricEQ").unwrap_or(name);
        self.current = Profile {
            id: String::new(),
            name: String::new(),
            bands,
            preamp,
            boost: 0.0,
        };
        self.save(if name.is_empty() { file_name } else { name }, true);
        self.enabled = true;
        true
    }

    pub fn set_boost(&mut self, db: f64) {
        self.current.boost = half_step(db, BOOST_DB);
    }

    /// Sposta una banda senza farle superare le vicine.
    pub fn move_band(&mut self, index: usize, gain: f64, frequency: f64) {
        let Some(old) = self.current.bands.get(index).copied().filter(|b| b.enabled) else {
            return;
        };
        if gain.is_nan()
            || frequency.is_nan()
            || !(FREQUENCIES.0..=FREQUENCIES.1).contains(&old.frequency)
        {
            return;
        }
        let mut order: Vec<usize> = (0..self.current.bands.len()).collect();
        order.sort_by(|a, b| {
            self.current.bands[*a]
                .frequency
                .total_cmp(&self.current.bands[*b].frequency)
        });
        let place = order.iter().position(|i| *i == index).unwrap_or(0);
        let near = |i: Option<usize>| {
            i.and_then(|i| order.get(i))
                .map(|i| self.current.bands[*i].frequency)
        };
        let low = near(place.checked_sub(1)).map_or(FREQUENCIES.0, |f| {
            old.frequency.min(f + 1.0).max(FREQUENCIES.0)
        });
        let high = near(Some(place + 1)).map_or(FREQUENCIES.1, |f| {
            old.frequency.max(f - 1.0).min(FREQUENCIES.1)
        });
        let band = &mut self.current.bands[index];
        band.frequency = frequency.clamp(low, high);
        if band.has_gain() && gain != old.gain {
            band.gain = half_step(gain, (-MAX_BAND_DB, MAX_BAND_DB));
        }
    }

    /// Aggiunge una banda nello spazio vuoto più largo.
    pub fn add_band(&mut self) {
        if self.current.bands.len() >= MAX_BANDS {
            return;
        }
        let mut edges: Vec<f64> = self.current.bands.iter().map(|b| b.frequency).collect();
        edges.retain(|f| (FREQUENCIES.0..=FREQUENCIES.1).contains(f));
        edges.extend([FREQUENCIES.0, FREQUENCIES.1]);
        edges.sort_by(f64::total_cmp);
        let gap = edges
            .windows(2)
            .max_by(|a, b| (a[1] / a[0]).total_cmp(&(b[1] / b[0])));
        if let Some(&[low, high]) = gap {
            let middle = (low * high).sqrt();
            self.current
                .bands
                .push(Band::new(middle, 0.0, middle / (high - low)));
        }
    }

    pub fn remove_band(&mut self, index: usize) {
        if index < self.current.bands.len() {
            self.current.bands.remove(index);
        }
    }

    pub fn reset_band(&mut self, index: usize) {
        let original = self.original().and_then(|p| p.bands.get(index).copied());
        if let Some(band) = self.current.bands.get_mut(index) {
            *band = original.unwrap_or(Band { gain: 0.0, ..*band });
        }
    }

    pub fn reset(&mut self) {
        if let Some(original) = self.original() {
            self.current.bands = original.bands;
        }
    }

    /// La curva da disegnare: quanti decibel a questa frequenza.
    pub fn response(&self, frequency: f64) -> f64 {
        Filters::new(&self.current).map_or(0.0, |f| f.response(frequency))
    }
}

fn parse(content: &str) -> Option<(f64, Vec<Band>)> {
    let (mut preamp, mut found) = (0.0, Vec::new());
    for line in content.trim_start_matches('\u{feff}').lines() {
        let words: Vec<String> = line.split_whitespace().map(str::to_uppercase).collect();
        let after = |key: &str| {
            words
                .iter()
                .position(|w| w == key)
                .and_then(|i| words.get(i + 1)?.parse::<f64>().ok())
        };
        let Some(first) = words.first() else { continue };
        if first == "PREAMP:" {
            preamp = words.get(1)?.parse().ok()?;
        } else if first.starts_with("FILTER") && words.iter().any(|w| w == "ON") {
            let kind = words.iter().find_map(|w| match w.as_str() {
                "PK" | "PEQ" => Some(FilterKind::Peak),
                "LS" | "LSC" => Some(FilterKind::LowShelf),
                "HS" | "HSC" => Some(FilterKind::HighShelf),
                "LP" | "LPQ" => Some(FilterKind::LowPass),
                "HP" | "HPQ" => Some(FilterKind::HighPass),
                _ => None,
            });
            let (Some(kind), Some(frequency)) = (kind, after("FC")) else {
                continue;
            };
            let flat = matches!(kind, FilterKind::LowPass | FilterKind::HighPass);
            let Some(gain) = after("GAIN").or(flat.then_some(0.0)) else {
                continue;
            };
            found.push(Band {
                frequency,
                gain,
                q: after("Q").unwrap_or(0.707),
                kind,
                enabled: true,
            });
        }
    }
    let good = |b: &Band| {
        (1.0..=100_000.0).contains(&b.frequency)
            && b.gain.abs() <= MAX_BAND_DB
            && b.q > 0.0
            && b.q <= 20.0
    };
    let valid = (1..=MAX_BANDS).contains(&found.len())
        && f64::abs(preamp) <= 50.0
        && found.iter().all(good);
    valid.then_some((preamp, found))
}

// --- Filtri ---

const CEILING: f64 = 0.98;
const SOFT_CLIP: f64 = 0.88;
const HOLD: u32 = (RATE as f64 * 0.03) as u32;

struct Filter {
    c: [f64; 5],
    state: [[f64; 4]; 2],
}

/// I filtri pronti a lavorare. Non esistono se il profilo non cambia niente.
pub(crate) struct Filters {
    filters: Vec<Filter>,
    gain: f64,
    peak: f64,
    hold: u32,
    /// Quanto spesso si supera il massimo, negli ultimi 5 ms.
    overload: f64,
    release: f64,
}

fn soft_clip(x: f64) -> f64 {
    let (size, range) = (x.abs(), 1.0 - SOFT_CLIP);
    if size <= SOFT_CLIP {
        x
    } else {
        x.signum() * (SOFT_CLIP + range * ((size - SOFT_CLIP) / range).tanh())
    }
}

impl Filters {
    pub fn new(profile: &Profile) -> Option<Self> {
        let valid = |b: &&Band| {
            !b.is_flat()
                && b.frequency > 0.0
                && b.frequency < f64::from(RATE) / 2.0
                && b.gain.is_finite()
                && b.q > 0.0
        };
        let filters: Vec<Filter> = profile
            .bands
            .iter()
            .filter(valid)
            .map(|b| Filter {
                c: b.coefficients(),
                state: [[0.0; 4]; 2],
            })
            .collect();
        let gain =
            10f64.powf((profile.preamp + profile.boost.clamp(BOOST_DB.0, BOOST_DB.1)) / 20.0);
        (!filters.is_empty() || gain != 1.0).then(|| Self {
            filters,
            gain,
            peak: 0.0,
            hold: 0,
            overload: 0.0,
            release: (-1.0 / (f64::from(RATE) * 0.10)).exp(),
        })
    }

    /// Cambia i filtri mentre suonano senza farli schioccare.
    pub fn follow(&mut self, old: Self) {
        if self.filters.len() == old.filters.len() {
            for (new, old) in self.filters.iter_mut().zip(old.filters) {
                new.state = old.state;
            }
        }
        (self.peak, self.hold, self.overload) = (old.peak, old.hold, old.overload);
    }

    pub fn process(&mut self, block: &mut [Frame]) {
        for frame in block {
            let mut out = [0.0; 2];
            for (channel, out) in out.iter_mut().enumerate() {
                let mut x = f64::from(frame[channel]);
                for Filter { c, state } in &mut self.filters {
                    let s = &mut state[channel];
                    let y = c[0] * x + c[1] * s[0] + c[2] * s[1] - c[3] * s[2] - c[4] * s[3];
                    *s = [x, s[0], y, s[2]];
                    x = y;
                }
                *out = x * self.gain;
            }
            let gain = self.limiter(out[0].abs().max(out[1].abs()));
            *frame = out.map(|x| soft_clip(x * gain) as f32);
        }
    }

    /// I picchi isolati si arrotondano; se durano si abbassa il volume.
    fn limiter(&mut self, raw: f64) -> f64 {
        let over = if raw > CEILING { 1.0 } else { 0.0 };
        self.overload += (over - self.overload) / (f64::from(RATE) * 0.005);
        let peak = if self.overload >= 0.1 {
            raw
        } else {
            soft_clip(raw)
        };
        if peak >= self.peak {
            (self.peak, self.hold) = (peak, HOLD);
        } else if self.hold > 0 {
            self.hold -= 1;
        } else {
            self.peak = peak + (self.peak - peak) * self.release;
        }
        if self.peak > CEILING {
            CEILING / self.peak
        } else {
            1.0
        }
    }

    fn response(&self, frequency: f64) -> f64 {
        let w = 2.0 * PI * frequency / f64::from(RATE);
        let power = |a: f64, b: f64, c: f64| {
            (a + b * w.cos() + c * (2.0 * w).cos()).powi(2)
                + (b * w.sin() + c * (2.0 * w).sin()).powi(2)
        };
        let curve = self.filters.iter().map(|Filter { c, .. }| {
            10.0 * (power(c[0], c[1], c[2]) / power(1.0, c[3], c[4])).log10()
        });
        20.0 * self.gain.log10() + curve.sum::<f64>()
    }
}

// --- Spettro ---

const FRAME: usize = 2048;
pub const SPECTRUM: [f64; 18] = [
    45.0, 63.0, 90.0, 125.0, 180.0, 250.0, 355.0, 500.0, 710.0, 1000.0, 1400.0, 2000.0, 2800.0,
    4000.0, 5600.0, 8000.0, 11_000.0, 15_000.0,
];

/// L'intensità delle frequenze che si stanno preparando, da disegnare dietro all'equalizzatore.
#[derive(Default)]
pub struct Spectrum {
    wanted: AtomicBool,
    frames: Mutex<Vec<Frame>>,
    levels: Mutex<[f32; SPECTRUM.len()]>,
    recent: Mutex<Recent>,
}

/// L'ultimo secondo preparato, con quanto ne manca ancora da suonare.
#[derive(Default)]
struct Recent {
    sound: VecDeque<f32>,
    queued: usize,
    at: Option<Instant>,
}

impl Spectrum {
    /// Va acceso solo mentre lo si guarda.
    pub fn show(&self, wanted: bool) {
        if self.wanted.swap(wanted, Relaxed) == wanted {
            return;
        }
        self.frames.lock().unwrap().clear();
        *self.recent.lock().unwrap() = Recent::default();
        *self.levels.lock().unwrap() = Default::default();
    }

    /// `queued`: quanti campioni aspettano già di essere suonati prima di questi.
    pub(crate) fn hear(&self, block: &[Frame], queued: usize) {
        if self.wanted.load(Relaxed) {
            let mut recent = self.recent.lock().unwrap();
            recent.sound.extend(block.iter().map(|f| (f[0] + f[1]) / 2.0));
            let extra = recent.sound.len().saturating_sub(RATE as usize);
            recent.sound.drain(..extra);
            (recent.queued, recent.at) = (queued + block.len(), Some(Instant::now()));
            drop(recent);
            let mut frames = self.frames.lock().unwrap();
            let room = FRAME - frames.len();
            frames.extend(block.iter().take(room));
        }
    }

    /// Gli ultimi `n` campioni già usciti dalle casse, dal più vecchio; meno se non ce ne sono abbastanza.
    pub fn recent(&self, n: usize) -> Vec<f32> {
        let recent = self.recent.lock().unwrap();
        let Some(at) = recent.at else { return Vec::new() };
        let played = (at.elapsed().as_secs_f64() * f64::from(RATE)) as usize;
        let end = recent.sound.len().saturating_sub(recent.queued.saturating_sub(played));
        recent.sound.range(end.saturating_sub(n)..end).copied().collect()
    }

    /// Un valore da 0 a 1 per ogni frequenza di [`SPECTRUM`]. Va chiesto a ogni fotogramma.
    pub fn levels(&self) -> [f32; SPECTRUM.len()] {
        let mut frames = self.frames.lock().unwrap();
        let mut levels = self.levels.lock().unwrap();
        if frames.len() < FRAME {
            levels
                .iter_mut()
                .for_each(|l| *l = if *l * 0.98 < 0.001 { 0.0 } else { *l * 0.98 });
            return *levels;
        }
        let taken = std::mem::take(&mut *frames);
        drop(frames);
        for (level, frequency) in levels.iter_mut().zip(SPECTRUM) {
            let k = 2.0 * (2.0 * PI * frequency / f64::from(RATE)).cos();
            let power: f64 = (0..2)
                .map(|channel| {
                    let (mut a, mut b) = (0.0, 0.0);
                    for (n, frame) in taken.iter().enumerate() {
                        let window = 0.5 - 0.5 * (2.0 * PI * n as f64 / (FRAME - 1) as f64).cos();
                        (a, b) = (f64::from(frame[channel]) * window + k * a - b, a);
                    }
                    (a * a + b * b - k * a * b).max(0.0)
                })
                .sum();
            let size = 2.0 * (power / 2.0).sqrt() / FRAME as f64;
            let next = ((20.0 * size.max(1e-6).log10() + 60.0) / 60.0).clamp(0.0, 1.0) as f32;
            let keep = if next > *level { 0.65 } else { 0.88 };
            *level = *level * keep + next * (1.0 - keep);
        }
        *levels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(frequency: f64, level: f64, n: usize) -> Vec<Frame> {
        let at = |i| (level * (2.0 * PI * frequency * i as f64 / f64::from(RATE)).sin()) as f32;
        (0..n).map(|i| [at(i); 2]).collect()
    }

    fn rms(block: &[Frame]) -> f64 {
        (block.iter().map(|f| f64::from(f[0]).powi(2)).sum::<f64>() / block.len() as f64).sqrt()
    }

    #[test]
    fn the_recent_sound_waits_for_the_speakers() {
        let spectrum = Spectrum::default();
        spectrum.show(true);
        spectrum.hear(&[[0.5; 2]; 4000], 0);
        // Un secondo in coda: di questo non si è ancora sentito niente.
        spectrum.hear(&[[1.0; 2]; 4000], RATE as usize);
        assert!(spectrum.recent(100).iter().all(|s| *s != 1.0));
        spectrum.show(false);
        spectrum.show(true);
        spectrum.hear(&[[1.0; 2]; 4000], 0);
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(spectrum.recent(100), vec![1.0; 100]);
    }

    #[test]
    fn filtra_come_dice_la_curva() {
        for kind in [
            FilterKind::Peak,
            FilterKind::LowShelf,
            FilterKind::HighShelf,
            FilterKind::LowPass,
            FilterKind::HighPass,
        ] {
            let band = Band {
                kind,
                ..Band::new(1000.0, -9.0, 0.9)
            };
            let profile = Profile {
                bands: vec![band],
                ..Default::default()
            };
            let mut filters = Filters::new(&profile).unwrap();
            for frequency in [200.0, 1000.0, 5000.0] {
                let mut block = tone(frequency, 0.3, 48_000);
                let before = rms(&block[24_000..]);
                filters.process(&mut block);
                let db = 20.0 * (rms(&block[24_000..]) / before).log10();
                assert!(
                    (db - filters.response(frequency)).abs() < 0.1,
                    "{kind:?} {frequency} {db}"
                );
            }
        }
    }

    #[test]
    fn non_supera_il_massimo() {
        let mut filters = Filters::new(&Profile {
            boost: 12.0,
            ..Default::default()
        })
        .unwrap();
        let mut block = tone(100.0, 0.9, 48_000);
        filters.process(&mut block);
        assert!(block.iter().all(|f| f[0].abs() <= 1.0));
        assert!(Filters::new(&preset("flat", "").unwrap()).is_none());
    }

    #[test]
    fn profili() {
        let mut eq = Equalizer::default();
        eq.choose_preset("bass", "Bassi");
        assert!(eq.enabled && !eq.has_changes());
        eq.move_band(0, 3.3, 5000.0);
        assert_eq!(eq.current.bands[0].gain, 3.5);
        assert!(eq.current.bands[0].frequency < eq.current.bands[1].frequency);
        assert!(eq.band_changed(0) && !eq.band_changed(1) && eq.has_changes());
        eq.save("Miei", false);
        assert_eq!(
            (eq.current.id.as_str(), eq.saved.len(), eq.has_changes()),
            ("custom_1", 1, false)
        );
        eq.set_boost(40.0);
        eq.save("Altri", true);
        assert_eq!((eq.current.boost, eq.saved.len()), (12.0, 2));
        eq.add_band();
        assert_eq!(eq.current.bands.len(), 11);
        eq.reset();
        assert_eq!(eq.current.bands.len(), 10);
        eq.delete("custom_2");
        assert!(!eq.enabled && eq.saved.len() == 1);

        let file = "Preamp: -6.2 dB\nFilter 1: ON PK Fc 105 Hz Gain -2.5 dB Q 0.70\nFilter 2: OFF PK Fc 1 Hz Gain 1 dB Q 1\nFilter 3: ON HPQ Fc 30 Hz\n";
        assert!(eq.import("Cuffie ParametricEQ.txt", file));
        assert_eq!(
            (
                eq.current.name.as_str(),
                eq.current.preamp,
                eq.current.bands.len()
            ),
            ("Cuffie", -6.2, 2)
        );
        assert!(!eq.import("x", "Preamp: 0 dB"));
    }

    #[test]
    fn spettro() {
        let spectrum = Spectrum::default();
        spectrum.show(true);
        for _ in 0..10 {
            spectrum.hear(&tone(1000.0, 0.8, FRAME), 0);
            spectrum.levels();
        }
        let levels = spectrum.levels();
        let top = (0..levels.len())
            .max_by(|a, b| levels[*a].total_cmp(&levels[*b]))
            .unwrap();
        assert_eq!(SPECTRUM[top], 1000.0);
    }
}
