//! Lo spartito dietro alla ricerca: fermo è un disegno, mentre il coniglio ascolta scorre come la musica.

use std::f32::consts::TAU;
use std::fmt::Write;

const POINTS: usize = 44;

/// A che altezza passa la prima riga, in parti dell'altezza. `t` va da 0 a 1 lungo la curva.
fn rest(t: f32) -> (f32, f32) {
    let (a, b, c, d) = ((1.0 - t).powi(3), 3.0 * (1.0 - t).powi(2) * t, 3.0 * (1.0 - t) * t * t, t.powi(3));
    (b * 0.3 + c * 0.45 + d, a * 0.24 + b * 0.04 + c * 0.7 + d * 0.46)
}

/// Quanto l'onda sposta la riga in quel punto.
fn swell(x: f32, time: f32, flow: f32, loud: f32) -> f32 {
    flow * ((0.03 + 0.03 * loud) * ((x * 1.25 + time * 0.3) * TAU).sin() + 0.014 * ((x * 2.6 + time * 0.47) * TAU).sin())
}

/// Le cinque righe, in un riquadro di quelle misure. `flow` da 0 a 1 dice quanto si muovono.
pub fn lines(width: f32, height: f32, time: f32, flow: f32, loud: f32) -> String {
    let mut out = String::with_capacity(5 * POINTS * 14);
    for i in 0..5 {
        for k in 0..=POINTS {
            let (x, y) = rest(k as f32 / POINTS as f32);
            // Le righe respirano: si allargano e si stringono mentre passa l'onda.
            let apart = 0.024 * (1.0 + 0.35 * flow * ((x * 0.8 + time * 0.22) * TAU).sin());
            let y = y + i as f32 * apart + swell(x, time, flow, loud);
            let _ = write!(out, "{} {:.1} {:.1} ", if k == 0 { 'M' } else { 'L' }, x * width, y * height);
        }
    }
    out
}

/// L'altezza della riga di mezzo in `x`, in parti dell'altezza: ci stanno sopra le note.
pub fn height(x: f32, time: f32, flow: f32, loud: f32) -> f32 {
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..12 {
        let middle = (low + high) / 2.0;
        if rest(middle).0 < x { low = middle } else { high = middle }
    }
    rest((low + high) / 2.0).1 + 0.048 + swell(x, time, flow, loud)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notes_sit_on_the_lines() {
        for (at, y) in [(0.0, 0.24), (1.0, 0.46)] {
            assert!((height(at, 3.0, 0.0, 0.0) - y - 0.048).abs() < 0.01);
        }
        for i in 0..=20 {
            assert!((0.0..0.75).contains(&height(i as f32 / 20.0, i as f32, 1.0, 1.0)));
        }
        assert_eq!(lines(400.0, 800.0, 0.0, 0.0, 0.0).matches('M').count(), 5);
        // Ferma, il tempo non la cambia.
        assert_eq!(lines(400.0, 800.0, 0.0, 0.0, 0.0), lines(400.0, 800.0, 9.0, 0.0, 1.0));
    }
}
