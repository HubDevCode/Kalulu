//! I colori di una scheda: i ruoli di Material 3 calcolati dal colore della sua copertina.

use crate::space::Color;
use material_colors::{color::Rgb, dynamic_color::{DynamicScheme, Variant}, hct::Hct};

/// Il viola di Kalulu, quando non c'è una copertina.
pub const VIOLET: Color = [122, 90, 240];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tones {
    /// Il fondo in alto, in basso e le due luci che si muovono.
    pub top: Color,
    pub low: Color,
    pub glow: Color,
    pub glow2: Color,
    pub ink: Color,
    pub quiet: Color,
    pub primary: Color,
    pub on_primary: Color,
    pub container: Color,
    pub on_container: Color,
    pub second: Color,
    pub on_second: Color,
    pub tertiary: Color,
    pub on_tertiary: Color,
    /// Lati e retri degli oggetti.
    pub deep: Color,
}

/// Come si veste una scheda: quasi nera, a colori pieni o chiara.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mood {
    Night,
    Bold,
    Day,
}

pub fn tones(seed: Color, mood: Mood) -> Tones {
    let seed = Rgb::new(seed[0], seed[1], seed[2]);
    let chroma = Hct::new(seed).get_chroma();
    // Una copertina grigia resta grigia, come nel resto dell'app.
    let variant = if chroma < 8.0 { Variant::Neutral } else if chroma < 24.0 { Variant::TonalSpot } else { Variant::Fidelity };
    let scheme = DynamicScheme::by_variant(seed, &variant, true, None);
    let c = |c: Rgb| [c.red, c.green, c.blue];
    let p = |tone: i32| c(scheme.primary_palette.tone(tone));
    let s = |tone: i32| c(scheme.secondary_palette.tone(tone));
    let t = |tone: i32| c(scheme.tertiary_palette.tone(tone));
    match mood {
        Mood::Night => Tones { top: p(12), low: p(4), glow: p(34), glow2: t(28), ink: p(98), quiet: p(80), primary: p(80), on_primary: p(20), container: p(30), on_container: p(90), second: s(30), on_second: s(90), tertiary: t(80), on_tertiary: t(20), deep: p(22) },
        Mood::Bold => Tones { top: p(36), low: p(20), glow: t(42), glow2: p(48), ink: p(99), quiet: p(90), primary: p(90), on_primary: p(20), container: p(24), on_container: p(95), second: s(20), on_second: s(95), tertiary: t(88), on_tertiary: t(20), deep: p(16) },
        Mood::Day => Tones { top: p(92), low: p(84), glow: t(90), glow2: p(96), ink: p(10), quiet: p(28), primary: p(36), on_primary: p(100), container: p(70), on_container: p(8), second: s(94), on_second: s(12), tertiary: t(36), on_tertiary: t(100), deep: p(26) },
    }
}

/// Quanto si staccano due colori, da 1 a 21 (WCAG).
pub fn contrast(a: Color, b: Color) -> f32 {
    let light = |c: Color| {
        let one = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * one(c[0]) + 0.7152 * one(c[1]) + 0.0722 * one(c[2])
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_can_be_read_in_every_mood() {
        for seed in [VIOLET, [217, 88, 58], [201, 193, 74], [58, 167, 122], [128, 128, 128], [250, 250, 250], [4, 4, 8], [255, 0, 40]] {
            for mood in [Mood::Night, Mood::Bold, Mood::Day] {
                let t = tones(seed, mood);
                for back in [t.top, t.low, t.glow, t.glow2] {
                    let ink = contrast(t.ink, back);
                    assert!(ink >= 4.5, "{seed:?} {mood:?} {back:?} {ink}");
                }
                for (ink, back) in [(t.on_primary, t.primary), (t.on_container, t.container), (t.on_second, t.second), (t.on_tertiary, t.tertiary), (t.quiet, t.top), (t.quiet, t.low)] {
                    assert!(contrast(ink, back) >= 4.0, "{seed:?} {mood:?} {ink:?} {back:?}");
                }
            }
        }
    }
}
