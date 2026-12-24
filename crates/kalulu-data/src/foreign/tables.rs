//! Riconosce e legge i database delle altre app dai nomi di tabelle e colonne.

use super::*;
use rusqlite::types::ValueRef;
use rusqlite::{Params, Row};
use serde_json::Value;

type Tables = HashMap<String, HashSet<String>>;

/// Una riga letta per nome di colonna: quello che manca è vuoto, come nelle versioni vecchie.
struct Fields<'a, 'b> {
    row: &'a Row<'b>,
    columns: &'a HashMap<String, usize>,
}

impl Fields<'_, '_> {
    fn value(&self, column: &str) -> Option<ValueRef<'_>> {
        let index = *self.columns.get(&column.to_lowercase())?;
        self.row.get_ref(index).ok()
    }

    fn text(&self, column: &str) -> Option<String> {
        match self.value(column)? {
            ValueRef::Text(t) => Some(String::from_utf8_lossy(t).into_owned()),
            ValueRef::Integer(n) => Some(n.to_string()),
            ValueRef::Real(n) => Some(n.to_string()),
            _ => None,
        }
    }

    fn long(&self, column: &str) -> Option<i64> {
        match self.value(column)? {
            ValueRef::Integer(n) => Some(n),
            ValueRef::Real(n) => Some(n as i64),
            ValueRef::Text(t) => Some(
                std::str::from_utf8(t)
                    .ok()
                    .and_then(|t| t.trim().parse().ok())
                    .unwrap_or(0),
            ),
            _ => None,
        }
    }

    fn yes(&self, column: &str) -> bool {
        self.long(column) == Some(1)
    }

    fn seconds(&self, column: &str) -> Option<u32> {
        self.long(column)
            .and_then(|d| u32::try_from(d).ok())
            .filter(|d| *d > 0)
    }

    fn string(&self, column: &str) -> String {
        self.text(column).unwrap_or_default()
    }
}

fn rows<T>(
    c: &Connection,
    sql: &str,
    params: impl Params,
    mut read: impl FnMut(&Fields) -> T,
) -> Result<Vec<T>> {
    let mut query = c.prepare(sql)?;
    let columns = query
        .column_names()
        .iter()
        .enumerate()
        .map(|(i, name)| (name.to_lowercase(), i))
        .collect();
    query
        .query_map(params, |row| {
            Ok(read(&Fields {
                row,
                columns: &columns,
            }))
        })?
        .collect()
}

fn tables(c: &Connection) -> Result<Tables> {
    let sql = "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'";
    let mut all = Tables::new();
    for name in rows(c, sql, [], |r| r.string("name"))? {
        let info = format!("PRAGMA table_info(\"{}\")", name.replace('"', "\"\""));
        let columns = rows(c, &info, [], |r| r.string("name").to_lowercase())?;
        all.insert(name.to_lowercase(), columns.into_iter().collect());
    }
    Ok(all)
}

fn detect(tables: &Tables) -> Option<ForeignApp> {
    // Nome della tabella e colonne che deve avere.
    let has = |wanted: &str| {
        let mut words = wanted.split(' ');
        let columns = words.next().and_then(|t| tables.get(&t.to_lowercase()));
        columns.is_some_and(|c| words.all(|w| c.contains(&w.to_lowercase())))
    };
    let all = |wanted: &[&str]| wanted.iter().all(|w| has(w));
    if all(&[
        "song id title liked",
        "playlist id name",
        "playlist_song_map playlistId songId position",
    ]) {
        Some(ForeignApp::InnerTune)
    } else if all(&[
        "song id title likedAt totalPlayTimeMs",
        "playlist id name",
        "songplaylistmap songId playlistId position",
    ]) {
        Some(ForeignApp::ViMusic)
    } else if all(&[
        "song id name origin duration",
        "user id active_since",
        "user_song user_id song_id liked_at",
        "user_playlist user_id playlist_id name",
        "song_playlist_map song_id playlist_id position",
    ]) || all(&[
        "songs id title liked_at total_playtime",
        "playlists id name",
        "song_playlist_map song_id playlist_id position",
    ]) {
        Some(ForeignApp::Kreate)
    } else if all(&["song videoId title liked", "local_playlist id title"])
        && (has("pair_song_local_playlist playlistId songId position")
            || all(&[
                "local_playlist tracks",
                "song artistName durationSeconds videoType",
            ]))
    {
        Some(ForeignApp::SimpMusic)
    } else if all(&[
        "songs id title artistName durationSec liked likedAt lastPlayed",
        "play_events id songId timestamp playedMs",
    ]) {
        Some(ForeignApp::Prism)
    } else {
        None
    }
}

