//! I casi di `ForeignLibraryImportTest` e `PrismBackupImportTest` di Meld.

use super::*;
use crate::Sort;
use tempfile::TempDir;

const A: &str = "aaaaaaaaaaa";
const B: &str = "bbbbbbbbbbb";
const C: &str = "ccccccccccc";

const INNERTUNE: &str = "
    CREATE TABLE song (id TEXT PRIMARY KEY, title TEXT, duration INTEGER, thumbnailUrl TEXT, albumId TEXT, albumName TEXT,
        liked INTEGER, totalPlayTime INTEGER, inLibrary INTEGER);
    CREATE TABLE artist (id TEXT PRIMARY KEY, name TEXT, thumbnailUrl TEXT, lastUpdateTime INTEGER, bookmarkedAt INTEGER);
    CREATE TABLE album (id TEXT PRIMARY KEY, title TEXT, year INTEGER, thumbnailUrl TEXT, bookmarkedAt INTEGER);
    CREATE TABLE playlist (id TEXT PRIMARY KEY, name TEXT, browseId TEXT);
    CREATE TABLE song_artist_map (songId TEXT, artistId TEXT, position INTEGER);
    CREATE TABLE playlist_song_map (id INTEGER PRIMARY KEY, playlistId TEXT, songId TEXT, position INTEGER);
    CREATE TABLE event (id INTEGER PRIMARY KEY, songId TEXT, timestamp INTEGER, playTime INTEGER);";

fn database(dir: &TempDir, name: &str, sql: &str) -> PathBuf {
    let path = dir.path().join(name);
    Connection::open(&path).unwrap().execute_batch(sql).unwrap();
    path
}

fn archive(dir: &TempDir, entries: &[(&str, &[u8])]) -> PathBuf {
    let path = dir.path().join("copia.zip");
    let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
    for (name, data) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
    path
}

fn members(data: &Data, id: &str) -> Vec<String> {
    let songs = data.playlist_songs(id).unwrap();
    songs.into_iter().map(|s| s.song.id).collect()
}

fn all_members(data: &Data) -> Vec<Vec<String>> {
    let lists = data.playlists(true).unwrap();
    let mut all: Vec<_> = lists.iter().map(|p| members(data, &p.id)).collect();
    all.sort();
    all
}

fn find<'a>(library: &'a Library, id: &str) -> &'a ForeignSong {
    library.songs.iter().find(|s| s.id == id).unwrap()
}

fn named(id: &str, title: &str) -> Song {
    Song {
        id: id.into(),
        title: title.into(),
        ..Default::default()
    }
}

#[test]
fn innertune_si_aggiunge_senza_rovinare() {
    let dir = tempfile::tempdir().unwrap();
    let source = database(
        &dir,
        "song.db",
        &format!(
            "{INNERTUNE} ALTER TABLE song ADD COLUMN likedDate INTEGER;
            INSERT INTO song VALUES ('{A}','Liked song',200,'https://img/a',NULL,NULL,1,5000,NULL,1700000000000),
                ('{B}','Playlist song',180,NULL,NULL,NULL,0,0,NULL,NULL), ('/sdcard/x.mp3','Local',10,NULL,NULL,NULL,1,0,NULL,NULL),
                ('{C}','Cached only',100,NULL,NULL,NULL,0,0,NULL,NULL);
            INSERT INTO artist VALUES ('UC1','Artist One',NULL,0,1700000000000), ('UC2','Not saved',NULL,0,NULL);
            INSERT INTO album VALUES ('MPREb1','Album One',2020,NULL,1700000000000);
            INSERT INTO song_artist_map VALUES ('{B}','UC1',0);
            INSERT INTO playlist VALUES ('p1','Road',NULL), ('p2','Saved mix','PLremote');
            INSERT INTO playlist_song_map(playlistId,songId,position) VALUES ('p1','{A}',1),('p1','{B}',0),('p1','/sdcard/x.mp3',2),('p2','{A}',0);
            INSERT INTO event(songId,timestamp,playTime) VALUES ('{A}',1700000100000,90000);"
        ),
    );
    let data = Data::in_memory().unwrap();
    data.save_songs(&[named(A, "Existing title")]).unwrap();
    let road = data
        .create_playlist("Road", &[named(B, "Existing B")])
        .unwrap();
    let summary = data.import_library(&source).unwrap();
    assert_eq!(summary.app, ForeignApp::InnerTune);
    assert_eq!(
        (
            summary.songs,
            summary.playlists,
            summary.plays,
            summary.skipped
        ),
        (2, 2, 1, 1)
    );
    assert_eq!(summary.likes.iter().map(|s| &s.id).collect::<Vec<_>>(), [A]);
    let liked = data.song(A).unwrap().unwrap();
    assert_eq!(liked.song.title, "Existing title");
    assert_eq!(
        (liked.liked_at, liked.library_at, liked.play_ms),
        (Some(1_700_000_000_000), Some(1_700_000_000_000), 90_000)
    );
    assert!(data.song(C).unwrap().is_none());
    assert_eq!(members(&data, &road), [B, A]);
    let remote = data.playlist("PLremote").unwrap().unwrap();
    assert!(!remote.editable);
    assert_eq!(members(&data, &remote.id), [A]);
    assert_eq!(data.saved_artists(true).unwrap().len(), 1);
    assert_eq!(data.saved_albums(true).unwrap().len(), 1);

    let again = data.import_library(&source).unwrap();
    assert_eq!((again.likes.len(), again.plays), (0, 0));
    assert_eq!(data.song(A).unwrap().unwrap().play_ms, 90_000);
    assert_eq!(members(&data, &road), [B, A]);
    assert_eq!(data.playlists(true).unwrap().len(), 2);
}

