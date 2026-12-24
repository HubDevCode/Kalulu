//! Kalulu sul telefono: dove stanno i file, l'avvio e ciò che Android non ha.

use slint::android::AndroidApp;
use slint::ComponentHandle;
use std::path::{Path, PathBuf};

/// Apre Kalulu e aspetta che Android lo chiuda.
pub fn run(android: AndroidApp) -> Result<(), Box<dyn std::error::Error>> {
    let home = android.internal_data_path().ok_or("Android non dà una cartella")?;
    let cache = home.join("cache");
    std::fs::create_dir_all(&cache)?;
    // Il resto di Kalulu cerca le cartelle qui, come sul computer.
    for (name, folder) in [("HOME", &home), ("XDG_DATA_HOME", &home), ("XDG_CACHE_HOME", &cache), ("TMPDIR", &cache)] {
        // SAFETY: è la prima cosa che si fa, non c'è ancora nessun altro thread nostro.
        unsafe { std::env::set_var(name, folder) };
    }
    slint::android::init(android)?;
    let app = crate::open()?;
    let result = app.run();
    crate::close();
    Ok(result?)
}

/// Su Android non c'è ancora la scelta dei file: chi la chiede riceve «annullato».
pub struct FileDialog;

impl FileDialog {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self
    }

    pub fn set_title(self, _: impl Into<String>) -> Self {
        self
    }

    pub fn set_file_name(self, _: impl Into<String>) -> Self {
        self
    }

    pub fn set_directory(self, _: impl AsRef<Path>) -> Self {
        self
    }

    pub fn add_filter(self, _: impl Into<String>, _: &[impl ToString]) -> Self {
        self
    }

    pub fn pick_file(self) -> Option<PathBuf> {
        None
    }

    pub fn pick_files(self) -> Option<Vec<PathBuf>> {
        None
    }

    pub fn pick_folder(self) -> Option<PathBuf> {
        None
    }

    pub fn save_file(self) -> Option<PathBuf> {
        None
    }
}
