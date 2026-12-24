//! Le scene del visualizer: dal suono di adesso ai tratti da disegnare.
//! Non sa niente della finestra: riceve campioni e misure, restituisce percorsi SVG.

use rustfft::{Fft, FftPlanner, num_complex::Complex};
use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};
use std::fmt::Write as _;
use std::sync::Arc;

pub const STYLES: [&str; 6] = ["NCS", "Corona", "Barre", "Onda", "Stelle", "Montagne"];
pub const PALETTES: [&str; 6] = ["Copertina", "NCS", "Neon", "Tramonto", "Oceano", "Bianco"];

pub const FRAME: usize = 4096;
const BANDS: usize = 64;
const LOW: f32 = 32.0;
const HIGH: f32 = 14_000.0;
/// Decibel tra una banda spenta e una piena.
const RANGE: f32 = 42.0;
/// Quanti fotogrammi di passato servono alle scie e alle montagne.
const PAST: usize = 48;
const POINTS: usize = 128;
const DUST: usize = 90;

type Color = [u8; 3];

/// Un percorso da riempire o da tracciare.
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub path: String,
    pub color: Color,
    pub alpha: f32,
    /// Zero vuol dire pieno.
    pub width: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub style: usize,
    /// Dal fondo al primo piano.
    pub colors: [Color; 3],
    pub dust: bool,
    /// 1 è normale.
    pub power: f32,
}

/// I colori di una tavolozza; la prima prende quelli della copertina.
pub fn palette(i: usize, cover: [Color; 3]) -> [Color; 3] {
    match i {
        1 => [[0, 120, 255], [60, 255, 170], [255, 255, 255]],
        2 => [[124, 77, 255], [255, 43, 214], [0, 229, 255]],
        3 => [[255, 45, 85], [255, 140, 40], [255, 225, 120]],
        4 => [[20, 70, 220], [0, 170, 230], [150, 255, 240]],
        5 => [[120, 120, 130], [190, 190, 200], [255, 255, 255]],
        _ => cover,
    }
}

struct Grain {
    angle: f32,
    /// Da 0, il centro, a 1, il bordo.
    far: f32,
    speed: f32,
    size: f32,
}

pub struct Scene {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    bands: [f32; BANDS],
    caps: [f32; BANDS],
    past: VecDeque<[f32; BANDS]>,
    wave: Vec<f32>,
    /// Il punto più forte sentito di recente: un brano piano si muove quanto uno forte.
    top: f32,
    pub bass: f32,
    turn: f32,
    dust: Vec<Grain>,
    seed: u32,
}

impl Default for Scene {
    fn default() -> Self {
        let mut scene = Self {
            fft: FftPlanner::new().plan_fft_forward(FRAME),
            window: (0..FRAME).map(|n| 0.5 - 0.5 * (TAU * n as f32 / FRAME as f32).cos()).collect(),
            bands: [0.0; BANDS],
            caps: [0.0; BANDS],
            past: VecDeque::from(vec![[0.0; BANDS]; PAST]),
            wave: vec![0.0; POINTS],
            top: -30.0,
            bass: 0.0,
            turn: 0.0,
            dust: Vec::new(),
            seed: 7,
        };
        for _ in 0..DUST {
            let far = scene.random();
            let grain = scene.grain(far);
            scene.dust.push(grain);
        }
        scene
    }
}

impl Scene {
    fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    fn grain(&mut self, far: f32) -> Grain {
        Grain { angle: self.random() * TAU, far, speed: 0.05 + 0.12 * self.random(), size: 0.6 + 1.6 * self.random() }
    }

