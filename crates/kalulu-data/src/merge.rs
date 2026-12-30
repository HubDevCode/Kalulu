//! Unisce una copia di Kalulu ai dati di adesso. Chi c'è resta com'è, dalla copia arriva solo ciò che manca:
//! per questo unire due volte la stessa copia la seconda volta non cambia niente.

use crate::backup::Restored;
use crate::library::LocalAudio;
use crate::{Result, put_song};
use kalulu_youtube::pages::Song;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;

const LYRICS: &str = "testi";
const MATCHES: &str = "abbinamenti";
const DISLIKES: &str = "non-mi-piace";
const ALIASES: &str = "artist_alias";
const ORIGINS: &str = "origine playlist";
/// Quando si è ascoltata l'ultima volta ogni lista di Spotify: vale la data più recente.
const HEARD_LISTS: &str = "spotify-liste-ascoltate";

/// Gli archivi con chiave di chi ascolta, con ciò che è costato trovare. Gli altri restano fuori: sono del
/// dispositivo (coda, scarichi, file letti, stanza, codici), degli account (voti e ascolti da mandare) o si rifanno da soli.
const SPACES: [&str; 18] = [
    LYRICS,
    "traduzioni",
    MATCHES,
    "abbinamenti-cina",
    "brani scelti",
    "brani importati",
    ORIGINS,
    DISLIKES,
    "artisti-bloccati",
    "nascosti-home",
    "brani-ai",
    ALIASES,
    "ordine della libreria",
    "tempo e tono",
    "mix",
    "remix",
    "album_year",
    HEARD_LISTS,
];

/// Legge una riga alla volta: la copia può essere grande.
fn each(
    c: &Connection,
    sql: &str,
    args: impl rusqlite::Params,
    mut act: impl FnMut(&Row) -> Result<()>,
) -> Result<()> {
    let mut query = c.prepare_cached(sql)?;
    let mut rows = query.query(args)?;
    while let Some(row) = rows.next()? {
        act(row)?;
    }
    Ok(())
}

fn texts(c: &Connection, sql: &str, args: impl rusqlite::Params) -> Result<Vec<String>> {
    c.prepare_cached(sql)?
        .query_map(args, |r| r.get(0))?
        .collect()
}

/// Un'immagine che sta in un file di un altro dispositivo qui non si vede.
fn visible(image: Option<String>) -> Option<String> {
    image.filter(|image| {
        let path = image.strip_prefix("file://").unwrap_or(image);
        let drive = path.as_bytes().get(1) == Some(&b':');
        !(path.starts_with('/') || path.starts_with('\\') || drive) || Path::new(path).is_file()
    })
}

/// Il brano di adesso, coi dati che gli mancano presi dalla copia.
fn filled(mut song: Song, copy: Song) -> Song {
    if song.title.is_empty() {
        song.title = copy.title;
    }
    if song.artists.is_empty() {
        song.artists = copy.artists;
    }
    song.album = song.album.or(copy.album);
    song.thumbnail = song.thumbnail.or(copy.thumbnail);
    song.duration = song.duration.or(copy.duration);
    song.kind = song.kind.or(copy.kind);
    song.upload_id = song.upload_id.or(copy.upload_id);
    song.podcast_id = song.podcast_id.or(copy.podcast_id);
    song.date = song.date.or(copy.date);
    song.description = song.description.or(copy.description);
    song
}

#[derive(Default)]
struct Songs {
    /// Quelli a cui il resto si può riferire.
    known: HashSet<String>,
    /// Quelli che prima non c'erano per niente.
    fresh: HashSet<String>,
    /// Quelli che chi ascolta trova in più, nella libreria o in una playlist.
    gained: HashSet<String>,
    likes: Vec<(i64, Song)>,
}

