//! Il ponte con Swift. È C semplice: funziona anche sul computer, dove le prove fanno la parte dell'iPhone.

use crate::{Frame, watcher};
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};

/// Risponde a una domanda con un testo nato da `malloc`, o con niente.
pub type Answer = extern "C" fn(what: *const c_char, text: *const c_char) -> *mut c_char;
type Listener = Arc<dyn Fn(&str) + Send + Sync>;
type Ear = Arc<dyn Fn(&[f32]) + Send + Sync>;

#[derive(Default)]
struct Listeners {
    all: HashMap<&'static str, Listener>,
    /// Le notizie arrivate prima di chi le aspetta, come il link che ha aperto l'app.
    waiting: Vec<(String, String)>,
}

static ANSWER: OnceLock<Answer> = OnceLock::new();
static LISTENERS: LazyLock<Mutex<Listeners>> = LazyLock::new(Default::default);
static EAR: Mutex<Option<Ear>> = Mutex::new(None);
/// Quante notizie si tengono da parte.
const MOST: usize = 16;

unsafe extern "C" {
    fn free(what: *mut c_void);
}

/// Da chiamare per prima cosa, con chi risponde.
pub fn start(answer: Answer) {
    ANSWER.set(answer).ok();
}

fn c(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

/// Chiede qualcosa al telefono. Va bene da ogni thread; se non si può la risposta è vuota.
pub fn ask(what: &str, text: &str) -> String {
    let Some(answer) = ANSWER.get() else { return String::new() };
    let (what, text) = (c(what), c(text));
    let said = answer(what.as_ptr(), text.as_ptr());
    if said.is_null() {
        return String::new();
    }
    // SAFETY: è un testo C nato da `malloc`, e adesso è nostro.
    unsafe {
        let text = CStr::from_ptr(said).to_string_lossy().into_owned();
        free(said.cast());
        text
    }
}

/// Chi ascolta `what`: uno solo, l'ultimo. Chi racconta non va fatto aspettare.
pub fn on(what: &'static str, listener: impl Fn(&str) + Send + Sync + 'static) {
    let listener: Listener = Arc::new(listener);
    let mut listeners = LISTENERS.lock().unwrap_or_else(PoisonError::into_inner);
    listeners.all.insert(what, listener.clone());
    let (mine, rest) = std::mem::take(&mut listeners.waiting).into_iter().partition(|w| w.0 == what);
    listeners.waiting = rest;
    drop(listeners);
    let mine: Vec<(String, String)> = mine;
    mine.iter().for_each(|w| listener(&w.1));
}

/// Una notizia dal telefono.
pub fn tell(what: &str, text: &str) {
    let mut listeners = LISTENERS.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(listener) = listeners.all.get(what).cloned() else {
        if listeners.waiting.len() < MOST {
            listeners.waiting.push((what.into(), text.into()));
        }
        return;
    };
    drop(listeners);
    listener(text);
}

/// Un'immagine della fotocamera.
pub fn frame(frame: Frame) {
    if let Some(watcher) = watcher() {
        watcher(frame);
    }
}

/// Chi ascolta dal microfono: uno solo, o nessuno.
pub fn hear(ear: Option<Ear>) {
    *EAR.lock().unwrap_or_else(PoisonError::into_inner) = ear;
}

/// Un po' di suono dal microfono, su un canale solo.
pub fn heard(sound: &[f32]) {
    let ear = EAR.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some(ear) = ear {
        ear(sound);
    }
}