    /// Manda avanti la scena di `seconds` col suono di adesso; senza suono si spegne piano.
    pub fn step(&mut self, sound: &[f32], seconds: f32) {
        let next = if sound.len() == FRAME { self.hear(sound) } else { [0.0; BANDS] };
        // I valori sono pensati per 60 fotogrammi al secondo.
        let beat = seconds * 60.0;
        for (i, (band, next)) in self.bands.iter_mut().zip(next).enumerate() {
            let keep = if next > *band { 0.35f32 } else { 0.84 }.powf(beat);
            *band = *band * keep + next * (1.0 - keep);
            self.caps[i] = (self.caps[i] - 0.006 * beat).max(*band);
        }
        let low = self.bands[..12].iter().sum::<f32>() / 12.0;
        let keep = if low > self.bass { 0.3f32 } else { 0.86 }.powf(beat);
        self.bass = self.bass * keep + low * (1.0 - keep);
        self.turn = (self.turn + (0.0015 + 0.004 * self.bass) * beat) % TAU;
        self.past.push_front(self.bands);
        self.past.truncate(PAST);
        let rush = seconds * (0.5 + 5.0 * self.bass * self.bass);
        for i in 0..self.dust.len() {
            self.dust[i].far += self.dust[i].speed * rush * (0.4 + self.dust[i].far);
            if self.dust[i].far > 1.0 {
                self.dust[i] = self.grain(0.0);
            }
        }
    }

    fn hear(&mut self, sound: &[f32]) -> [f32; BANDS] {
        let step = FRAME / 4 / POINTS;
        for (i, point) in self.wave.iter_mut().enumerate() {
            let chunk = &sound[FRAME * 3 / 4 + i * step..][..step];
            *point = *point * 0.4 + 0.6 * chunk.iter().sum::<f32>() / step as f32;
        }
        let mut data: Vec<_> = sound.iter().zip(&self.window).map(|(s, w)| Complex::new(s * w, 0.0)).collect();
        self.fft.process(&mut data);
        let hz = kalulu_player::RATE as f32 / FRAME as f32;
        let edge = |i: usize| LOW * (HIGH / LOW).powf(i as f32 / BANDS as f32) / hz;
        let levels: [f32; BANDS] = std::array::from_fn(|i| {
            let (from, to) = (edge(i), edge(i + 1));
            // In basso più bande stanno nella stessa riga dello spettro: si sfuma tra le vicine.
            let size = if to - from < 1.5 {
                let (at, part) = (from as usize, from.fract());
                data[at].norm() * (1.0 - part) + data[at + 1].norm() * part
            } else {
                data[from as usize..to.ceil() as usize].iter().map(|c| c.norm()).fold(0.0, f32::max)
            };
            // Gli acuti hanno meno forza dei bassi: 3 decibel in più per ottava.
            20.0 * (4.0 * size / FRAME as f32).max(1e-6).log10() + 3.0 * (from * hz / 1000.0).log2()
        });
        let loudest = levels.iter().copied().fold(f32::MIN, f32::max);
        self.top = if loudest > self.top { loudest } else { (self.top - 0.03).max(-45.0) };
        levels.map(|l| ((l - self.top + RANGE) / RANGE).clamp(0.0, 1.0).powf(1.7))
    }

    /// Il raggio del cerchio al centro, dove sta la copertina.
    pub fn core(&self, w: f32, h: f32) -> f32 {
        w.min(h) * 0.21 * (1.0 + 0.16 * self.bass)
    }

    pub fn draw(&self, look: &Look, w: f32, h: f32) -> Vec<Stroke> {
        let mut out = Vec::new();
        if w < 20.0 || h < 20.0 {
            return out;
        }
        if look.dust && look.style != 4 {
            self.dust(look, w, h, &mut out);
        }
        match look.style {
            1 => self.crown(look, w, h, &mut out),
            2 => self.bars(look, w, h, &mut out),
            3 => self.waves(look, w, h, &mut out),
            4 => self.stars(look, w, h, &mut out),
            5 => self.ridges(look, w, h, &mut out),
            _ => self.blob(look, w, h, &mut out),
        }
        out
    }