#[test]
fn le_ripetizioni_in_playlist_restano() {
    let dir = tempfile::tempdir().unwrap();
    let source = database(
        &dir,
        "song.db",
        &format!(
            "{INNERTUNE} INSERT INTO song(id,title,liked) VALUES ('{A}','a',0),('{B}','b',0);
            INSERT INTO playlist VALUES ('p','Repeats',NULL);
            INSERT INTO playlist_song_map(playlistId,songId,position) VALUES ('p','{A}',0),('p','{B}',1),('p','{A}',2);"
        ),
    );
    let data = Data::in_memory().unwrap();
    for _ in 0..2 {
        data.import_library(&source).unwrap();
        assert_eq!(all_members(&data), [[A, B, A]]);
    }
}

#[test]
fn video_episodi_e_caricati() {
    let dir = tempfile::tempdir().unwrap();
    let source = database(
        &dir,
        "song.db",
        &format!(
            "{INNERTUNE} ALTER TABLE song ADD COLUMN isMusicVideo INTEGER; ALTER TABLE song ADD COLUMN isPodcast INTEGER;
            ALTER TABLE song ADD COLUMN isUploaded INTEGER; ALTER TABLE playlist ADD COLUMN createdAt INTEGER;
            ALTER TABLE playlist ADD COLUMN thumbnailUrl TEXT;
            INSERT INTO song(id,title,liked,isMusicVideo) VALUES ('{A}','Clip',1,1);
            INSERT INTO song(id,title,liked,isPodcast) VALUES ('{B}','Talk',1,1);
            INSERT INTO song(id,title,liked,isUploaded) VALUES ('{C}','Upload',1,1);
            INSERT INTO playlist VALUES ('p','Mix','VLPLmix',1000,'https://img/cover');"
        ),
    );
    let data = Data::in_memory().unwrap();
    data.save_songs(&[Song {
        explicit: true,
        ..named(A, "Existing")
    }])
    .unwrap();
    data.set_custom_names(A, Some("My edit"), None).unwrap();
    data.import_library(&source).unwrap();
    let kind = |id| data.song(id).unwrap().unwrap().song;
    assert_eq!(
        (kind(A).title.as_str(), kind(A).kind, kind(A).explicit),
        ("My edit", Some(VideoKind::Official), true)
    );
    assert_eq!(kind(B).kind, Some(VideoKind::Podcast));
    assert_eq!(kind(C).kind, Some(VideoKind::Uploaded));
    let mix = data.playlist("PLmix").unwrap().unwrap();
    assert_eq!(
        (mix.created_at, mix.cover.as_deref()),
        (1000, Some("https://img/cover"))
    );
}

