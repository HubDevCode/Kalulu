//! Le forme di Material 3 come raggio che cambia con l'angolo: mescolando due raggi una diventa l'altra.
//! Quelle a stella e a petali vengono dai numeri di `MaterialShapes.kt`.

use std::f32::consts::{PI, TAU};
use std::fmt::Write;

/// Quanti raggi tiene una sagoma.
pub const RAYS: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Circle,
    Square,
    Pentagon,
    Gem,
    Sunny,
    Cookie4,
    Cookie6,
    Cookie7,
    Cookie9,
    Cookie12,
    Clover4,
    Clover8,
    Burst,
    SoftBurst,
    Flower,
    Puffy,
    Heart,
    Pill,
    Oval,
}

use Shape::*;

/// Le tappe di chi cambia forma di continuo.
pub const PARADE: [Shape; 12] = [SoftBurst, Cookie9, Pentagon, Pill, Sunny, Cookie4, Oval, Flower, Clover4, Gem, Cookie12, Puffy];

/// Un poligono regolare con gli spigoli smussati.
fn polygon(sides: f32, angle: f32, round: f32) -> f32 {
    let part = TAU / sides;
    let edge = (part / 2.0).cos() / ((angle + PI / 2.0).rem_euclid(part) - part / 2.0).cos();
    edge * (1.0 - round) + round * (0.5 + 0.5 * (part / 2.0).cos())
}

/// La curva classica del cuore, vista dal suo centro.
fn heart(angle: f32) -> f32 {
    static RADII: std::sync::OnceLock<[f32; 360]> = std::sync::OnceLock::new();
    let radii = RADII.get_or_init(|| {
        let mut radii = [0.0f32; 360];
        for i in 0..7200 {
            let a = i as f32 / 7200.0 * TAU;
            let (x, y) = (16.0 * a.sin().powi(3), 5.0 * (2.0 * a).cos() + 2.0 * (3.0 * a).cos() + (4.0 * a).cos() - 13.0 * a.cos() - 1.0);
            let at = (y.atan2(x).to_degrees().rem_euclid(360.0) as usize).min(359);
            radii[at] = radii[at].max(x.hypot(y) / 17.0);
        }
        radii
    });
    let at = angle.to_degrees().rem_euclid(360.0);
    let (i, part) = (at as usize % 360, at.fract());
    (radii[i] * (1.0 - part) + radii[(i + 1) % 360] * part).max(0.3)
}

fn radius(shape: Shape, angle: f32) -> f32 {
    let petals = |n: f32, depth: f32| 1.0 - depth + depth * (n * (angle + PI / 2.0)).cos();
    match shape {
        Circle => 1.0,
        Square => 0.92 * (angle.cos().abs().powi(6) + angle.sin().abs().powi(6)).powf(-1.0 / 6.0),
        Pentagon => polygon(5.0, angle, 0.3),
        Gem => polygon(6.0, angle, 0.25) * (1.0 - 0.1 * angle.sin().max(0.0)),
        Sunny => petals(8.0, 0.085),
        Cookie4 => petals(4.0, 0.1),
        Cookie6 => petals(6.0, 0.075),
        Cookie7 => petals(7.0, 0.065),
        Cookie9 => petals(9.0, 0.055),
        Cookie12 => petals(12.0, 0.04),
        Clover4 => 0.78 + 0.22 * (2.0 * angle).sin().abs().sqrt(),
        Clover8 => 0.86 + 0.14 * (4.0 * angle).sin().abs().sqrt(),
        // Punte strette e valli larghe.
        Burst => 0.74 + 0.26 * (0.5 + 0.5 * (12.0 * angle).cos()).powf(1.6),
        SoftBurst => 0.82 + 0.18 * (0.5 + 0.5 * (10.0 * (angle + PI / 2.0)).cos()).powf(0.8),
        Flower => 0.8 + 0.2 * (4.0 * (angle + PI / 2.0)).cos().abs().powf(0.55),
        Puffy => (0.95 + 0.05 * (12.0 * angle).cos()) / (angle.cos()).hypot(angle.sin() / 0.86),
        Heart => heart(angle),
        Pill => {
            let turned = angle - PI / 4.0;
            let (c, s) = (turned.cos().abs(), turned.sin().abs());
            let side = 0.62 / s.max(1e-4);
            if side * c <= 0.38 { side } else { 0.38 * c + (0.62f32.powi(2) - (0.38 * s).powi(2)).max(0.0).sqrt() }
        }
        Oval => {
            let turned = angle + PI / 4.0;
            1.0 / turned.cos().hypot(turned.sin() / 0.7)
        }
    }
}