    /// Il cerchio che si deforma coi bassi, con le scie colorate dei momenti prima.
    fn blob(&self, look: &Look, w: f32, h: f32, out: &mut Vec<Stroke>) {
        let core = self.core(w, h);
        let room = (w.min(h) / 2.0 - core) * 0.62 * look.power;
        let [a, b, c] = look.colors;
        for (age, size, color, alpha) in [(9, 1.5, a, 0.35), (6, 1.28, a, 0.9), (4, 1.12, b, 0.9), (2, 1.0, b, 1.0), (0, 0.82, c, 1.0)] {
            let bands = &self.past[age];
            // Metà cerchio specchiata: i bassi in basso, gli acuti in alto.
            let reach = |i: usize| {
                let half = 1.0 - (i as f32 / POINTS as f32 * 2.0 - 1.0).abs();
                let at = half * 40.0;
                let near = (0..5).map(|k| sample(bands, at + k as f32 - 2.0) * [0.1, 0.2, 0.4, 0.2, 0.1][k]).sum::<f32>();
                core * 1.03 + room * size * near
            };
            let points: Vec<_> = (0..POINTS)
                .map(|i| {
                    let angle = PI / 2.0 + PI + TAU * i as f32 / POINTS as f32;
                    polar(w, h, reach((i + POINTS / 2) % POINTS), angle)
                })
                .collect();
            out.push(Stroke { path: smooth(&points, true), color, alpha, width: 0.0 });
        }
    }

    /// Raggi attorno alla copertina, col punto più alto che ricade piano.
    fn crown(&self, look: &Look, w: f32, h: f32, out: &mut Vec<Stroke>) {
        let core = self.core(w, h) * 1.1;
        let room = (w.min(h) / 2.0 - core) * 0.85 * look.power.min(1.15);
        let count = BANDS * 2;
        let thick = TAU * core / count as f32 * 0.6;
        let mut paths = [String::new(), String::new(), String::new()];
        let mut caps = String::new();
        for i in 0..count {
            let band = if i < BANDS { i } else { count - 1 - i };
            let angle = self.turn + TAU * i as f32 / count as f32;
            let level = self.bands[band];
            let (x, y) = polar(w, h, core, angle);
            let (x2, y2) = polar(w, h, core + thick + room * level, angle);
            let _ = write!(paths[band * 3 / BANDS], "M {x:.1} {y:.1} L {x2:.1} {y2:.1} ");
            let far = core + thick + room * self.caps[band] + thick * 1.6;
            let ((x, y), (x2, y2)) = (polar(w, h, far, angle), polar(w, h, far + thick * 0.8, angle));
            let _ = write!(caps, "M {x:.1} {y:.1} L {x2:.1} {y2:.1} ");
        }
        for (path, color) in paths.into_iter().zip(look.colors) {
            out.push(Stroke { path: path.clone(), color, alpha: 0.18, width: thick * 2.6 });
            out.push(Stroke { path, color, alpha: 1.0, width: thick });
        }
        out.push(Stroke { path: caps, color: look.colors[2], alpha: 0.7, width: thick });
    }

    /// Colonne col riflesso sotto.
    fn bars(&self, look: &Look, w: f32, h: f32, out: &mut Vec<Stroke>) {
        let count = ((w / 9.0) as usize).clamp(16, BANDS);
        let step = w * 0.94 / count as f32;
        let (wide, floor) = (step * 0.62, h * 0.7);
        let mut parts = [String::new(), String::new(), String::new()];
        let (mut mirror, mut caps) = (String::new(), String::new());
        for i in 0..count {
            let at = i as f32 * (BANDS - 1) as f32 / (count - 1) as f32;
            let level = (sample(&self.bands, at) * look.power).min(1.05);
            let x = w * 0.03 + i as f32 * step + (step - wide) / 2.0;
            let tall = (h * 0.6 * level).max(wide);
            round(&mut parts[i * 3 / count], x, floor - tall, wide, tall);
            round(&mut mirror, x, floor + h * 0.02, wide, tall * 0.36);
            let cap = (h * 0.6 * (sample(&self.caps, at) * look.power).min(1.05)).max(wide) + wide * 0.8;
            round(&mut caps, x, floor - cap - wide * 0.3, wide, wide * 0.3);
        }
        for (path, color) in parts.into_iter().zip(look.colors) {
            out.push(Stroke { path, color, alpha: 1.0, width: 0.0 });
        }
        out.push(Stroke { path: mirror, color: look.colors[1], alpha: 0.2, width: 0.0 });
        out.push(Stroke { path: caps, color: look.colors[2], alpha: 0.85, width: 0.0 });
    }

