use crate::Palette;
use material_colors::{
    color::Rgb,
    dynamic_color::{SpecVersion, Variant},
    hct::Hct,
    theme::ThemeBuilder,
};
use slint::Color;
use std::cell::RefCell;

thread_local! {
    static SYSTEM: RefCell<Option<kalulu_desktop::Palette>> = const { RefCell::new(None) };
}

/// I colori scelti da Matugen; `None` se non ci sono più.
pub fn set_system(palette: Option<kalulu_desktop::Palette>) {
    SYSTEM.set(palette);
}

/// I colori del sistema, se ci sono.
pub fn system(black: bool) -> Option<Palette> {
    SYSTEM.with_borrow(|p| {
        let p = p.as_ref()?;
        let c = |role| p.color(role, true).map(|[r, g, b]| Color::from_rgb_u8(r, g, b));
        Some(Palette {
            primary: c("primary")?,
            on_primary: c("on_primary")?,
            primary_container: c("primary_container")?,
            on_primary_container: c("on_primary_container")?,
            secondary_container: c("secondary_container")?,
            on_secondary_container: c("on_secondary_container")?,
            tertiary: c("tertiary")?,
            tertiary_container: c("tertiary_container")?,
            on_tertiary_container: c("on_tertiary_container")?,
            surface: if black { Color::from_rgb_u8(0, 0, 0) } else { c("surface")? },
            container_low: c("surface_container_low")?,
            container: c("surface_container")?,
            container_high: c("surface_container_high")?,
            container_highest: c("surface_container_highest")?,
            on_surface: c("on_surface")?,
            on_surface_variant: c("on_surface_variant")?,
            outline_variant: c("outline_variant")?,
            primary_fixed: c("primary_fixed").or_else(|| c("primary"))?,
        })
    })
}

/// Ricava i ruoli scuri di Material 3 da un colore della copertina, con le regole di Meld:
/// la variante dipende da quanto è acceso il colore e la specifica è quella del 2025.
pub fn palette(seed: Color, black: bool) -> Palette {
    let seed = Rgb::new(seed.red(), seed.green(), seed.blue());
    let scheme = |variant| {
        ThemeBuilder::with_source(seed).variant(variant).spec_version(SpecVersion::Spec2025).build().schemes.dark
    };
    let s = scheme(variant(Hct::new(seed).get_chroma()));
    // Gli sfondi restano quasi neri come nei concept: con `Vibrant` diventerebbero rossi o viola.
    let calm = scheme(Variant::TonalSpot);
    let c = |c: Rgb| Color::from_rgb_u8(c.red, c.green, c.blue);
    let dark = |c: Rgb| if black { Color::from_rgb_u8(c.red / 3, c.green / 3, c.blue / 3) } else { Color::from_rgb_u8(c.red, c.green, c.blue) };
    Palette {
        primary: c(s.primary),
        on_primary: c(s.on_primary),
        primary_container: c(s.primary_container),
        on_primary_container: c(s.on_primary_container),
        secondary_container: c(s.secondary_container),
        on_secondary_container: c(s.on_secondary_container),
        tertiary: c(s.tertiary),
        tertiary_container: c(s.tertiary_container),
        on_tertiary_container: c(s.on_tertiary_container),
        surface: if black { Color::from_rgb_u8(0, 0, 0) } else { c(calm.surface) },
        container_low: dark(calm.surface_container_low),
        container: dark(calm.surface_container),
        container_high: c(calm.surface_container_high),
        container_highest: c(calm.surface_container_highest),
        on_surface: c(s.on_surface),
        on_surface_variant: c(s.on_surface_variant),
        outline_variant: c(s.outline_variant),
        primary_fixed: c(s.primary_fixed),
    }
}

fn variant(chroma: f64) -> Variant {
    match chroma {
        c if c < 24.0 => Variant::Neutral,
        c if c < 48.0 => Variant::TonalSpot,
        _ => Variant::Vibrant,
    }
}

/// Onda della barra di avanzamento, a tratti di 4 px.
pub fn wave(width: f32, wavelength: f32, amplitude: f32, phase: f32) -> String {
    use std::fmt::Write;
    const STEP: f32 = 4.0;
    let y = |x: f32| amplitude * ((x + phase) / wavelength.max(1.0) * std::f32::consts::TAU).sin();
    let mut path = format!("M 0 {:.2}", y(0.0));
    let mut x = 0.0;
    while x < width {
        x = (x + STEP).min(width);
        let _ = write!(path, " L {x:.2} {:.2}", y(x));
    }
    path
}

/// L'anello ondulato di Material 3, in un quadrato di 36 unità, pieno fino a `part`.
pub fn ring(part: f32, time: f32) -> String {
    use std::fmt::Write;
    use std::f32::consts::{FRAC_PI_2, TAU};
    const WAVES: f32 = 8.0;
    const SPIN_MS: f32 = 6_000.0;
    let part = part.clamp(0.0, 1.0);
    // Vicino all'inizio e alla fine l'onda si spiana.
    let swell = 1.2 * (part.min(1.0 - part) / 0.1).clamp(0.0, 1.0);
    let steps = (part * 120.0).ceil().max(1.0) as usize;
    let mut path = String::new();
    for i in 0..=steps {
        let turn = part * i as f32 / steps as f32 * TAU;
        let radius = 15.0 + swell * (turn * WAVES + time / SPIN_MS * TAU * WAVES).sin();
        let (y, x) = (turn - FRAC_PI_2).sin_cos();
        let _ = write!(path, "{} {:.2} {:.2} ", if i == 0 { 'M' } else { 'L' }, 18.0 + radius * x, 18.0 + radius * y);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grey_covers_stay_neutral_and_bright_ones_vibrant() {
        assert_eq!(variant(5.0), Variant::Neutral);
        assert_eq!(variant(30.0), Variant::TonalSpot);
        assert_eq!(variant(70.0), Variant::Vibrant);
    }

    #[test]
    fn a_ring_starts_at_the_top_and_closes() {
        assert!(ring(0.0, 0.0).starts_with("M 18.00 3.00"));
        assert!(ring(1.0, 0.0).trim_end().ends_with("L 18.00 3.00"));
    }

    #[test]
    fn wave_covers_the_width() {
        assert_eq!(wave(10.0, 40.0, 0.0, 0.0), "M 0 0.00 L 4.00 0.00 L 8.00 0.00 L 10.00 0.00");
        assert!(wave(10.0, 40.0, 3.0, 10.0).starts_with("M 0 3.00"));
        assert_eq!(wave(0.0, 40.0, 3.0, 0.0), "M 0 0.00");
    }
}
