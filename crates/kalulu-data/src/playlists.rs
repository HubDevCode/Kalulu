//! Le playlist di chi ascolta, sue o collegate a YouTube.

use crate::{Area, Data, Result, SONG, now_ms, put_song, song_from};
use kalulu_youtube::pages::Song;
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::collections::HashSet;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    /// La stessa playlist su YouTube.
    pub remote_id: Option<String>,
    pub source: Option<String>,
    pub description: Option<String>,
    pub cover: Option<String>,
    pub editable: bool,
    pub auto_sync: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub song_count: u32,
    /// Fino a quattro copertine per comporre quella della playlist.
    pub previews: Vec<String>,
}

/// Un posto nella playlist: lo stesso brano può esserci due volte.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistEntry {
    pub entry: i64,
    pub song: Song,
}

pub(crate) fn new_id() -> String {
    // Lo stesso inizio che usa Meld per le playlist locali.
    format!(
        "LP{}",
        kalulu_youtube::nonce().chars().take(8).collect::<String>()
    )
}

const PLAYLIST: &str = "p.id, p.name, p.remote_id, p.source, p.description, p.cover, p.editable, p.auto_sync, p.created_at,
    p.updated_at, (SELECT COUNT(*) FROM playlist_song WHERE playlist_id = p.id)";

fn playlist_from(row: &Row) -> Result<Playlist> {
    Ok(Playlist {
        id: row.get(0)?,
        name: row.get(1)?,
        remote_id: row.get(2)?,
        source: row.get(3)?,
        description: row.get(4)?,
        cover: row.get(5)?,
        editable: row.get(6)?,
        auto_sync: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
        song_count: row.get(10)?,
        previews: Vec::new(),
    })
}

fn previews(c: &Connection, id: &str) -> Result<Vec<String>> {
    let mut query = c.prepare_cached(
        "SELECT json_extract(song.data, '$.thumbnail') AS cover FROM playlist_song s JOIN song ON song.id = s.song_id
         WHERE s.playlist_id = ? AND cover IS NOT NULL GROUP BY cover ORDER BY MIN(s.position) LIMIT 4",
    )?;
    query.query_map([id], |r| r.get(0))?.collect()
}

fn append(t: &Connection, id: &str, songs: &[Song]) -> Result<Vec<i64>> {
    let next = "SELECT COALESCE(MAX(position) + 1, 0) FROM playlist_song WHERE playlist_id = ?";
    let first: i64 = t.query_row(next, [id], |r| r.get(0))?;
    let mut entries = Vec::new();
    for (i, song) in songs.iter().enumerate() {
        put_song(t, song)?;
        t.prepare_cached("INSERT INTO playlist_song(playlist_id, song_id, position, set_video_id) VALUES (?, ?, ?, ?)")?
            .execute(params![id, song.id, first + i as i64, song.set_video_id])?;
        entries.push(t.last_insert_rowid());
    }
    Ok(entries)
}

fn touch(t: &Connection, id: &str) -> Result<()> {
    t.execute(
        "UPDATE playlist SET updated_at = ? WHERE id = ?",
        params![now_ms(), id],
    )
    .map(drop)
}

/// Rimette le posizioni in fila, nell'ordine dato.
fn renumber(t: &Connection, entries: &[i64]) -> Result<()> {
    let mut update = t.prepare_cached("UPDATE playlist_song SET position = ? WHERE id = ?")?;
    entries
        .iter()
        .enumerate()
        .try_for_each(|(i, id)| update.execute(params![i, id]).map(drop))
}

fn order(t: &Connection, id: &str) -> Result<Vec<i64>> {
    let mut query = t.prepare_cached(
        "SELECT id FROM playlist_song WHERE playlist_id = ? ORDER BY position, id",
    )?;
    query.query_map([id], |r| r.get(0))?.collect()
}

impl Data {
    pub fn create_playlist(&self, name: &str, songs: &[Song]) -> Result<String> {
        let playlist = Playlist {
            name: name.into(),
            editable: true,
            ..Default::default()
        };
        self.put_playlist(&playlist, Some(songs))
    }

