//! Tutto quello che Kalulu ricorda. Un solo file SQLite, usabile da più thread.

mod aliases;
mod auto;
mod backup;
mod foreign;
mod history;
mod library;
mod meld;
mod merge;
mod playlists;
mod stats;
mod store;

pub use aliases::Aliases;
pub use auto::{AutoBackup, Frequency, KEPT as COPIES_KEPT, SavedCopy, backup_name, copy_time, saved_copies};
pub use backup::{BackupError, Restored, Way, is_kalulu_backup};
pub use foreign::{ForeignApp, ForeignSummary};
pub use history::{HistoryEntry, PlayValues};
pub use library::{LocalAudio, Saved, SavedItem, Sort, StoredSong};
pub use playlists::{Playlist, PlaylistEntry};
pub use stats::{Diary, Heard, Listen, Period, Ranking, Session, SongStat, Stat, Stats, Week, shades, ticks};
pub use store::SettingsFile;

use kalulu_youtube::pages::Song;
pub use rusqlite::Error;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

pub type Result<T, E = rusqlite::Error> = std::result::Result<T, E>;

const VERSION: i64 = 1;

/// Che cosa è cambiato, per ridisegnare solo quello.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Area {
    Songs,
    Saved,
    Playlists,
    History,
    Search,
    SpeedDial,
}

/// Copiarlo costa poco: tutte le copie usano lo stesso file.
#[derive(Clone)]
pub struct Data(Arc<Inner>);

struct Inner {
    connection: Mutex<Connection>,
    listeners: Mutex<Vec<Sender<Area>>>,
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Il testo da confrontare in una ricerca: senza accenti né maiuscole.
pub fn search_key(text: &str) -> String {
    if text.is_ascii() {
        return text.to_lowercase();
    }
    let plain = text.nfd().filter(|c| !is_combining_mark(*c));
    let upper: String = plain.flat_map(char::to_uppercase).collect();
    upper.to_lowercase().nfc().collect()
}

/// Anno, mese e giorno a tanti giorni dal 1970, col calendario civile di Howard Hinnant.
pub fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// Il contrario di [`civil`].
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = i64::from((month + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// `2026-12-24`, in ora UTC.
pub fn date(ms: i64) -> String {
    let (year, month, day) = civil(ms.div_euclid(86_400_000));
    format!("{year:04}-{month:02}-{day:02}")
}

impl Data {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).ok();
        }
        Self::with(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::with(Connection::open_in_memory()?)
    }

    fn with(mut connection: Connection) -> Result<Self> {
        prepare(&mut connection)?;
        Ok(Self(Arc::new(Inner {
            connection: Mutex::new(connection),
            listeners: Mutex::default(),
        })))
    }

    pub fn subscribe(&self) -> Receiver<Area> {
        let (sender, receiver) = channel();
        self.0.listeners.lock().unwrap().push(sender);
        receiver
    }

    fn changed(&self, area: Area) {
        self.0
            .listeners
            .lock()
            .unwrap()
            .retain(|l| l.send(area).is_ok());
    }

    fn read<T>(&self, query: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        query(&self.0.connection.lock().unwrap())
    }

    /// Fa tutto o niente, e poi avvisa chi guarda.
    fn write<T>(&self, area: Area, change: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let mut connection = self.0.connection.lock().unwrap();
        let transaction = connection.transaction()?;
        let result = change(&transaction)?;
        transaction.commit()?;
        drop(connection);
        self.changed(area);
        Ok(result)
    }
}

fn prepare(connection: &mut Connection) -> Result<()> {
    connection.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;",
    )?;
    let version: i64 = connection.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > VERSION {
        // Un file di una versione più nuova non si tocca.
        return Err(rusqlite::Error::InvalidQuery);
    }
    if version == 0 {
        let transaction = connection.transaction()?;
        transaction.execute_batch(include_str!("schema.sql"))?;
        transaction.pragma_update(None, "user_version", VERSION)?;
        transaction.commit()?;
    }
    Ok(())
}

