//! Brani, album, artisti e podcast tenuti da chi ascolta.

use crate::{Area, Data, Result, SONG, now_ms, put_song, song_from};
use kalulu_youtube::pages::{Album, Artist, Podcast, Song};
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Un brano con quello che ci ha aggiunto chi ascolta.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredSong {
    pub song: Song,
    pub liked_at: Option<i64>,
    pub library_at: Option<i64>,
    pub downloaded_at: Option<i64>,
    pub is_local: bool,
    pub play_ms: i64,
    pub lyrics_offset_ms: i64,
    pub romanize: bool,
}

const STORED: &str = "song.liked_at, song.library_at, song.downloaded_at, song.is_local, song.play_ms, song.lyrics_offset, song.romanize";

fn stored_from(row: &Row) -> Result<StoredSong> {
    Ok(StoredSong {
        song: song_from(row)?,
        liked_at: row.get(5)?,
        library_at: row.get(6)?,
        downloaded_at: row.get(7)?,
        is_local: row.get(8)?,
        play_ms: row.get(9)?,
        lyrics_offset_ms: row.get(10)?,
        romanize: row.get(11)?,
    })
}

/// Il file di un brano scaricato o locale.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalAudio {
    pub path: PathBuf,
    pub mime_type: String,
    pub bitrate: u32,
    pub duration_ms: u64,
    pub loudness_db: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Sort {
    #[default]
    Added,
    Name,
    Artist,
    PlayTime,
}

impl Sort {
    fn sql(self, date: &str) -> String {
        match self {
            Sort::Added => format!("{date} DESC, song.rowid DESC"),
            Sort::Name => "COALESCE(song.custom_title, song.title) COLLATE NOCASE".into(),
            Sort::Artist => "COALESCE(song.custom_artist, song.artist) COLLATE NOCASE, song.title COLLATE NOCASE".into(),
            Sort::PlayTime => "song.play_ms DESC, song.title COLLATE NOCASE".into(),
        }
    }
}

/// Un album, artista o podcast che si può salvare.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SavedItem {
    Album(Album),
    Artist(Artist),
    Podcast(Podcast),
}

