//! Gli stessi colori di `kalulu-app/src/theme.rs` e `covers.rs`, senza Slint: se cambiano là vanno cambiati qui.

use material_colors::{
    color::Rgb,
    dynamic_color::{SpecVersion, Variant},
    hct::Hct,
    quantize::{Quantizer, QuantizerCelebi},
    score::Score,
    theme::ThemeBuilder,
};

pub const ROLES: usize = 18;

fn number(c: Rgb) -> u32 {
    u32::from(c.red) << 16 | u32::from(c.green) << 8 | u32::from(c.blue)
}

pub fn palette(seed: u32, light: bool, black: bool, style: i32) -> [u32; ROLES] {
    let seed = Rgb::new((seed >> 16) as u8, (seed >> 8) as u8, seed as u8);
    let scheme = |variant| {
        let all = ThemeBuilder::with_source(seed).variant(variant).spec_version(SpecVersion::Spec2025).build().schemes;
        if light { all.light } else { all.dark }
    };
    let s = scheme(match style {
        1 => Variant::TonalSpot,
        2 => Variant::Vibrant,
        3 => Variant::Expressive,
        4 => Variant::Rainbow,
        5 => Variant::FruitSalad,
        6 => Variant::Monochrome,
        7 => Variant::Neutral,
        8 => Variant::Content,
        _ => match Hct::new(seed).get_chroma() {
            c if c < 24.0 => Variant::Neutral,
            c if c < 48.0 => Variant::TonalSpot,
            _ => Variant::Vibrant,
        },
    });
    // Gli sfondi restano quasi neri come nei concept: con `Vibrant` diventerebbero rossi o viola.
    let calm = scheme(Variant::TonalSpot);
    let dark = |c: Rgb| if black { Rgb::new(c.red / 3, c.green / 3, c.blue / 3) } else { c };
    [
        s.primary,
        s.on_primary,
        s.primary_container,
        s.on_primary_container,
        s.secondary_container,
        s.on_secondary_container,
        s.tertiary,
        s.tertiary_container,
        s.on_tertiary_container,
        if black { Rgb::new(0, 0, 0) } else { calm.surface },
        dark(calm.surface_container_low),
        dark(calm.surface_container),
        calm.surface_container_high,
        calm.surface_container_highest,
        s.on_surface,
        s.on_surface_variant,
        s.outline_variant,
        s.primary_fixed,
    ]
    .map(number)
}

/// Il colore da cui nasce il tema, scelto come fa Android: il più adatto, non il più diffuso.
pub fn main_color(rgba: &[u8]) -> u32 {
    let pixels: Vec<Rgb> = rgba.chunks_exact(4).map(|p| Rgb::new(p[0], p[1], p[2])).collect();
    let found = QuantizerCelebi::quantize(&pixels, 128).color_to_count;
    let common = found.iter().max_by_key(|(_, n)| **n).map(|(c, _)| *c);
    number(Score::score(&found, Some(1), common, None).first().copied().unwrap_or(Rgb::new(122, 90, 240)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_and_black_change_the_background() {
        let surface = |light, black| palette(0xc8283c, light, black, 0)[9];
        assert!(surface(true, false) >> 16 > 200 && surface(false, false) >> 16 < 60);
        assert_eq!(surface(false, true), 0);
    }

    #[test]
    fn a_red_cover_gives_a_red() {
        let red = main_color(&[200, 30, 40, 255].repeat(64));
        assert!(red >> 16 > 150 && (red >> 8 & 255) < 90, "{red:06x}");
    }
}