    /// La forma vera del suono, in tre fili che vibrano insieme.
    fn waves(&self, look: &Look, w: f32, h: f32, out: &mut Vec<Stroke>) {
        let loud = self.wave.iter().fold(0.12f32, |m, s| m.max(s.abs()));
        for (n, color) in look.colors.into_iter().enumerate() {
            let size = [0.42, 0.32, 0.22][n] * h * look.power * (0.35 + 0.8 * self.bass);
            let points: Vec<_> = (0..POINTS)
                .map(|i| {
                    let part = i as f32 / (POINTS - 1) as f32;
                    let hush = (PI * part).sin().max(0.0).powf(0.8);
                    let shift = [0, 9, 0][n];
                    let near = (0..3).map(|k| self.wave[(i + k + shift).min(POINTS - 1)]).sum::<f32>() / 3.0;
                    let sway = (part * TAU * (1.0 + n as f32) + self.turn * 12.0 + n as f32).sin() * 0.16;
                    (w * part, h / 2.0 + size * hush * (near / loud + sway) * if n == 1 { -1.0 } else { 1.0 })
                })
                .collect();
            let path = smooth(&points, false);
            let thin = (h / 160.0).clamp(1.6, 5.0);
            out.push(Stroke { path: path.clone(), color, alpha: 0.12, width: thin * 7.0 });
            out.push(Stroke { path: path.clone(), color, alpha: 0.25, width: thin * 3.0 });
            out.push(Stroke { path, color, alpha: 1.0, width: thin });
        }
    }

    /// Un volo tra le stelle: più bassi, più velocità.
    fn stars(&self, look: &Look, w: f32, h: f32, out: &mut Vec<Stroke>) {
        let reach = w.hypot(h) / 2.0;
        let streak = 0.015 + 0.14 * self.bass * look.power;
        for (n, color) in look.colors.into_iter().enumerate() {
            let mut path = String::new();
            for grain in self.dust.iter().skip(n).step_by(3) {
                // Due stelle per granello, così il cielo è pieno.
                for turn in [0.0, 2.4] {
                    let far = grain.far * grain.far;
                    let ((x, y), (x2, y2)) =
                        (polar(w, h, reach * far, grain.angle + turn), polar(w, h, reach * (far + streak * (0.1 + far)), grain.angle + turn));
                    let _ = write!(path, "M {x:.1} {y:.1} L {x2:.1} {y2:.1} ");
                }
            }
            let thin = (w.min(h) / 240.0).max(1.4);
            out.push(Stroke { path: path.clone(), color, alpha: 0.2, width: thin * 3.0 });
            out.push(Stroke { path, color, alpha: 0.95, width: thin });
        }
        let core = self.core(w, h);
        for (age, size, color) in [(5, 0.5, look.colors[0]), (2, 0.34, look.colors[1]), (0, 0.2, look.colors[2])] {
            let bass = self.past[age][..12].iter().sum::<f32>() / 12.0;
            let mut path = String::new();
            circle(&mut path, w / 2.0, h / 2.0, core * (1.05 + size * bass * look.power));
            out.push(Stroke { path, color, alpha: 0.8, width: 0.0 });
        }
    }

