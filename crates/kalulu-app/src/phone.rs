//! Kalulu sul telefono: dove stanno i file, l'avvio, la scelta dei file e ciò che si passa alle altre app.

use kalulu_lang::tr;
use kalulu_phone::ask;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::channel;

/// Il thread che la chiama lascia passare la grafica e l'audio.
pub(crate) fn step_aside() {
    #[cfg(target_os = "android")]
    // SAFETY: cambia solo la precedenza di questo thread.
    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 8) };
}

#[cfg(target_os = "android")]
mod window;
#[cfg(target_os = "android")]
pub use window::host;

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
