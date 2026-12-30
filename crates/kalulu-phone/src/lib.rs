//! Il ponte col telefono. Rust chiede con [`ask`] e il telefono racconta a chi si è messo in ascolto con [`on`]:
//! in tutti e due i versi passano solo due testi, il nome della cosa e ciò che serve per farla.
//! Dall'altra parte c'è `android/java/dev/kalulu/app/Bridge.java`, oppure `ios/Kalulu/Engine/Phone.swift`.

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::*;
#[cfg(not(target_os = "android"))]
mod glass;
#[cfg(not(target_os = "android"))]
pub use glass::*;

use std::sync::{Arc, Mutex};

/// Un'immagine della fotocamera, com'è uscita dal sensore: luce e due colori, e di quanti gradi va girata.
/// Vale solo finché dura la chiamata.
pub struct Frame<'a> {
    pub y: &'a [u8],
    pub u: &'a [u8],
    pub v: &'a [u8],
    pub width: usize,
    pub height: usize,
    pub row: usize,
    pub chroma_row: usize,
    pub chroma_step: usize,
    pub turn: i32,
    /// È la fotocamera davanti.
    pub mirror: bool,
}

type Watcher = Box<dyn Fn(Frame) + Send + Sync>;
static WATCHER: Mutex<Option<Arc<Watcher>>> = Mutex::new(None);

/// Chi guarda dalla fotocamera: uno solo, o nessuno.
pub fn watch(watcher: Option<Watcher>) {
    *WATCHER.lock().unwrap() = watcher.map(Arc::new);
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn watcher() -> Option<Arc<Watcher>> {
    WATCHER.lock().unwrap().clone()
}
