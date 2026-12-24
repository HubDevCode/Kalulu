//! Le copie in JSON di BitChord e delle app nate da lui.

use super::*;
use serde::Deserialize;

pub const MAX_BYTES: u64 = 32 << 20;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Backup {
    app: String,
    version: i64,
    listening: Vec<Month>,
    #[serde(default)]
    favorites: Vec<SavedTrack>,
    #[serde(default)]
    playlists: Vec<SavedPlaylist>,
    local_playlists: Option<String>,
}

#[derive(Deserialize)]
struct SavedPlaylist {
    id: String,
    title: String,
    #[serde(default)]
    songs: Vec<SavedTrack>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedTrack {
    video_id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    artist: String,
    artist_id: Option<String>,
    album_name: Option<String>,
    album_id: Option<String>,
    thumbnail_url: Option<String>,
    duration_text: Option<String>,
    #[serde(default)]
    is_video: bool,
}

#[derive(Deserialize)]
struct Month {
    month: String,
    #[serde(default)]
    tracks: Vec<Track>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Track {
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    artist: String,
    artist_id: Option<String>,
    album: Option<String>,
    album_id: Option<String>,
    art: Option<String>,
    #[serde(default)]
    ms: i64,
    #[serde(default)]
    last: i64,
    #[serde(default)]
    podcast: bool,
}

fn artist(name: String, id: Option<String>) -> Vec<ArtistRef> {
    let found = full(Some(name)).map(|name| ArtistRef {
        id: channel(id),
        name,
    });
    found.into_iter().collect()
}

/// I brani nell'ordine in cui si incontrano.
#[derive(Default)]
struct Songs {
    list: Vec<ForeignSong>,
    places: HashMap<String, usize>,
}

impl Songs {
    fn at(&mut self, id: &str) -> &mut ForeignSong {
        let place = *self.places.entry(id.to_owned()).or_insert_with(|| {
            self.list.push(ForeignSong {
                id: id.to_owned(),
                ..Default::default()
            });
            self.list.len() - 1
        });
        &mut self.list[place]
    }

    fn saved(&mut self, track: SavedTrack, liked: bool) -> Option<String> {
        if !is_video_id(&track.video_id) {
            return None;
        }
        let song = self.at(&track.video_id);
        if song.title.trim().is_empty() {
            song.title = track.title;
        }
        if song.artists.is_empty() {
            song.artists = artist(track.artist, track.artist_id);
        }
        song.album_id = song.album_id.take().or(track.album_id);
        song.album = song.album.take().or(track.album_name);
        song.thumbnail = song
            .thumbnail
            .take()
            .or_else(|| remote_image(track.thumbnail_url));
        song.duration = song
            .duration
            .or_else(|| track.duration_text.as_deref().and_then(duration));
        song.video |= track.is_video;
        song.liked |= liked;
        Some(track.video_id)
    }
}

pub fn read(data: &[u8]) -> Option<Library> {
    let mut backup: Backup = serde_json::from_slice(data).ok()?;
    let known = match backup.app.as_str() {
        "bitchord" | "bitchard" | "chordplay" | "laya" | "rechord" | "tunetable" | "zenith" => {
            backup.version == 1
        }
        "auden" => backup.version == 2,
        _ => false,
    };
    if !known {
        return None;
    }
    let (mut songs, mut plays) = (Songs::default(), Vec::new());
    backup.listening.sort_by(|a, b| a.month.cmp(&b.month));
    let mut months = HashSet::new();
    for month in backup.listening {
        if !months.insert(month.month) {
            return None;
        }
        let mut seen = HashSet::new();
        for track in month.tracks {
            if !is_video_id(&track.id) {
                continue;
            }
            if !seen.insert(track.id.clone()) || track.ms < 0 {
                return None;
            }
            let song = songs.at(&track.id);
            song.play_ms = song.play_ms.checked_add(track.ms)?;
            // Vale il mese più recente.
            if !track.title.trim().is_empty() {
                song.title = track.title;
            }
            let artists = artist(track.artist, track.artist_id);
            if !artists.is_empty() {
                song.artists = artists;
            }
            song.album_id = track.album_id.or(song.album_id.take());
            song.album = track.album.or(song.album.take());
            song.thumbnail = remote_image(track.art).or(song.thumbnail.take());
            song.episode |= track.podcast;
            // Del mese si sa solo il totale e quando è stato l'ultimo ascolto.
            if track.last > 0 {
                plays.push(ForeignPlay {
                    song: track.id,
                    at: track.last,
                    heard_ms: 0,
                });
            }
        }
    }
    let saved = match (backup.app.as_str(), backup.local_playlists) {
        ("bitchard", _) => {
            for track in backup.favorites {
                songs.saved(track, true);
            }
            backup.playlists
        }
        // Sonara tiene il nome di BitChord, ma le playlist sono JSON dentro una stringa.
        ("bitchord", Some(text)) => serde_json::from_str(&text).ok()?,
        _ => Vec::new(),
    };
    let (mut playlists, mut ids) = (Vec::new(), HashSet::new());
    for list in saved {
        if list.id.trim().is_empty() || !ids.insert(list.id.clone()) {
            return None;
        }
        playlists.push(ForeignPlaylist {
            name: list.title,
            songs: list
                .songs
                .into_iter()
                .filter_map(|t| songs.saved(t, false))
                .collect(),
            editable: true,
            local_copy: true,
            source: Some(format!("{}:{}", backup.app, list.id)),
            ..Default::default()
        });
    }
    Some(Library {
        app: ForeignApp::BitChord,
        songs: songs.list,
        playlists,
        plays,
        artists: Vec::new(),
        albums: Vec::new(),
        profile: None,
    })
}
