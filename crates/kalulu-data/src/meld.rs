//! Legge il database dentro una copia di Meld e ne aggiunge il contenuto al nostro.

use crate::backup::Restored;
use crate::{Result, put_song};
use kalulu_youtube::pages::{Album, AlbumRef, Artist, ArtistRef, Song};
use rusqlite::{Connection, Row, Transaction, params};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Legge una tabella, se c'è: le copie vecchie non le hanno tutte.
fn rows<T>(
    c: &Connection,
    table: &str,
    sql: &str,
    read: impl FnMut(&Row) -> Result<T>,
) -> Result<Vec<T>> {
    let known = c
        .prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?")?
        .exists([table])?;
    if !known {
        return Ok(Vec::new());
    }
    c.prepare(sql)?.query_map([], read)?.collect()
}

/// Un codice che Meld ha inventato (`LA…`) non serve fuori da lì.
fn real_artist(id: String) -> Option<String> {
    Some(id).filter(|id| !id.starts_with("LA") && !id.is_empty())
}

struct ImportedSong {
    song: Song,
    liked_at: Option<i64>,
    library_at: Option<i64>,
    play_ms: i64,
    custom_title: Option<String>,
    custom_artist: Option<String>,
    local: bool,
}

pub fn import(source: &Connection, settings: Option<&[u8]>, t: &Transaction) -> Result<Restored> {
    let mut artists: HashMap<String, Vec<ArtistRef>> = HashMap::new();
    let credits = "SELECT m.songId, a.id, a.name FROM song_artist_map m JOIN artist a ON a.id = m.artistId ORDER BY m.songId, m.position";
    for (song, id, name) in rows(source, "song_artist_map", credits, |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })? {
        artists.entry(song).or_default().push(ArtistRef {
            id: real_artist(id),
            name,
        });
    }

    // `SELECT *` e nomi delle colonne: da una versione all'altra ne mancano alcune.
    let songs = rows(source, "song", "SELECT * FROM song", |r| {
        let id: String = r.get("id")?;
        let album: Option<String> = r.get("albumName").unwrap_or(None);
        let duration: i64 = r.get("duration").unwrap_or(-1);
        let liked: bool = r.get("liked").unwrap_or(false);
        let date = |name| r.get::<_, Option<i64>>(name).unwrap_or(None);
        Ok(ImportedSong {
            song: Song {
                title: r.get("title")?,
                thumbnail: r.get("thumbnailUrl").unwrap_or(None),
                album: album.map(|name| AlbumRef {
                    id: r.get("albumId").unwrap_or(None),
                    name,
                }),
                duration: u32::try_from(duration).ok(),
                explicit: r.get("explicit").unwrap_or(false),
                id,
                ..Default::default()
            },
            liked_at: liked.then(|| date("likedDate").unwrap_or(1)),
            library_at: date("inLibrary"),
            play_ms: r.get("totalPlayTime").unwrap_or(0),
            custom_title: r.get("customTitle").unwrap_or(None),
            custom_artist: r.get("customArtist").unwrap_or(None),
            local: r.get("isLocal").unwrap_or(false),
        })
    })?;
    // I file locali di un altro computer qui non ci sono.
    let mut known = HashSet::new();
    let mut update = t.prepare(
        "UPDATE song SET liked_at = COALESCE(liked_at, ?2), library_at = COALESCE(library_at, ?3, ?2),
            play_ms = MAX(play_ms, ?4), custom_title = COALESCE(custom_title, ?5), custom_artist = COALESCE(custom_artist, ?6)
         WHERE id = ?1",
    )?;
    for mut row in songs.into_iter().filter(|r| !r.local) {
        row.song.artists = artists.remove(&row.song.id).unwrap_or_default();
        put_song(t, &row.song)?;
        let ImportedSong {
            song,
            liked_at,
            library_at,
            play_ms,
            custom_title,
            custom_artist,
            ..
        } = &row;
        update.execute(params![
            song.id,
            liked_at,
            library_at,
            play_ms,
            custom_title,
            custom_artist
        ])?;
        known.insert(row.song.id);
    }

    // Nelle versioni nuove i "mi piace" stanno nelle impostazioni.
    let settings = settings.and_then(|s| serde_json::from_slice::<Value>(s).ok());
    let liked = settings
        .as_ref()
        .and_then(|s| find(s, "likedSongsJson"))
        .map(liked_songs)
        .unwrap_or_default();
    let total = liked.len() as i64;
    for (i, (song, at)) in liked.iter().enumerate() {
        put_song(t, song)?;
        let at = at.unwrap_or(total - i as i64);
        t.execute(
            "UPDATE song SET liked_at = COALESCE(liked_at, ?2), library_at = COALESCE(library_at, ?2) WHERE id = ?1",
            params![song.id, at],
        )?;
        known.insert(song.id.clone());
    }

    let aliases = settings
        .as_ref()
        .and_then(|s| find(s, "artistNameAliasesJson"));
    let aliases =
        aliases.and_then(|a| serde_json::from_str::<HashMap<String, String>>(a.as_str()?).ok());
    for (key, name) in aliases.unwrap_or_default() {
        let name = serde_json::to_string(&name).unwrap_or_default();
        t.execute(
            "INSERT OR IGNORE INTO store VALUES ('artist_alias', ?, ?, ?)",
            params![key, name, crate::now_ms()],
        )?;
    }

    let mut save = t.prepare("INSERT OR IGNORE INTO saved VALUES (?, ?, ?, ?, ?)")?;
    let albums = "SELECT id, title, thumbnailUrl, year, playlistId, bookmarkedAt FROM album WHERE bookmarkedAt IS NOT NULL";
    let albums = rows(source, "album", albums, |r| {
        let year: Option<i64> = r.get(3)?;
        let (id, title, thumbnail, playlist_id) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(4)?);
        Ok((
            Album {
                id,
                title,
                thumbnail,
                year: year.map(|y| y.to_string()),
                playlist_id,
                ..Default::default()
            },
            r.get::<_, i64>(5)?,
        ))
    })?;
    for (album, at) in albums {
        let data =
            serde_json::to_string(&crate::SavedItem::Album(album.clone())).unwrap_or_default();
        save.execute(params!["album", album.id, album.title, data, at])?;
    }
    let saved =
        "SELECT id, name, thumbnailUrl, bookmarkedAt FROM artist WHERE bookmarkedAt IS NOT NULL";
    let saved = rows(source, "artist", saved, |r| {
        let artist = Artist {
            id: r.get(0)?,
            title: r.get(1)?,
            thumbnail: r.get(2)?,
            ..Default::default()
        };
        Ok((artist, r.get::<_, i64>(3)?))
    })?;
    for (artist, at) in saved.into_iter().filter(|(a, _)| !a.id.starts_with("LA")) {
        let data =
            serde_json::to_string(&crate::SavedItem::Artist(artist.clone())).unwrap_or_default();
        save.execute(params!["artist", artist.id, artist.title, data, at])?;
    }

    let playlists = rows(source, "playlist", "SELECT * FROM playlist", |r| {
        let date = |name| {
            r.get::<_, Option<i64>>(name)
                .unwrap_or(None)
                .unwrap_or_else(crate::now_ms)
        };
        let text = |name| r.get::<_, Option<String>>(name).unwrap_or(None);
        Ok((
            r.get::<_, String>("id")?,
            r.get::<_, String>("name")?,
            text("browseId"),
            text("description"),
            text("customThumbnailUrl"),
            r.get::<_, bool>("isEditable").unwrap_or(true),
            date("createdAt"),
            date("lastUpdateTime"),
        ))
    })?;
    let mut count = 0;
    let mut added = HashSet::new();
    for (id, name, remote, description, cover, editable, created, updated) in playlists {
        let sql = "INSERT OR IGNORE INTO playlist VALUES (?, ?, ?, 'meld', ?, ?, ?, 0, ?, ?)";
        if t.execute(
            sql,
            params![
                id,
                name,
                remote,
                description,
                cover,
                editable,
                created,
                updated
            ],
        )? > 0
        {
            added.insert(id);
            count += 1;
        }
    }
    let members = "SELECT * FROM playlist_song_map ORDER BY playlistId, position";
    let members = rows(source, "playlist_song_map", members, |r| {
        let set: Option<String> = r.get("setVideoId").unwrap_or(None);
        Ok((
            r.get::<_, String>("playlistId")?,
            r.get::<_, String>("songId")?,
            r.get::<_, i64>("position")?,
            set,
        ))
    })?;
    for (playlist, song, position, set) in members {
        if added.contains(&playlist) && known.contains(&song) {
            let sql = "INSERT INTO playlist_song(playlist_id, song_id, position, set_video_id) VALUES (?, ?, ?, ?)";
            t.execute(sql, params![playlist, song, position, set])?;
        }
    }

    let events = rows(
        source,
        "event",
        "SELECT songId, timestamp, playTime FROM event",
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        },
    )?;
    for (song, at, heard) in events.iter().filter(|e| known.contains(&e.0)) {
        // Rileggere la stessa copia non raddoppia la cronologia.
        t.execute(
            "INSERT INTO event(song_id, at, heard_ms) SELECT ?1, ?2, ?3
             WHERE NOT EXISTS (SELECT 1 FROM event WHERE song_id = ?1 AND at = ?2)",
            params![song, at, heard],
        )?;
    }
    for (query, id) in rows(
        source,
        "search_history",
        "SELECT query, id FROM search_history",
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
    )? {
        t.execute(
            "INSERT OR IGNORE INTO search_history VALUES (?, ?)",
            params![query, id],
        )?;
    }
    Ok(Restored {
        from_meld: true,
        songs: known.len(),
        playlists: count,
        ..Default::default()
    })
}