fn songs(source: &Connection, t: &Transaction) -> Result<Songs> {
    let mut all = Songs::default();
    let blocked = "SELECT key FROM store WHERE space = ?";
    let blocked: HashSet<String> = texts(t, blocked, [DISLIKES])?.into_iter().collect();
    let sql = "SELECT id, data, liked_at, library_at, downloaded_at, media, is_local, custom_title, custom_artist,
                   lyrics_offset, romanize, resume_ms, played FROM song ORDER BY rowid";
    each(source, sql, [], |r| {
        let id: String = r.get(0)?;
        let Ok(mut copy) = serde_json::from_str::<Song>(&r.get::<_, String>(1)?) else {
            return Ok(());
        };
        copy.id = id.clone();
        copy.thumbnail = visible(copy.thumbnail);
        let mut liked_at: Option<i64> = r.get(2)?;
        let library_at: Option<i64> = r.get(3)?;
        let media: Option<String> = r.get(5)?;
        let is_local: bool = r.get(6)?;
        // I file di un altro dispositivo qui non ci sono.
        let media = media.filter(|m| {
            serde_json::from_str::<LocalAudio>(m).is_ok_and(|audio| audio.path.is_file())
        });
        let before = t
            .prepare_cached("SELECT data, liked_at, library_at FROM song WHERE id = ?")?
            .query_row([&id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<i64>>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                ))
            })
            .optional()?;
        if before.is_none() && media.is_none() && (is_local || id.starts_with("local_")) {
            return Ok(());
        }
        match before.as_ref().map(|b| serde_json::from_str::<Song>(&b.0)) {
            Some(Ok(now)) => {
                let song = filled(now.clone(), copy.clone());
                if song != now {
                    put_song(t, &song)?;
                }
            }
            _ => put_song(t, &copy)?,
        }
        if blocked.contains(&id) {
            // Qui si è detto che non piace: vale più di quello che dice la copia.
            liked_at = None;
        }
        // La data è quella di adesso, se c'è: l'ordine che si vede non cambia, e le date finte che arrivano
        // da un'altra app non prendono il posto di quelle vere.
        t.prepare_cached(
            "UPDATE song SET liked_at = COALESCE(liked_at, ?2), library_at = COALESCE(library_at, ?3),
                custom_title = COALESCE(custom_title, ?4), custom_artist = COALESCE(custom_artist, ?5),
                lyrics_offset = CASE WHEN lyrics_offset = 0 THEN ?6 ELSE lyrics_offset END, romanize = MIN(romanize, ?7),
                resume_ms = CASE WHEN resume_ms IS NULL AND played = 0 THEN ?8 ELSE resume_ms END,
                played = CASE WHEN resume_ms IS NULL AND played = 0 THEN ?9 ELSE played END
             WHERE id = ?1",
        )?
        .execute(params![
            id,
            liked_at,
            library_at,
            r.get::<_, Option<String>>(7)?,
            r.get::<_, Option<String>>(8)?,
            r.get::<_, i64>(9)?,
            r.get::<_, i64>(10)?,
            r.get::<_, Option<i64>>(11)?,
            r.get::<_, bool>(12)?,
        ])?;
        if let Some(media) = media {
            let path = serde_json::from_str::<LocalAudio>(&media)
                .map(|a| a.path.to_string_lossy().into_owned())
                .unwrap_or_default();
            t.prepare_cached(
                "UPDATE song SET path = ?2, media = ?3, is_local = ?4, downloaded_at = COALESCE(downloaded_at, ?5)
                 WHERE id = ?1 AND media IS NULL",
            )?
            .execute(params![id, path, media, is_local, r.get::<_, Option<i64>>(4)?])?;
        }
        let (liked, kept) = before.as_ref().map_or((None, None), |b| (b.1, b.2));
        if let (None, Some(at)) = (liked, liked_at) {
            all.likes.push((at, copy));
        }
        if liked.or(kept).is_none() && liked_at.or(library_at).is_some() {
            all.gained.insert(id.clone());
        }
        if before.is_none() {
            all.fresh.insert(id.clone());
        }
        all.known.insert(id);
        Ok(())
    })?;
    all.likes.sort_by_key(|(at, _)| *at);
    Ok(all)
}

/// Album e brani simili: di quelli che qui hanno già il loro elenco non si tocca niente.
fn lists(source: &Connection, t: &Transaction, songs: &Songs) -> Result<()> {
    let have = texts(t, "SELECT DISTINCT album_id FROM album_song", [])?;
    let have: HashSet<String> = have.into_iter().collect();
    let sql = "SELECT album_id, song_id, position FROM album_song";
    each(source, sql, [], |r| {
        let (album, song): (String, String) = (r.get(0)?, r.get(1)?);
        if !have.contains(&album) && songs.known.contains(&song) {
            t.prepare_cached("INSERT OR IGNORE INTO album_song VALUES (?, ?, ?)")?
                .execute(params![album, song, r.get::<_, i64>(2)?])?;
        }
        Ok(())
    })?;
    let have = texts(t, "SELECT DISTINCT song_id FROM related", [])?;
    let have: HashSet<String> = have.into_iter().collect();
    each(source, "SELECT song_id, related_id FROM related", [], |r| {
        let (song, related): (String, String) = (r.get(0)?, r.get(1)?);
        if !have.contains(&song) && songs.known.contains(&related) {
            t.prepare_cached("INSERT OR IGNORE INTO related VALUES (?, ?)")?
                .execute([song, related])?;
        }
        Ok(())
    })
}

const MEMBERS: &str = "SELECT song_id FROM playlist_song WHERE playlist_id = ? ORDER BY position, id";

