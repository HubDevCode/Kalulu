use crate::Theme;
use material_colors::{color::Rgb, theme::ThemeBuilder};
use slint::Color;

/// Ricava i ruoli scuri di Material 3 da un colore della copertina.
pub fn apply(theme: &Theme, seed: Color) {
    let s = ThemeBuilder::with_source(Rgb::new(seed.red(), seed.green(), seed.blue())).build().schemes.dark;
    let c = |c: Rgb| Color::from_rgb_u8(c.red, c.green, c.blue);
    theme.set_primary(c(s.primary));
    theme.set_on_primary(c(s.on_primary));
    theme.set_primary_container(c(s.primary_container));
    theme.set_on_primary_container(c(s.on_primary_container));
    theme.set_secondary_container(c(s.secondary_container));
    theme.set_on_secondary_container(c(s.on_secondary_container));
    theme.set_surface(c(s.surface));
    theme.set_container_low(c(s.surface_container_low));
    theme.set_container(c(s.surface_container));
    theme.set_container_high(c(s.surface_container_high));
    theme.set_on_surface(c(s.on_surface));
    theme.set_on_surface_variant(c(s.on_surface_variant));
    theme.set_outline_variant(c(s.outline_variant));
}
