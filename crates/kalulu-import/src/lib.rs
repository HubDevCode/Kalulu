//! Playlist e librerie che arrivano da fuori: file, link di altri servizi, altre app. E l'esportazione.
//!
//! Si parte da [`Importer`]: legge la fonte, trova i brani su YouTube Music e li salva.

use kalulu_lang::{tr, trf};
mod export;
mod importer;
mod matching;
mod text;
pub mod web;

pub use export::{Format, export};
pub use importer::{Check, Destination, Finder, Importer, Job, Origin, Outcome, Progress, Report, Status, Step};
pub use matching::Doubt;
pub use text::{Columns, Csv, decode, parse, prepare_file, video_id};
pub use web::{One, Provider, load as load_link, provider_of};

use std::path::PathBuf;

/// Più brani di così in una volta non si importano.
pub const MAX_TRACKS: usize = 100_000;

/// Un brano come lo dice la fonte.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(default)]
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
    /// Dove rileggerla per aggiungere i brani nuovi: un link, o il codice di Spotify.
    pub origin: Option<String>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("{}", tr("there's nothing to import"))]
    Empty,
    #[error("{}", tr("this link can't be imported"))]
    BadLink,
    #[error("{}", tr("no songs recognized"))]
    NothingRecognized,
    #[error("{}", tr("none of these songs were found on YouTube Music"))]
    NothingFound,
    #[error("{}", tr("this album isn't on YouTube Music"))]
    NoAlbum,
    #[error("{}", tr("YouTube Music search isn't working: try again later"))]
    SearchFailed,
    #[error("{}", tr("the service didn't return the whole playlist"))]
    Incomplete,
    #[error("{}", tr("the playlist has items that aren't songs"))]
    Unsupported,
    #[error("{}", tr("files on this computer can only go in a playlist on this computer"))]
    LocalFiles,
    #[error("{}", tr("the file can't be read"))]
    Unreadable,
    #[error("{}", trf!("there are more than {MAX_TRACKS} songs", MAX_TRACKS = MAX_TRACKS))]
    TooMany,
    #[error("{}", tr("it doesn't exist, or it's private"))]
    NotFound,
    #[error("{}", tr("the sign-in isn't valid or has expired"))]
    SignedOut,
    #[error("interrotto")]
    Cancelled,
    #[error("{0}")]
    Save(String),
}