impl SavedItem {
    fn parts(&self) -> (&'static str, &str, &str) {
        match self {
            SavedItem::Album(a) => ("album", &a.id, &a.title),
            SavedItem::Artist(a) => ("artist", &a.id, &a.title),
            SavedItem::Podcast(p) => ("podcast", &p.id, &p.title),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub item: SavedItem,
    pub at: i64,
}

fn like_pattern(text: &str) -> String {
    let mut out = String::from("%");
    for c in text.trim().chars() {
        if "%_!".contains(c) {
            out.push('!');
        }
        out.push(c);
    }
    out + "%"
}

impl Data {
    pub fn save_songs(&self, songs: &[Song]) -> Result<()> {
        self.write(Area::Songs, |t| {
            songs.iter().try_for_each(|s| put_song(t, s))
        })
    }

    pub fn song(&self, id: &str) -> Result<Option<StoredSong>> {
        self.read(|c| {
            let sql = format!("SELECT {SONG}, {STORED} FROM song WHERE id = ?");
            c.prepare_cached(&sql)?
                .query_row([id], stored_from)
                .optional()
        })
    }

    fn songs_where(&self, filter: &str, order: &str) -> Result<Vec<StoredSong>> {
        self.read(|c| {
            let sql = format!("SELECT {SONG}, {STORED} FROM song WHERE {filter} ORDER BY {order}");
            c.prepare(&sql)?.query_map([], stored_from)?.collect()
        })
    }

    pub fn liked_songs(&self, sort: Sort) -> Result<Vec<StoredSong>> {
        self.songs_where("song.liked_at IS NOT NULL", &sort.sql("song.liked_at"))
    }

    pub fn library_songs(&self, sort: Sort) -> Result<Vec<StoredSong>> {
        self.songs_where("song.library_at IS NOT NULL", &sort.sql("song.library_at"))
    }

    pub fn downloaded_songs(&self, sort: Sort) -> Result<Vec<StoredSong>> {
        self.songs_where(
            "song.downloaded_at IS NOT NULL",
            &sort.sql("song.downloaded_at"),
        )
    }

    /// Gli episodi lasciati a metà, dagli ultimi arrivati.
    pub fn episodes_in_progress(&self) -> Result<Vec<Song>> {
        let found = self.songs_where("song.resume_ms > 0 AND song.played = 0", "song.rowid DESC")?;
        Ok(found.into_iter().map(|s| s.song).collect())
    }

    pub fn local_songs(&self, sort: Sort) -> Result<Vec<StoredSong>> {
        self.songs_where("song.is_local = 1", &sort.sql("song.library_at"))
    }

    pub fn is_liked(&self, id: &str) -> Result<bool> {
        self.read(|c| {
            c.prepare_cached("SELECT 1 FROM song WHERE id = ? AND liked_at IS NOT NULL")?
                .exists([id])
        })
    }

    /// Un brano che piace entra anche in libreria, come in Meld.
    pub fn set_liked(&self, song: &Song, liked: bool) -> Result<()> {
        self.set_liked_at(song, liked.then(now_ms))
    }

    pub fn set_liked_at(&self, song: &Song, at: Option<i64>) -> Result<()> {
        self.write(Area::Songs, |t| {
            put_song(t, song)?;
            t.execute(
                "UPDATE song SET liked_at = ?2, library_at = COALESCE(library_at, ?2) WHERE id = ?1",
                params![song.id, at],
            )?;
            Ok(())
        })
    }

    pub fn set_in_library(&self, song: &Song, inside: bool) -> Result<()> {
        self.write(Area::Songs, |t| {
            put_song(t, song)?;
            t.execute(
                "UPDATE song SET library_at = ?2 WHERE id = ?1",
                params![song.id, inside.then(now_ms)],
            )?;
            Ok(())
        })
    }

    /// Titolo e artista scelti a mano; `None` rimette quelli veri.
    pub fn set_custom_names(
        &self,
        id: &str,
        title: Option<&str>,
        artist: Option<&str>,
    ) -> Result<()> {
        self.write(Area::Songs, |t| {
            t.execute(
                "UPDATE song SET custom_title = ?2, custom_artist = ?3 WHERE id = ?1",
                params![id, title, artist],
            )?;
            Ok(())
        })
    }

    pub fn set_lyrics_options(&self, id: &str, offset_ms: i64, romanize: bool) -> Result<()> {
        self.write(Area::Songs, |t| {
            t.execute(
                "UPDATE song SET lyrics_offset = ?2, romanize = ?3 WHERE id = ?1",
                params![id, offset_ms, romanize],
            )?;
            Ok(())
        })
    }

    /// A che punto è un episodio.
    pub fn set_progress(&self, id: &str, position_ms: Option<u64>, played: bool) -> Result<()> {
        self.write(Area::Songs, |t| {
            t.execute(
                "UPDATE song SET resume_ms = ?2, played = ?3 WHERE id = ?1",
                params![id, position_ms, played],
            )?;
            Ok(())
        })
    }

    pub fn set_downloaded(&self, song: &Song, audio: &LocalAudio) -> Result<()> {
        self.set_file(song, audio, false)
    }

    pub fn set_local(&self, song: &Song, audio: &LocalAudio) -> Result<()> {
        self.set_file(song, audio, true)
    }

    fn set_file(&self, song: &Song, audio: &LocalAudio, local: bool) -> Result<()> {
        self.write(Area::Songs, |t| {
            put_song(t, song)?;
            let column = if local { "library_at" } else { "downloaded_at" };
            t.execute(
                &format!("UPDATE song SET path = ?2, media = ?3, is_local = ?4, {column} = COALESCE({column}, ?5) WHERE id = ?1"),
                params![song.id, audio.path.to_string_lossy(), serde_json::to_string(audio).unwrap_or_default(), local, now_ms()],
            )?;
            Ok(())
        })
    }

    /// Il file del brano, se c'è ancora sul disco.
    pub fn local_audio(&self, id: &str) -> Result<Option<LocalAudio>> {
        let media: Option<String> = self.read(|c| {
            let mut query =
                c.prepare_cached("SELECT media FROM song WHERE id = ? AND media IS NOT NULL")?;
            query.query_row([id], |r| r.get(0)).optional()
        })?;
        Ok(media
            .and_then(|m| serde_json::from_str::<LocalAudio>(&m).ok())
            .filter(|a| a.path.is_file()))
    }

    /// Dimentica il file; quello sul disco lo toglie chi chiama.
    pub fn forget_file(&self, id: &str) -> Result<()> {
        self.write(Area::Songs, |t| {
            t.execute(
                "UPDATE song SET path = NULL, media = NULL, downloaded_at = NULL WHERE id = ?",
                [id],
            )?;
            t.execute("DELETE FROM song WHERE id = ? AND is_local = 1", [id])?;
            Ok(())
        })
    }

    /// Cerca nella libreria per titolo, artista o album.
    pub fn search_library(&self, text: &str) -> Result<Vec<StoredSong>> {
        self.read(|c| {
            let sql = format!(
                "SELECT {SONG}, {STORED} FROM song
                 WHERE (library_at IS NOT NULL OR liked_at IS NOT NULL OR downloaded_at IS NOT NULL)
                   AND (title LIKE ?1 ESCAPE '!' OR custom_title LIKE ?1 ESCAPE '!' OR artist LIKE ?1 ESCAPE '!'
                        OR custom_artist LIKE ?1 ESCAPE '!' OR album LIKE ?1 ESCAPE '!')
                 ORDER BY COALESCE(custom_title, title) COLLATE NOCASE"
            );
            c.prepare_cached(&sql)?.query_map([like_pattern(text)], stored_from)?.collect()
        })
    }

    pub fn songs_of_artist(&self, artist_id: &str) -> Result<Vec<StoredSong>> {
        self.read(|c| {
            let sql = format!(
                "SELECT {SONG}, {STORED} FROM song JOIN song_artist a ON a.song_id = song.id
                 WHERE a.artist_id = ? AND song.library_at IS NOT NULL ORDER BY song.title COLLATE NOCASE"
            );
            c.prepare_cached(&sql)?.query_map([artist_id], stored_from)?.collect()
        })
    }

    pub fn save(&self, item: &SavedItem) -> Result<()> {
        self.save_at(item, now_ms())
    }

    pub fn save_at(&self, item: &SavedItem, at: i64) -> Result<()> {
        let (kind, id, title) = item.parts();
        let data = serde_json::to_string(item).unwrap_or_default();
        self.write(Area::Saved, |t| {
            t.execute(
                "INSERT INTO saved VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO UPDATE SET title = ?3, data = ?4",
                params![kind, id, title, data, at],
            )?;
            Ok(())
        })
    }

    pub fn unsave(&self, item: &SavedItem) -> Result<()> {
        let (kind, id, _) = item.parts();
        self.write(Area::Saved, |t| {
            t.execute("DELETE FROM saved WHERE kind = ? AND id = ?", [kind, id])
                .map(drop)
        })
    }

    pub fn is_saved(&self, item: &SavedItem) -> Result<bool> {
        let (kind, id, _) = item.parts();
        self.read(|c| {
            c.prepare_cached("SELECT 1 FROM saved WHERE kind = ? AND id = ?")?
                .exists([kind, id])
        })
    }

    fn saved(&self, kind: &str, by_name: bool) -> Result<Vec<Saved>> {
        let order = if by_name {
            "title COLLATE NOCASE"
        } else {
            "saved_at DESC"
        };
        self.read(|c| {
            let mut query = c.prepare(&format!(
                "SELECT data, saved_at FROM saved WHERE kind = ? ORDER BY {order}"
            ))?;
            let rows = query.query_map([kind], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))?;
            let rows = rows.collect::<Result<Vec<_>>>()?;
            Ok(rows
                .into_iter()
                .filter_map(|(d, at)| {
                    Some(Saved {
                        item: serde_json::from_str(&d).ok()?,
                        at,
                    })
                })
                .collect())
        })
    }

    pub fn saved_albums(&self, by_name: bool) -> Result<Vec<Saved>> {
        self.saved("album", by_name)
    }

    pub fn saved_artists(&self, by_name: bool) -> Result<Vec<Saved>> {
        self.saved("artist", by_name)
    }

    pub fn saved_podcasts(&self, by_name: bool) -> Result<Vec<Saved>> {
        self.saved("podcast", by_name)
    }

    /// I brani di un album salvato, per aprirlo anche senza rete.
    pub fn set_album_songs(&self, album_id: &str, songs: &[Song]) -> Result<()> {
        self.write(Area::Saved, |t| {
            t.execute("DELETE FROM album_song WHERE album_id = ?", [album_id])?;
            for (i, song) in songs.iter().enumerate() {
                put_song(t, song)?;
                t.execute(
                    "INSERT OR IGNORE INTO album_song VALUES (?, ?, ?)",
                    params![album_id, song.id, i],
                )?;
            }
            Ok(())
        })
    }

    pub fn album_songs(&self, album_id: &str) -> Result<Vec<Song>> {
        self.read(|c| {
            let sql = format!("SELECT {SONG} FROM song JOIN album_song a ON a.song_id = song.id WHERE a.album_id = ? ORDER BY a.position");
            c.prepare_cached(&sql)?.query_map([album_id], song_from)?.collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::song;

    fn ids(songs: &[StoredSong]) -> String {
        songs.iter().map(|s| s.song.id.as_str()).collect()
    }

    #[test]
    fn mi_piace_e_libreria() {
        let data = Data::in_memory().unwrap();
        let changes = data.subscribe();
        data.set_liked_at(&song("a", "Zucchero"), Some(10)).unwrap();
        data.set_liked_at(&song("b", "Mina"), Some(20)).unwrap();
        assert_eq!(changes.try_iter().count(), 2);
        assert_eq!(ids(&data.liked_songs(Sort::Added).unwrap()), "ba");
        assert_eq!(ids(&data.liked_songs(Sort::Name).unwrap()), "ab");
        assert_eq!(ids(&data.library_songs(Sort::Artist).unwrap()), "ba");
        data.set_liked(&song("a", "Zucchero"), false).unwrap();
        assert!(!data.is_liked("a").unwrap() && data.is_liked("b").unwrap());
        assert_eq!(
            data.library_songs(Sort::Added).unwrap().len(),
            2,
            "resta in libreria"
        );
    }

    #[test]
    fn ricerca_e_nomi_scelti() {
        let data = Data::in_memory().unwrap();
        data.set_in_library(&song("a", "Mina"), true).unwrap();
        data.set_in_library(&song("100%", "Mina"), true).unwrap();
        data.set_custom_names("a", Some("Il mio nome"), Some("Io"))
            .unwrap();
        assert_eq!(ids(&data.search_library("mio").unwrap()), "a");
        assert_eq!(ids(&data.search_library("%").unwrap()), "100%");
        let found = &data.search_library("io ").unwrap()[0].song;
        assert_eq!(
            (found.title.as_str(), found.artists[0].name.as_str()),
            ("Il mio nome", "Io")
        );
        assert_eq!(data.songs_of_artist("UCMina").unwrap().len(), 2);
    }

    #[test]
    fn file_scaricati() {
        let dir = tempfile::tempdir().unwrap();
        let audio = LocalAudio {
            path: dir.path().join("a.webm"),
            duration_ms: 5,
            ..Default::default()
        };
        std::fs::write(&audio.path, "x").unwrap();
        let data = Data::in_memory().unwrap();
        data.set_downloaded(&song("a", "Mina"), &audio).unwrap();
        assert_eq!(data.local_audio("a").unwrap(), Some(audio.clone()));
        std::fs::remove_file(&audio.path).unwrap();
        assert_eq!(data.local_audio("a").unwrap(), None);
        data.forget_file("a").unwrap();
        assert!(
            data.downloaded_songs(Sort::Added).unwrap().is_empty()
                && data.song("a").unwrap().is_some()
        );
        data.set_local(&song("file", "Mina"), &audio).unwrap();
        data.forget_file("file").unwrap();
        assert!(data.song("file").unwrap().is_none());
    }

    #[test]
    fn album_salvati() {
        let data = Data::in_memory().unwrap();
        let album = SavedItem::Album(Album {
            id: "MPREb1".into(),
            title: "Disco".into(),
            ..Default::default()
        });
        data.save(&album).unwrap();
        data.set_album_songs("MPREb1", &[song("b", "Mina"), song("a", "Mina")])
            .unwrap();
        assert!(data.is_saved(&album).unwrap());
        assert_eq!(data.saved_albums(true).unwrap()[0].item, album);
        assert_eq!(
            data.album_songs("MPREb1")
                .unwrap()
                .iter()
                .map(|s| s.id.as_str())
                .collect::<String>(),
            "ba"
        );
        data.unsave(&album).unwrap();
        assert!(!data.is_saved(&album).unwrap());
    }
}