pub fn read(c: &Connection) -> Result<Option<Library>> {
    c.execute_batch("PRAGMA query_only = ON")?;
    let tables = tables(c)?;
    let library = match detect(&tables) {
        Some(ForeignApp::InnerTune) => innertune(c, &tables)?,
        Some(ForeignApp::ViMusic) => vimusic(c, &VIMUSIC, &tables)?,
        Some(ForeignApp::Kreate) if tables.contains_key("user_song") => return kreate(c),
        Some(ForeignApp::Kreate) => vimusic(c, &KREATE, &tables)?,
        Some(ForeignApp::SimpMusic) => simpmusic(c, &tables)?,
        Some(ForeignApp::Prism) => prism(c)?,
        _ => return Ok(None),
    };
    Ok(Some(library))
}

type Credits = HashMap<String, Vec<ArtistRef>>;

/// Gli artisti di ogni brano, da una domanda con le colonne `song`, `id` e `name`.
fn credits(c: &Connection, sql: &str, params: impl Params) -> Result<Credits> {
    let mut all = Credits::new();
    for (song, id, name) in rows(c, sql, params, |r| {
        (r.string("song"), r.text("id"), full(r.text("name")))
    })? {
        if let Some(name) = name {
            all.entry(song).or_default().push(ArtistRef {
                id: channel(id),
                name,
            });
        }
    }
    Ok(all)
}

/// I brani di ogni playlist, da una domanda con le colonne `playlist` e `song`.
fn members(c: &Connection, sql: &str, params: impl Params) -> Result<HashMap<String, Vec<String>>> {
    let mut all: HashMap<String, Vec<String>> = HashMap::new();
    for (playlist, song) in rows(c, sql, params, |r| (r.string("playlist"), r.string("song")))? {
        all.entry(playlist).or_default().push(song);
    }
    Ok(all)
}

fn by_name(name: Option<String>) -> Vec<ArtistRef> {
    let artist = full(name).map(|name| ArtistRef { id: None, name });
    artist.into_iter().collect()
}

fn strings(text: Option<String>) -> Vec<Option<String>> {
    let list: Vec<Value> = text
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    list.into_iter()
        .map(|v| v.as_str().map(String::from))
        .collect()
}

fn bookmarks(
    c: &Connection,
    tables: &Tables,
    table: &str,
    name: &str,
    thumbnail: &str,
    date: &str,
) -> Result<Vec<Bookmark>> {
    let known = tables.get(&table.to_lowercase());
    if !known.is_some_and(|c| c.contains(&date.to_lowercase())) {
        return Ok(Vec::new());
    }
    let sql = format!("SELECT * FROM {table} WHERE {date} IS NOT NULL");
    rows(c, &sql, [], |r| Bookmark {
        id: r.string("id"),
        name: r.string(name),
        thumbnail: r.text(thumbnail),
        at: r.long(date).unwrap_or(0),
        year: r.text("year"),
    })
}

