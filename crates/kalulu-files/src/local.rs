//! La musica che c'è già sul computer.

use kalulu_data::{Data, LocalAudio};
use kalulu_player::tags;
use kalulu_youtube::pages::{AlbumRef, ArtistRef, Song};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const EXTENSIONS: [&str; 12] = [
    "mp3", "flac", "m4a", "aac", "ogg", "oga", "opus", "wav", "wma", "aiff", "aif", "alac",
];
const MAX_DEPTH: u32 = 8;
const MAX_FILES: usize = 20_000;
/// Più corti sono suoni, non brani.
const MIN_MS: u64 = 20_000;

/// La cartella Musica scelta nel sistema.
#[cfg(windows)]
pub fn music_folders() -> Vec<PathBuf> {
    kalulu_windows::folder(kalulu_windows::Folder::Music).filter(|f| f.is_dir()).into_iter().collect()
}

/// La cartella Musica scelta nel sistema.
#[cfg(unix)]
pub fn music_folders() -> Vec<PathBuf> {
    let Some(home) = std::env::home_dir() else {
        return Vec::new();
    };
    let config =
        std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
    let text = fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    let named = text.lines().find_map(|l| {
        l.trim()
            .strip_prefix("XDG_MUSIC_DIR=")
            .map(|v| v.trim_matches('"').to_string())
    });
    let named = named.map(|v| {
        v.strip_prefix("$HOME/")
            .map_or_else(|| PathBuf::from(&v), |rest| home.join(rest))
    });
    let mut folders: Vec<PathBuf> = named.into_iter().chain([home.join("Music")]).collect();
    folders.retain(|f| f.is_dir() && *f != home);
    folders.dedup();
    folders
}

fn collect(folder: &Path, depth: u32, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        if found.len() >= MAX_FILES {
            return;
        }
        let (path, Ok(kind)) = (entry.path(), entry.file_type()) else {
            continue;
        };
        let hidden = entry.file_name().as_encoded_bytes().starts_with(b".");
        if kind.is_dir() && depth < MAX_DEPTH && !hidden {
            collect(&path, depth + 1, found);
        }
        let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase());
        if !hidden && extension.is_some_and(|e| EXTENSIONS.contains(&e.as_str())) && path.is_file()
        {
            found.push(path);
        }
    }
}

/// Lo stesso file ha sempre lo stesso codice.
fn id_of(path: &Path) -> String {
    let hash = path
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3)
        });
    format!("local_{}", hash & i64::MAX as u64)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Albums,
    Artists,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub name: String,
    /// L'artista di un album.
    pub detail: Option<String>,
    pub thumbnail: Option<String>,
    pub songs: Vec<Song>,
}

/// I brani divisi per album o per artista, in ordine alfabetico.
pub fn group(songs: &[Song], view: View) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut places: HashMap<(String, String), usize> = HashMap::new();
    for song in songs {
        let artist = song.artists.first().map(|a| a.name.trim().to_string());
        let names: Vec<(String, Option<String>)> = match view {
            View::Albums => song
                .album
                .iter()
                .map(|a| (a.name.trim().to_string(), artist.clone()))
                .collect(),
            View::Artists => song
                .artists
                .iter()
                .map(|a| (a.name.trim().to_string(), None))
                .collect(),
        };
        for (name, detail) in names.into_iter().filter(|n| !n.0.is_empty()) {
            let key = (
                name.to_lowercase(),
                detail.as_deref().unwrap_or_default().to_lowercase(),
            );
            let at = *places.entry(key).or_insert_with(|| {
                groups.push(Group {
                    name,
                    detail,
                    thumbnail: None,
                    songs: Vec::new(),
                });
                groups.len() - 1
            });
            groups[at].songs.push(song.clone());
            if groups[at].thumbnail.is_none() {
                groups[at].thumbnail.clone_from(&song.thumbnail);
            }
        }
    }
    groups.sort_by_key(|g| g.name.to_lowercase());
    groups
}

pub struct LocalFiles {
    data: Data,
    covers: PathBuf,
}

impl LocalFiles {
    /// Le copertine trovate dentro ai file vanno in `covers`.
    pub fn new(data: Data, covers: PathBuf) -> Self {
        Self { data, covers }
    }