#[test]
fn vimusic() {
    let dir = tempfile::tempdir().unwrap();
    let source = database(
        &dir,
        "vimusic.db",
        &format!(
            "CREATE TABLE Song (id TEXT, title TEXT, artistsText TEXT, durationText TEXT, thumbnailUrl TEXT, likedAt INTEGER, totalPlayTimeMs INTEGER,
                podcastBrowseId TEXT, album TEXT);
            CREATE TABLE Artist (id TEXT, name TEXT, thumbnailUrl TEXT, timestamp INTEGER, bookmarkedAt INTEGER);
            CREATE TABLE Album (id TEXT, title TEXT, thumbnailUrl TEXT, year TEXT, bookmarkedAt INTEGER);
            CREATE TABLE SongArtistMap (songId TEXT, artistId TEXT); CREATE TABLE SongAlbumMap (songId TEXT, albumId TEXT, position INTEGER);
            CREATE TABLE Playlist (id INTEGER PRIMARY KEY, name TEXT, browseId TEXT);
            CREATE TABLE SongPlaylistMap (songId TEXT, playlistId INTEGER, position INTEGER);
            CREATE TABLE Event (id INTEGER PRIMARY KEY, songId TEXT, timestamp INTEGER, playTime INTEGER);
            INSERT INTO Song VALUES ('{A}','Liked','A, B','3:25',NULL,1700000000000,1000,NULL,NULL),('{B}','Disliked','C','1:02:03',NULL,-1,0,'MPSPshow','Show');
            INSERT INTO Artist VALUES ('UC1','Artist A',NULL,0,1700000000000); INSERT INTO Album VALUES ('MPREb1','Album',NULL,'2019',NULL);
            INSERT INTO SongArtistMap VALUES ('{A}','UC1'); INSERT INTO SongAlbumMap VALUES ('{A}','MPREb1',0);
            INSERT INTO Playlist VALUES (1,'Mine',NULL),(2,'Imported','VLPLimported');
            INSERT INTO SongPlaylistMap VALUES ('{B}',1,1),('{A}',1,0);
            INSERT INTO Event VALUES (1,'{A}',1700000100000,1000);"
        ),
    );
    let library = load(&source).unwrap();
    assert_eq!(library.app, ForeignApp::ViMusic);
    let liked = find(&library, A);
    assert_eq!(
        (
            liked.liked,
            liked.duration,
            liked.album.as_deref(),
            liked.artists[0].id.as_deref()
        ),
        (true, Some(205), Some("Album"), Some("UC1"))
    );
    let other = find(&library, B);
    assert_eq!(
        (
            other.liked,
            other.episode,
            other.duration,
            other.album.as_deref(),
            other.artists[0].name.as_str()
        ),
        (false, true, Some(3723), Some("Show"), "C")
    );
    let lists: Vec<_> = library
        .playlists
        .iter()
        .map(|p| (p.name.as_str(), p.remote.as_deref(), p.songs.len()))
        .collect();
    assert_eq!(
        lists,
        [("Mine", None, 2), ("Imported", Some("PLimported"), 0)]
    );
    assert!(
        library
            .playlists
            .iter()
            .all(|p| p.local_copy && p.editable && p.source.is_some())
    );
    assert_eq!((library.artists.len(), library.albums.len()), (1, 0));
    assert_eq!(library.plays[0].heard_ms, 1000);
}

#[test]
fn kreate_vecchio() {
    let dir = tempfile::tempdir().unwrap();
    let source = database(
        &dir,
        "data.db",
        &format!(
            "CREATE TABLE songs (id TEXT, title TEXT, artists TEXT, duration TEXT, thumbnail_url TEXT, liked_at INTEGER, total_playtime INTEGER, is_explicit INTEGER, is_local INTEGER);
            CREATE TABLE playlists (name TEXT, browse_id TEXT, editable INTEGER, id INTEGER PRIMARY KEY);
            CREATE TABLE song_playlist_map (song_id TEXT, playlist_id INTEGER, position INTEGER);
            CREATE TABLE playback_history (song_id TEXT, created_at INTEGER, time_spent INTEGER, id INTEGER PRIMARY KEY);
            INSERT INTO songs VALUES ('{A}','Song','Someone','4:00',NULL,1700000000000,240000,1,0);
            INSERT INTO playlists VALUES ('Synced','VLPLsynced',1,1); INSERT INTO song_playlist_map VALUES ('{A}',1,0);
            INSERT INTO playback_history VALUES ('{A}',1700000200000,240000,1);"
        ),
    );
    let library = load(&source).unwrap();
    assert_eq!(library.app, ForeignApp::Kreate);
    let song = find(&library, A);
    assert_eq!(
        (song.liked, song.explicit, song.duration, song.play_ms),
        (true, true, Some(240), 240_000)
    );
    let list = &library.playlists[0];
    assert_eq!(
        (list.remote.as_deref(), list.editable, list.local_copy),
        (Some("PLsynced"), true, false)
    );
    assert_eq!(library.plays[0].heard_ms, 240_000);
}