/// Mette le playlist che mancano e completa quelle che ci sono. Dà quante sono nuove e, per ogni playlist
/// della copia, quale le corrisponde qui.
fn playlists(
    source: &Connection,
    t: &Transaction,
    songs: &mut Songs,
) -> Result<(usize, HashMap<String, String>)> {
    let mut here = Vec::new();
    each(t, "SELECT id, name, remote_id FROM playlist", [], |r| {
        here.push((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<String>>(2)?,
        ));
        Ok(())
    })?;
    let mut places: HashMap<String, String> = HashMap::new();
    each(source, "SELECT id, remote_id FROM playlist", [], |r| {
        let (id, remote): (String, Option<String>) = (r.get(0)?, r.get(1)?);
        let same = here.iter().find(|h| h.0 == id);
        let same = same.or_else(|| here.iter().find(|h| remote.is_some() && h.2 == remote));
        if let Some(same) = same {
            places.insert(id, same.0.clone());
        }
        Ok(())
    })?;
    // Quelle che ricevono brani cambiano: per nome si confrontano solo le altre, così la volta dopo il confronto è uguale.
    let mut twins: HashMap<&str, Vec<(&str, Vec<String>)>> = HashMap::new();
    let taken: HashSet<&String> = places.values().collect();
    for (id, name, _) in here.iter().filter(|h| !taken.contains(&h.0)) {
        let mut all = texts(t, MEMBERS, [id])?;
        all.sort_unstable();
        twins.entry(name.trim()).or_default().push((id, all));
    }

    let mut count = 0;
    let mut mirrored = Vec::new();
    let sql = "SELECT id, name, remote_id, source, description, cover, editable, auto_sync, created_at, updated_at
               FROM playlist ORDER BY rowid";
    each(source, sql, [], |r| {
        let (id, name): (String, String) = (r.get(0)?, r.get(1)?);
        let description: Option<String> = r.get(4)?;
        let cover = visible(r.get(5)?);
        let updated: i64 = r.get(9)?;
        let mut entries: Vec<(String, Option<String>)> = Vec::new();
        let sql = "SELECT song_id, set_video_id FROM playlist_song WHERE playlist_id = ? ORDER BY position, id";
        each(source, sql, [&id], |r| {
            let song: String = r.get(0)?;
            if songs.known.contains(&song) {
                entries.push((song, r.get(1)?));
            }
            Ok(())
        })?;
        let target = if let Some(target) = places.get(&id) {
            t.execute(
                "UPDATE playlist SET description = COALESCE(description, ?2), cover = COALESCE(cover, ?3) WHERE id = ?1",
                params![target, description, cover],
            )?;
            let editable = "SELECT editable FROM playlist WHERE id = ?";
            if !t.query_row(editable, [target], |r| r.get::<_, bool>(0))? {
                // È di un altro: i suoi brani li decide lui.
                return Ok(());
            }
            let mut seen: HashSet<String> = texts(t, MEMBERS, [target])?.into_iter().collect();
            entries.retain(|e| seen.insert(e.0.clone()));
            let remote: Option<String> = r.get(2)?;
            if !here.iter().any(|h| h.0 == *target && h.2 == remote) {
                // Il posto vale solo nella stessa playlist di YouTube.
                entries.iter_mut().for_each(|e| e.1 = None);
            }
            target.clone()
        } else {
            let mut all: Vec<&String> = entries.iter().map(|e| &e.0).collect();
            all.sort_unstable();
            let twin = twins.get(name.trim()).into_iter().flatten();
            let mut twin = twin.filter(|(_, songs)| songs.iter().eq(all.iter().copied()));
            if let Some((twin, _)) = twin.next() {
                mirrored.push((id, (*twin).to_owned()));
                return Ok(());
            }
            t.execute(
                "INSERT INTO playlist VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    id,
                    name,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    description,
                    cover,
                    r.get::<_, bool>(6)?,
                    r.get::<_, bool>(7)?,
                    r.get::<_, i64>(8)?,
                    updated
                ],
            )?;
            count += 1;
            id.clone()
        };
        if entries.is_empty() {
            return Ok(());
        }
        let next = "SELECT COALESCE(MAX(position) + 1, 0) FROM playlist_song WHERE playlist_id = ?";
        let next: i64 = t.query_row(next, [&target], |r| r.get(0))?;
        for (i, (song, place)) in entries.into_iter().enumerate() {
            t.prepare_cached("INSERT INTO playlist_song(playlist_id, song_id, position, set_video_id) VALUES (?, ?, ?, ?)")?
                .execute(params![target, song, next + i as i64, place])?;
            if songs.fresh.contains(&song) {
                songs.gained.insert(song);
            }
        }
        t.execute(
            "UPDATE playlist SET updated_at = MAX(updated_at, ?2) WHERE id = ?1",
            params![target, updated],
        )?;
        Ok(())
    })?;
    places.extend(mirrored);
    Ok((count, places))
}

/// Il tempo d'ascolto di un brano oltre a quello dei suoi ascolti: c'è quando viene da un'altra app.
const EXTRA: &str = "SELECT id, play_ms - COALESCE((SELECT SUM(heard_ms) FROM event WHERE song_id = song.id), 0) FROM song";

fn plays(
    source: &Connection,
    t: &Transaction,
    songs: &Songs,
    places: &HashMap<String, String>,
) -> Result<()> {
    let mut extra: Vec<(String, i64)> = Vec::new();
    each(source, &format!("{EXTRA} WHERE play_ms > 0 OR EXISTS (SELECT 1 FROM event WHERE song_id = song.id)"), [], |r| {
        let (id, theirs): (String, i64) = (r.get(0)?, r.get(1)?);
        if songs.known.contains(&id) {
            let ours: i64 = t
                .prepare_cached(&format!("{EXTRA} WHERE id = ?"))?
                .query_row([&id], |r| r.get(1))?;
            extra.push((id, theirs.max(ours).max(0)));
        }
        Ok(())
    })?;
    let sql = "SELECT song_id, at, heard_ms, source, remote_token, playlist_id FROM event ORDER BY at, id";
    each(source, sql, [], |r| {
        let song: String = r.get(0)?;
        if !songs.known.contains(&song) {
            return Ok(());
        }
        let playlist: Option<String> = r.get(5)?;
        let playlist = playlist.map(|id| places.get(&id).cloned().unwrap_or(id));
        // Un ascolto già arrivato da YouTube ha lo stesso codice, che è uno solo.
        t.prepare_cached(
            "INSERT OR IGNORE INTO event(song_id, at, heard_ms, source, remote_token, playlist_id)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6 WHERE NOT EXISTS (SELECT 1 FROM event WHERE song_id = ?1 AND at = ?2)",
        )?
        .execute(params![
            song,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, Option<String>>(4)?,
            playlist
        ])?;
        Ok(())
    })?;
    for (id, extra) in extra {
        t.prepare_cached(
            "UPDATE song SET play_ms = MAX(play_ms, ?2 + (SELECT COALESCE(SUM(heard_ms), 0) FROM event WHERE song_id = ?1))
             WHERE id = ?1",
        )?
        .execute(params![id, extra])?;
    }
    Ok(())
}