fn find<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    let map = value.as_object()?;
    map.get(key)
        .or_else(|| map.values().find_map(|v| find(v, key)))
}

/// I brani, con la data se c'è. L'elenco può essere JSON dentro una stringa.
fn liked_songs(value: &Value) -> Vec<(Song, Option<i64>)> {
    let parsed;
    let list = match value {
        Value::String(text) => {
            parsed = serde_json::from_str::<Value>(text).unwrap_or_default();
            &parsed
        }
        Value::Object(map) => return map.get("value").map(liked_songs).unwrap_or_default(),
        other => other,
    };
    let text = |v: &Value, key: &str| v[key].as_str().map(String::from);
    let songs = list.as_array().into_iter().flatten().filter_map(|v| {
        let artists = v["artists"].as_array().into_iter().flatten();
        let song = Song {
            id: text(v, "id")?,
            title: text(v, "title")?,
            thumbnail: text(v, "thumbnail"),
            artists: artists
                .filter_map(|a| {
                    Some(ArtistRef {
                        id: text(a, "id"),
                        name: text(a, "name")?,
                    })
                })
                .collect(),
            album: text(&v["album"], "name").map(|name| AlbumRef {
                id: text(&v["album"], "id"),
                name,
            }),
            duration: v["duration"].as_u64().map(|d| d as u32),
            explicit: v["isExplicit"].as_bool().unwrap_or(false),
            ..Default::default()
        };
        (v["isLocal"] != true).then(|| (song, v["libraryAddedAt"].as_i64()))
    });
    songs.collect()
}