fn artist_names(song: &Song) -> String {
    song.artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Salva o aggiorna un brano, senza perdere quello che si sapeva già se i dati nuovi sono più poveri.
fn put_song(t: &Connection, song: &Song) -> Result<()> {
    let old: Option<String> = t
        .prepare_cached("SELECT data FROM song WHERE id = ?")?
        .query_row([&song.id], |r| r.get(0))
        .optional()?;
    let mut song = song.clone();
    if let Some(old) = old.and_then(|o| serde_json::from_str::<Song>(&o).ok()) {
        song.album = song.album.or(old.album);
        song.duration = song.duration.or(old.duration);
        song.thumbnail = song.thumbnail.or(old.thumbnail);
        song.kind = song.kind.or(old.kind);
        song.podcast_id = song.podcast_id.or(old.podcast_id);
        if song.artists.is_empty() {
            song.artists = old.artists;
        }
        if song.title.is_empty() {
            song.title = old.title;
        }
    }
    // Il posto in una playlist e i progressi non sono del brano.
    song.set_video_id = None;
    song.resume_ms = None;
    song.played = false;
    let data = serde_json::to_string(&song).unwrap_or_default();
    t.prepare_cached(
        "INSERT INTO song(id, data, title, artist, album) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(id) DO UPDATE SET data = ?2, title = ?3, artist = ?4, album = ?5",
    )?
    .execute(params![
        song.id,
        data,
        song.title,
        artist_names(&song),
        song.album.as_ref().map(|a| &a.name)
    ])?;
    t.prepare_cached("DELETE FROM song_artist WHERE song_id = ?")?
        .execute([&song.id])?;
    let mut insert = t.prepare_cached("INSERT OR IGNORE INTO song_artist VALUES (?, ?, ?, ?)")?;
    for (i, artist) in song.artists.iter().enumerate() {
        let id = artist
            .id
            .clone()
            .unwrap_or_else(|| format!("nome:{}", artist.name));
        insert.execute(params![song.id, id, artist.name, i])?;
    }
    Ok(())
}

/// Le colonne da chiedere per leggere un brano con [`song_from`].
const SONG: &str = "song.data, song.custom_title, song.custom_artist, song.resume_ms, song.played";

fn song_from(row: &Row) -> Result<Song> {
    let data: String = row.get(0)?;
    let mut song: Song = serde_json::from_str(&data).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, e.into())
    })?;
    if let Some(title) = row.get::<_, Option<String>>(1)? {
        song.title = title;
    }
    if let Some(artist) = row.get::<_, Option<String>>(2)? {
        song.artists = vec![kalulu_youtube::pages::ArtistRef {
            id: song.artists.first().and_then(|a| a.id.clone()),
            name: artist,
        }];
    }
    song.resume_ms = row.get(3)?;
    song.played = row.get(4)?;
    Ok(song)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use kalulu_youtube::pages::{AlbumRef, ArtistRef};

    pub fn song(id: &str, artist: &str) -> Song {
        Song {
            id: id.into(),
            title: format!("Titolo {id}"),
            artists: vec![ArtistRef {
                id: Some(format!("UC{artist}")),
                name: artist.into(),
            }],
            album: Some(AlbumRef {
                id: Some("MPREb1".into()),
                name: "Disco".into(),
            }),
            duration: Some(200),
            ..Default::default()
        }
    }

    #[test]
    fn calendario() {
        assert_eq!(date(1_709_210_096_789), "2024-02-29");
        for days in [-800_000, -1, 0, 59, 60, 20_000, 800_000] {
            let (y, m, d) = civil(days);
            assert_eq!(days_from_civil(y, m, d), days);
        }
        assert_eq!(days_from_civil(2026, 1, 1), 20_454);
    }

    #[test]
    fn i_dati_poveri_non_cancellano_quelli_buoni() {
        let data = Data::in_memory().unwrap();
        data.save_songs(&[song("a", "Mina")]).unwrap();
        data.save_songs(&[Song {
            id: "a".into(),
            title: "Nuovo".into(),
            ..Default::default()
        }])
        .unwrap();
        let song = data.song("a").unwrap().unwrap().song;
        assert_eq!(
            (
                song.title.as_str(),
                song.duration,
                song.artists[0].name.as_str()
            ),
            ("Nuovo", Some(200), "Mina")
        );
    }

    #[test]
    fn un_file_piu_nuovo_non_si_tocca() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x/kalulu.db");
        Data::open(&path).unwrap();
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", 99)
            .unwrap();
        assert!(Data::open(&path).is_err());
    }
}
