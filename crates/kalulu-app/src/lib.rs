//! Interfaccia di Kalulu, collegata al motore da `engine`.

slint::include_modules!();

#[cfg(target_os = "android")]
use phone::{FileDialog, deliver};
#[cfg(not(target_os = "android"))]
use rfd::FileDialog;

mod covers;
mod dawn;
mod demo;
pub use demo::sample_share;
mod engine;
mod fonts;
mod mixing;
mod bunny;
mod sleuth;
mod stave;
mod menu;
#[cfg(target_os = "android")]
pub mod phone;
mod shapes;
mod story;
pub use story::pose_story;
mod theme;
mod visualizer;

use slint::{Color, ComponentHandle, Model};

/// L'app minimale: niente si muove e ciò che pesa è spento. Lo dice anche a Slint, che è chi muove le cose.
pub(crate) use i_slint_core::animations::still;

fn blank() -> Result<App, slint::PlatformError> {
    let app = App::new()?;
    // Senza una scelta Slint prenderebbe la lingua del sistema, e metà dei testi non sarebbe in inglese.
    slint::select_bundled_translation("").ok();
    kalulu_share::own_fonts(fonts::folder());
    app.global::<Theme>().set_seeds(slint::ModelRc::new(slint::VecModel::from((0..theme::SEEDS.len()).map(|i| theme::seed(i as i32)).collect::<Vec<_>>())));
    app.global::<Theme>().set_ground(theme::ground());
    let weak = app.as_weak();
    app.global::<Look>().on_system_changed(move |dark| {
        dawn::keep_dark(dark);
        if let Some(app) = weak.upgrade().filter(|_| theme::set_system_dark(dark)) {
            refresh(&app);
        }
    });
    app.global::<Wave>().on_ring(|part, time| theme::ring(part, time).into());
    app.global::<Wave>().on_loading(|time| shapes::loading(time).into());
    app.global::<Wave>().on_artist(|cover, id| shapes::artist(cover, &id));
    app.global::<Wave>().on_portrait(|cover, id| shapes::portrait(cover, &id));
    app.global::<Wave>().on_outline(|id| shapes::outline(&id).into());
    app.global::<Wave>().on_spinning(shapes::spinning);
    app.global::<Wave>().on_framed(shapes::framed);
    app.global::<Wave>().on_bunny(|solid, time, search, loud, dance, joy| bunny::acting(solid, time, bunny::Act { search, loud, dance, joy }).into());
    app.global::<Wave>().on_sleuth(|layer, time| sleuth::draw(layer, time).into());
    app.global::<Wave>().on_melting(|time, much| shapes::melting(time, much).into());
    app.global::<Wave>().on_stave(|width, height, time, flow, loud| stave::lines(width, height, time, flow, loud).into());
    app.global::<Wave>().on_stave_at(stave::height);
    app.global::<Wave>().on_intro(|solid, time, leave| bunny::intro(solid, time, leave).into());
    app.global::<Nav>().set_version(env!("CARGO_PKG_VERSION").into());
    app.global::<Wave>().on_path(|width, wavelength, amplitude, phase| {
        theme::wave(width, wavelength, amplitude, phase).into()
    });
    Ok(app)
}

/// Sul computer un file salvato è già al suo posto.
#[cfg(not(target_os = "android"))]
fn deliver(_: &std::path::Path) -> Result<(), String> {
    Ok(())
}

/// Sugli schermi veloci (120, 165 Hz) ogni animazione ridisegnerebbe la finestra a ogni scatto dello schermo:
/// sessanta volte al secondo bastano. Va chiamata a ogni passo del disegno.
pub fn rest_between_frames(state: &slint::RenderingState) {
    const LEAST: std::time::Duration = std::time::Duration::from_millis(15);
    thread_local!(static LAST: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) });
    if matches!(state, slint::RenderingState::BeforeRendering) {
        if let Some(last) = LAST.get() {
            std::thread::sleep(LEAST.saturating_sub(last.elapsed()));
        }
        LAST.set(Some(std::time::Instant::now()));
    }
}