#[test]
fn kreate_prende_solo_il_profilo_in_uso() {
    let dir = tempfile::tempdir().unwrap();
    let source = database(
        &dir,
        "kreate.db",
        &format!(
            "CREATE TABLE user (id TEXT, active_since INTEGER, last_seen INTEGER);
            CREATE TABLE song (id TEXT, origin TEXT, name TEXT, duration INTEGER, thumbnail TEXT, is_explicit INTEGER, album_id TEXT);
            CREATE TABLE user_song (user_id TEXT, song_id TEXT, name TEXT, artists TEXT, thumbnail TEXT, liked_at INTEGER);
            CREATE TABLE artist (id TEXT, origin TEXT, name TEXT, thumbnail TEXT);
            CREATE TABLE album (id TEXT, origin TEXT, name TEXT, thumbnail TEXT, year INTEGER);
            CREATE TABLE user_artist (user_id TEXT, artist_id TEXT, name TEXT, thumbnail TEXT, follow_since INTEGER);
            CREATE TABLE user_album (user_id TEXT, album_id TEXT, name TEXT, thumbnail TEXT, bookmarked_at INTEGER);
            CREATE TABLE song_artist_map (song_id TEXT, artist_id TEXT);
            CREATE TABLE user_playlist (user_id TEXT, playlist_id INTEGER, name TEXT, origin TEXT, remote_id TEXT);
            CREATE TABLE song_playlist_map (playlist_id INTEGER, song_id TEXT, position INTEGER);
            CREATE TABLE playback_history (id INTEGER, user_id TEXT, song_id TEXT, created_at INTEGER, time_spent INTEGER);
            INSERT INTO user VALUES ('old',1,2),('current',3,NULL);
            INSERT INTO song VALUES ('{A}','YOUTUBE','Song',180,NULL,1,'MPREalbum'),('{B}','LOCAL','File',90,NULL,0,NULL),('{C}','YOUTUBE','Second',120,NULL,0,NULL);
            INSERT INTO user_song VALUES ('old','{A}','Private',NULL,NULL,-1),('current','{A}','Mine',NULL,NULL,1234);
            INSERT INTO artist VALUES ('UCartist','YOUTUBE','Artist',NULL);
            INSERT INTO user_artist VALUES ('old','UCartist','Private',NULL,100),('current','UCartist',NULL,NULL,200);
            INSERT INTO song_artist_map VALUES ('{A}','UCartist'); INSERT INTO album VALUES ('MPREalbum','YOUTUBE','Record',NULL,2025);
            INSERT INTO user_album VALUES ('current','MPREalbum',NULL,NULL,300);
            INSERT INTO user_playlist VALUES ('old',1,'Private','LOCAL',NULL),('current',2,'List','YOUTUBE','VLPLlist'),('current',3,'Mix','LOCAL',NULL),('current',4,'Mix','LOCAL',NULL);
            INSERT INTO song_playlist_map VALUES (2,'{A}',0),(3,'{A}',0),(3,'{C}',1),(4,'{C}',0),(4,'{A}',1);
            INSERT INTO playback_history VALUES (1,'old','{A}',3000,10),(2,'current','{A}',4000,45);"
        ),
    );
    let library = load(&source).unwrap();
    let song = find(&library, A);
    assert_eq!(
        (
            song.title.as_str(),
            song.liked,
            song.artists[0].name.as_str(),
            song.album.as_deref()
        ),
        ("Mine", true, "Artist", Some("Record"))
    );
    assert_eq!((library.artists[0].at, library.albums[0].at), (200, 300));
    assert_eq!(
        library.plays,
        [ForeignPlay {
            song: A.into(),
            at: 4000,
            heard_ms: 45_000
        }]
    );
    let data = Data::in_memory().unwrap();
    let mine = data.create_playlist("Mix", &[]).unwrap();
    for _ in 0..2 {
        data.import_library(&source).unwrap();
        // Quella con lo stesso nome non è per forza la stessa.
        assert!(members(&data, &mine).is_empty());
        assert_eq!(
            all_members(&data),
            [
                vec![],
                vec![A.to_owned()],
                vec![A.into(), C.into()],
                vec![C.into(), A.into()]
            ]
        );
    }
}

