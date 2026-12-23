//! Interfaccia di Kalulu. Per ora mostra dati d'esempio: serve a decidere l'aspetto.

slint::include_modules!();

mod demo;
mod theme;

use slint::{ComponentHandle, Model};

/// Crea la finestra con i dati d'esempio.
pub fn window() -> Result<App, slint::PlatformError> {
    let app = App::new()?;
    app.global::<Wave>().on_path(|width, wavelength, amplitude, phase| {
        theme::wave(width, wavelength, amplitude, phase).into()
    });
    demo::fill(&app);
    let weak = app.as_weak();
    app.global::<Player>().on_song_changed(move |at| {
        if let Some(app) = weak.upgrade() {
            recolor(&app, at);
        }
    });
    recolor(&app, 0);
    Ok(app)
}

/// Prende i colori dell'app dalla copertina del brano.
fn recolor(app: &App, at: i32) {
    if let Some(song) = usize::try_from(at).ok().and_then(|i| app.global::<Player>().get_songs().row_data(i)) {
        let theme = app.global::<Theme>();
        let palette = theme::palette(song.tint);
        if theme.get_side() == 0.0 {
            theme.set_odd(palette);
            theme.set_side(1.0);
        } else {
            theme.set_even(palette);
            theme.set_side(0.0);
        }
    }
}
