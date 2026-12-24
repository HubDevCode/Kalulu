//! Porta qui la libreria di altre app musicali: InnerTune, OuterTune, ArchiveTune, ViMusic, RiMusic, Kreate,
//! SimpMusic, Prism e la famiglia di BitChord. Quello che c'è già resta com'è.

mod bitchord;
mod prism;
mod tables;

use crate::backup::BackupError;
use crate::{Area, Data, Result, SavedItem, now_ms, put_song};
use kalulu_youtube::pages::{Album, AlbumRef, Artist, ArtistRef, Song, VideoKind};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};

const SQLITE: &[u8] = b"SQLite format 3\0";
const MAX_ENTRIES: usize = 4096;
const MAX_DATABASE: u64 = 512 << 20;
const MAX_COMPANION: u64 = 10 << 20;
const MAX_TOTAL: u64 = 1 << 30;

/// Le app che usano lo stesso formato.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForeignApp {
    InnerTune,
    ViMusic,
    Kreate,
    SimpMusic,
    Prism,
    BitChord,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ForeignSummary {
    pub app: ForeignApp,
    pub songs: usize,
    pub playlists: usize,
    pub plays: usize,
    /// File locali e altro che fuori da quell'app non si può suonare.
    pub skipped: usize,
    /// I nuovi "mi piace", dal più recente: sono già salvati, resta da dirlo a YouTube.
    pub likes: Vec<Song>,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct ForeignSong {
    id: String,
    title: String,
    artists: Vec<ArtistRef>,
    album_id: Option<String>,
    album: Option<String>,
    duration: Option<u32>,
    thumbnail: Option<String>,
    explicit: bool,
    liked: bool,
    liked_at: Option<i64>,
    library_at: Option<i64>,
    play_ms: i64,
    local: bool,
    video: bool,
    uploaded: bool,
    episode: bool,
    live: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct ForeignPlaylist {
    name: String,
    remote: Option<String>,
    songs: Vec<String>,
    editable: bool,
    /// L'app ne teneva una copia sua: qui resta locale anche se ricorda un codice di YouTube.
    local_copy: bool,
    source: Option<String>,
    description: Option<String>,
    created: Option<i64>,
    updated: Option<i64>,
    cover: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
struct ForeignPlay {
    song: String,
    at: i64,
    heard_ms: i64,
}

#[derive(Debug, Clone, PartialEq)]
struct Bookmark {
    id: String,
    name: String,
    thumbnail: Option<String>,
    at: i64,
    year: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
struct Library {
    app: ForeignApp,
    songs: Vec<ForeignSong>,
    playlists: Vec<ForeignPlaylist>,
    plays: Vec<ForeignPlay>,
    artists: Vec<Bookmark>,
    albums: Vec<Bookmark>,
    /// Kreate tiene più profili nello stesso file.
    profile: Option<String>,
}

fn is_video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn channel(id: Option<String>) -> Option<String> {
    id.filter(|id| id.starts_with("UC"))
}

fn remote_image(url: Option<String>) -> Option<String> {
    url.filter(|u| u.starts_with("https://") || u.starts_with("http://"))
}

fn remote_playlist(id: Option<String>) -> Option<String> {
    let id = id?;
    let id = id.strip_prefix("VL").unwrap_or(&id);
    (!id.trim().is_empty()).then(|| id.to_owned())
}

fn full(text: Option<String>) -> Option<String> {
    text.filter(|t| !t.trim().is_empty())
}

/// `3:25` o `1:02:03`.
fn duration(text: &str) -> Option<u32> {
    let parts: Vec<&str> = text.trim().split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let total = parts.iter().try_fold(0u32, |total, part| {
        total.checked_mul(60)?.checked_add(part.parse().ok()?)
    })?;
    (total > 0).then_some(total)
}

impl ForeignSong {
    fn kind(&self) -> Option<VideoKind> {
        if self.episode {
            Some(VideoKind::Podcast)
        } else if self.uploaded {
            Some(VideoKind::Uploaded)
        } else {
            self.video.then_some(VideoKind::Official)
        }
    }

    fn song(&self) -> Song {
        Song {
            id: self.id.clone(),
            title: self.title.clone(),
            thumbnail: self.thumbnail.clone(),
            artists: self.artists.clone(),
            album: self.album.clone().map(|name| AlbumRef {
                id: self.album_id.clone(),
                name,
            }),
            duration: self.duration,
            explicit: self.explicit,
            kind: self.kind(),
            ..Default::default()
        }
    }
}

impl ForeignPlaylist {
    /// Che cosa la distingue: i numeri di riga si ripetono da un'app all'altra.
    fn key(&self, library: &Library) -> String {
        let app = library.app;
        let name = self.name.trim();
        let Some(id) = &self.source else {
            return format!("import:{app:?}:nome:{name}");
        };
        let numbered = matches!(
            app,
            ForeignApp::ViMusic | ForeignApp::SimpMusic | ForeignApp::Kreate
        );
        match (&library.profile, &self.remote) {
            (Some(profile), _) => format!("import:{app:?}:profilo:{profile}:{id}"),
            _ if !numbered => format!("import:{app:?}:{id}"),
            (None, Some(remote)) => format!("import:{app:?}:{id}:youtube:{remote}"),
            (None, None) => format!("import:{app:?}:{id}:locale:{name}"),
        }
    }
}

/// Copia al massimo `limit` byte.
fn copy(from: &mut impl Read, to: &mut impl Write, limit: u64) -> Result<u64, BackupError> {
    let size = io::copy(&mut from.take(limit + 1), to)?;
    if size > limit {
        return Err(BackupError::TooLarge);
    }
    Ok(size)
}

fn is_database(path: &Path) -> io::Result<bool> {
    let mut start = Vec::new();
    File::open(path)?
        .take(SQLITE.len() as u64)
        .read_to_end(&mut start)?;
    Ok(start == SQLITE)
}

/// Mette in `dir` i database dell'archivio e i file di Prism, che dà a parte.
fn unpack(path: &Path, dir: &Path) -> Result<(Vec<PathBuf>, HashMap<String, String>), BackupError> {
    let mut archive = zip::ZipArchive::new(BufReader::new(File::open(path)?))?;
    if archive.len() > MAX_ENTRIES {
        return Err(BackupError::TooLarge);
    }
    let (mut databases, mut companions) = (Vec::new(), HashMap::new());
    let mut total = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let full_name = entry.name().to_owned();
        if prism::is_companion(&full_name) {
            let mut data = Vec::new();
            total += copy(&mut entry, &mut data, MAX_COMPANION)?;
            let text = String::from_utf8(data).map_err(|_| BackupError::Unknown)?;
            if companions.insert(full_name, text).is_some() {
                return Err(BackupError::Unknown);
            }
        } else {
            let name = full_name.rsplit(['/', '\\']).next().unwrap_or_default();
            let target = dir.join(name);
            // `exoplayer` è la memoria del lettore, non la libreria.
            let skip = name.trim().is_empty()
                || name.starts_with('.')
                || name.to_lowercase().contains("exoplayer")
                || target.exists();
            if skip {
                continue;
            }
            total += copy(&mut entry, &mut File::create(&target)?, MAX_DATABASE)?;
            if !(name.ends_with("-wal") || name.ends_with("-shm")) {
                if is_database(&target)? {
                    databases.push(target);
                } else {
                    std::fs::remove_file(&target)?;
                }
            }
        }
        if total > MAX_TOTAL {
            return Err(BackupError::TooLarge);
        }
    }
    Ok((databases, companions))
}

fn load(path: &Path) -> Result<Library, BackupError> {
    let mut file = BufReader::new(File::open(path)?);
    let mut start = Vec::new();
    (&mut file)
        .take(SQLITE.len() as u64)
        .read_to_end(&mut start)?;
    let first = start.first().copied().unwrap_or_default();
    if first == b'{' || first.is_ascii_whitespace() {
        let mut data = Vec::new();
        copy(
            &mut start.as_slice().chain(file),
            &mut data,
            bitchord::MAX_BYTES,
        )?;
        return bitchord::read(&data).ok_or(BackupError::Unknown);
    }
    let dir = tempfile::tempdir()?;
    let (databases, companions) = if start == SQLITE {
        let target = dir.path().join("source.db");
        copy(
            &mut start.as_slice().chain(file),
            &mut File::create(&target)?,
            MAX_DATABASE,
        )?;
        (vec![target], HashMap::new())
    } else {
        unpack(path, dir.path())?
    };
    for database in databases {
        let connection = Connection::open(database)?;
        if let Some(library) = tables::read(&connection)? {
            return prism::complete(library, &companions).ok_or(BackupError::Unknown);
        }
    }
    Err(BackupError::Unknown)
}

impl Data {
    /// Aggiunge la libreria di un'altra app: database, archivio o JSON. Rileggere lo stesso file non raddoppia nulla.
    pub fn import_library(&self, path: &Path) -> Result<ForeignSummary, BackupError> {
        let library = load(path)?;
        self.merge(&library).map_err(Into::into)
    }

    fn merge(&self, library: &Library) -> Result<ForeignSummary> {
        let summary = self.write(Area::Songs, |t| merge(library, t))?;
        for area in [Area::Saved, Area::Playlists, Area::History] {
            self.changed(area);
        }
        Ok(summary)
    }
}

fn merge(library: &Library, t: &Transaction) -> Result<ForeignSummary> {
    let now = now_ms();
    let usable: HashMap<&str, &ForeignSong> = library
        .songs
        .iter()
        .filter(|s| !s.local && !s.live && is_video_id(&s.id))
        .map(|s| (s.id.as_str(), s))
        .collect();
    // Un brano solo di passaggio nella memoria dell'altra app non serve.
    let mut wanted: HashSet<&str> = library
        .songs
        .iter()
        .filter(|s| s.liked || s.library_at.is_some() || s.play_ms > 0)
        .map(|s| s.id.as_str())
        .collect();
    wanted.extend(
        library
            .playlists
            .iter()
            .flat_map(|p| p.songs.iter().map(String::as_str)),
    );
    wanted.extend(library.plays.iter().map(|p| p.song.as_str()));
    let imported: HashSet<&str> = wanted
        .iter()
        .copied()
        .filter(|id| usable.contains_key(id))
        .collect();

    let mut likes = Vec::new();
    for id in &imported {
        let source = usable[id];
        let liked_at = source.liked_at.filter(|at| *at > 0).unwrap_or(now);
        if merge_song(t, source, liked_at)? {
            likes.push((liked_at, source.song()));
        }
    }

    let mut plays = 0;
    for play in &library.plays {
        if play.at <= 0 || !imported.contains(play.song.as_str()) {
            continue;
        }
        plays += t
            .prepare_cached(
                "INSERT INTO event(song_id, at, heard_ms, source) SELECT ?1, ?2, ?3, 'FOREIGN_IMPORT'
                 WHERE NOT EXISTS (SELECT 1 FROM event WHERE song_id = ?1 AND at = ?2)",
            )?
            .execute(params![play.song, play.at, play.heard_ms.max(0)])?;
    }
    if plays > 0 {
        for id in &imported {
            t.prepare_cached(
                "UPDATE song SET play_ms = MAX(play_ms, (SELECT COALESCE(SUM(heard_ms), 0) FROM event WHERE song_id = ?1)) WHERE id = ?1",
            )?
            .execute([id])?;
        }
    }

    let mut playlists = 0;
    for playlist in &library.playlists {
        playlists += usize::from(merge_playlist(t, library, playlist, &imported, now)?);
    }

    let mut save = t.prepare(
        "INSERT OR IGNORE INTO saved(kind, id, title, data, saved_at) VALUES (?, ?, ?, ?, ?)",
    )?;
    for artist in library.artists.iter().filter(|a| a.id.starts_with("UC")) {
        let item = SavedItem::Artist(Artist {
            id: artist.id.clone(),
            title: artist.name.clone(),
            thumbnail: artist.thumbnail.clone(),
            ..Default::default()
        });
        let data = serde_json::to_string(&item).unwrap_or_default();
        save.execute(params!["artist", artist.id, artist.name, data, artist.at])?;
    }
    for album in library.albums.iter().filter(|a| a.id.starts_with("MPRE")) {
        let item = SavedItem::Album(Album {
            id: album.id.clone(),
            title: album.name.clone(),
            thumbnail: album.thumbnail.clone(),
            year: album.year.clone(),
            ..Default::default()
        });
        let data = serde_json::to_string(&item).unwrap_or_default();
        save.execute(params!["album", album.id, album.name, data, album.at])?;
    }

    likes.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    Ok(ForeignSummary {
        app: library.app,
        songs: imported.len(),
        playlists,
        plays,
        skipped: wanted.len() - imported.len(),
        likes: likes.into_iter().map(|(_, song)| song).collect(),
    })
}

/// Vero se il "mi piace" è nuovo.
fn merge_song(t: &Transaction, source: &ForeignSong, liked_at: i64) -> Result<bool> {
    let stored: Option<(String, bool)> = t
        .prepare_cached("SELECT data, liked_at IS NOT NULL FROM song WHERE id = ?")?
        .query_row([&source.id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    match stored
        .as_ref()
        .and_then(|(data, _)| serde_json::from_str::<Song>(data).ok())
    {
        // I nomi che c'erano restano; si impara solo che è un video o un episodio.
        Some(mut song) if source.kind().is_some() && song.kind != source.kind() => {
            song.kind = source.kind();
            put_song(t, &song)?;
        }
        Some(_) => {}
        None => put_song(t, &source.song())?,
    }
    let liked_at = source.liked.then_some(liked_at);
    t.prepare_cached(
        "UPDATE song SET liked_at = COALESCE(liked_at, ?2), library_at = COALESCE(library_at, ?3, ?2),
            play_ms = MAX(play_ms, ?4) WHERE id = ?1",
    )?
    .execute(params![source.id, liked_at, source.library_at, source.play_ms])?;
    Ok(source.liked && !stored.is_some_and(|(_, liked)| liked))
}

/// Falso se non c'era niente da fare.
fn merge_playlist(
    t: &Transaction,
    library: &Library,
    source: &ForeignPlaylist,
    imported: &HashSet<&str>,
    now: i64,
) -> Result<bool> {
    let name = match (source.name.trim(), &source.remote) {
        ("", Some(remote)) => remote.as_str(),
        ("", None) => return Ok(false),
        (name, _) => name,
    };
    let remote = source.remote.as_ref().filter(|_| !source.local_copy);
    let key = source.key(library);
    let existing: Option<(String, bool)> = match remote {
        Some(remote) => {
            let known = t
                .prepare("SELECT 1 FROM playlist WHERE remote_id = ?")?
                .exists([remote])?;
            if known {
                return Ok(false);
            }
            None
        }
        None => {
            // Il nome da solo non dice di quale profilo è, né se è la copia di una playlist di YouTube.
            let same_name = library.profile.is_none() && source.remote.is_none();
            t.query_row(
                "SELECT id, editable FROM playlist WHERE source = ?1
                    OR (?3 AND source IS NULL AND remote_id IS NULL AND editable AND name = ?2 COLLATE NOCASE)
                 ORDER BY source IS NOT NULL DESC, rowid LIMIT 1",
                params![key, name, same_name],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
        }
    };
    let id = match existing {
        Some((_, false)) => return Ok(false),
        Some((id, true)) => {
            t.execute(
                "UPDATE playlist SET source = ? WHERE id = ? AND source IS NULL",
                params![key, id],
            )?;
            id
        }
        None => {
            let id = crate::playlists::new_id();
            t.execute(
                "INSERT INTO playlist VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?, ?)",
                params![
                    id,
                    name,
                    remote,
                    key,
                    source.description,
                    source.cover,
                    remote.is_none() || source.editable,
                    source.created.unwrap_or(now),
                    source.updated.unwrap_or(now)
                ],
            )?;
            id
        }
    };
    let mut there: HashMap<String, usize> = HashMap::new();
    for song in t
        .prepare_cached("SELECT song_id FROM playlist_song WHERE playlist_id = ?")?
        .query_map([&id], |r| r.get::<_, String>(0))?
    {
        *there.entry(song?).or_default() += 1;
    }
    let mut position: i64 = t.query_row(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM playlist_song WHERE playlist_id = ?",
        [&id],
        |r| r.get(0),
    )?;
    for song in source
        .songs
        .iter()
        .filter(|s| imported.contains(s.as_str()))
    {
        // Lo stesso brano può esserci più volte: si aggiungono solo quelle che mancano.
        match there.get_mut(song) {
            Some(left) if *left > 0 => *left -= 1,
            _ => {
                t.prepare_cached(
                    "INSERT INTO playlist_song(playlist_id, song_id, position) VALUES (?, ?, ?)",
                )?
                .execute(params![id, song, position])?;
                position += 1;
            }
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests;