#[test]
fn simpmusic_vecchio_con_copie_omonime() {
    let dir = tempfile::tempdir().unwrap();
    let source = database(
        &dir,
        "legacy.db",
        &format!(
            r#"CREATE TABLE song (videoId TEXT, title TEXT, liked INTEGER, artistName TEXT, durationSeconds INTEGER, duration TEXT, videoType TEXT);
            CREATE TABLE local_playlist (id INTEGER, title TEXT, tracks TEXT, thumbnail TEXT, youtubePlaylistId TEXT);
            INSERT INTO song VALUES ('{A}','Video',0,NULL,0,'3:30','MUSIC_VIDEO_TYPE_OMV'),('{B}','Song',0,NULL,180,NULL,NULL);
            INSERT INTO local_playlist VALUES (1,'Mix','["{A}","{A}"]','https://img/cover','VLPLmix'),(2,'Mix','["{B}","{A}"]',NULL,'VLPLother'),
                (3,'Mix','["{B}"]',NULL,NULL),(4,'Mix','["{A}","{B}"]',NULL,'VLPLmix'),(5,'Mix','["{A}"]',NULL,NULL);"#
        ),
    );
    let mut library = load(&source).unwrap();
    let video = find(&library, A);
    assert_eq!((video.duration, video.video), (Some(210), true));
    let data = Data::in_memory().unwrap();
    for _ in 0..2 {
        data.merge(&library).unwrap();
        library.playlists.reverse();
        let lists = [vec![A], vec![A, A], vec![A, B], vec![B], vec![B, A]];
        assert_eq!(all_members(&data), lists);
    }
    assert!(
        data.playlists(true)
            .unwrap()
            .iter()
            .all(|p| p.editable && p.remote_id.is_none())
    );
}

#[test]
fn simpmusic_in_archivio() {
    let dir = tempfile::tempdir().unwrap();
    let source = database(
        &dir,
        "Music Database",
        &format!(
            r#"CREATE TABLE song (videoId TEXT, albumId TEXT, albumName TEXT, artistId TEXT, artistName TEXT, durationSeconds INTEGER, thumbnails TEXT,
                title TEXT, videoType TEXT, liked INTEGER, totalPlayTime INTEGER, favoriteAt INTEGER);
            CREATE TABLE local_playlist (id INTEGER PRIMARY KEY, title TEXT, youtubePlaylistId TEXT, tracks TEXT);
            CREATE TABLE pair_song_local_playlist (id INTEGER PRIMARY KEY, playlistId INTEGER, songId TEXT, position INTEGER);
            CREATE TABLE playback_event (eventId INTEGER PRIMARY KEY, timestamp INTEGER, videoId TEXT, listenedSecond INTEGER);
            CREATE TABLE playlist (id TEXT, description TEXT, thumbnails TEXT, title TEXT, tracks TEXT, liked INTEGER);
            CREATE TABLE artist (channelId TEXT, name TEXT, thumbnails TEXT, followed INTEGER, followedAt INTEGER);
            INSERT INTO song VALUES ('{A}','MPREb1','Album','["UC1",null]','["First","Second"]',180,'https://img/a','Song','MUSIC_VIDEO_TYPE_ATV',1,7,1700000000000);
            INSERT INTO local_playlist VALUES (1,'Local',NULL,NULL); INSERT INTO pair_song_local_playlist VALUES (1,1,'{A}',0);
            INSERT INTO playback_event VALUES (1,1700000300000,'{A}',120);
            INSERT INTO playlist VALUES ('VLPLsaved','','','Saved','["{A}"]',1); INSERT INTO artist VALUES ('UC1','First',NULL,1,1700000000000);"#
        ),
    );
    let bytes = std::fs::read(&source).unwrap();
    let zip = archive(
        &dir,
        &[
            ("settings.preferences_pb", &[1, 2, 3]),
            ("exoplayer_internal.db", b"SQLite format 3\0 finto"),
            ("Music Database", &bytes),
        ],
    );
    let library = load(&zip).unwrap();
    let song = find(&library, A);
    assert_eq!(
        song.artists,
        [
            ArtistRef {
                id: Some("UC1".into()),
                name: "First".into()
            },
            ArtistRef {
                id: None,
                name: "Second".into()
            }
        ]
    );
    // Il contatore di SimpMusic non è un tempo.
    assert_eq!((song.play_ms, song.video), (0, false));
    let data = Data::in_memory().unwrap();
    let summary = data.import_library(&zip).unwrap();
    assert_eq!((summary.likes.len(), summary.playlists), (1, 2));
    assert_eq!(data.song(A).unwrap().unwrap().play_ms, 120_000);
    assert!(data.playlist("PLsaved").unwrap().is_some());
    assert_eq!(data.saved_artists(true).unwrap()[0].at, 1_700_000_000_000);
}