    /// Salva una playlist così com'è. Senza codice ne crea una nuova; `songs` sostituisce i brani.
    pub fn put_playlist(&self, playlist: &Playlist, songs: Option<&[Song]>) -> Result<String> {
        self.write(Area::Playlists, |t| {
            let p = playlist;
            let known = match (&p.remote_id, p.id.is_empty()) {
                (Some(remote), true) => {
                    t.query_row("SELECT id FROM playlist WHERE remote_id = ?", [remote], |r| r.get(0)).optional()?
                }
                _ => None,
            };
            let id = known.unwrap_or_else(|| if p.id.is_empty() { new_id() } else { p.id.clone() });
            let now = now_ms();
            let date = |at: i64| if at > 0 { at } else { now };
            t.execute(
                "INSERT INTO playlist VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(id) DO UPDATE SET name = ?2, remote_id = ?3, source = ?4, description = ?5, cover = ?6,
                    editable = ?7, auto_sync = ?8, updated_at = ?10",
                params![
                    id, p.name, p.remote_id, p.source, p.description, p.cover, p.editable, p.auto_sync,
                    date(p.created_at), date(p.updated_at)
                ],
            )?;
            if let Some(songs) = songs {
                t.execute("DELETE FROM playlist_song WHERE playlist_id = ?", [&id])?;
                append(t, &id, songs)?;
            }
            Ok(id)
        })
    }

    pub fn delete_playlist(&self, id: &str) -> Result<()> {
        self.write(Area::Playlists, |t| {
            t.execute("DELETE FROM playlist WHERE id = ?", [id])
                .map(drop)
        })
    }

    pub fn playlist(&self, id: &str) -> Result<Option<Playlist>> {
        self.read(|c| {
            let sql =
                format!("SELECT {PLAYLIST} FROM playlist p WHERE p.id = ?1 OR p.remote_id = ?1");
            let Some(mut p) = c
                .prepare_cached(&sql)?
                .query_row([id], playlist_from)
                .optional()?
            else {
                return Ok(None);
            };
            p.previews = previews(c, &p.id)?;
            Ok(Some(p))
        })
    }

    pub fn playlists(&self, by_name: bool) -> Result<Vec<Playlist>> {
        let order = if by_name {
            "p.name COLLATE NOCASE"
        } else {
            "p.updated_at DESC"
        };
        self.read(|c| {
            let mut query = c.prepare(&format!(
                "SELECT {PLAYLIST} FROM playlist p ORDER BY {order}"
            ))?;
            let mut all = query
                .query_map([], playlist_from)?
                .collect::<Result<Vec<_>>>()?;
            for p in &mut all {
                p.previews = previews(c, &p.id)?;
            }
            Ok(all)
        })
    }

    pub fn playlist_songs(&self, id: &str) -> Result<Vec<PlaylistEntry>> {
        self.read(|c| {
            let sql = format!(
                "SELECT {SONG}, s.id, s.set_video_id FROM playlist_song s JOIN song ON song.id = s.song_id
                 WHERE s.playlist_id = ? ORDER BY s.position, s.id"
            );
            let entry = |r: &Row| {
                let song = Song { set_video_id: r.get(6)?, ..song_from(r)? };
                Ok(PlaylistEntry { entry: r.get(5)?, song })
            };
            c.prepare_cached(&sql)?.query_map([id], entry)?.collect()
        })
    }

    /// Aggiunge brani in fondo; dà i posti nuovi, per poter annullare.
    pub fn add_to_playlist(
        &self,
        id: &str,
        songs: &[Song],
        no_duplicates: bool,
    ) -> Result<Vec<i64>> {
        self.write(Area::Playlists, |t| {
            let mut seen: HashSet<String> = HashSet::new();
            if no_duplicates {
                let mut query =
                    t.prepare("SELECT song_id FROM playlist_song WHERE playlist_id = ?")?;
                seen = query
                    .query_map([id], |r| r.get(0))?
                    .collect::<Result<_>>()?;
            }
            let new: Vec<Song> = songs
                .iter()
                .filter(|s| !no_duplicates || seen.insert(s.id.clone()))
                .cloned()
                .collect();
            let entries = append(t, id, &new)?;
            touch(t, id)?;
            Ok(entries)
        })
    }