/// Una sagoma pronta: i raggi a passi uguali, partendo da destra e girando verso il basso.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outline(pub [f32; RAYS]);

impl Outline {
    /// `turn` in radianti.
    pub fn of(shape: Shape, turn: f32) -> Self {
        Self(std::array::from_fn(|i| radius(shape, i as f32 / RAYS as f32 * TAU - turn)))
    }

    /// A metà strada tra due forme; `part` può superare 1, come una molla.
    pub fn between(a: Shape, b: Shape, part: f32, turn: f32) -> Self {
        Self(std::array::from_fn(|i| {
            let angle = i as f32 / RAYS as f32 * TAU - turn;
            radius(a, angle) * (1.0 - part) + radius(b, angle) * part
        }))
    }

    /// Il punto `i` di una sagoma grande 1.
    pub fn point(&self, i: usize) -> (f32, f32) {
        let i = i % RAYS;
        let (s, c) = (i as f32 / RAYS as f32 * TAU).sin_cos();
        (c * self.0[i], s * self.0[i])
    }

    /// La sagoma come tracciato SVG, per le immagini.
    pub fn svg(&self, x: f32, y: f32, r: f32) -> String {
        let mut path = String::new();
        for i in 0..RAYS {
            let (px, py) = self.point(i);
            let _ = write!(path, "{} {:.1} {:.1} ", if i == 0 { 'M' } else { 'L' }, x + px * r, y + py * r);
        }
        path + "Z"
    }

    /// Il raggio in una direzione qualunque.
    pub fn toward(&self, x: f32, y: f32) -> f32 {
        let at = quick_angle(y, x) * RAYS as f32;
        let (i, part) = (at as usize, at.fract());
        self.0[i % RAYS] * (1.0 - part) + self.0[(i + 1) % RAYS] * part
    }

    pub fn largest(&self) -> f32 {
        self.0.iter().copied().fold(0.0, f32::max)
    }

    pub fn smallest(&self) -> f32 {
        self.0.iter().copied().fold(f32::MAX, f32::min)
    }
}

/// L'angolo in giri, da 0 a 1; sbaglia di meno di un millesimo e non usa funzioni lente.
fn quick_angle(y: f32, x: f32) -> f32 {
    let (ax, ay) = (x.abs(), y.abs());
    let (small, big) = if ax < ay { (ax, ay) } else { (ay, ax) };
    let r = small / big.max(1e-9);
    let a = r * 0.125 + 0.043_45 * r * (1.0 - r);
    let a = if ax < ay { 0.25 - a } else { a };
    let a = if x < 0.0 { 0.5 - a } else { a };
    if y < 0.0 { 1.0 - a } else { a }
}

/// La forma del momento: una per volta, con lo scatto della molla. `step` è quanto dura ognuna.
pub fn parade(time: f32, step: f32, first: usize) -> Outline {
    let at = (time / step).max(0.0);
    let (now, part) = (at as usize + first, at.fract() * step);
    let blend = crate::motion::NORMAL.at(part);
    let turn = (now as f32 + blend) * PI / 4.0;
    Outline::between(PARADE[now % PARADE.len()], PARADE[(now + 1) % PARADE.len()], blend, turn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_stays_in_its_circle() {
        for shape in PARADE.into_iter().chain([Circle, Square, Cookie6, Cookie7, Clover8, Burst, Heart]) {
            for r in Outline::of(shape, 0.3).0 {
                assert!((0.3..=1.16).contains(&r), "{shape:?} {r}");
            }
        }
    }

    #[test]
    fn a_direction_finds_the_nearest_ray() {
        for i in 0..720 {
            let angle = i as f32 / 720.0 * TAU;
            let found = quick_angle(angle.sin(), angle.cos()) * TAU;
            let off = (found - angle).abs().min(TAU - (found - angle).abs());
            assert!(off < 0.01, "{angle} {found}");
        }
        let one = Outline::of(Cookie4, 0.0);
        assert!((one.toward(1.0, 0.0) - one.0[0]).abs() < 0.01);
    }

    #[test]
    fn a_morph_starts_and_ends_on_the_real_shapes() {
        assert_eq!(Outline::between(Sunny, Heart, 0.0, 0.0), Outline::of(Sunny, 0.0));
        let end = Outline::between(Sunny, Pill, 1.0, 0.0);
        assert!(end.0.iter().zip(Outline::of(Pill, 0.0).0).all(|(a, b)| (a - b).abs() < 1e-5));
    }
}