#[test]
fn bitchord() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("copia.json");
    let json = r#"{"app":"bitchord","version":1,"settings":{},"listening":[
        {"month":"2025-02","tracks":[{"id":"aaaaaaaaaaa","title":"New title","ms":32000,"last":1738454400000,"plays":2},
            {"id":"bbbbbbbbbbb","title":"Episode","podcast":true,"ms":5000},{"id":"local:/file","title":"Offline","ms":6000,"last":1738454400000}]},
        {"month":"2025-01","tracks":[{"id":"aaaaaaaaaaa","title":"Old title","artist":"Singer","artistId":"UCsinger","album":"Album",
            "ms":123000,"last":1735776000000}]}]}"#;
    let data = Data::in_memory().unwrap();
    let load = |text: &str| {
        std::fs::write(&path, text).unwrap();
        data.import_library(&path)
    };
    for (from, to) in [
        ("bitchord", "other"),
        ("\"version\":1", "\"version\":2"),
        ("2025-02", "2025-01"),
    ] {
        assert!(matches!(
            load(&json.replace(from, to)),
            Err(BackupError::Unknown)
        ));
    }
    let summary = load(json).unwrap();
    assert_eq!(
        (summary.songs, summary.plays, summary.likes.len()),
        (2, 2, 0)
    );
    let song = data.song(A).unwrap().unwrap();
    assert_eq!(
        (
            song.song.title.as_str(),
            song.song.artists[0].name.as_str(),
            song.play_ms
        ),
        ("New title", "Singer", 155_000)
    );
    assert!(data.song(B).unwrap().unwrap().song.is_podcast());
    assert_eq!(load(json).unwrap().plays, 0);
    assert_eq!(data.song(A).unwrap().unwrap().play_ms, 155_000);
}

#[test]
fn bitchord_e_derivate_con_playlist() {
    let lists = r#"[{"id":"list","title":"Mix","songs":[{"videoId":"bbbbbbbbbbb","title":"Second","durationText":"1:30","isVideo":true},
        {"videoId":"aaaaaaaaaaa","title":"First"},{"videoId":"local:42","title":"Offline"}]},
        {"id":"other","title":"Mix","songs":[{"videoId":"aaaaaaaaaaa","title":"First"},{"videoId":"bbbbbbbbbbb","title":"Second"}]}]"#;
    let bitchard = format!(
        r#"{{"app":"bitchard","version":1,"listening":[{{"month":"2025-02","tracks":[{{"id":"{A}","title":"Played","ms":42000,"last":1}}]}}],
        "playlists":{lists},"favorites":[{{"videoId":"{A}","title":"First","albumName":"Record"}}]}}"#
    );
    let mut library = bitchord::read(bitchard.as_bytes()).unwrap();
    let song = find(&library, A);
    assert_eq!(
        (song.liked, song.play_ms, song.album.as_deref()),
        (true, 42_000, Some("Record"))
    );
    assert_eq!(find(&library, B).duration, Some(90));
    let sonara = format!(
        r#"{{"app":"bitchord","version":1,"listening":[],"localPlaylists":{}}}"#,
        serde_json::to_string(lists).unwrap()
    );
    assert!(bitchord::read(sonara.replace("other", "list").as_bytes()).is_none());
    let data = Data::in_memory().unwrap();
    data.merge(&library).unwrap();
    library.playlists.reverse();
    // Il nome è cambiato, ma sono sempre loro.
    library
        .playlists
        .iter_mut()
        .for_each(|p| p.name = "Renamed".into());
    data.merge(&library).unwrap();
    assert_eq!(all_members(&data), [[A, B], [B, A]]);
    data.merge(&bitchord::read(sonara.as_bytes()).unwrap())
        .unwrap();
    assert_eq!(data.playlists(true).unwrap().len(), 4);
    let auden = bitchard
        .replace("bitchard", "auden")
        .replace("\"version\":1", "\"version\":2");
    assert_eq!(bitchord::read(auden.as_bytes()).unwrap().plays.len(), 1);
}