fn innertune(c: &Connection, tables: &Tables) -> Result<Library> {
    let mut artists = if tables.contains_key("song_artist_map") && tables.contains_key("artist") {
        let sql = "SELECT m.songId AS song, a.id AS id, a.name AS name FROM song_artist_map m
             JOIN artist a ON a.id = m.artistId ORDER BY m.songId, m.position";
        credits(c, sql, [])?
    } else {
        Credits::new()
    };
    let songs = rows(c, "SELECT * FROM song", [], |r| {
        let id = r.string("id");
        ForeignSong {
            title: r.string("title"),
            artists: artists
                .remove(&id)
                .unwrap_or_else(|| by_name(r.text("artistName"))),
            album_id: r.text("albumId"),
            album: r.text("albumName"),
            duration: r.seconds("duration"),
            thumbnail: r.text("thumbnailUrl"),
            explicit: r.yes("explicit"),
            liked: r.yes("liked"),
            liked_at: r.long("likedDate"),
            library_at: r.long("inLibrary"),
            play_ms: r.long("totalPlayTime").unwrap_or(0),
            local: r.yes("isLocal"),
            video: ["isVideo", "isMusicVideo", "isVideoSong"]
                .iter()
                .any(|c| r.yes(c)),
            episode: ["isEpisode", "isPodcast", "isPodcastEpisode"]
                .iter()
                .any(|c| r.yes(c)),
            uploaded: r.yes("isUploaded"),
            live: false,
            id,
        }
    })?;
    let tie = if tables["playlist_song_map"].contains("id") {
        ", id"
    } else {
        ""
    };
    let sql = format!(
        "SELECT playlistId AS playlist, songId AS song FROM playlist_song_map ORDER BY playlistId, position{tie}"
    );
    let members = members(c, &sql, [])?;
    let playlists = rows(c, "SELECT * FROM playlist", [], |r| {
        let id = r.string("id");
        let remote = remote_playlist(r.text("browseId")).filter(|_| !r.yes("isLocal"));
        ForeignPlaylist {
            name: r.string("name"),
            songs: members.get(&id).cloned().unwrap_or_default(),
            editable: r.yes("isEditable"),
            local_copy: false,
            source: full(Some(id)).filter(|_| remote.is_none()),
            remote,
            description: full(r.text("description")),
            created: r.long("createdAt").or_else(|| r.long("createDate")),
            updated: r.long("lastUpdateTime"),
            cover: remote_image(r.text("thumbnailUrl")),
        }
    })?;
    let plays = if tables.contains_key("event") {
        rows(c, "SELECT * FROM event ORDER BY timestamp, id", [], |r| {
            ForeignPlay {
                song: r.string("songId"),
                at: r.long("timestamp").unwrap_or(0),
                heard_ms: r.long("playTime").unwrap_or(0),
            }
        })?
    } else {
        Vec::new()
    };
    Ok(Library {
        app: ForeignApp::InnerTune,
        songs,
        playlists,
        plays,
        artists: bookmarks(c, tables, "artist", "name", "thumbnailUrl", "bookmarkedAt")?,
        albums: bookmarks(c, tables, "album", "title", "thumbnailUrl", "bookmarkedAt")?,
        profile: None,
    })
}

/// Kreate è nato da ViMusic e ha cambiato solo i nomi.
struct Names {
    app: ForeignApp,
    song: &'static str,
    artists_text: &'static str,
    duration: &'static str,
    thumbnail: &'static str,
    liked_at: &'static str,
    play_time: &'static str,
    explicit: &'static str,
    song_artist: &'static str,
    artist: &'static str,
    song_album: &'static str,
    album: &'static str,
    playlist: &'static str,
    browse_id: &'static str,
    song_playlist: &'static str,
    song_id: &'static str,
    artist_id: &'static str,
    album_id: &'static str,
    playlist_id: &'static str,
    event: &'static str,
    event_at: &'static str,
    event_time: &'static str,
    bookmarked: &'static str,
}

const VIMUSIC: Names = Names {
    app: ForeignApp::ViMusic,
    song: "Song",
    artists_text: "artistsText",
    duration: "durationText",
    thumbnail: "thumbnailUrl",
    liked_at: "likedAt",
    play_time: "totalPlayTimeMs",
    explicit: "explicit",
    song_artist: "SongArtistMap",
    artist: "Artist",
    song_album: "SongAlbumMap",
    album: "Album",
    playlist: "Playlist",
    browse_id: "browseId",
    song_playlist: "SongPlaylistMap",
    song_id: "songId",
    artist_id: "artistId",
    album_id: "albumId",
    playlist_id: "playlistId",
    event: "Event",
    event_at: "timestamp",
    event_time: "playTime",
    bookmarked: "bookmarkedAt",
};