/// Cose salvate, ricerche, scorciatoie, riconoscimenti ed esclusioni dalle statistiche.
fn small(source: &Connection, t: &Transaction, places: &HashMap<String, String>) -> Result<()> {
    each(source, "SELECT kind, id, title, data, saved_at FROM saved", [], |r| {
        t.prepare_cached("INSERT OR IGNORE INTO saved VALUES (?, ?, ?, ?, ?)")?
            .execute(params![
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?
            ])
            .map(drop)
    })?;
    each(source, "SELECT query, at FROM search_history ORDER BY rowid", [], |r| {
        t.prepare_cached(
            "INSERT INTO search_history VALUES (?1, ?2) ON CONFLICT(query) DO UPDATE SET at = MAX(at, ?2)",
        )?
        .execute(params![r.get::<_, String>(0)?, r.get::<_, i64>(1)?])
        .map(drop)
    })?;
    each(source, "SELECT kind, value FROM stat_exclusion", [], |r| {
        t.prepare_cached("INSERT OR IGNORE INTO stat_exclusion VALUES (?, ?)")?
            .execute([r.get::<_, String>(0)?, r.get::<_, String>(1)?])
            .map(drop)
    })?;
    each(source, "SELECT id, data FROM speed_dial ORDER BY position, rowid", [], |r| {
        let id: String = r.get(0)?;
        if places.get(&id).is_some_and(|here| *here != id) {
            // Qui quella playlist ha un altro codice: la scorciatoia non porterebbe da nessuna parte.
            return Ok(());
        }
        t.prepare_cached(
            "INSERT OR IGNORE INTO speed_dial VALUES (?, ?, (SELECT COALESCE(MAX(position) + 1, 0) FROM speed_dial))",
        )?
        .execute([id, r.get(1)?])
        .map(drop)
    })?;
    each(source, "SELECT data, at FROM recognition ORDER BY id", [], |r| {
        t.prepare_cached(
            "INSERT INTO recognition(data, at) SELECT ?1, ?2 WHERE NOT EXISTS (SELECT 1 FROM recognition WHERE at = ?2 AND data = ?1)",
        )?
        .execute(params![r.get::<_, String>(0)?, r.get::<_, i64>(1)?])
        .map(drop)
    })
}

/// Fatto a mano: vale più di quello che si è trovato da soli.
fn by_hand(space: &str, value: &Value) -> bool {
    match space {
        LYRICS => !value["own"].is_null() || value["chosen"] == true,
        MATCHES => value["manual"] == true,
        _ => false,
    }
}

/// I brani già arrivati dall'altro servizio si sommano, sennò aggiornando la playlist tornerebbero.
fn seen_together(ours: &str, theirs: &str) -> Option<String> {
    let mut ours: Value = serde_json::from_str(ours).ok()?;
    let theirs: Value = serde_json::from_str(theirs).ok()?;
    if ours["from"] != theirs["from"] {
        return None;
    }
    let seen = ours.get_mut("seen")?.as_array_mut()?;
    let had: HashSet<String> = seen.iter().map(Value::to_string).collect();
    let more = theirs["seen"].as_array()?.iter();
    let more: Vec<Value> = more.filter(|s| !had.contains(&s.to_string())).cloned().collect();
    if more.is_empty() {
        return None;
    }
    seen.extend(more);
    Some(ours.to_string())
}

