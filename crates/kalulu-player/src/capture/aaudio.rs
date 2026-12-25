//! La registrazione su Android: solo dal microfono, e solo se l'utente l'ha permesso.

use kalulu_lang::tr;
use super::{Heard, Source};
use crate::output::system::microphone;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::Sender;

/// Ascolta finché `during` lavora.
pub fn with<T>(source: &Source, rate: u32, sender: Sender<Heard>, during: impl FnOnce() -> T) -> T {
    if *source != Source::Microphone {
        sender.send(Heard::Failed(tr("on Android it only listens through the microphone").into())).ok();
        return during();
    }
    let on = Arc::new(AtomicBool::new(true));
    let still = on.clone();
    let thread = std::thread::spawn(move || {
        let result = microphone(rate, |audio| {
            // Una lettura a vuoto non conta come suono arrivato.
            still.load(Relaxed) && (audio.is_empty() || sender.send(Heard::Audio(audio.to_vec())).is_ok())
        });
        if let Err(e) = result {
            sender.send(Heard::Failed(e.to_string())).ok();
        }
    });
    let result = during();
    on.store(false, Relaxed);
    thread.join().ok();
    result
}