const KREATE: Names = Names {
    app: ForeignApp::Kreate,
    song: "songs",
    artists_text: "artists",
    duration: "duration",
    thumbnail: "thumbnail_url",
    liked_at: "liked_at",
    play_time: "total_playtime",
    explicit: "is_explicit",
    song_artist: "song_artist_map",
    artist: "artists",
    song_album: "song_album_map",
    album: "albums",
    playlist: "playlists",
    browse_id: "browse_id",
    song_playlist: "song_playlist_map",
    song_id: "song_id",
    artist_id: "artist_id",
    album_id: "album_id",
    playlist_id: "playlist_id",
    event: "playback_history",
    event_at: "created_at",
    event_time: "time_spent",
    bookmarked: "bookmarked_at",
};

fn vimusic(c: &Connection, n: &Names, tables: &Tables) -> Result<Library> {
    let both = |a: &str, b: &str| {
        tables.contains_key(&a.to_lowercase()) && tables.contains_key(&b.to_lowercase())
    };
    let mut artists = Credits::new();
    if both(n.song_artist, n.artist) {
        // L'ordine degli artisti è quello di inserimento.
        let sql = format!(
            "SELECT m.{} AS song, a.id AS id, a.name AS name FROM {} m JOIN {} a ON a.id = m.{} ORDER BY m.rowid",
            n.song_id, n.song_artist, n.artist, n.artist_id
        );
        artists = credits(c, &sql, [])?;
    }
    let mut albums = HashMap::new();
    if both(n.song_album, n.album) {
        let sql = format!(
            "SELECT m.{} AS song, a.id AS id, a.title AS title FROM {} m JOIN {} a ON a.id = m.{}",
            n.song_id, n.song_album, n.album, n.album_id
        );
        albums = rows(c, &sql, [], |r| {
            (r.string("song"), (r.text("id"), r.text("title")))
        })?
        .into_iter()
        .collect();
    }
    let songs = rows(c, &format!("SELECT * FROM {}", n.song), [], |r| {
        let id = r.string("id");
        // -1 vuol dire "non mi piace".
        let liked_at = r.long(n.liked_at).filter(|at| *at > 0);
        let (album_id, album) = albums.remove(&id).unwrap_or_default();
        ForeignSong {
            title: r.string("title"),
            artists: artists
                .remove(&id)
                .unwrap_or_else(|| by_name(r.text(n.artists_text))),
            album_id,
            album: album.or_else(|| full(r.text("album"))),
            duration: r.text(n.duration).as_deref().and_then(duration),
            thumbnail: r.text(n.thumbnail),
            explicit: r.yes(n.explicit),
            liked: liked_at.is_some(),
            liked_at,
            play_ms: r.long(n.play_time).unwrap_or(0),
            local: r.yes("is_local"),
            episode: full(r.text("podcastBrowseId")).is_some(),
            id,
            ..Default::default()
        }
    })?;
    let sql = format!(
        "SELECT {} AS playlist, {} AS song FROM {} ORDER BY {}, position",
        n.playlist_id, n.song_id, n.song_playlist, n.playlist_id
    );
    let members = members(c, &sql, [])?;
    let playlists = rows(c, &format!("SELECT * FROM {}", n.playlist), [], |r| {
        let editable = r.long("isEditable").or_else(|| r.long("editable"));
        let id = r.text("id");
        let remote = remote_playlist(r.text(n.browse_id));
        ForeignPlaylist {
            name: r.string("name"),
            songs: id
                .as_ref()
                .and_then(|id| members.get(id))
                .cloned()
                .unwrap_or_default(),
            editable: editable.is_none_or(|e| e == 1),
            // ViMusic non ha questa colonna e tiene ogni playlist, anche quelle di YouTube, come copia sua.
            local_copy: editable.is_none(),
            source: id.filter(|_| editable.is_none() || remote.is_none()),
            remote,
            cover: remote_image(r.text("thumbnail")),
            ..Default::default()
        }
    })?;
    let mut plays = Vec::new();
    if tables.contains_key(&n.event.to_lowercase()) {
        let sql = format!(
            "SELECT {} AS song, {} AS at, {} AS heard FROM {} ORDER BY at, id",
            n.song_id, n.event_at, n.event_time, n.event
        );
        plays = rows(c, &sql, [], |r| ForeignPlay {
            song: r.string("song"),
            at: r.long("at").unwrap_or(0),
            heard_ms: r.long("heard").unwrap_or(0),
        })?;
    }
    Ok(Library {
        app: n.app,
        songs,
        playlists,
        plays,
        artists: bookmarks(c, tables, n.artist, "name", n.thumbnail, n.bookmarked)?,
        albums: bookmarks(c, tables, n.album, "title", n.thumbnail, n.bookmarked)?,
        profile: None,
    })
}

