//! Una sola copia aperta: la seconda passa il suo link alla prima e si chiude.

use std::fs::{self, File, TryLockError};
use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::time::{Duration, Instant};

const MAX_MESSAGE: u64 = 8 * 1024;
const WAIT: Duration = Duration::from_secs(2);

/// Finché esiste, le altre copie sanno che ce n'è già una.
pub struct Instance {
    lock: File,
    listener: UnixListener,
}

impl Instance {
    /// `None` se Kalulu è già aperto: in quel caso gli ha dato `message`, di solito un link, e basta uscire.
    /// `folder` è una cartella che può leggere solo l'utente, come `$XDG_RUNTIME_DIR/kalulu`.
    pub fn claim(folder: &Path, message: Option<&str>) -> io::Result<Option<Self>> {
        fs::create_dir_all(folder)?;
        let socket = folder.join("kalulu.sock");
        let lock = File::create(folder.join("kalulu.lock"))?;
        match lock.try_lock() {
            Ok(()) => {
                // Resta lì se l'altra volta il programma è stato chiuso di colpo.
                fs::remove_file(&socket).ok();
                Ok(Some(Self {
                    lock,
                    listener: UnixListener::bind(&socket)?,
                }))
            }
            Err(TryLockError::WouldBlock) => {
                send(&socket, message.unwrap_or_default())?;
                Ok(None)
            }
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    /// Chiama `opened` ogni volta che si riapre Kalulu, col link se c'è. Va mostrata la finestra.
    pub fn listen(self, opened: impl Fn(Option<String>) + Send + 'static) {
        let Self { lock, listener } = self;
        std::thread::spawn(move || {
            // Il blocco dura quanto l'ascolto.
            let _lock = lock;
            for stream in listener.incoming().flatten() {
                if let Ok(message) = receive(stream) {
                    let message = message.trim();
                    opened((!message.is_empty()).then(|| message.into()));
                }
            }
        });
    }
}

fn receive(stream: UnixStream) -> io::Result<String> {
    stream.set_read_timeout(Some(WAIT))?;
    let mut message = String::new();
    stream.take(MAX_MESSAGE).read_to_string(&mut message)?;
    Ok(message)
}

fn send(socket: &Path, message: &str) -> io::Result<()> {
    let start = Instant::now();
    loop {
        match UnixStream::connect(socket) {
            Ok(mut stream) => return stream.write_all(message.as_bytes()),
            // L'altra copia sta partendo proprio adesso.
            Err(_) if start.elapsed() < WAIT => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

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
    fn dopo_una_chiusura_di_colpo() {
        let dir = tempfile::tempdir().unwrap();
        drop(Instance::claim(dir.path(), None).unwrap().unwrap());
        assert!(dir.path().join("kalulu.sock").exists());
        assert!(Instance::claim(dir.path(), None).unwrap().is_some());
    }
}
