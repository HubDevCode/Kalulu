use crate::Palette;
use material_colors::{
    color::Rgb,
    dynamic_color::{SpecVersion, Variant},
    hct::Hct,
    theme::ThemeBuilder,
};
use slint::Color;
use std::cell::{Cell, RefCell};

thread_local! {
    static SYSTEM: RefCell<Option<kalulu_desktop::Palette>> = const { RefCell::new(None) };
}

/// I colori scelti da Matugen; `None` se non ci sono più.
#[cfg(all(unix, not(target_os = "ios")))]
pub fn set_system(palette: Option<kalulu_desktop::Palette>) {
    SYSTEM.set(palette);
}

/// Da dove vengono i colori dell'app: le scelte di Meld.
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Tone {
    /// 0 come il sistema, 1 chiaro, 2 scuro, 3 nero puro.
    pub mode: i32,
    pub matugen: bool,
    pub material_you: bool,
    /// Dalla copertina del brano.
    pub dynamic: bool,
    pub seed: i32,
    /// 0 decide il colore, poi le tavolozze di Material 3.
    pub palette: i32,
}

/// I colori tra cui scegliere; il primo è il viola di Kalulu.
pub const SEEDS: [u32; 12] = [
    0x7a5af0, 0x5c6bc0, 0x2196f3, 0x00acc1, 0x009688, 0x43a047, 0x9e9d24, 0xf9a825, 0xf4511e, 0xe53935, 0xec407a, 0x8d6e63,
];

thread_local! {
    static TONE: RefCell<Tone> = const { RefCell::new(Tone { mode: 2, matugen: false, material_you: true, dynamic: true, seed: 0, palette: 0 }) };
    /// Il colore dell'ultima copertina; all'inizio il viola di Kalulu.
    static COVER: std::cell::Cell<Color> = Cell::new(seed(0));
    static OVER_FILM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SYSTEM_DARK: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Vero se è cambiato qualcosa.
pub fn set_tone(tone: Tone) -> bool {
    TONE.replace(tone) != tone
}

/// Il computer è passato al chiaro o allo scuro. Vero se l'app lo segue.
pub fn set_system_dark(dark: bool) -> bool {
    SYSTEM_DARK.replace(dark) != dark && TONE.with_borrow(|t| t.mode == 0)
}

pub fn set_cover(tint: Color) {
    COVER.set(tint);
}

pub fn cover() -> Color {
    COVER.get()
}

fn is_light(tone: Tone) -> bool {
    tone.mode == 1 || (tone.mode == 0 && !SYSTEM_DARK.get())
}

/// Il fondo da cui si apre l'app, senza ancora colori. Gli stessi di `android/res/values/styles.xml`.
pub fn ground() -> Color {
    let tone = TONE.with_borrow(|t| *t);
    match (is_light(tone), tone.mode) {
        (true, _) => Color::from_rgb_u8(0xfa, 0xf8, 0xfc),
        (_, 3) => Color::from_rgb_u8(0, 0, 0),
        _ => Color::from_rgb_u8(0x12, 0x11, 0x15),
    }
}

pub fn seed(at: i32) -> Color {
    let c = SEEDS[(at.max(0) as usize).min(SEEDS.len() - 1)];
    Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// Sopra a un Canvas le scritte sono chiare anche col tema chiaro. Vero se cambia qualcosa.
pub fn set_over_film(on: bool) -> bool {
    OVER_FILM.replace(on) != on
}

/// La tavolozza di adesso, se la copertina è di questo colore.
pub fn current(cover: Color) -> Palette {
    let tone = TONE.with_borrow(|t| *t);
    let light = !OVER_FILM.get() && is_light(tone);
    let black = tone.mode == 3;
    let from = match (tone.material_you, tone.dynamic) {
        (true, true) => cover,
        (true, false) => seed(0),
        _ => seed(tone.seed),
    };
    tone.matugen.then(|| system(light, black)).flatten().unwrap_or_else(|| palette(from, light, black, tone.palette))
}

/// I colori del sistema, se ci sono.
fn system(light: bool, black: bool) -> Option<Palette> {
    SYSTEM.with_borrow(|p| {
        let p = p.as_ref()?;
        let c = |role| p.color(role, !light).map(|[r, g, b]| Color::from_rgb_u8(r, g, b));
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

/// Ricava i ruoli di Material 3 da un colore della copertina, con le regole di Meld:
/// la variante dipende da quanto è acceso il colore e la specifica è quella del 2025.
pub fn palette(seed: Color, light: bool, black: bool, style: i32) -> Palette {
    let seed = Rgb::new(seed.red(), seed.green(), seed.blue());
    let scheme = |variant| {
        let all = ThemeBuilder::with_source(seed).variant(variant).spec_version(SpecVersion::Spec2025).build().schemes;
        if light { all.light } else { all.dark }
    };
    let chosen = match style {
        1 => Variant::TonalSpot,
        2 => Variant::Vibrant,
        3 => Variant::Expressive,
        4 => Variant::Rainbow,
        5 => Variant::FruitSalad,
        6 => Variant::Monochrome,
        7 => Variant::Neutral,
        8 => Variant::Content,
        _ => variant(Hct::new(seed).get_chroma()),
    };
    let s = scheme(chosen);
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
    fn the_ground_follows_the_choice_and_the_system() {
        let with = |mode| {
            TONE.with_borrow_mut(|t| t.mode = mode);
            ground().red()
        };
        assert!(with(1) > 200 && with(2) < 60 && with(3) == 0);
        SYSTEM_DARK.set(false);
        assert!(with(0) > 200);
        SYSTEM_DARK.set(true);
        assert!(with(0) < 60);
    }

    #[test]
    fn grey_covers_stay_neutral_and_bright_ones_vibrant() {
        assert_eq!(variant(5.0), Variant::Neutral);
        assert_eq!(variant(30.0), Variant::TonalSpot);
        assert_eq!(variant(70.0), Variant::Vibrant);
    }

    #[test]
    fn light_and_black_change_the_background() {
        let seed = Color::from_rgb_u8(200, 40, 60);
        let bright = |light, black| palette(seed, light, black, 0).surface.red();
        assert!(bright(true, false) > 200 && bright(false, false) < 60);
        assert_eq!(bright(false, true), 0);
        assert_ne!(palette(seed, false, false, 2).primary, palette(seed, false, false, 6).primary);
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
