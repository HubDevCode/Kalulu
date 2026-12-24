//! Playlist e librerie che arrivano da fuori: file, link di altri servizi, altre app. E l'esportazione.
//!
//! Si parte da [`Importer`]: legge la fonte, trova i brani su YouTube Music e li salva.

mod export;
mod importer;
mod matching;
mod text;
pub mod web;

pub use export::{Format, export};
pub use importer::{Destination, Finder, Importer, Outcome, Progress, Status};
pub use text::{Columns, Csv, decode, parse, prepare_file, video_id};
pub use web::{Provider, load as load_link, provider_of};

use std::path::PathBuf;

/// Più brani di così in una volta non si importano.
pub const MAX_TRACKS: usize = 100_000;

/// Un brano come lo dice la fonte.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Track {
    pub title: String,
    /// Più artisti separati da ", ".
    pub artist: String,
    pub album: String,
    /// Secondi.
    pub duration: Option<u32>,
    /// Quando la fonte dice già qual è su YouTube.
    pub video_id: Option<String>,
    /// Un link o un percorso che non porta a YouTube.
    pub reference: Option<String>,
    /// Il file del computer a cui porta `reference`.
    pub file: Option<PathBuf>,
    /// Il titolo scritto da chi ha fatto la playlist, che vince su quello di YouTube.
    pub custom_title: Option<String>,
}

impl Track {
    pub(crate) fn of(title: impl Into<String>, artist: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            artist: artist.into(),
            ..Default::default()
        }
    }
}

/// Una playlist letta e pronta da importare.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Source {
    pub title: String,
    pub tracks: Vec<Track>,
    pub cover: Option<String>,
    pub provider: Option<Provider>,
    /// Una tabella di cui chi ascolta deve confermare le colonne: poi `csv.tracks(…)`.
    pub csv: Option<Csv>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("non c'è niente da importare")]
    Empty,
    #[error("questo link non si può importare")]
    BadLink,
    #[error("non ho riconosciuto nessun brano")]
    NothingRecognized,
    #[error("nessuno di questi brani è stato trovato su YouTube Music")]
    NothingFound,
    #[error("la ricerca su YouTube Music non funziona: riprova più tardi")]
    SearchFailed,
    #[error("il servizio non ha dato la playlist intera")]
    Incomplete,
    #[error("la playlist contiene elementi che non sono brani")]
    Unsupported,
    #[error("i file del computer si possono mettere solo in una playlist di questo computer")]
    LocalFiles,
    #[error("il file non si legge")]
    Unreadable,
    #[error("ci sono più di {MAX_TRACKS} brani")]
    TooMany,
    #[error("non esiste, o è privata")]
    NotFound,
    #[error("l'accesso non è valido o è scaduto")]
    SignedOut,
    #[error("interrotto")]
    Cancelled,
    #[error("{0}")]
    Save(String),
}
