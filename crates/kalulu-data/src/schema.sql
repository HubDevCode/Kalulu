CREATE TABLE song (
    id TEXT PRIMARY KEY,
    data TEXT NOT NULL,          -- la canzone come la dà il catalogo
    title TEXT NOT NULL,
    artist TEXT NOT NULL,        -- nomi separati da ", "
    album TEXT,
    custom_title TEXT,
    custom_artist TEXT,
    liked_at INTEGER,            -- tutte le date sono millisecondi UTC
    library_at INTEGER,
    downloaded_at INTEGER,
    path TEXT,                   -- file locale o scaricato
    media TEXT,                  -- formato e volume del file
    is_local INTEGER NOT NULL DEFAULT 0,
    play_ms INTEGER NOT NULL DEFAULT 0,
    resume_ms INTEGER,
    played INTEGER NOT NULL DEFAULT 0,
    lyrics_offset INTEGER NOT NULL DEFAULT 0,
    romanize INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX song_liked ON song(liked_at) WHERE liked_at IS NOT NULL;
CREATE INDEX song_library ON song(library_at) WHERE library_at IS NOT NULL;

CREATE TABLE song_artist (
    song_id TEXT NOT NULL REFERENCES song(id) ON DELETE CASCADE,
    artist_id TEXT NOT NULL,     -- il codice, o "nome:" e il nome se non c'è
    name TEXT NOT NULL,
    position INTEGER NOT NULL,
    PRIMARY KEY (song_id, artist_id)
) WITHOUT ROWID;
CREATE INDEX song_artist_artist ON song_artist(artist_id);

-- Album, artisti e podcast salvati.
CREATE TABLE saved (
    kind TEXT NOT NULL,
    id TEXT NOT NULL,
    title TEXT NOT NULL,
    data TEXT NOT NULL,
    saved_at INTEGER NOT NULL,
    PRIMARY KEY (kind, id)
) WITHOUT ROWID;

CREATE TABLE album_song (
    album_id TEXT NOT NULL,
    song_id TEXT NOT NULL REFERENCES song(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (album_id, song_id)
) WITHOUT ROWID;

CREATE TABLE playlist (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    remote_id TEXT UNIQUE,       -- la stessa playlist su YouTube
    source TEXT,                 -- da dove è stata importata
    description TEXT,
    cover TEXT,
    editable INTEGER NOT NULL DEFAULT 1,
    auto_sync INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE TABLE playlist_song (
    id INTEGER PRIMARY KEY,
    playlist_id TEXT NOT NULL REFERENCES playlist(id) ON DELETE CASCADE,
    song_id TEXT NOT NULL REFERENCES song(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    set_video_id TEXT
);
CREATE INDEX playlist_song_playlist ON playlist_song(playlist_id, position);

CREATE TABLE event (
    id INTEGER PRIMARY KEY,
    song_id TEXT NOT NULL REFERENCES song(id) ON DELETE CASCADE,
    at INTEGER NOT NULL,         -- quando è finito l'ascolto
    heard_ms INTEGER NOT NULL,
    source TEXT NOT NULL DEFAULT 'LOCAL',
    remote_token TEXT UNIQUE,
    playlist_id TEXT
);
CREATE INDEX event_song ON event(song_id);
CREATE INDEX event_at ON event(at);

CREATE TABLE related (
    song_id TEXT NOT NULL,
    related_id TEXT NOT NULL REFERENCES song(id) ON DELETE CASCADE,
    PRIMARY KEY (song_id, related_id)
) WITHOUT ROWID;

-- Brani e artisti che non contano nelle statistiche.
CREATE TABLE stat_exclusion (kind TEXT NOT NULL, value TEXT NOT NULL, PRIMARY KEY (kind, value)) WITHOUT ROWID;

CREATE TABLE search_history (query TEXT PRIMARY KEY, at INTEGER NOT NULL);
CREATE TABLE speed_dial (id TEXT PRIMARY KEY, data TEXT NOT NULL, position INTEGER NOT NULL);
CREATE TABLE recognition (id INTEGER PRIMARY KEY, data TEXT NOT NULL, at INTEGER NOT NULL);

-- Piccoli archivi con chiave: testi, abbinamenti Spotify, like in attesa, scrobble da mandare…
CREATE TABLE store (
    space TEXT NOT NULL,
    key TEXT NOT NULL,
    value TEXT NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (space, key)
) WITHOUT ROWID;