#[cfg(test)]
mod tests {
    use crate::{Data, Sort};
    use std::io::Write;

    #[test]
    fn legge_una_copia_di_meld() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("song.db");
        rusqlite::Connection::open(&db)
            .unwrap()
            .execute_batch(
                "CREATE TABLE song(id, title, duration, thumbnailUrl, albumId, albumName, explicit, liked, likedDate, totalPlayTime, inLibrary, isLocal);
                 INSERT INTO song VALUES ('a','Uno',100,NULL,'MPREb','Disco',1,1,500,9000,400,0), ('b','Due',-1,NULL,NULL,NULL,0,0,NULL,0,NULL,0),
                    ('local_1','File',10,NULL,NULL,NULL,0,0,NULL,0,1,1);
                 CREATE TABLE artist(id, name, thumbnailUrl, bookmarkedAt);
                 INSERT INTO artist VALUES ('UC1','Mina','x',7), ('LAabc','Boh',NULL,NULL);
                 CREATE TABLE song_artist_map(songId, artistId, position); INSERT INTO song_artist_map VALUES ('a','LAabc',1), ('a','UC1',0);
                 CREATE TABLE playlist(id, name, browseId, createdAt, lastUpdateTime, isEditable);
                 INSERT INTO playlist VALUES ('LP1','Estate','PL9',1,2,1);
                 CREATE TABLE playlist_song_map(id, playlistId, songId, position, setVideoId);
                 INSERT INTO playlist_song_map VALUES (1,'LP1','b',0,'s'), (2,'LP1','a',1,NULL), (3,'LP1','local_1',2,NULL);
                 CREATE TABLE event(id, songId, timestamp, playTime); INSERT INTO event VALUES (1,'a',1000,30000);",
            )
            .unwrap();
        let path = dir.path().join("meld.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("song.db", options).unwrap();
        zip.write_all(&std::fs::read(&db).unwrap()).unwrap();
        zip.start_file("settings.json", options).unwrap();
        zip.write_all(br#"{"values":{"likedSongsJson":"[{\"id\":\"c\",\"title\":\"Tre\",\"artists\":[{\"name\":\"Lucio\",\"id\":null}],\"album\":null}]"}}"#).unwrap();
        zip.finish().unwrap();

        let data = Data::in_memory().unwrap();
        for _ in 0..2 {
            let restored = data.restore(&path).unwrap();
            assert!(restored.from_meld);
            assert_eq!(restored.songs, 3);
        }
        let liked = data.liked_songs(Sort::Added).unwrap();
        assert_eq!(
            liked.iter().map(|s| s.song.id.as_str()).collect::<String>(),
            "ac"
        );
        let artists: Vec<_> = liked[0]
            .song
            .artists
            .iter()
            .map(|a| (a.name.as_str(), a.id.as_deref()))
            .collect();
        assert_eq!(artists, [("Mina", Some("UC1")), ("Boh", None)]);
        let songs = data.playlist_songs("LP1").unwrap();
        assert_eq!(
            songs.iter().map(|s| s.song.id.as_str()).collect::<String>(),
            "ba"
        );
        assert_eq!(data.history("", 10, 0).unwrap().len(), 1);
        assert_eq!(data.saved_artists(true).unwrap().len(), 1);
    }
}