    /// Lo spettro dei momenti passati, una cresta dietro l'altra.
    fn ridges(&self, look: &Look, w: f32, h: f32, out: &mut Vec<Stroke>) {
        const ROWS: usize = 14;
        for row in 0..ROWS {
            let part = row as f32 / (ROWS - 1) as f32;
            let bands = &self.past[(ROWS - 1 - row) * 3];
            let half = w * (0.27 + 0.2 * part);
            let base = h * (0.3 + 0.62 * part);
            let points: Vec<_> = (0..=48)
                .map(|i| {
                    let side = i as f32 / 24.0 - 1.0;
                    let level = sample(bands, side.abs() * 46.0) * (1.0 - side * side).max(0.0).powf(0.7);
                    (w / 2.0 + half * side, base - h * 0.3 * level * look.power)
                })
                .collect();
            let line = smooth(&points, false);
            let mut body = line.clone();
            let _ = write!(body, "L {:.1} {:.1} L {:.1} {:.1} Z", w / 2.0 + half, base + 2.0, w / 2.0 - half, base + 2.0);
            // Davanti copre ciò che sta dietro.
            out.push(Stroke { path: body, color: GROUND, alpha: 1.0, width: 0.0 });
            let color = blend(look.colors, part);
            out.push(Stroke { path: line, color, alpha: 0.35 + 0.65 * part, width: (h / 260.0).clamp(1.4, 3.6) });
        }
    }

    fn dust(&self, look: &Look, w: f32, h: f32, out: &mut Vec<Stroke>) {
        let (mut near, mut far) = (String::new(), String::new());
        let reach = w.hypot(h) / 2.0;
        let unit = (w.min(h) / 420.0).max(0.7);
        for grain in &self.dust {
            let (x, y) = polar(w, h, reach * (0.12 + 0.88 * grain.far), grain.angle);
            circle(if grain.far > 0.5 { &mut near } else { &mut far }, x, y, unit * grain.size * (0.6 + grain.far));
        }
        out.push(Stroke { path: far, color: look.colors[1], alpha: 0.35, width: 0.0 });
        out.push(Stroke { path: near, color: look.colors[2], alpha: 0.7, width: 0.0 });
    }
}

/// Il fondo della scena, uguale in chiaro e in scuro.
pub const GROUND: Color = [8, 8, 12];

fn blend(colors: [Color; 3], part: f32) -> Color {
    let (from, to, t) = if part < 0.5 { (colors[0], colors[1], part * 2.0) } else { (colors[1], colors[2], part * 2.0 - 1.0) };
    std::array::from_fn(|i| (f32::from(from[i]) * (1.0 - t) + f32::from(to[i]) * t) as u8)
}

fn sample(bands: &[f32; BANDS], at: f32) -> f32 {
    let at = at.abs().min((BANDS - 1) as f32);
    let (i, part) = (at as usize, at.fract());
    bands[i] * (1.0 - part) + bands[(i + 1).min(BANDS - 1)] * part
}

fn polar(w: f32, h: f32, radius: f32, angle: f32) -> (f32, f32) {
    (w / 2.0 + radius * angle.cos(), h / 2.0 + radius * angle.sin())
}

fn circle(out: &mut String, x: f32, y: f32, r: f32) {
    let _ = write!(out, "M {:.1} {y:.1} A {r:.1} {r:.1} 0 1 0 {:.1} {y:.1} A {r:.1} {r:.1} 0 1 0 {:.1} {y:.1} Z ", x - r, x + r, x - r);
}

fn round(out: &mut String, x: f32, y: f32, w: f32, h: f32) {
    let r = (w / 2.0).min(h / 2.0);
    let _ = write!(
        out,
        "M {x:.1} {:.1} Q {x:.1} {y:.1} {:.1} {y:.1} L {:.1} {y:.1} Q {:.1} {y:.1} {:.1} {:.1} L {:.1} {:.1} Q {:.1} {:.1} {:.1} {:.1} L {:.1} {:.1} Q {x:.1} {:.1} {x:.1} {:.1} Z ",
        y + r, x + r, x + w - r, x + w, x + w, y + r, x + w, y + h - r, x + w, y + h, x + w - r, y + h, x + r, y + h, y + h, y + h - r,
    );
}

