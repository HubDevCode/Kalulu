//! Il movimento di Material 3 Expressive: molle per ciò che si sposta, molle senza rimbalzo per colori e
//! trasparenze, e la curva «emphasized». I tempi sono in secondi.

/// Una molla: quanto si smorza e quanto è rigida.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring(pub f32, pub f32);

/// I valori di Material 3 Expressive (`ExpressiveMotionTokens.kt`).
pub const FAST: Spring = Spring(0.6, 800.0);
pub const NORMAL: Spring = Spring(0.8, 380.0);
pub const SLOW: Spring = Spring(0.8, 200.0);
pub const FADE_FAST: Spring = Spring(1.0, 3800.0);
pub const FADE: Spring = Spring(1.0, 1600.0);
pub const FADE_SLOW: Spring = Spring(1.0, 800.0);
/// Per gli oggetti grandi del racconto: la stessa famiglia, molto più morbida.
pub const GRAND: Spring = Spring(0.72, 42.0);

impl Spring {
    /// Da 0 a 1, `t` secondi dopo la partenza; con poco smorzamento supera l'arrivo e torna.
    pub fn at(self, t: f32) -> f32 {
        if t <= 0.0 {
            return 0.0;
        }
        let Spring(damping, stiffness) = self;
        let speed = stiffness.sqrt();
        if damping >= 1.0 {
            return 1.0 - (1.0 + speed * t) * (-speed * t).exp();
        }
        let turn = speed * (1.0 - damping * damping).sqrt();
        let (sin, cos) = (turn * t).sin_cos();
        1.0 - (-damping * speed * t).exp() * (cos + damping * speed / turn * sin)
    }
}

/// La parte di strada fatta tra due istanti, da 0 a 1.
pub fn part(t: f32, from: f32, to: f32) -> f32 {
    ((t - from) / (to - from)).clamp(0.0, 1.0)
}

/// La stessa, morbida ai due capi.
pub fn soft(t: f32, from: f32, to: f32) -> f32 {
    let p = part(t, from, to);
    p * p * (3.0 - 2.0 * p)
}

/// Sale e torna giù tra due istanti.
pub fn hump(t: f32, from: f32, to: f32) -> f32 {
    let p = part(t, from, to);
    4.0 * p * (1.0 - p)
}

pub fn mix(a: f32, b: f32, part: f32) -> f32 {
    a + (b - a) * part
}

/// Un tratto di Bézier: la `y` dove la curva ha quella `x`.
fn bezier(p: [(f32, f32); 4], x: f32) -> f32 {
    let along = |t: f32, i: fn(&(f32, f32)) -> f32| {
        let u = 1.0 - t;
        u * u * u * i(&p[0]) + 3.0 * u * u * t * i(&p[1]) + 3.0 * u * t * t * i(&p[2]) + t * t * t * i(&p[3])
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..18 {
        let middle = (low + high) / 2.0;
        if along(middle, |p| p.0) < x { low = middle } else { high = middle }
    }
    along(low, |p| p.1)
}

/// La curva «emphasized»: due tratti, parte piano e arriva lunghissima.
pub fn emphasized(p: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    if p < 0.166_666 {
        bezier([(0.0, 0.0), (0.05, 0.0), (0.133_333, 0.06), (0.166_666, 0.4)], p)
    } else {
        bezier([(0.166_666, 0.4), (0.208_333, 0.82), (0.25, 1.0), (1.0, 1.0)], p)
    }
}

/// Un numero sempre uguale per lo stesso posto, da 0 a 1: sparge le cose senza tirare a sorte.
pub fn chance(seed: u32) -> f32 {
    let mut n = seed.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    n = (n ^ (n >> 15)).wrapping_mul(0x85eb_ca6b);
    n = (n ^ (n >> 13)).wrapping_mul(0xc2b2_ae35);
    ((n ^ (n >> 16)) >> 8) as f32 / (1u32 << 24) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn springs_arrive_and_only_the_spatial_ones_overshoot() {
        for spring in [FAST, NORMAL, SLOW, GRAND, FADE, FADE_FAST, FADE_SLOW] {
            assert_eq!((spring.at(-1.0), spring.at(0.0)), (0.0, 0.0));
            assert!((spring.at(4.0) - 1.0).abs() < 0.001, "{spring:?}");
            let top = (0..2000).map(|i| spring.at(i as f32 / 500.0)).fold(0.0, f32::max);
            assert_eq!(top > 1.0001, spring.0 < 1.0, "{spring:?} {top}");
            assert!(top < 1.12, "{spring:?} {top}");
        }
    }

    #[test]
    fn the_emphasized_curve_passes_through_its_knee() {
        assert!((emphasized(0.0), emphasized(1.0)) == (0.0, 1.0) || emphasized(1.0) > 0.999);
        assert!((emphasized(0.166_666) - 0.4).abs() < 0.01);
        let all: Vec<f32> = (0..=100).map(|i| emphasized(i as f32 / 100.0)).collect();
        assert!(all.windows(2).all(|w| w[1] >= w[0] - 1e-4));
    }

    #[test]
    fn chances_are_spread() {
        let mean = (0..4000).map(chance).sum::<f32>() / 4000.0;
        assert!((mean - 0.5).abs() < 0.02 && chance(7) == chance(7) && chance(7) != chance(8));
    }
}
