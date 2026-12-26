//! Le forme di Material 3 come in `kalulu-app/src/shapes.rs`, senza i ritagli delle immagini: su iPhone li fa SwiftUI.

use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    Cookie(f32, f32),
    Clover,
    Bun,
    Puffy,
    Pentagon,
    Pill,
    Oval,
}

use Shape::*;

const SUNNY: Shape = Cookie(8.0, 0.085);
/// Le stesse di Meld, nello stesso ordine.
const ARTISTS: [Shape; 9] =
    [SUNNY, Cookie(4.0, 0.1), Cookie(6.0, 0.075), Cookie(7.0, 0.065), Cookie(9.0, 0.05), Cookie(12.0, 0.035), Clover, Puffy, Bun];
/// Le tappe dell'indicatore di caricamento di Material 3.
const LOADING: [Shape; 7] = [Cookie(10.0, 0.09), Cookie(9.0, 0.05), Pentagon, Pill, SUNNY, Cookie(4.0, 0.1), Oval];
const STEP_MS: f32 = 650.0;
const POINTS: usize = 96;

fn radius(shape: Shape, angle: f32) -> f32 {
    let oval = |wide: f32, tall: f32| 1.0 / (angle.cos() / wide).hypot(angle.sin() / tall);
    match shape {
        Cookie(sides, depth) => 1.0 - depth + depth * (sides * angle).cos(),
        Clover => 0.8 + 0.2 * (4.0 * angle).cos().abs().sqrt(),
        Puffy => oval(1.0, 0.86) * (0.95 + 0.05 * (12.0 * angle).cos()),
        // Due panini sovrapposti: un quadrato morbido stretto a metà.
        Bun => {
            let square = (angle.cos().abs().powi(5) + angle.sin().abs().powi(5)).powf(-0.2);
            0.97 * square * (1.0 - 0.14 * (-(angle.sin() / 0.16).powi(2)).exp())
        }
        Pentagon => {
            let part = TAU / 5.0;
            let edge = (part / 2.0).cos() / ((angle + PI / 2.0).rem_euclid(part) - part / 2.0).cos();
            0.35 + 0.65 * edge
        }
        Pill => {
            let turned = angle - PI / 4.0;
            let (c, s) = (turned.cos().abs(), turned.sin().abs());
            // Un rettangolo con le estremità tonde: metà lunghezza 1, metà altezza 0.62.
            let side = 0.62 / s.max(1e-4);
            if side * c <= 0.38 { side } else { 0.38 * c + (0.62f32.powi(2) - (0.38 * s).powi(2)).max(0.0).sqrt() }
        }
        Oval => {
            let turned = angle + PI / 4.0;
            1.0 / turned.cos().hypot(turned.sin() / 0.7)
        }
    }
}

fn seed(id: &str) -> usize {
    id.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b.into())) & 0x7fff_ffff
}

/// La forma di un artista e di quanto è girata.
fn of(id: &str) -> (Shape, f32) {
    let seed = seed(id);
    (ARTISTS[seed % ARTISTS.len()], ((seed / ARTISTS.len()) % 8) as f32 * PI / 4.0)
}

fn path(center: f32, turn: f32, radius: impl Fn(f32) -> f32) -> String {
    use std::fmt::Write;
    let mut path = String::with_capacity(POINTS * 14);
    for i in 0..POINTS {
        let angle = i as f32 / POINTS as f32 * TAU;
        let r = radius(angle);
        let (x, y) = (center + r * (angle + turn).cos(), center + r * (angle + turn).sin());
        let _ = write!(path, "{} {x:.2} {y:.2} ", if i == 0 { 'M' } else { 'L' });
    }
    path + "Z"
}

/// La sagoma di un artista in un quadrato di 100 unità.
pub fn outline(id: &str) -> String {
    let (shape, turn) = of(id);
    path(50.0, turn, |a| 49.0 * radius(shape, a))
}

/// L'indicatore di caricamento dopo `time` millisecondi, in un quadrato di 48 unità. Nasce da un cerchio:
/// `much` va da 0, tondo, a 1.
pub fn melting(time: f32, much: f32) -> String {
    let step = (time / STEP_MS).max(0.0);
    let (now, part) = (step.floor() as usize, step.fract());
    // Arriva un po' oltre e torna, come la molla di Material.
    let (t, over) = ((part * 1.35).min(1.0) - 1.0, 1.2);
    let blend = 1.0 + (over + 1.0) * t.powi(3) + over * t.powi(2);
    let (from, to) = (LOADING[now % LOADING.len()], LOADING[(now + 1) % LOADING.len()]);
    let turn = (now as f32 + blend) * PI / 2.0 + time / 4_666.0 * TAU;
    path(24.0, turn % TAU, |a| 19.0 * (1.0 - much + much * (radius(from, a) * (1.0 - blend) + radius(to, a) * blend)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_artist_keeps_its_shape() {
        assert_eq!(outline("UC1"), outline("UC1"));
        assert_ne!(melting(0.0, 1.0), melting(300.0, 1.0));
    }
}
