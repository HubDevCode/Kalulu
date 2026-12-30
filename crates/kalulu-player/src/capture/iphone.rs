//! La registrazione su iPhone: il microfono lo apre Swift, che manda qui il suono già alla frequenza chiesta.

use super::{Heard, Source};
use kalulu_lang::tr;
use std::sync::Arc;
use std::sync::mpsc::Sender;

/// Ascolta finché `during` lavora.
pub fn with<T>(source: &Source, rate: u32, sender: Sender<Heard>, during: impl FnOnce() -> T) -> T {
    if *source != Source::Microphone {
        sender.send(Heard::Failed(tr("on iPhone it only listens through the microphone").into())).ok();
        return during();
    }
    let to = sender.clone();
    kalulu_phone::hear(Some(Arc::new(move |sound: &[f32]| {
        to.send(Heard::Audio(sound.to_vec())).ok();
    })));
    if kalulu_phone::ask("ear-open", &rate.to_string()).is_empty() {
        sender.send(Heard::Failed(tr("I can't listen without the microphone").into())).ok();
    }
    let result = during();
    kalulu_phone::ask("ear-close", "");
    kalulu_phone::hear(None);
    result
}