/// Una curva morbida che passa a metà tra un punto e l'altro.
fn smooth(points: &[(f32, f32)], closed: bool) -> String {
    let n = points.len();
    let middle = |i: usize| {
        let (a, b) = (points[i % n], points[(i + 1) % n]);
        ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
    };
    let mut out = String::with_capacity(n * 26);
    let start = if closed { middle(n - 1) } else { points[0] };
    let _ = write!(out, "M {:.1} {:.1} ", start.0, start.1);
    for i in 0..if closed { n } else { n - 1 } {
        let ((x, y), (mx, my)) = (points[i], middle(i));
        let _ = write!(out, "Q {x:.1} {y:.1} {mx:.1} {my:.1} ");
    }
    if closed {
        out.push('Z');
    } else {
        let _ = write!(out, "L {:.1} {:.1} ", points[n - 1].0, points[n - 1].1);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, level: f32) -> Vec<f32> {
        (0..FRAME).map(|i| level * (TAU * hz * i as f32 / kalulu_player::RATE as f32).sin()).collect()
    }

    fn strongest(scene: &Scene) -> f32 {
        let i = (0..BANDS).max_by(|a, b| scene.bands[*a].total_cmp(&scene.bands[*b])).unwrap();
        LOW * (HIGH / LOW).powf(i as f32 / BANDS as f32)
    }

    #[test]
    fn a_note_lights_its_band_loud_or_quiet() {
        for (hz, level) in [(60.0, 0.8), (440.0, 0.8), (440.0, 0.02), (5000.0, 0.3)] {
            let mut scene = Scene::default();
            for _ in 0..600 {
                scene.step(&tone(hz, level), 1.0 / 60.0);
            }
            let found = strongest(&scene);
            assert!((found / hz).log2().abs() < 0.35, "{hz} Hz trovata a {found}");
            assert!(scene.bands.iter().any(|b| *b > 0.7), "{hz} Hz a {level} resta fioca");
        }
    }

    #[test]
    fn the_bass_pushes_the_circle_and_silence_calms_it() {
        let mut scene = Scene::default();
        let still = scene.core(400.0, 400.0);
        let mix: Vec<_> = (0..8).map(|i| tone(40.0 + 14.0 * i as f32, 0.12)).reduce(|a, b| a.iter().zip(&b).map(|(x, y)| x + y).collect()).unwrap();
        for _ in 0..30 {
            scene.step(&mix, 1.0 / 60.0);
        }
        assert!(scene.core(400.0, 400.0) > still * 1.05);
        for _ in 0..240 {
            scene.step(&[], 1.0 / 60.0);
        }
        assert!(scene.bass < 0.01 && scene.core(400.0, 400.0) < still * 1.01);
    }

    #[test]
    fn every_style_draws_good_paths() {
        let mut scene = Scene::default();
        let look = |style| Look { style, colors: palette(2, [[0; 3]; 3]), dust: true, power: 1.0 };
        for loud in [false, true] {
            if loud {
                (0..60).for_each(|_| scene.step(&tone(90.0, 0.9), 1.0 / 60.0));
            }
            for style in 0..STYLES.len() {
                for (w, h) in [(296.0, 160.0), (1920.0, 1080.0), (400.0, 860.0)] {
                    let strokes = scene.draw(&look(style), w, h);
                    assert!(!strokes.is_empty());
                    for s in strokes {
                        assert!(s.path.starts_with('M') && !s.path.contains("NaN") && !s.path.contains("inf"), "stile {style}");
                    }
                }
            }
        }
        assert!(scene.draw(&look(0), 0.0, 0.0).is_empty());
    }
}