/// Kreate 3: il catalogo è di tutti, ma si prende solo il profilo usato per ultimo.
fn kreate(c: &Connection) -> Result<Option<Library>> {
    let sql = "SELECT id FROM user ORDER BY active_since DESC, last_seen DESC, id LIMIT 1";
    let Some(user) = rows(c, sql, [], |r| r.text("id"))?
        .into_iter()
        .next()
        .flatten()
    else {
        return Ok(None);
    };
    let mut artists = credits(
        c,
        "SELECT m.song_id AS song, a.id AS id, COALESCE(u.name, a.name) AS name
         FROM song_artist_map m JOIN artist a ON a.id = m.artist_id
         LEFT JOIN user_artist u ON u.artist_id = a.id AND u.user_id = ?1
         WHERE a.origin = 'YOUTUBE' ORDER BY m.rowid",
        [&user],
    )?;
    let sql = "SELECT s.id AS id, COALESCE(u.name, s.name) AS title, u.artists AS artists, u.liked_at AS liked_at,
            s.duration AS duration, s.is_explicit AS is_explicit, s.album_id AS album_id, COALESCE(ua.name, a.name) AS album,
            COALESCE(u.thumbnail, s.thumbnail, ua.thumbnail, a.thumbnail) AS artwork
         FROM song s LEFT JOIN user_song u ON u.song_id = s.id AND u.user_id = ?1
         LEFT JOIN album a ON a.id = s.album_id LEFT JOIN user_album ua ON ua.album_id = a.id AND ua.user_id = ?1
         WHERE s.origin = 'YOUTUBE'";
    let songs = rows(c, sql, [&user], |r| {
        let id = r.string("id");
        let liked_at = r.long("liked_at").filter(|at| *at > 0);
        let names: Vec<ArtistRef> = strings(r.text("artists"))
            .into_iter()
            .flat_map(by_name)
            .collect();
        ForeignSong {
            title: r.string("title"),
            artists: if names.is_empty() {
                artists.remove(&id).unwrap_or_default()
            } else {
                names
            },
            album_id: r.text("album_id"),
            album: r.text("album"),
            duration: r.seconds("duration"),
            thumbnail: remote_image(r.text("artwork")),
            explicit: r.yes("is_explicit"),
            liked: liked_at.is_some(),
            liked_at,
            id,
            ..Default::default()
        }
    })?;
    let members = members(
        c,
        "SELECT m.playlist_id AS playlist, m.song_id AS song FROM song_playlist_map m
         JOIN user_playlist p ON p.playlist_id = m.playlist_id WHERE p.user_id = ?1 ORDER BY m.playlist_id, m.position",
        [&user],
    )?;
    let sql = "SELECT * FROM user_playlist WHERE user_id = ?1 AND origin IN ('LOCAL', 'YOUTUBE')";
    let playlists = rows(c, sql, [&user], |r| {
        let id = r.string("playlist_id");
        let remote =
            remote_playlist(r.text("remote_id")).filter(|_| r.string("origin") == "YOUTUBE");
        ForeignPlaylist {
            name: r.string("name"),
            songs: members.get(&id).cloned().unwrap_or_default(),
            source: Some(id).filter(|_| remote.is_none()),
            remote,
            created: r.long("created_at"),
            updated: r.long("updated_at"),
            cover: remote_image(r.text("thumbnail")),
            ..Default::default()
        }
    })?;
    let sql = "SELECT * FROM playback_history WHERE user_id = ?1 ORDER BY created_at, id";
    let plays = rows(c, sql, [&user], |r| ForeignPlay {
        song: r.string("song_id"),
        at: r.long("created_at").unwrap_or(0),
        heard_ms: r.long("time_spent").unwrap_or(0).saturating_mul(1000),
    })?;
    let saved = |table: &str, date: &str| {
        let sql = format!(
            "SELECT a.*, COALESCE(u.name, a.name) AS shown, COALESCE(u.thumbnail, a.thumbnail) AS artwork, u.{date} AS at
             FROM user_{table} u JOIN {table} a ON a.id = u.{table}_id
             WHERE u.user_id = ?1 AND a.origin = 'YOUTUBE' AND u.{date} > 0"
        );
        rows(c, &sql, [&user], |r| Bookmark {
            id: r.string("id"),
            name: r.string("shown"),
            thumbnail: remote_image(r.text("artwork")),
            at: r.long("at").unwrap_or(0),
            year: r.text("year"),
        })
    };
    Ok(Some(Library {
        app: ForeignApp::Kreate,
        songs,
        playlists,
        plays,
        artists: saved("artist", "follow_since")?,
        albums: saved("album", "bookmarked_at")?,
        profile: Some(user),
    }))
}

