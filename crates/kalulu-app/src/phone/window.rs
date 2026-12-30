//! La finestra di Android: la prima volta apre Kalulu, poi mostra quello che c'è già.

use kalulu_lang::tr;
use kalulu_phone::ask;
use slint::ComponentHandle;
use slint::android::AndroidApp;
use slint::android::android_activity::{MainEvent, PollEvent};
use std::sync::atomic::{AtomicBool, Ordering};

/// `SCHED_RESET_ON_FORK` di Linux.
const RESET_ON_FORK: i32 = 0x4000_0000;

/// Android ha dato una finestra nuova e aspetta di sapere quando c'è disegnato qualcosa.
static BLANK: AtomicBool = AtomicBool::new(true);

/// Una finestra di Android: la prima volta apre Kalulu, poi mostra quello che c'è già. La musica e tutto il
/// resto vivono in un thread che va avanti anche quando la finestra si chiude.
pub fn host(android: AndroidApp) {
    i_slint_backend_android_activity::host(android, |android| {
        if let Err(e) = run(android) {
            eprintln!("Kalulu won't start: {e}");
        }
    });
}

/// Apre Kalulu e resta finché non si chiude davvero.
fn run(android: AndroidApp) -> Result<(), Box<dyn std::error::Error>> {
    let home = android.internal_data_path().ok_or(tr("Android isn't giving a folder"))?;
    let cache = home.with_file_name("cache");
    std::fs::create_dir_all(&cache)?;
    // Il resto di Kalulu cerca le cartelle qui, come sul computer.
    for (name, folder) in [("HOME", &home), ("XDG_CONFIG_HOME", &home), ("XDG_DATA_HOME", &home), ("XDG_CACHE_HOME", &cache), ("TMPDIR", &cache)] {
        // SAFETY: è la prima cosa che si fa, non c'è ancora nessun altro thread nostro.
        unsafe { std::env::set_var(name, folder) };
    }
    kalulu_phone::start(android.vm_as_ptr(), android.activity_as_ptr())?;
    // Come Kalulu si presenta agli altri dispositivi.
    // SAFETY: nessun thread di Kalulu è ancora partito.
    unsafe { std::env::set_var("HOSTNAME", ask("model", "")) };
    // La grafica viene prima del resto, come il thread dell'interfaccia di ogni app.
    // Chi nasce da lui riparte da zero: altrimenti i lavori di contorno gli passerebbero avanti.
    // SAFETY: cambia solo la precedenza di questo thread.
    unsafe {
        let same = libc::sched_param { sched_priority: 0 };
        libc::sched_setscheduler(0, libc::SCHED_NORMAL | RESET_ON_FORK, &same);
        libc::setpriority(libc::PRIO_PROCESS, 0, -10);
    }
    slint::android::init_with_event_listener(android, |event| match event {
        PollEvent::Main(MainEvent::InputAvailable) => crate::engine::touched(),
        PollEvent::Main(MainEvent::Start) => crate::engine::seen(true),
        PollEvent::Main(MainEvent::Stop) => crate::engine::seen(false),
        _ => {}
    })?;
    // Che cosa ha mostrato Android mentre Kalulu si preparava, e se è allo scuro: `rrggbb scuro`.
    let opened = ask("opened", "");
    let (ground, dark) = opened.split_once(' ').unwrap_or_default();
    crate::theme::set_system_dark(dark != "0");
    let app = crate::open()?;
    if let Ok(c) = u32::from_str_radix(ground, 16) {
        app.global::<crate::Theme>().set_ground(slint::Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8));
    }
    let window = app.as_weak();
    kalulu_phone::on("paint", move |_| {
        BLANK.store(true, Ordering::Relaxed);
        window.upgrade_in_event_loop(|app| app.window().request_redraw()).ok();
    });
    let nav = app.global::<crate::Nav>();
    nav.set_starting(!crate::still());
    nav.set_drawn(false);
    let (weak, first) = (app.as_weak(), std::cell::Cell::new(true));
    app.window().set_rendering_notifier(move |state, _| {
        if crate::still() {
            crate::rest_between_frames(&state);
        }
        if matches!(state, slint::RenderingState::AfterRendering) && BLANK.swap(false, Ordering::Relaxed) {
            // Al giro dopo il disegno è già sullo schermo.
            slint::invoke_from_event_loop(|| {
                ask("painted", "");
            })
            .ok();
        }
        if matches!(state, slint::RenderingState::AfterRendering) && first.replace(false) {
            weak.upgrade_in_event_loop(|app| app.global::<crate::Nav>().set_drawn(true)).ok();
        }
    })?;
    let result = app.run();
    crate::close();
    if let Err(e) = result {
        eprintln!("Kalulu is stopping: {e}");
    }
    // Slint non riparte due volte nello stesso processo: la prossima volta se ne fa uno nuovo.
    std::process::exit(0)
}