fn companions() -> Vec<(&'static str, &'static [u8])> {
    vec![
        (
            "files/library/prism.json",
            br#"{"lists":[{"id":"prism:mine","title":"My Prism list","description":"A personal collection",
            "createdAt":1700000000000,"updatedAt":1700000001000,"songs":[
                {"id":"ddddddddddd","title":"Playlist only","artists":[{"name":"JSON artist","id":"UCjson"}],"explicit":true,"isUpload":true},
                {"id":"aaaaaaaaaaa","title":"Liked track"},{"id":"local:42","title":"Local track"},{"id":"fffffffffff","title":"Live station","isLive":true}]},
            {"id":"prism:empty","title":"Empty list","songs":[]}],"albums":[{"id":"MPRE_saved","title":"Saved album","savedAt":1700000000000}]}"#,
        ),
        (
            "files/offline/library.json",
            br#"{"playlists":[{"kind":"playlist","id":"VLPLsaved","title":"Remote list","thumbnail":"https://example.test/list.jpg"},
            {"kind":"playlist","id":"LM","title":"Likes"},{"kind":"playlist","id":"RDmix","title":"Mix","isMix":true},{"kind":"podcast","id":"MPSPshow","title":"Show"}],
            "albums":[{"kind":"album","id":"MPRE_remote","title":"Remote album"}],
            "artists":[{"kind":"artist","id":"UCfollowed","title":"Followed artist"},{"kind":"artist","id":"UCstarred","title":"Star & Artist"}]}"#,
        ),
        (
            "files/offline/pages/VLPLsaved.json",
            br#"{"id":"PLsaved","album":false,"owned":true,"songs":[{"id":"eeeeeeeeeee","title":"Episode","isEpisode":true},{"id":"bbbbbbbbbbb","title":"History track"}]}"#,
        ),
        (
            "files/offline/pages/PLnotSaved.json",
            br#"{"id":"PLnotSaved","songs":[{"id":"ggggggggggg","title":"Unrelated cache"}]}"#,
        ),
        (
            "shared_prefs/artist_prefs.xml",
            br#"<map><string name="favorites">[{"id":"UCstarred","name":"Star &amp; Artist","at":1700000000000}]</string></map>"#,
        ),
        ("files/library/../../prism.json", b"{broken"),
        ("other/prism.json", b"{broken"),
    ]
}

fn prism_archive(dir: &TempDir, extra: &[(&str, &[u8])]) -> PathBuf {
    let source = dir.path().join("source.db");
    if !source.exists() {
        database(dir, "source.db", include_str!("prove/prism.sql"));
    }
    let bytes = std::fs::read(source).unwrap();
    let mut entries: Vec<(&str, &[u8])> = vec![("databases/prism.db", &bytes)];
    entries.extend(extra);
    archive(dir, &entries)
}

#[test]
fn prism_con_i_suoi_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = prism_archive(&dir, &companions());
    let data = Data::in_memory().unwrap();
    let summary = data.import_library(&path).unwrap();
    assert_eq!(summary.app, ForeignApp::Prism);
    assert_eq!(
        (
            summary.songs,
            summary.likes.len(),
            summary.playlists,
            summary.plays,
            summary.skipped
        ),
        (4, 1, 3, 3, 3)
    );
    let liked = data.song(A).unwrap().unwrap();
    assert_eq!(
        (liked.play_ms, liked.liked_at),
        (120_000, Some(1_700_000_000_000))
    );
    assert_eq!(liked.song.artists[0].name, "Comma, Artist");
    assert!(data.song(C).unwrap().is_none() && data.song("ggggggggggg").unwrap().is_none());
    let lists = data.playlists(true).unwrap();
    let mine = lists.iter().find(|p| p.name == "My Prism list").unwrap();
    assert_eq!(
        (mine.description.as_deref(), mine.created_at),
        (Some("A personal collection"), 1_700_000_000_000)
    );
    assert_eq!(members(&data, &mine.id), ["ddddddddddd", A]);
    let remote = data.playlist("PLsaved").unwrap().unwrap();
    assert!(remote.editable);
    assert_eq!(members(&data, &remote.id), ["eeeeeeeeeee", B]);
    let artists = data.saved_artists(true).unwrap();
    assert_eq!(artists.len(), 2);
    let star = artists.iter().find(|a| a.at == 1_700_000_000_000).unwrap();
    assert!(matches!(&star.item, SavedItem::Artist(a) if a.title == "Star & Artist"));
    assert_eq!(data.saved_albums(true).unwrap().len(), 2);
    let again = data.import_library(&path).unwrap();
    assert_eq!((again.likes.len(), again.plays), (0, 0));
    assert_eq!(data.playlists(true).unwrap().len(), 3);
}

