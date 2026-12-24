//! Interfaccia di Kalulu, collegata al motore da `engine`.

slint::include_modules!();

mod covers;
mod demo;
mod engine;
mod mixing;
mod theme;

use slint::{Color, ComponentHandle, Model};

/// Il colore di Kalulu.
const VIOLET: Color = Color::from_rgb_u8(0x7a, 0x5a, 0xf0);

fn blank() -> Result<App, slint::PlatformError> {
    let app = App::new()?;
    app.global::<Wave>().on_path(|width, wavelength, amplitude, phase| {
        theme::wave(width, wavelength, amplitude, phase).into()
    });
    Ok(app)
}

/// Prepara la finestra col motore acceso. Alla fine va chiamata [`close`].
pub fn open() -> Result<App, Box<dyn std::error::Error>> {
    let app = blank()?;
    recolor(&app, VIOLET);
    engine::start(&app)?;
    Ok(app)
}

/// Salva tutto e spegne il motore.
pub fn close() {
    engine::stop();
}

/// Apre Kalulu e aspetta che si chiuda.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let app = open()?;
    // Il nome con cui il desktop riconosce la finestra.
    slint::set_xdg_app_id("kalulu")?;
    let result = app.run();
    close();
    Ok(result?)
}

/// La finestra con dati inventati e senza motore, per le immagini delle schermate.
pub fn example() -> Result<App, slint::PlatformError> {
    let app = blank()?;
    demo::fill(&app);
    Ok(app)
}

/// Prende i colori dell'app dalla copertina del brano.
fn recolor(app: &App, tint: Color) {
    let theme = app.global::<Theme>();
    let look = app.global::<Look>();
    let tint = if look.get_colors() == 1 { VIOLET } else { tint };
    let palette = theme::palette(tint, look.get_black());
    if theme.get_side() == 0.0 {
        theme.set_odd(palette);
        theme.set_side(1.0);
    } else {
        theme.set_even(palette);
        theme.set_side(0.0);
    }
}
