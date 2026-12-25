//! I font scelti da chi usa l'app: restano nella sua cartella e si caricano all'avvio.

use kalulu_lang::tr;
use sha2::{Digest, Sha256};
use slint::fontique_012::{fontique, shared_collection};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Download {
    pub name: &'static str,
    /// Indirizzo e impronta di ogni file: gli stessi di Meld.
    files: [(&'static str, &'static str); 2],
}

pub const DOWNLOADS: [Download; 2] = [
    Download {
        name: "Inter",
        files: [
            ("https://fonts.gstatic.com/s/inter/v20/UcCO3FwrK3iLTeHuS_nVMrMxCp50SjIw2boKoduKmMEVuLyfMZg.ttf", "1b08e7fc267a5c7e1d614100f604b83e7e8a0be241f0f288faa2b3ac93a683ba"),
            ("https://fonts.gstatic.com/s/inter/v20/UcCO3FwrK3iLTeHuS_nVMrMxCp50SjIw2boKoduKmMEVuFuYMZg.ttf", "b37284b5701b6b168dfc770aa1a4ac492106422fd3ba76bc7641e37434e8019c"),
        ],
    },
    Download {
        name: "Google Sans",
        files: [
            ("https://fonts.gstatic.com/s/googlesans/v70/4Ua_rENHsxJlGDuGo1OIlJfC6l_24rlCK1Yo_Iqcsih3SAyH6cAwhX9RFD48TE63OOYKtrwEIKlirS7iEw.ttf", "8a5485b127f97b9a196cda5252e075e63aff8cb35c0bff65fd0c90fe1e24a14c"),
            ("https://fonts.gstatic.com/s/googlesans/v70/4Ua_rENHsxJlGDuGo1OIlJfC6l_24rlCK1Yo_Iqcsih3SAyH6cAwhX9RFD48TE63OOYKtrzjJ6lirS7iEw.ttf", "366109a647b0f2612805a291132c3d49b7c90792b7461055de8d5b468d71d900"),
        ],
    },
];
/// Un font più grande di così non è un font.
const MAX_BYTES: u64 = 40 << 20;

pub(crate) fn folder() -> PathBuf {
    crate::engine::data_folder().join("font")
}

/// Carica i font già scelti e dice come si chiamano.
pub fn load() -> Vec<String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder()).into_iter().flatten().flatten().map(|e| e.path()).collect();
    files.sort();
    let mut names: Vec<String> = files.iter().flat_map(|f| register(f)).collect();
    names.sort();
    names.dedup();
    names
}

/// Rende il font usabile dall'interfaccia. Va chiamata dal thread della grafica.
pub fn register(file: &Path) -> Vec<String> {
    let Ok(data) = std::fs::read(file) else { return Vec::new() };
    let mut collection = shared_collection();
    let found = collection.register_fonts(fontique::Blob::new(Arc::new(data)), None);
    found.iter().filter_map(|(id, _)| collection.family_name(*id).map(str::to_owned)).collect()
}

fn keep(name: &str, data: &[u8]) -> Result<PathBuf, String> {
    let path = folder().join(name);
    std::fs::create_dir_all(folder()).and_then(|()| std::fs::write(&path, data)).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn import(path: &Path) -> Result<PathBuf, String> {
    let size = path.metadata().map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES {
        return Err(tr("the file is too large").into());
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    keep(&name, &std::fs::read(path).map_err(|e| e.to_string())?)
}

pub fn download(font: &Download) -> Result<Vec<PathBuf>, String> {
    let get = |(url, print): &(&str, &str)| -> Result<PathBuf, String> {
        let mut answer = ureq::get(*url).call().map_err(|e| e.to_string())?;
        let data = answer.body_mut().with_config().limit(MAX_BYTES).read_to_vec().map_err(|e| e.to_string())?;
        let found: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
        if found != *print {
            return Err(tr("the downloaded file isn't the expected one").into());
        }
        keep(&format!("{}-{}.ttf", font.name, &print[..8]), &data)
    };
    font.files.iter().map(get).collect()
}