fn simpmusic(c: &Connection, tables: &Tables) -> Result<Library> {
    let songs = rows(c, "SELECT * FROM song", [], |r| {
        let ids = strings(r.text("artistId"));
        let artists = strings(r.text("artistName"))
            .into_iter()
            .enumerate()
            .filter_map(|(i, name)| {
                Some(ArtistRef {
                    id: channel(ids.get(i).cloned().flatten()),
                    name: full(name)?,
                })
            })
            .collect();
        let kind = r.string("videoType").to_uppercase();
        let liked = r.yes("liked");
        ForeignSong {
            id: r.string("videoId"),
            title: r.string("title"),
            artists,
            album_id: r.text("albumId"),
            album: r.text("albumName"),
            duration: r
                .seconds("durationSeconds")
                .or_else(|| duration(&r.string("duration"))),
            thumbnail: r.text("thumbnails"),
            explicit: r.yes("isExplicit"),
            liked,
            liked_at: r.long("favoriteAt").filter(|_| liked),
            // `totalPlayTime` qui conta gli ascolti, non il tempo: quello viene dalla cronologia.
            video: ["_OMV", "_UGC", "_LIVE", "_VIDEO"]
                .iter()
                .any(|k| kind.ends_with(k)),
            uploaded: kind.contains("PRIVATELY_OWNED"),
            episode: kind.contains("PODCAST"),
            ..Default::default()
        }
    })?;
    let mapped = tables.contains_key("pair_song_local_playlist");
    let members = if mapped {
        let sql = "SELECT playlistId AS playlist, songId AS song FROM pair_song_local_playlist ORDER BY playlistId, position, id";
        members(c, sql, [])?
    } else {
        HashMap::new()
    };
    let mut playlists = rows(c, "SELECT * FROM local_playlist", [], |r| {
        let id = r.text("id");
        ForeignPlaylist {
            name: r.string("title"),
            remote: remote_playlist(r.text("youtubePlaylistId")),
            songs: if mapped {
                id.as_ref()
                    .and_then(|id| members.get(id))
                    .cloned()
                    .unwrap_or_default()
            } else {
                strings(r.text("tracks")).into_iter().flatten().collect()
            },
            cover: remote_image(r.text("thumbnail")),
            editable: true,
            local_copy: true,
            source: id,
            ..Default::default()
        }
    })?;
    if tables.contains_key("playlist") {
        let sql = "SELECT * FROM playlist WHERE liked = 1";
        playlists.extend(rows(c, sql, [], |r| ForeignPlaylist {
            name: r.string("title"),
            remote: remote_playlist(r.text("id")),
            songs: strings(r.text("tracks")).into_iter().flatten().collect(),
            description: full(r.text("description")),
            cover: remote_image(r.text("thumbnails")),
            ..Default::default()
        })?);
    }
    let mut plays = Vec::new();
    if tables.contains_key("playback_event") {
        let sql = "SELECT videoId, timestamp, listenedSecond FROM playback_event ORDER BY timestamp, eventId";
        plays = rows(c, sql, [], |r| ForeignPlay {
            song: r.string("videoId"),
            at: r.long("timestamp").unwrap_or(0),
            heard_ms: r.long("listenedSecond").unwrap_or(0).saturating_mul(1000),
        })?;
    }
    let now = now_ms();
    let saved = |table: &str, mark: &str, id: &str, name: &str, date: &str| {
        if !tables.contains_key(table) {
            return Ok(Vec::new());
        }
        let sql = format!("SELECT * FROM {table} WHERE {mark} = 1");
        rows(c, &sql, [], |r| Bookmark {
            id: r.string(id),
            name: r.string(name),
            thumbnail: r.text("thumbnails"),
            at: r.long(date).unwrap_or(now),
            year: r.text("year"),
        })
    };
    Ok(Library {
        app: ForeignApp::SimpMusic,
        songs,
        playlists,
        plays,
        artists: saved("artist", "followed", "channelId", "name", "followedAt")?,
        albums: saved("album", "liked", "browseId", "title", "favoriteAt")?,
        profile: None,
    })
}