    /// Cerca i brani e aggiorna l'archivio. `progress` riceve quanti ne ha letti e quanti sono, e può fermarsi.
    /// I file che non ci sono più spariscono dalla libreria.
    pub fn scan(
        &self,
        folders: &[PathBuf],
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> kalulu_data::Result<Vec<Song>> {
        let mut files = Vec::new();
        folders.iter().for_each(|f| collect(f, 1, &mut files));
        // I brani scaricati da Kalulu possono stare nella stessa cartella.
        let downloaded = self.data.downloaded_songs(Default::default())?;
        let downloaded: HashSet<PathBuf> = downloaded
            .iter()
            .filter_map(|s| Some(self.data.local_audio(&s.song.id).ok()??.path))
            .collect();
        let mut seen = HashSet::new();
        files.retain(|f| !downloaded.contains(f) && seen.insert(f.clone()));
        let known = self.data.local_songs(Default::default())?;
        let mut known: HashMap<String, Song> = known
            .into_iter()
            .map(|s| (s.song.id.clone(), s.song))
            .collect();
        let mut found = Vec::new();
        let total = files.len();
        for (i, path) in files.iter().enumerate() {
            let id = id_of(path);
            let age = path
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
            let age = age.map_or(0, |d| d.as_secs());
            // Un file già letto e non cambiato non si riapre.
            let same = self.data.get::<u64>("file", &id)? == Some(age);
            let song = match known.remove(&id).filter(|_| same) {
                Some(song) => Some(song),
                None => self.read(path, &id)?,
            };
            self.data.put("file", &id, &age)?;
            found.extend(song.map(|s| (age, s)));
            if !progress(i + 1, total) {
                return Ok(in_order(found));
            }
        }
        for id in known.into_keys() {
            self.data.forget_file(&id)?;
            self.data.delete("file", Some(&id))?;
            fs::remove_file(self.covers.join(format!("{id}.jpg"))).ok();
        }
        Ok(in_order(found))
    }

    /// Un file solo, anche fuori dalle cartelle guardate.
    pub fn song_at(&self, path: &Path) -> kalulu_data::Result<Option<Song>> {
        #[cfg(all(unix, not(target_os = "ios")))]
        let path = path.canonicalize();
        // Su iPhone la cartella dell'app cambia nome a ogni aggiornamento: si tiene il percorso com'è.
        #[cfg(target_os = "ios")]
        let path = path.metadata().map(|_| path);
        // Su Windows diventerebbe `\\?\C:\…`, che non è il nome trovato guardando nelle cartelle.
        #[cfg(windows)]
        let path = path.metadata().and_then(|_| std::path::absolute(path));
        let Ok(path) = path else {
            return Ok(None);
        };
        let id = id_of(&path);
        match self.data.song(&id)? {
            Some(known) => Ok(Some(known.song)),
            None => self.read(&path, &id),
        }
    }

    fn read(&self, path: &Path, id: &str) -> kalulu_data::Result<Option<Song>> {
        let tags = tags::read(path).unwrap_or_default();
        if (1..MIN_MS).contains(&tags.duration_ms) {
            return Ok(None);
        }
        let cover = tags::cover(path).and_then(|bytes| {
            let to = self.covers.join(format!("{id}.jpg"));
            fs::create_dir_all(&self.covers).ok()?;
            kalulu_player::cache::write_whole(&to, &bytes).ok()?;
            Some(format!("file://{}", to.display()))
        });
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let song = Song {
            id: id.into(),
            title: tags.title.unwrap_or(name),
            thumbnail: cover,
            artists: tags
                .artist
                .into_iter()
                .map(|name| ArtistRef { id: None, name })
                .collect(),
            album: tags.album.map(|name| AlbumRef { id: None, name }),
            duration: Some((tags.duration_ms / 1000) as u32).filter(|d| *d > 0),
            ..Default::default()
        };
        let audio = LocalAudio {
            path: path.into(),
            mime_type: String::new(),
            bitrate: 0,
            duration_ms: tags.duration_ms,
            loudness_db: None,
        };
        self.data.set_local(&song, &audio)?;
        Ok(Some(song))
    }
}

/// Prima gli ultimi arrivati.
fn in_order(mut found: Vec<(u64, Song)>) -> Vec<Song> {
    found.sort_by_key(|(age, _)| std::cmp::Reverse(*age));
    found.into_iter().map(|f| f.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un WAV muto di `seconds` secondi a 8000 istanti.
    fn wav(seconds: u32) -> Vec<u8> {
        let len = seconds * 8000;
        let mut out = b"RIFF".to_vec();
        out.extend((36 + len).to_le_bytes());
        out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        out.extend(8000u32.to_le_bytes());
        out.extend(8000u32.to_le_bytes());
        out.extend(b"\x01\0\x08\0data");
        out.extend(len.to_le_bytes());
        out.resize(out.len() + len as usize, 128);
        out
    }

    #[test]
    fn legge_la_cartella() {
        let dir = tempfile::tempdir().unwrap();
        let music = dir.path().join("musica");
        fs::create_dir_all(music.join("disco/.nascosta")).unwrap();
        fs::write(music.join("disco/Brano uno.WAV"), wav(30)).unwrap();
        fs::write(music.join("disco/.nascosta/no.wav"), wav(30)).unwrap();
        fs::write(music.join("corto.wav"), wav(3)).unwrap();
        fs::write(music.join("note.txt"), "x").unwrap();
        let data = Data::in_memory().unwrap();
        let files = LocalFiles::new(data.clone(), dir.path().join("copertine"));
        for _ in 0..2 {
            let found = files
                .scan(std::slice::from_ref(&music), |_, _| true)
                .unwrap();
            assert_eq!(
                found
                    .iter()
                    .map(|s| (s.title.as_str(), s.duration))
                    .collect::<Vec<_>>(),
                [("Brano uno", Some(30))]
            );
            assert!(crate::find(&data, &found[0]).is_some());
        }
        fs::remove_file(music.join("disco/Brano uno.WAV")).unwrap();
        assert!(files.scan(&[music], |_, _| true).unwrap().is_empty());
        assert!(data.local_songs(Default::default()).unwrap().is_empty());
    }

    #[test]
    fn gruppi() {
        let song = |title: &str, artists: &[&str], album: &str| Song {
            title: title.into(),
            artists: artists
                .iter()
                .map(|n| ArtistRef {
                    id: None,
                    name: (*n).into(),
                })
                .collect(),
            album: Some(AlbumRef {
                id: None,
                name: album.into(),
            }),
            ..Default::default()
        };
        let songs = [
            song("a", &["Zeta", "Alfa"], "Disco"),
            song("b", &["zeta"], "disco "),
            song("c", &["Alfa"], "Disco"),
        ];
        let names = |view| {
            group(&songs, view)
                .into_iter()
                .map(|g| (g.name, g.songs.len()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(View::Artists),
            [("Alfa".into(), 2), ("Zeta".into(), 2)]
        );
        assert_eq!(
            names(View::Albums),
            [("Disco".into(), 2), ("Disco".into(), 1)]
        );
    }
}