#[test]
fn prism_rovinato_non_porta_mezza_libreria() {
    let dir = tempfile::tempdir().unwrap();
    let data = Data::in_memory().unwrap();
    let big = vec![b' '; MAX_COMPANION as usize + 1];
    let external = br#"<!DOCTYPE map [<!ENTITY x SYSTEM "file:///nessuno">]><map><string name="favorites">&x;</string></map>"#;
    for (name, bad) in [
        ("files/library/prism.json", b"{broken".as_slice()),
        ("files/library/prism.json", &big),
        ("shared_prefs/artist_prefs.xml", external),
    ] {
        assert!(
            data.import_library(&prism_archive(&dir, &[(name, bad)]))
                .is_err()
        );
        assert!(data.song(A).unwrap().is_none());
    }
    // I preferiti illeggibili invece si saltano.
    let path = prism_archive(&dir, &[("shared_prefs/artist_prefs.xml", b"<map>")]);
    assert_eq!(data.import_library(&path).unwrap().songs, 2);
}

#[test]
fn preferiti_di_prism() {
    let read = |xml: &str| prism::favorites(xml, 1).unwrap().remove(0);
    let numeric = read(
        "<map><string name=\"favorites\">&#91;{\"id\":\"UC&amp;1\",\"name\":\"Artist &#x1F3B5;\"}&#93;</string></map>",
    );
    assert_eq!(
        (numeric.id.as_str(), numeric.name.as_str()),
        ("UC&1", "Artist \u{1F3B5}")
    );
    let mixed = read(
        r#"<map><string name="favorites">[{"id":"UCm","name":"Artist <![CDATA[</string>]]> Name","thumbnail":null}]</string></map>"#,
    );
    assert_eq!(
        (mixed.name.as_str(), mixed.thumbnail),
        ("Artist </string> Name", None)
    );
}

#[test]
fn legge_anche_il_giornale_wal() {
    let dir = tempfile::tempdir().unwrap();
    let source = database(&dir, "source.db", include_str!("prove/prism.sql"));
    let c = Connection::open(&source).unwrap();
    c.execute_batch(&format!(
        "PRAGMA journal_mode = WAL; PRAGMA wal_autocheckpoint = 0; UPDATE songs SET title = 'Dal WAL' WHERE id = '{A}';"
    ))
    .unwrap();
    let wal = std::fs::read(dir.path().join("source.db-wal")).unwrap();
    let path = prism_archive(&dir, &[("databases/prism.db-wal", &wal)]);
    let data = Data::in_memory().unwrap();
    data.import_library(&path).unwrap();
    assert_eq!(data.song(A).unwrap().unwrap().song.title, "Dal WAL");
}

#[test]
fn i_file_sconosciuti_non_passano() {
    let dir = tempfile::tempdir().unwrap();
    let data = Data::in_memory().unwrap();
    let other = database(&dir, "x.db", "CREATE TABLE songs (id, title, liked)");
    let text = archive(&dir, &[("notes.txt", b"hello")]);
    for path in [other, text] {
        assert!(matches!(
            data.import_library(&path),
            Err(BackupError::Unknown)
        ));
    }
    assert_eq!(
        (
            duration("0:59"),
            duration("1:02:03"),
            duration("live"),
            duration("-1:00")
        ),
        (Some(59), Some(3723), None, None)
    );
    assert!(data.liked_songs(Sort::Added).unwrap().is_empty());
}
