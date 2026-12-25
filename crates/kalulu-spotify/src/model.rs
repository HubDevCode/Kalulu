//! Le cose di Spotify come servono alla grafica.

use kalulu_lang::{tr, trf};
use crate::matching::Query;
use serde::{Deserialize, Serialize};

/// Una pagina. `next` si calcola dai numeri di Spotify, perché qualche elemento può non essere leggibile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: Option<u32>,
    pub next: Option<u32>,
}

impl<T> Default for Page<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            total: None,
            next: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct User {
    pub id: String,
    pub name: Option<String>,
    pub image: Option<String>,
    /// Il nome che usa il servizio delle playlist: non sempre è `id`.
    pub username: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub image: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Album {
    pub id: String,
    pub name: String,
    pub kind: Option<String>,
    pub artists: Vec<Artist>,
    pub image: Option<String>,
    pub release_date: Option<String>,
    pub total_tracks: Option<u32>,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub artists: Vec<Artist>,
    pub album: Option<Album>,
    pub duration_ms: u64,
    pub explicit: bool,
    pub isrc: Option<String>,
    pub playable: Option<bool>,
}

impl Track {
    pub fn uri(&self) -> String {
        format!("spotify:track:{}", self.id)
    }

    pub fn query(&self) -> Query {
        Query {
            title: self.name.clone(),
            artists: self.artists.iter().map(|a| a.name.clone()).collect(),
            album: self.album.as_ref().map(|a| a.name.clone()),
            duration_ms: Some(self.duration_ms).filter(|d| *d > 0),
            // Spotify segna solo quelli espliciti: gli altri non si sa.
            explicit: self.explicit.then_some(true),
            isrc: self.isrc.clone(),
        }
    }
}

/// Un posto in una playlist. `track` manca per episodi e file locali: il posto resta, così l'ordine torna.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub uid: Option<String>,
    pub uri: Option<String>,
    pub added_at: Option<String>,
    pub track: Option<Track>,
    /// Appena aggiunto: non ha ancora un `uid`.
    #[serde(skip)]
    pub waiting: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub image: Option<String>,
    pub owner_id: Option<String>,
    pub owner_name: Option<String>,
    pub track_count: Option<u32>,
    /// Se chi ascolta può cambiare i brani; `None` se Spotify non l'ha detto.
    pub can_edit_items: Option<bool>,
    pub can_edit_details: Option<bool>,
    /// Nell'elenco "aggiungi a playlist": se il brano c'è già.
    pub contains_item: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Folder {
    pub uri: String,
    pub name: String,
    pub children: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LibraryItem {
    Playlist(Playlist),
    Folder(Folder),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ArtistOverview {
    pub artist: Artist,
    pub top_tracks: Vec<Track>,
    pub related: Vec<Artist>,
    pub albums: Vec<Album>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Search {
    pub tracks: Page<Track>,
    pub albums: Page<Album>,
    pub artists: Page<Artist>,
    pub playlists: Page<Playlist>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Category {
    pub uri: String,
    pub title: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Home {
    pub greeting: Option<String>,
    pub sections: Vec<HomeSection>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HomeSection {
    pub uri: String,
    pub title: Option<String>,
    pub kind: String,
    pub total: u32,
    pub items: Vec<HomeItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HomeItem {
    Playlist {
        playlist: Playlist,
        format: Option<String>,
        color: Option<String>,
        made_for: Option<String>,
    },
    Album(Album),
    Artist(Artist),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("{}", tr("Spotify isn't connected"))]
    NotLoggedIn,
    #[error("{}", tr("your Spotify sign-in has expired"))]
    Expired,
    #[error("{}", trf!("Spotify asks to wait {} seconds", _0))]
    RateLimited(u64),
    #[error("{}", trf!("Spotify isn't responding: {}", _0))]
    Offline(String),
    #[error("{}", trf!("Spotify has a problem (error {})", _0))]
    Unavailable(u16),
    #[error("{}", trf!("Spotify doesn't allow this: {}", _0))]
    Forbidden(String),
    /// Spotify è cambiato: è Kalulu a doversi aggiornare.
    #[error("{}", trf!("Spotify has changed: {}", _0))]
    Changed(String),
}

pub type Result<T> = std::result::Result<T, Error>;