    pub fn remove_from_playlist(&self, id: &str, entries: &[i64]) -> Result<()> {
        self.write(Area::Playlists, |t| {
            for entry in entries {
                t.execute(
                    "DELETE FROM playlist_song WHERE id = ? AND playlist_id = ?",
                    params![entry, id],
                )?;
            }
            renumber(t, &order(t, id)?)?;
            touch(t, id)
        })
    }

    pub fn move_in_playlist(&self, id: &str, from: usize, to: usize) -> Result<()> {
        self.write(Area::Playlists, |t| {
            let mut all = order(t, id)?;
            if from >= all.len() || to >= all.len() {
                return Ok(());
            }
            let entry = all.remove(from);
            all.insert(to, entry);
            renumber(t, &all)?;
            touch(t, id)
        })
    }

    /// Rende la playlist uguale a quella di YouTube senza cambiare i posti che restano.
    /// Quelli in `keep` non sono ancora arrivati là e vanno in fondo.
    pub fn follow_remote_playlist(&self, id: &str, remote: &[Song], keep: &[i64]) -> Result<()> {
        let local = self.playlist_songs(id)?;
        self.write(Area::Playlists, |t| {
            let mut free: Vec<&PlaylistEntry> =
                local.iter().filter(|e| !keep.contains(&e.entry)).collect();
            let mut placed = vec![None; remote.len()];
            // Prima i posti sicuri, poi i brani che un posto non ce l'avevano ancora.
            for exact in [true, false] {
                for (song, slot) in remote.iter().zip(&mut placed).filter(|(_, s)| s.is_none()) {
                    let same = |e: &&PlaylistEntry| {
                        let (ours, theirs) = (&e.song.set_video_id, &song.set_video_id);
                        e.song.id == song.id
                            && if exact { ours.is_some() && ours == theirs } else { ours.is_none() || theirs.is_none() }
                    };
                    if let Some(i) = free.iter().position(same) {
                        *slot = Some(free.remove(i).entry);
                    }
                }
            }
            for entry in free {
                t.execute("DELETE FROM playlist_song WHERE id = ?", [entry.entry])?;
            }
            let mut all = Vec::new();
            for (song, slot) in remote.iter().zip(placed) {
                all.push(match slot {
                    Some(entry) => {
                        put_song(t, song)?;
                        t.prepare_cached("UPDATE playlist_song SET set_video_id = COALESCE(?, set_video_id) WHERE id = ?")?
                            .execute(params![song.set_video_id, entry])?;
                        entry
                    }
                    None => append(t, id, std::slice::from_ref(song))?[0],
                });
            }
            all.extend(local.iter().map(|e| e.entry).filter(|e| keep.contains(e)));
            renumber(t, &all)
        })
    }

    /// Rimette un brano al posto che aveva.
    pub fn insert_in_playlist(&self, id: &str, at: usize, song: &Song) -> Result<i64> {
        self.write(Area::Playlists, |t| {
            let mut all = order(t, id)?;
            let new = append(t, id, std::slice::from_ref(song))?[0];
            all.insert(at.min(all.len()), new);
            renumber(t, &all)?;
            touch(t, id)?;
            Ok(new)
        })
    }

    /// Ricorda il posto che YouTube ha dato a ogni brano.
    pub fn set_playlist_places(&self, places: &[(i64, String)]) -> Result<()> {
        self.write(Area::Playlists, |t| {
            for (entry, place) in places {
                t.execute(
                    "UPDATE playlist_song SET set_video_id = ? WHERE id = ?",
                    params![place, entry],
                )?;
            }
            Ok(())
        })
    }

