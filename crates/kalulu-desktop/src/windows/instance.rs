//! Una sola copia aperta: la seconda passa il suo link alla prima e si chiude.

use kalulu_windows::pipe::{Listener, Stream};
use std::fs::{self, File, TryLockError};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const MAX_MESSAGE: u64 = 8 * 1024;
const WAIT: Duration = Duration::from_secs(2);

/// Finché esiste, le altre copie sanno che ce n'è già una.
pub struct Instance {
    lock: File,
    messages: Receiver<String>,
}

/// Le pipe hanno un nome solo per tutto il computer: lo si ricava dalla cartella, che è di un utente solo.
fn pipe_name(folder: &Path) -> io::Result<String> {
    let folder = std::path::absolute(folder)?;
    let hash = folder.to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    Ok(format!(r"\\.\pipe\kalulu-{hash:016x}"))
}

impl Instance {
    /// `None` se Kalulu è già aperto: in quel caso gli ha dato `message`, di solito un link, e basta uscire.
    /// `folder` è una cartella dell'utente.
    pub fn claim(folder: &Path, message: Option<&str>) -> io::Result<Option<Self>> {
        fs::create_dir_all(folder)?;
        let name = pipe_name(folder)?;
        let lock = File::create(folder.join("kalulu.lock"))?;
        match lock.try_lock() {
            Ok(()) => {
                let mut listener = retry(|| Listener::bind(&name))?;
                let (sender, messages) = channel();
                // Risponde da subito: chi arriva mentre si parte aspetta nella fila.
                std::thread::spawn(move || {
                    loop {
                        let received = listener.accept(WAIT).and_then(receive);
                        match received.map(|message| sender.send(message)) {
                            Ok(Err(_)) => return,
                            Ok(Ok(())) => {}
                            Err(_) => std::thread::sleep(Duration::from_millis(50)),
                        }
                    }
                });
                Ok(Some(Self { lock, messages }))
            }
            Err(TryLockError::WouldBlock) => {
                // Così la finestra già aperta può venire davanti a questa.
                kalulu_windows::window::yield_front();
                retry(|| Stream::connect(&name, WAIT))?.write_all(message.unwrap_or_default().as_bytes())?;
                Ok(None)
            }
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    /// Chiama `opened` ogni volta che si riapre Kalulu, col link se c'è. Va mostrata la finestra.
    pub fn listen(self, opened: impl Fn(Option<String>) + Send + 'static) {
        std::thread::spawn(move || {
            // Il blocco dura quanto l'ascolto.
            let _lock = self.lock;
            for message in self.messages {
                let message = message.trim();
                opened((!message.is_empty()).then(|| message.into()));
            }
        });
    }
}

fn receive(stream: Stream) -> io::Result<String> {
    let mut message = String::new();
    stream.take(MAX_MESSAGE).read_to_string(&mut message)?;
    Ok(message)
}

/// L'altra copia può essere in partenza, o la vecchia non aver ancora finito di chiudersi.
fn retry<T>(mut job: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let start = Instant::now();
    loop {
        match job() {
            Err(_) if start.elapsed() < WAIT => std::thread::sleep(Duration::from_millis(50)),
            done => return done,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_seconda_copia_passa_il_link() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("kalulu");
        let first = Instance::claim(&folder, Some("ignorato")).unwrap().unwrap();
        // Arriva prima che la prima copia sia pronta ad ascoltare.
        let link = "kalulu://watch?v=R93xV3v718s";
        assert!(Instance::claim(&folder, Some(link)).unwrap().is_none());
        let (sender, opened) = channel();
        first.listen(move |message| sender.send(message).unwrap());
        assert!(Instance::claim(&folder, None).unwrap().is_none());
        let next = || opened.recv_timeout(WAIT).unwrap();
        assert_eq!(next().as_deref(), Some(link));
        assert_eq!(next(), None);
    }

    #[test]
    fn two_folders_are_two_kalulu() {
        let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let _first = Instance::claim(one.path(), None).unwrap().unwrap();
        assert!(Instance::claim(two.path(), None).unwrap().is_some());
        assert_eq!(pipe_name(Path::new(r"C:\Kalulu")).unwrap(), pipe_name(Path::new(r"c:\kalulu")).unwrap());
    }
}
