//! Sendspin, il protocollo aperto per il suono in rete di Music Assistant (<https://www.sendspin-audio.com>).
//! Con una cassa Kalulu fa il server ([`speaker`]); con Music Assistant fa l'ingresso dal vivo ([`server`]). A tutti e
//! due manda il suono del motore, già mescolato: mix del DJ, equalizzatore e coda sono gli stessi di quando suona qui. Portato in Rust da Meld 1.1.0, `cast/sendspin` (GPL-3.0), che segue il protocollo 1.0.0-rc2.

mod audio;
mod clock;
mod curve;
mod flac;
mod keys;
mod noise;
mod pairing;
mod server;
mod speaker;
mod wire;

pub use keys::Keys;
pub use server::Server;
pub use speaker::Speaker;

use crate::{Problem, Shared};
use kalulu_youtube::pages::Song;
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

pub const DEFAULT_PATH: &str = "/sendspin";
/// Quanto si aspetta chi deve scrivere un codice.
const PATIENCE: Duration = Duration::from_secs(600);

/// Perché un collegamento è finito.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fault {
    /// L'ha chiuso chi ascolta: non c'è niente da dire.
    Cancelled,
    Of(Problem),
}

impl From<Problem> for Fault {
    fn from(problem: Problem) -> Self {
        Self::Of(problem)
    }
}

impl From<io::Error> for Fault {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::Interrupted => Self::Cancelled,
            _ => Self::Of(Problem::ConnectionFailed),
        }
    }
}

impl From<Fault> for io::Error {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Cancelled => crate::session::abandoned(),
            Fault::Of(problem) => crate::session::invalid(format!("Sendspin: {problem:?}")),
        }
    }
}

/// L'altro non rispetta il protocollo.
fn wrong() -> Fault {
    Problem::ConnectionFailed.into()
}

/// Quello che chi ascolta deve fare prima che il collegamento vada avanti.
#[derive(Debug, Clone, PartialEq)]
pub enum Prompt {
    /// La cassa aspetta un tasto o simili; a volte lo spiega lei.
    Wait(Option<String>),
    /// Da scrivere qui: la cassa mostra, dice o ha stampato un codice di `digits` cifre.
    Code { digits: usize, printed: bool, rejected: bool },
    /// Da scrivere qui: il codice lungo che accompagna la cassa.
    Token { rejected: bool },
    /// Da copiare nelle impostazioni del server.
    ShowToken(String),
    /// Da scrivere nel server.
    ShowCode(String),
    /// Collegati, ma il server non sta suonando questo ingresso.
    ChooseInput,
}

/// Parla con chi ascolta mentre ci si collega.
#[derive(Clone)]
pub struct Asker {
    pub(crate) shared: Arc<Shared>,
    /// Il comando che ha chiesto il collegamento: se ne arriva un altro si lascia stare.
    pub(crate) id: u64,
}

impl Asker {
    fn show(&self, prompt: Prompt) {
        self.shared.change(|s| s.prompt = Some(prompt));
    }

    fn clear(&self) {
        self.shared.change(|s| s.prompt = None);
    }

    /// Toglie solo l'invito a scegliere l'ingresso.
    fn clear_hint(&self) {
        self.shared.change(|s| _ = s.prompt.take_if(|p| *p == Prompt::ChooseInput));
    }

    fn is_cancelled(&self) -> bool {
        self.shared.wanted.load(Relaxed) != self.id
    }

    /// Aspetta la risposta. `alive` dice se il collegamento c'è ancora.
    fn ask(&self, prompt: Prompt, alive: &dyn Fn() -> Result<(), Fault>) -> Result<String, Fault> {
        *self.shared.answer.lock().unwrap() = None;
        self.show(prompt);
        let start = Instant::now();
        loop {
            if let Some(answer) = self.shared.answer.lock().unwrap().take() {
                // Un codice sbagliato lo fa ricomparire.
                self.clear();
                return Ok(answer);
            }
            self.check(start)?;
            alive()?;
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn check(&self, since: Instant) -> Result<(), Fault> {
        if self.is_cancelled() {
            return Err(Fault::Cancelled);
        }
        if since.elapsed() > PATIENCE {
            return Err(Problem::ConnectionFailed.into());
        }
        Ok(())
    }
}

/// Dove e come collegarsi.
pub struct Target<'a> {
    pub to: SocketAddr,
    pub path: &'a str,
    pub name: &'a str,
}

/// Il brano che si sente, per chi ne mostra il nome.
#[derive(Clone, PartialEq)]
struct Track {
    title: String,
    artist: Option<String>,
    album: Option<String>,
    duration_ms: u64,
}

impl Track {
    fn new(song: &Song, duration_ms: u64) -> Self {
        let artists: Vec<&str> = song.artists.iter().map(|a| a.name.as_str()).collect();
        Self {
            title: song.title.clone(),
            artist: Some(artists.join(", ")).filter(|a| !a.is_empty()),
            album: song.album.as_ref().map(|a| a.name.clone()),
            duration_ms,
        }
    }
}

/// Come si presenta Kalulu.
fn local_name() -> String {
    clip(&format!("Kalulu ({})", kalulu_connect::host_name()), 64).into()
}

/// Al massimo `max` byte, senza spezzare un carattere.
fn clip(text: &str, max: usize) -> &str {
    let mut len = text.len().min(max);
    while !text.is_char_boundary(len) {
        len -= 1;
    }
    &text[..len]
}

/// Un percorso annunciato in rete non può cambiare indirizzo né aggiungere altro (RFC 3986, path-absolute).
pub fn is_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix('/') else { return false };
    if rest.starts_with('/') {
        return false;
    }
    let mut bytes = rest.bytes();
    while let Some(b) = bytes.next() {
        let fine = match b {
            b'%' => (0..2).all(|_| bytes.next().is_some_and(|h| h.is_ascii_hexdigit())),
            _ => b.is_ascii_alphanumeric() || b"/._~!$&'()*+,;=:@-".contains(&b),
        };
        if !fine {
            return false;
        }
    }
    true
}

fn spawn(name: &str, run: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().name(format!("sendspin-{name}")).spawn(run).expect("impossibile creare un thread");
}

#[cfg(test)]
mod tests;