/// Prepara la finestra col motore acceso. Alla fine va chiamata [`close`].
pub fn open() -> Result<App, Box<dyn std::error::Error>> {
    let app = blank()?;
    // L'ultimo colore usato; il viola solo se non ce n'è ancora uno.
    dawn::load(&engine::data_folder());
    engine::start(&app)?;
    settle(&app);
    app.global::<Theme>().set_ground(theme::ground());
    Ok(app)
}

/// Salva tutto e spegne il motore.
pub fn close() {
    engine::stop();
}

/// Apre Kalulu e aspetta che si chiuda.
#[cfg(not(target_os = "android"))]
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let link = std::env::args().nth(1);
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map(|d| std::path::PathBuf::from(d).join("kalulu"));
    #[cfg(windows)]
    let folder = folder.or_else(|| Some(engine::data_folder()));
    // Raggruppa le finestre e dice ai comandi multimediali chi suona.
    #[cfg(windows)]
    kalulu_windows::window::name_process("Kalulu");
    // Una copia sola: la seconda passa il link alla prima e si chiude.
    let instance = match &folder {
        Some(folder) => match kalulu_desktop::Instance::claim(folder, link.as_deref()) {
            Ok(None) => return Ok(()),
            Ok(instance) => instance,
            Err(e) => {
                eprintln!("single instance: {e}");
                None
            }
        },
        None => None,
    };
    // I pulsanti «Ascolta su Kalulu» aprono questo programma.
    std::thread::spawn(|| {
        if let Err(e) = kalulu_desktop::register() {
            eprintln!("kalulu:// links: {e}");
        }
    });
    let app = open()?;
    app.global::<Nav>().set_starting(!still());
    if let Some(instance) = instance {
        instance.listen(engine::called);
    }
    engine::dock();
    engine::called(link);
    // Senza scheda grafica non si può sapere quando si disegna: lì il ritmo resta quello dello schermo.
    let _ = app.window().set_rendering_notifier(|state, _| rest_between_frames(&state));
    // Il nome con cui il desktop riconosce la finestra.
    slint::set_xdg_app_id("kalulu")?;
    let result = app.run();
    close();
    #[cfg(target_os = "linux")]
    kalulu_desktop::appimage::reopen_if_asked();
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
    theme::set_cover(tint);
    refresh(app);
}

/// Il tema chiaro o quello scuro, per le schermate di prova.
#[doc(hidden)]
pub fn sample_light(app: &App, light: bool) {
    theme::set_tone(theme::Tone { mode: if light { 1 } else { 2 }, matugen: false, material_you: true, dynamic: true, seed: 0, palette: 0 });
    refresh(app);
}

/// Rifà i colori con le scelte di adesso, sfumando da quelli che si vedono.
fn refresh(app: &App) {
    let theme = app.global::<Theme>();
    let palette = theme::current(theme::cover());
    if theme.get_to() == palette {
        return;
    }
    theme.set_from(shown(&theme));
    theme.set_to(palette);
    theme.set_base(theme.get_blend());
    theme.set_side(theme.get_side() + 1.0);
}

/// I colori di adesso senza sfumare: prima che la finestra si veda.
fn settle(app: &App) {
    let theme = app.global::<Theme>();
    let palette = theme::current(theme::cover());
    theme.set_from(palette.clone());
    theme.set_to(palette);
}

/// La tavolozza sullo schermo in questo momento, anche a metà di un passaggio.
fn shown(theme: &Theme) -> Palette {
    Palette {
        primary: theme.get_primary(),
        on_primary: theme.get_on_primary(),
        primary_container: theme.get_primary_container(),
        on_primary_container: theme.get_on_primary_container(),
        secondary_container: theme.get_secondary_container(),
        on_secondary_container: theme.get_on_secondary_container(),
        tertiary: theme.get_tertiary(),
        tertiary_container: theme.get_tertiary_container(),
        on_tertiary_container: theme.get_on_tertiary_container(),
        surface: theme.get_surface(),
        container_low: theme.get_container_low(),
        container: theme.get_container(),
        container_high: theme.get_container_high(),
        container_highest: theme.get_container_highest(),
        on_surface: theme.get_on_surface(),
        on_surface_variant: theme.get_on_surface_variant(),
        outline_variant: theme.get_outline_variant(),
        primary_fixed: theme.get_primary_fixed(),
    }
}
