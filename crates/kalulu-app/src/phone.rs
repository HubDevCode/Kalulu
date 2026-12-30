//! Kalulu sul telefono: dove stanno i file, l'avvio, la scelta dei file e ciò che si passa alle altre app.

use kalulu_lang::tr;
use kalulu_phone::ask;
use serde_json::{Value, json};
use slint::ComponentHandle;
use slint::android::AndroidApp;
use slint::android::android_activity::{MainEvent, PollEvent};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;

/// `SCHED_RESET_ON_FORK` di Linux.
const RESET_ON_FORK: i32 = 0x4000_0000;

/// Il thread che la chiama lascia passare la grafica e l'audio.
pub(crate) fn step_aside() {
    // SAFETY: cambia solo la precedenza di questo thread.
    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 8) };
}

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

/// Le cartelle che dà Android: `downloads`, `music`, `received`.
pub fn shared_folder(name: &str) -> Option<PathBuf> {
    let all: Value = serde_json::from_str(&ask("folders", "")).ok()?;
    all[name].as_str().filter(|p| !p.is_empty()).map(PathBuf::from)
}

/// La musica del telefono sta nella cartella Musica e tra i file ricevuti.
pub fn music_folders() -> Vec<PathBuf> {
    ["music", "received"].into_iter().filter_map(shared_folder).collect()
}

/// Dove va consegnato il file che si sta salvando.
static PLACE: Mutex<Option<(PathBuf, String)>> = Mutex::new(None);

/// Le stesse domande di `rfd`, fatte con la scelta dei file di Android. Aspettano la risposta: mai dal
/// thread della grafica.
#[derive(Default)]
pub struct FileDialog {
    name: String,
    pictures: bool,
}

impl FileDialog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_title(self, _: impl Into<String>) -> Self {
        self
    }

    pub fn set_file_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// Android conosce per tipo solo le immagini: gli altri file si scelgono tra tutti.
    pub fn add_filter(mut self, _: impl Into<String>, endings: &[impl ToString]) -> Self {
        self.pictures |= endings.iter().any(|e| e.to_string() == "png");
        self
    }

    fn pick(order: &Value) -> Vec<String> {
        let (sender, answer) = channel();
        kalulu_phone::on("picked", move |files| {
            sender.send(serde_json::from_str(files).unwrap_or_default()).ok();
        });
        if ask("pick", &order.to_string()).is_empty() {
            return Vec::new();
        }
        answer.recv().unwrap_or_default()
    }

    pub fn pick_file(self) -> Option<PathBuf> {
        let kinds: &[&str] = if self.pictures { &["image/*"] } else { &[] };
        Self::pick(&json!({ "kinds": kinds })).into_iter().next().map(PathBuf::from)
    }

    /// Un posto dove scrivere: finito, il file va dato ad Android con [`deliver`].
    pub fn save_file(self) -> Option<PathBuf> {
        let place = Self::pick(&json!({ "name": self.name })).into_iter().next()?;
        let path = folder("salvati")?.join(self.name);
        PLACE.lock().unwrap().replace((path.clone(), place));
        Some(path)
    }
}

/// Una cartella del telefono, col permesso che resta: indirizzo e nome.
pub fn pick_tree() -> Option<(String, String)> {
    let mut picked = FileDialog::pick(&json!({ "tree": true })).into_iter();
    Some((picked.next()?, picked.next()?))
}

fn folder(name: &str) -> Option<PathBuf> {
    let folder = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

/// Porta il file appena scritto dove si è scelto di salvarlo.
pub fn deliver(path: &Path) -> Result<(), String> {
    let place = PLACE.lock().unwrap().take().filter(|(p, _)| p == path).ok_or(tr("the place is gone"))?;
    let done = ask("deliver", &json!({ "from": path, "to": place.1 }).to_string());
    std::fs::remove_file(path).ok();
    if done.is_empty() { Err(tr("Android won't let it be written").into()) } else { Ok(()) }
}

/// Un file di `condivisi` a un'altra app: quale lo sceglie chi usa il telefono.
/// `story` lo porta dritto alle storie di Instagram, se c'è.
pub fn give_file(path: &Path, story: bool) -> bool {
    !ask(if story { "share-story" } else { "share-file" }, &path.to_string_lossy()).is_empty()
}

/// Un'immagine negli appunti o a un'altra app: `what` è `copy-picture`, `share-file` o `share-story`.
pub fn give_picture(what: &str, png: &[u8]) -> bool {
    let Some(path) = folder("condivisi").map(|f| f.join("Kalulu.png")) else { return false };
    std::fs::write(&path, png).is_ok() && !ask(what, &path.to_string_lossy()).is_empty()
}
