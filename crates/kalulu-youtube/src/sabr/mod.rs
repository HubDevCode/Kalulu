//! SABR, il protocollo a flusso con cui YouTube manda l'audio ai client recenti.
//!
//! Si chiede "sono al secondo X, ho già da A a B" e arrivano i segmenti che mancano,
//! con le istruzioni per la richiesta dopo. Portato da `SabrAudioStream.kt`.

pub mod proto;
mod stream;
pub mod wire;

pub use stream::{Sink, checked_url, run};

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Protocol,
    /// Serve un token di attestazione valido.
    Attestation,
    /// YouTube vuole una nuova risposta del player.
    Reload,
    /// Risposta HTTP non riuscita.
    Http(u16),
    /// Rete caduta dopo i tentativi concessi.
    Transport,
    Cancelled,
}

#[derive(Debug, Clone, thiserror::Error)]
#[error("{message}")]
pub struct Error {
    pub kind: Kind,
    pub message: String,
}

impl Error {
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn protocol(message: impl Into<String>) -> Self {
        Self::new(Kind::Protocol, message)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormatId {
    pub itag: i32,
    pub last_modified: u64,
    pub xtags: Option<String>,
}

impl FormatId {
    pub fn matches(&self, wanted: &FormatId) -> bool {
        self.itag == wanted.itag
            && (wanted.last_modified == 0 || self.last_modified == wanted.last_modified)
            && (wanted.xtags.as_deref().unwrap_or_default().is_empty()
                || self.xtags == wanted.xtags)
    }
}

/// Tutto quello che serve per aprire il flusso, preso dalla risposta del player.
#[derive(Clone)]
pub struct Bootstrap {
    pub video_id: String,
    pub url: String,
    pub config: Vec<u8>,
    pub client_number: u32,
    pub client_version: String,
    pub audio: FormatId,
    /// Video più piccolo, dichiarato come già scaricato.
    pub video: FormatId,
    pub video_height: u32,
    pub duration_ms: u64,
    pub length: Option<u64>,
    pub audio_track: Option<String>,
    pub is_drc: bool,
    pub user_agent: &'static str,
    pub origin: Option<&'static str>,
    pub token: Option<Arc<PendingToken>>,
}

impl std::fmt::Debug for Bootstrap {
    // L'indirizzo e la configurazione sono riservati: non finiscono nei log.
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(
            f,
            "Bootstrap(itag {}, {} ms)",
            self.audio.itag, self.duration_ms
        )
    }
}

/// Un token che può arrivare mentre l'audio è già partito.
#[derive(Default)]
pub struct PendingToken {
    state: Mutex<Option<Option<Vec<u8>>>>,
    ready: Condvar,
}

impl PendingToken {
    pub fn ready(token: Vec<u8>) -> Self {
        Self {
            state: Mutex::new(Some(Some(token))),
            ready: Condvar::new(),
        }
    }

    pub fn set(&self, token: Option<Vec<u8>>) {
        *self.state.lock().unwrap() = Some(token.filter(|t| !t.is_empty() && t.len() <= 16 << 10));
        self.ready.notify_all();
    }

    pub fn is_ready(&self) -> bool {
        self.state.lock().unwrap().is_some()
    }

    pub fn wait(&self, limit: Duration) -> Option<Vec<u8>> {
        let deadline = Instant::now() + limit;
        let mut state = self.state.lock().unwrap();
        while state.is_none() {
            let left = deadline.checked_duration_since(Instant::now())?;
            state = self.ready.wait_timeout(state, left).unwrap().0;
        }
        state.clone().flatten()
    }
}
