//! Le cose di Spotify come servono alla grafica.

use kalulu_lang::{tr, trf};
use crate::matching::Query;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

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

/// Che cosa dice Spotify di una cosa in libreria, in millisecondi dal 1970: quando è stata aggiunta e ascoltata.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dates {
    pub added: Option<i64>,
    pub played: Option<i64>,
}

impl Dates {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub image: Option<String>,
    /// Solo in libreria.
    #[serde(skip_serializing_if = "Dates::is_empty")]
    pub library: Dates,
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
    /// Solo in libreria.
    #[serde(skip_serializing_if = "Dates::is_empty")]
    pub library: Dates,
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
    /// Solo in libreria.
    #[serde(skip_serializing_if = "Dates::is_empty")]
    pub library: Dates,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Folder {
    pub uri: String,
    pub name: String,
    pub children: u32,
    /// Solo in libreria.
    #[serde(skip_serializing_if = "Dates::is_empty")]
    pub library: Dates,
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
    /// Come li mette Spotify: li usa anche la home.
    pub albums: Vec<Album>,
    // Da qui in poi ciò che serve solo alla pagina: ogni uscita sta in un gruppo solo, dalla più recente.
    /// Gli stessi di `albums`, dal più recente.
    pub newest_albums: Vec<Album>,
    /// Singoli ed EP.
    pub singles: Vec<Album>,
    pub compilations: Vec<Album>,
    /// Dischi di altri in cui c'è anche lui.
    pub appears_on: Vec<Album>,
    /// Le playlist fatte dall'artista.
    pub playlists: Vec<Playlist>,
    /// Le playlist in cui si trova.
    pub featured_on: Vec<Playlist>,
    pub biography: Option<String>,
    pub monthly_listeners: Option<u64>,
    /// Qui ci sono solo le prime uscite di ogni gruppo: le altre si chiedono a parte.
    pub more_releases: bool,
}

impl ArtistOverview {
    /// Aggiunge il resto della discografia, ogni uscita nel suo gruppo.
    pub fn with_releases(mut self, all: Vec<Album>) -> Self {
        let mut seen: HashSet<String> = [&self.newest_albums, &self.singles, &self.compilations]
            .into_iter()
            .flatten()
            .map(|a| a.id.clone())
            .collect();
        for album in all {
            let group = match album.kind.as_deref() {
                Some("album") => &mut self.newest_albums,
                Some("single" | "ep") => &mut self.singles,
                Some("compilation") => &mut self.compilations,
                _ => continue,
            };
            if seen.insert(album.id.clone()) {
                group.push(album);
            }
        }
        for group in [&mut self.newest_albums, &mut self.singles, &mut self.compilations] {
            newest_first(group);
        }
        self.appears_on.retain(|a| !seen.contains(&a.id));
        self.more_releases = false;
        self
    }
}

/// Dalla più recente; a pari data resta l'ordine di Spotify.
pub fn newest_first(albums: &mut [Album]) {
    albums.sort_by(|a, b| b.release_date.cmp(&a.release_date));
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
    /// L'accesso c'è, ma chi ascolta ha spento Spotify.
    #[error("{}", tr("Spotify is turned off in Kalulu's settings"))]
    Off,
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
