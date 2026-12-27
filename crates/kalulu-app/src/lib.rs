//! Interfaccia di Kalulu, collegata al motore da `engine`.

slint::include_modules!();

#[cfg(target_os = "android")]
use phone::{FileDialog, deliver};
#[cfg(not(target_os = "android"))]
use rfd::FileDialog;

mod covers;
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
    let weak = app.as_weak();
    app.global::<Look>().on_system_changed(move |dark| {
        if let Some(app) = weak.upgrade().filter(|_| theme::set_system_dark(dark)) {
            recolor(&app, app.global::<Player>().get_song().tint);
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
    recolor(&app, theme::seed(0));
    engine::start(&app)?;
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
    let theme = app.global::<Theme>();
    let palette = theme::current(tint);
    if theme.get_side() == 0.0 {
        theme.set_odd(palette);
        theme.set_side(1.0);
    } else {
        theme.set_even(palette);
        theme.set_side(0.0);
    }
}