fn stores(source: &Connection, t: &Transaction, places: &HashMap<String, String>) -> Result<()> {
    // Un nome che qui si è scelto non deve diventarne un altro per colpa della copia.
    let shown = texts(t, "SELECT value FROM store WHERE space = ?", [ALIASES])?;
    let shown: HashSet<String> = shown
        .iter()
        .filter_map(|v| Some(format!("name:{}", serde_json::from_str::<String>(v).ok()?)))
        .collect();
    let mut put = t.prepare("INSERT OR REPLACE INTO store VALUES (?, ?, ?, ?)")?;
    for space in SPACES {
        each(source, "SELECT key, value, at FROM store WHERE space = ?", [space], |r| {
            let (mut key, mut value): (String, String) = (r.get(0)?, r.get(1)?);
            let at: i64 = r.get(2)?;
            if space == ORIGINS {
                key = places.get(&key).cloned().unwrap_or(key);
            }
            let ours: Option<String> = t
                .prepare_cached("SELECT value FROM store WHERE space = ? AND key = ?")?
                .query_row([space, &key], |r| r.get(0))
                .optional()?;
            let read = |text: &str| serde_json::from_str::<Value>(text).unwrap_or_default();
            let wanted = match (space, &ours) {
                (ORIGINS, Some(ours)) => match seen_together(ours, &value) {
                    Some(both) => {
                        value = both;
                        true
                    }
                    None => false,
                },
                (LYRICS | MATCHES, Some(ours)) => {
                    by_hand(space, &read(&value)) && !by_hand(space, &read(ours))
                }
                (HEARD_LISTS, Some(ours)) => read(&value).as_i64() > read(ours).as_i64(),
                (_, Some(_)) => false,
                // Una ricerca che non aveva trovato niente non serve.
                (LYRICS, None) => {
                    let value = read(&value);
                    by_hand(space, &value) || !value["found"].is_null()
                }
                (ALIASES, None) => !shown.contains(&key),
                (DISLIKES, None) => !t
                    .prepare_cached("SELECT 1 FROM song WHERE id = ? AND liked_at IS NOT NULL")?
                    .exists([&key])?,
                (_, None) => true,
            };
            if wanted {
                put.execute(params![space, key, value, at])?;
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// `source` è già stata portata alla versione di adesso.
pub fn merge(source: &Connection, t: &Transaction) -> Result<Restored> {
    let mut songs = songs(source, t)?;
    lists(source, t, &songs)?;
    let (playlists, places) = playlists(source, t, &mut songs)?;
    plays(source, t, &songs, &places)?;
    small(source, t, &places)?;
    stores(source, t, &places)?;
    Ok(Restored {
        songs: songs.gained.len(),
        playlists,
        likes: songs.likes.into_iter().map(|(_, song)| song).collect(),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::song;
    use crate::{BackupError, Data, Playlist, SavedItem, Sort, Way};
    use kalulu_youtube::pages::Artist;
    use serde_json::json;
    use std::path::PathBuf;

    /// Un dispositivo con la sua cartella delle copie.
    struct Device {
        dir: tempfile::TempDir,
        data: Data,
    }

    impl Device {
        fn new() -> Self {
            Self { dir: tempfile::tempdir().unwrap(), data: Data::in_memory().unwrap() }
        }

        fn copies(&self) -> PathBuf {
            self.dir.path().join("copie")
        }

        fn backup(&self) -> PathBuf {
            let path = self.dir.path().join("copia.zip");
            self.data.backup(&path, "{\"x\":1}").unwrap();
            path
        }

        fn take(&self, path: &Path, way: Way) -> Restored {
            self.data.restore_safely(path, way, &self.copies(), "{}").unwrap()
        }

        /// Tutto quello che c'è, riga per riga.
        fn content(&self) -> Vec<String> {
            let c = self.data.0.connection.lock().unwrap();
            let tables = texts(&c, "SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name", []).unwrap();
            let mut all = Vec::new();
            for table in tables {
                let mut query = c.prepare(&format!("SELECT * FROM {table}")).unwrap();
                let width = query.column_count();
                let rows = query.query_map([], |r| {
                    let cells: Result<Vec<_>> = (0..width).map(|i| Ok(format!("{:?}", r.get_ref(i)?))).collect();
                    Ok(format!("{table}: {}", cells?.join("|")))
                });
                all.extend(rows.unwrap().map(Result::unwrap));
            }
            all
        }

        fn list(&self, id: &str) -> String {
            self.data.playlist_songs(id).unwrap().iter().map(|e| e.song.id.as_str()).collect()
        }
    }

    fn list(id: &str, name: &str, remote: Option<&str>) -> Playlist {
        Playlist { id: id.into(), name: name.into(), remote_id: remote.map(Into::into), editable: true, created_at: 1, updated_at: 5, ..Default::default() }
    }

    fn tunes(ids: &str) -> Vec<Song> {
        ids.chars().map(|c| song(&c.to_string(), "Mina")).collect()
    }

    fn liked(data: &Data) -> Vec<(String, i64)> {
        let all = data.liked_songs(Sort::Added).unwrap();
        all.into_iter().map(|s| (s.song.id, s.liked_at.unwrap())).collect()
    }

    #[test]
    fn unisce_i_brani_e_la_seconda_volta_non_cambia_niente() {
        let (here, there) = (Device::new(), Device::new());
        let poor = Song { id: "a".into(), title: "Mio".into(), ..Default::default() };
        here.data.set_liked_at(&poor, Some(100)).unwrap();
        here.data.set_in_library(&song("m", "Mina"), true).unwrap();
        here.data.put(DISLIKES, "n", &song("n", "Mina")).unwrap();
        here.data.set_custom_names("m", Some("Scelto qui"), None).unwrap();
        there.data.set_liked_at(&song("a", "Mina"), Some(50)).unwrap();
        there.data.set_liked_at(&song("b", "Lucio"), Some(70)).unwrap();
        there.data.set_liked_at(&song("c", "Lucio"), Some(60)).unwrap();
        there.data.set_liked_at(&song("n", "Mina"), Some(60)).unwrap();
        there.data.set_in_library(&song("m", "Mina"), true).unwrap();
        there.data.set_custom_names("m", Some("Scelto là"), Some("Io")).unwrap();
        there.data.set_lyrics_options("m", 250, false).unwrap();
        there.data.set_progress("b", Some(9), false).unwrap();
        there.data.save_songs(&tunes("z")).unwrap();
        there.data.set_related("z", &tunes("a")).unwrap();
        there.data.set_album_songs("MPREb1", &tunes("ba")).unwrap();

        let copy = there.backup();
        let done = here.take(&copy, Way::Merge);
        // "n" qui non piace, "z" era solo di passaggio.
        assert_eq!((done.songs, done.playlists, done.settings, done.from_meld), (3, 0, None, false));
        assert_eq!(done.likes.iter().map(|s| s.id.as_str()).collect::<String>(), "cb");
        assert_eq!(liked(&here.data), [("a".into(), 100), ("b".into(), 70), ("c".into(), 60)]);
        let a = here.data.song("a").unwrap().unwrap().song;
        assert_eq!((a.title.as_str(), a.artists[0].name.as_str(), a.duration), ("Mio", "Mina", Some(200)));
        let m = here.data.song("m").unwrap().unwrap();
        assert_eq!((m.song.title.as_str(), m.song.artists[0].name.as_str()), ("Scelto qui", "Io"));
        assert_eq!((m.lyrics_offset_ms, m.romanize), (250, false));
        assert_eq!(here.data.episodes_in_progress().unwrap()[0].id, "b");
        assert!(here.data.has_related("z").unwrap());
        assert_eq!(here.data.album_songs("MPREb1").unwrap().len(), 2);

        let before = here.content();
        let again = here.take(&copy, Way::Merge);
        assert_eq!(again, Restored::default());
        assert_eq!(here.content(), before);
        // Anche la propria copia non cambia niente.
        here.take(&here.backup(), Way::Merge);
        assert_eq!(here.content(), before);
    }

    #[test]
    fn le_playlist_si_completano_senza_doppioni() {
        let (here, there) = (Device::new(), Device::new());
        let (h, t) = (&here.data, &there.data);
        h.put_playlist(&list("LPuna", "Estate", None), Some(&tunes("cab"))).unwrap();
        h.put_playlist(&list("LPmia", "Viaggio", None), Some(&tunes("xy"))).unwrap();
        h.put_playlist(&list("LPyt", "Da YouTube", Some("PL1")), Some(&tunes("a"))).unwrap();
        h.put_playlist(&Playlist { editable: false, ..list("LPsua", "Di un altro", Some("PL2")) }, Some(&tunes("a"))).unwrap();
        t.put_playlist(&list("LPuna", "Estate 2", None), Some(&tunes("adbde"))).unwrap();
        t.put_playlist(&list("LPaltra", "Viaggio", None), Some(&tunes("yx"))).unwrap();
        t.put_playlist(&list("LPnuova", "Viaggio", None), Some(&tunes("yxx"))).unwrap();
        t.put_playlist(&list("LPlink", "Altro nome", Some("PL1")), Some(&tunes("af"))).unwrap();
        t.put_playlist(&list("LPsua", "Di un altro", Some("PL2")), Some(&tunes("ag"))).unwrap();
        // Lo stesso nome e gli stessi brani di una che sta per riceverne altri.
        t.put_playlist(&list("LPgemella", "Estate", None), Some(&tunes("cab"))).unwrap();
        t.put(ORIGINS, "LPaltra", &json!({ "from": "x", "seen": [1, 2] })).unwrap();
        h.put(ORIGINS, "LPuna", &json!({ "from": "y", "seen": [1] })).unwrap();
        t.put(ORIGINS, "LPuna", &json!({ "from": "y", "seen": [1, 7] })).unwrap();
        t.record_play(&song("a", "Mina"), 10, 5, Some("LPaltra")).unwrap();

        let copy = there.backup();
        let done = here.take(&copy, Way::Merge);
        assert_eq!(here.list("LPuna"), "cabde");
        assert_eq!(h.playlist("LPuna").unwrap().unwrap().name, "Estate");
        assert_eq!(here.list("LPmia"), "xy");
        assert_eq!(here.list("LPnuova"), "yxx");
        assert_eq!(here.list("LPyt"), "af");
        assert_eq!(here.list("LPsua"), "a");
        assert_eq!(here.list("LPgemella"), "cab");
        assert!(h.playlist("LPaltra").unwrap().is_none() && h.playlist("LPlink").unwrap().is_none());
        // Nuovi: "d" ed "e" nella prima, "f" in quella di YouTube.
        assert_eq!((done.songs, done.playlists), (3, 2));
        assert_eq!(h.get::<Value>(ORIGINS, "LPmia").unwrap().unwrap()["seen"], json!([1, 2]));
        assert_eq!(h.get::<Value>(ORIGINS, "LPuna").unwrap().unwrap()["seen"], json!([1, 7]));
        assert_eq!(h.read(|c| texts(c, "SELECT playlist_id FROM event", [])).unwrap(), ["LPmia"]);

        let before = here.content();
        assert_eq!(here.take(&copy, Way::Merge), Restored::default());
        assert_eq!(here.content(), before);
    }

    #[test]
    fn gli_ascolti_si_contano_una_volta() {
        let (here, there) = (Device::new(), Device::new());
        let a = song("a", "Mina");
        for device in [&here, &there] {
            device.data.record_play(&a, 1000, 30, None).unwrap();
            device.data.record_remote_play(&a, 1500, "YT", "codice").unwrap();
        }
        here.data.record_play(&a, 9000, 40, None).unwrap();
        there.data.record_play(&a, 2000, 50, None).unwrap();
        there.data.record_play(&song("b", "Mina"), 2000, 7, None).unwrap();
        // Ascoltato altrove, prima che ci fosse la cronologia.
        there.data.write(crate::Area::Songs, |t| t.execute("UPDATE song SET play_ms = play_ms + 500 WHERE id = 'a'", [])).unwrap();

        let copy = there.backup();
        for _ in 0..2 {
            here.take(&copy, Way::Merge);
            let values = here.data.play_values().unwrap();
            assert_eq!((values["a"].plays, values["a"].heard_ms, values["b"].plays), (4, 120, 1));
            assert_eq!(here.data.song("a").unwrap().unwrap().play_ms, 620);
            assert_eq!(here.data.song("b").unwrap().unwrap().play_ms, 7);
            assert_eq!(here.data.history("", 10, 0).unwrap()[0].at, 9000);
        }
    }

    #[test]
    fn il_resto_si_unisce_e_le_scelte_di_adesso_restano() {
        let (here, there) = (Device::new(), Device::new());
        let artist = |id: &str, title: &str| SavedItem::Artist(Artist { id: id.into(), title: title.into(), ..Default::default() });
        let (h, t) = (&here.data, &there.data);
        h.save_at(&artist("UC1", "Mina"), 9).unwrap();
        t.save_at(&artist("UC1", "MINA"), 3).unwrap();
        t.save_at(&artist("UC2", "Lucio"), 3).unwrap();
        h.remember_search("mina").unwrap();
        t.remember_search("lucio").unwrap();
        h.pin("a", &"qui").unwrap();
        t.pin("b", &"là").unwrap();
        t.pin("a", &"là").unwrap();
        t.remember_recognition(&"trovato").unwrap();
        t.exclude_from_stats("artist", "UC2", true).unwrap();
        // Testi: scritto a mano là, trovato da solo qui; e il contrario.
        h.put(LYRICS, "a", &json!({ "found": "x", "chosen": false, "own": null })).unwrap();
        t.put(LYRICS, "a", &json!({ "found": null, "chosen": false, "own": "mio" })).unwrap();
        h.put(LYRICS, "b", &json!({ "found": null, "chosen": false, "own": "mio" })).unwrap();
        t.put(LYRICS, "b", &json!({ "found": "x", "chosen": true, "own": null })).unwrap();
        t.put(LYRICS, "c", &json!({ "found": null, "chosen": false, "own": null, "missed": [] })).unwrap();
        h.put(MATCHES, "1", &json!({ "song": "x", "manual": false })).unwrap();
        t.put(MATCHES, "1", &json!({ "song": "y", "manual": true })).unwrap();
        h.put(ALIASES, "name:Uno", &"Due").unwrap();
        t.put(ALIASES, "name:Due", &"Tre").unwrap();
        t.put(ALIASES, "name:Altro", &"Quattro").unwrap();
        h.put(HEARD_LISTS, "x", &5).unwrap();
        t.put(HEARD_LISTS, "x", &9).unwrap();
        h.set_liked(&song("p", "Mina"), true).unwrap();
        t.put(DISLIKES, "p", &song("p", "Mina")).unwrap();
        t.put(DISLIKES, "q", &song("q", "Mina")).unwrap();
        // Cose del dispositivo.
        for space in ["scarichi", "liste scaricate", "insieme", "scrobble", "voti in attesa", "cina-dispositivo", "file", "backup"] {
            t.put(space, "k", &1).unwrap();
        }

        let copy = there.backup();
        here.take(&copy, Way::Merge);
        let saved: Vec<_> = h.saved_artists(false).unwrap().into_iter().map(|s| (s.item, s.at)).collect();
        assert_eq!(saved, [(artist("UC1", "Mina"), 9), (artist("UC2", "Lucio"), 3)]);
        assert_eq!(h.searches("", 9).unwrap().len(), 2);
        assert_eq!(h.speed_dial::<String>().unwrap(), ["qui", "là"]);
        assert_eq!(h.recognitions::<String>().unwrap().len(), 1);
        let get = |space: &str, key: &str| h.get::<Value>(space, key).unwrap();
        assert_eq!(get(LYRICS, "a").unwrap()["own"], "mio");
        assert_eq!(get(LYRICS, "b").unwrap()["own"], "mio");
        assert!(get(LYRICS, "c").is_none());
        assert_eq!(get(MATCHES, "1").unwrap()["song"], "y");
        assert_eq!(get(HEARD_LISTS, "x").unwrap(), 9);
        let aliases = h.aliases().unwrap();
        assert_eq!((aliases.resolve(None, "Uno"), aliases.resolve(None, "Altro")), ("Due".into(), "Quattro".into()));
        assert!(get(DISLIKES, "p").is_none() && get(DISLIKES, "q").is_some());
        for space in ["scarichi", "liste scaricate", "insieme", "scrobble", "voti in attesa", "cina-dispositivo", "file", "backup"] {
            assert!(get(space, "k").is_none(), "{space}");
        }
        let before = here.content();
        here.take(&copy, Way::Merge);
        assert_eq!(here.content(), before);
    }

    #[test]
    fn i_file_che_qui_non_ci_sono_restano_fuori() {
        let (here, there) = (Device::new(), Device::new());
        let audio = |name: &str| LocalAudio { path: there.dir.path().join(name), ..Default::default() };
        for name in ["c'è", "via", "locale", "locale via"] {
            std::fs::write(audio(name).path, "x").unwrap();
        }
        there.data.set_downloaded(&song("a", "Mina"), &audio("c'è")).unwrap();
        there.data.set_downloaded(&song("b", "Mina"), &audio("via")).unwrap();
        there.data.set_local(&song("local_1", "Mina"), &audio("locale")).unwrap();
        there.data.set_local(&song("local_2", "Mina"), &audio("locale via")).unwrap();
        there.data.create_playlist("Mista", &[song("local_2", "Mina"), song("b", "Mina")]).unwrap();
        there.data.record_play(&song("local_2", "Mina"), 5, 5, None).unwrap();
        std::fs::remove_file(audio("via").path).unwrap();
        std::fs::remove_file(audio("locale via").path).unwrap();
        let copy = there.backup();
        here.take(&copy, Way::Merge);
        let ids = |all: Vec<crate::StoredSong>| all.into_iter().map(|s| s.song.id).collect::<Vec<_>>();
        assert_eq!(ids(here.data.downloaded_songs(Sort::Added).unwrap()), ["a"]);
        assert_eq!(ids(here.data.local_songs(Sort::Added).unwrap()), ["local_1"]);
        assert!(here.data.song("b").unwrap().is_some() && here.data.song("local_2").unwrap().is_none());
        assert_eq!(here.data.playlists(true).unwrap()[0].song_count, 1);
        assert!(here.data.history("", 9, 0).unwrap().is_empty());
        let before = here.content();
        here.take(&copy, Way::Merge);
        assert_eq!(here.content(), before);
        assert_eq!(visible(Some("/non/c'è.jpg".into())), None);
        assert_eq!(visible(Some("C:\\non\\c'è.jpg".into())), None);
        assert_eq!(visible(Some("https://x/y.jpg".into())).as_deref(), Some("https://x/y.jpg"));
    }

    #[test]
    fn prima_si_mette_tutto_al_sicuro() {
        let (here, there) = (Device::new(), Device::new());
        here.data.set_liked_at(&song("a", "Mina"), Some(1)).unwrap();
        there.data.set_liked_at(&song("b", "Mina"), Some(2)).unwrap();
        let copy = there.backup();
        let before = here.content();
        // Senza la copia di sicurezza non si tocca niente.
        let busy = here.dir.path().join("occupata");
        std::fs::write(&busy, "x").unwrap();
        for way in [Way::Merge, Way::Replace] {
            let why = here.data.restore_safely(&copy, way, &busy, "{}");
            assert!(matches!(why, Err(BackupError::Safety(_))));
            assert_eq!(here.content(), before);
        }
        // Un file che non va bene non lascia copie.
        assert!(here.data.restore_safely(&busy, Way::Merge, &here.copies(), "{}").is_err());
        assert!(!here.copies().exists());

        let done = here.take(&copy, Way::Replace);
        assert_eq!((done.songs, done.settings.as_deref()), (1, Some("{\"x\":1}")));
        assert_eq!(liked(&here.data), [("b".into(), 2)]);
        let safe = std::fs::read_dir(here.copies()).unwrap().next().unwrap().unwrap().path();
        // Si torna indietro, e la copia che si sta leggendo non sparisce mai.
        for _ in 0..5 {
            here.take(&safe, Way::Replace);
            assert_eq!(liked(&here.data), [("a".into(), 1)]);
        }
        assert!(safe.exists());
        assert!(std::fs::read_dir(here.copies()).unwrap().count() <= 4);
    }

    #[test]
    fn copie_vecchie_e_troppo_nuove() {
        use std::io::Write;
        let here = Device::new();
        here.data.set_liked_at(&song("a", "Mina"), Some(1)).unwrap();
        let zipped = |version: i64| {
            let db = here.dir.path().join(format!("{version}.db"));
            let c = Connection::open(&db).unwrap();
            c.pragma_update(None, "user_version", version).unwrap();
            drop(c);
            let path = here.dir.path().join(format!("{version}.zip"));
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            zip.start_file("kalulu.db", zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(&std::fs::read(&db).unwrap()).unwrap();
            zip.finish().unwrap();
            path
        };
        // Una di prima che ci fossero le tabelle, e senza impostazioni: passa dalle migrazioni e non porta niente.
        let old = zipped(0);
        assert!(crate::is_kalulu_backup(&old).unwrap());
        assert_eq!(here.take(&old, Way::Merge), Restored::default());
        assert_eq!(liked(&here.data).len(), 1);
        assert!(matches!(here.data.restore_safely(&zipped(99), Way::Merge, &here.copies(), "{}"), Err(BackupError::Unknown)));
        assert_eq!(liked(&here.data).len(), 1);
    }
}
