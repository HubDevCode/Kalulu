//! Tiene acceso lo schermo mentre serve, come fanno i lettori video.

use std::sync::mpsc::{Sender, channel};
use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};

/// La richiesta vale per il thread che l'ha fatta: ne ha uno suo. Lasciandolo cade anche lei.
pub struct Awake(Sender<bool>);

impl Default for Awake {
    fn default() -> Self {
        let (say, listen) = channel::<bool>();
        std::thread::spawn(move || {
            for on in listen {
                let wanted = if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
                // SAFETY: cambia solo una scelta di questo thread.
                if unsafe { SetThreadExecutionState(wanted) }.0 == 0 {
                    eprintln!("schermo acceso: Windows non lo permette");
                }
            }
        });
        Self(say)
    }
}

impl Awake {
    pub fn set(&self, on: bool) {
        self.0.send(on).ok();
    }
}
