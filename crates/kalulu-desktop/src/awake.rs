//! Tiene acceso lo schermo mentre serve, chiedendolo al desktop come fanno i lettori video.

use kalulu_lang::tr;
use std::sync::mpsc::{Sender, channel};
use zbus::blocking::Connection;

const PLACE: &str = "org.freedesktop.ScreenSaver";
const PATH: &str = "/org/freedesktop/ScreenSaver";

/// La richiesta vive in un thread suo: il desktop può rispondere con calma. Lasciandolo cade anche lei.
pub struct Awake(Sender<bool>);

impl Default for Awake {
    fn default() -> Self {
        let (say, listen) = channel::<bool>();
        std::thread::spawn(move || {
            let mut held: Option<(Connection, u32)> = None;
            for on in listen {
                if on == held.is_some() {
                    continue;
                }
                if on {
                    held = ask().map_err(|e| eprintln!("schermo acceso: {e}")).ok();
                } else if let Some((desktop, ticket)) = held.take() {
                    desktop.call_method(Some(PLACE), PATH, Some(PLACE), "UnInhibit", &ticket).ok();
                }
            }
        });
        Self(say)
    }
}

fn ask() -> zbus::Result<(Connection, u32)> {
    let desktop = Connection::session()?;
    let answer = desktop.call_method(Some(PLACE), PATH, Some(PLACE), "Inhibit", &("Kalulu", tr("Music playing")))?;
    let ticket = answer.body().deserialize()?;
    Ok((desktop, ticket))
}

impl Awake {
    pub fn set(&self, on: bool) {
        self.0.send(on).ok();
    }
}