    /// Le playlist in cui c'è già questo brano.
    pub fn playlists_with(&self, song_id: &str) -> Result<HashSet<String>> {
        self.read(|c| {
            let mut query = c.prepare_cached(
                "SELECT DISTINCT playlist_id FROM playlist_song WHERE song_id = ?",
            )?;
            query.query_map([song_id], |r| r.get(0))?.collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::song;

    fn ids(data: &Data, id: &str) -> String {
        data.playlist_songs(id)
            .unwrap()
            .iter()
            .map(|e| e.song.id.as_str())
            .collect()
    }

    #[test]
    fn crea_sposta_e_toglie() {
        let data = Data::in_memory().unwrap();
        let songs = ["a", "b", "c", "a"].map(|id| song(id, "Mina"));
        let id = data.create_playlist("Estate", &songs).unwrap();
        assert!(id.starts_with("LP"));
        data.move_in_playlist(&id, 3, 1).unwrap();
        assert_eq!(ids(&data, &id), "aabc");
        let second = data.playlist_songs(&id).unwrap()[1].entry;
        data.remove_from_playlist(&id, &[second]).unwrap();
        assert_eq!(ids(&data, &id), "abc");
        assert_eq!(
            data.add_to_playlist(&id, &[song("a", "Mina"), song("d", "Mina")], true)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(ids(&data, &id), "abcd");
        assert_eq!(data.playlist(&id).unwrap().unwrap().song_count, 4);
        assert!(data.playlists_with("d").unwrap().contains(&id));
        data.delete_playlist(&id).unwrap();
        assert!(
            data.playlists(true).unwrap().is_empty()
                && data.playlists_with("d").unwrap().is_empty()
        );
    }

    #[test]
    fn segue_quella_di_youtube_tenendo_i_posti() {
        let data = Data::in_memory().unwrap();
        let at = |id: &str, place: &str| Song {
            set_video_id: Some(place.into()),
            ..song(id, "Mina")
        };
        let first = [
            at("a", "1"),
            at("b", "2"),
            song("c", "Mina"),
            song("z", "Mina"),
        ];
        let id = data.create_playlist("Estate", &first).unwrap();
        let before = data.playlist_songs(&id).unwrap();
        let remote = [at("c", "3"), at("a", "1"), at("a", "4")];
        data.follow_remote_playlist(&id, &remote, &[before[3].entry])
            .unwrap();
        let after = data.playlist_songs(&id).unwrap();
        assert_eq!(ids(&data, &id), "caaz");
        assert_eq!(after[0].entry, before[2].entry);
        assert_eq!(after[0].song.set_video_id.as_deref(), Some("3"));
        assert_eq!(
            (after[1].entry, after[3].entry),
            (before[0].entry, before[3].entry)
        );
        data.insert_in_playlist(&id, 1, &song("n", "Mina")).unwrap();
        assert_eq!(ids(&data, &id), "cnaaz");
    }

    #[test]
    fn una_playlist_di_youtube_non_si_duplica() {
        let data = Data::in_memory().unwrap();
        let remote = Playlist {
            name: "Hit".into(),
            remote_id: Some("PL1".into()),
            ..Default::default()
        };
        let mut one = song("a", "Mina");
        one.set_video_id = Some("posto".into());
        one.thumbnail = Some("https://x/a".into());
        let id = data.put_playlist(&remote, Some(&[one])).unwrap();
        assert_eq!(
            data.put_playlist(
                &Playlist {
                    name: "Hit 2".into(),
                    ..remote
                },
                None
            )
            .unwrap(),
            id
        );
        let found = data.playlist("PL1").unwrap().unwrap();
        assert_eq!(
            (found.name.as_str(), found.song_count, found.previews.len()),
            ("Hit 2", 1, 1)
        );
        assert_eq!(
            data.playlist_songs(&id).unwrap()[0]
                .song
                .set_video_id
                .as_deref(),
            Some("posto")
        );
    }
}