fn prism(c: &Connection) -> Result<Library> {
    let sql = "SELECT songId, timestamp, playedMs FROM play_events ORDER BY timestamp, id";
    let plays = rows(c, sql, [], |r| ForeignPlay {
        song: r.string("songId"),
        at: r.long("timestamp").unwrap_or(0),
        heard_ms: r.long("playedMs").unwrap_or(0),
    })?;
    let mut heard: HashMap<&str, i64> = HashMap::new();
    for play in plays.iter().filter(|p| p.at > 0) {
        let total = heard.entry(&play.song).or_default();
        *total = total.saturating_add(play.heard_ms.max(0));
    }
    let songs = rows(c, "SELECT * FROM songs", [], |r| {
        let id = r.string("id");
        let list = r
            .text("artistsJson")
            .and_then(|t| super::prism::artists(&serde_json::from_str(&t).ok()?));
        let artist_id = r.text("artistId");
        let artists = list.unwrap_or_else(|| {
            let names = r.string("artistName");
            if names == "Unknown artist" && artist_id.is_none() {
                return Vec::new();
            }
            let names = names.split(", ").filter(|n| !n.trim().is_empty());
            names
                .enumerate()
                .map(|(i, name)| ArtistRef {
                    id: channel(artist_id.clone()).filter(|_| i == 0),
                    name: name.to_owned(),
                })
                .collect()
        });
        ForeignSong {
            title: r.string("title"),
            artists,
            album_id: r.text("albumId"),
            album: r.text("albumTitle"),
            duration: r.seconds("durationSec"),
            thumbnail: r.text("thumbnail"),
            liked: r.yes("liked"),
            liked_at: r.long("likedAt").filter(|at| *at > 0),
            play_ms: heard.get(id.as_str()).copied().unwrap_or(0),
            local: id.starts_with("local:"),
            video: r.yes("isVideo"),
            id,
            ..Default::default()
        }
    })?;
    Ok(Library {
        app: ForeignApp::Prism,
        songs,
        playlists: Vec::new(),
        plays,
        artists: Vec::new(),
        albums: Vec::new(),
        profile: None,
    })
}
