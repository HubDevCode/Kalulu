//! Le operazioni: ricerca, playlist e riproduzione.

use kalulu_lang::tr;
use crate::service::{Fault, Operation, Operations, Permits};
use kalulu_core::{Duplicates, PlaylistError, Playlists};
use kalulu_data::{Data, Playlist};
use kalulu_home::filter::{Filter, Options};
use kalulu_import::{Error as ImportError, Finder, Importer, MAX_TRACKS, Track, parse, video_id};
use kalulu_player::Player;
use kalulu_youtube::pages::Song;
use serde_json::{Map, Value, json};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

type Arguments = Map<String, Value>;
type Outcome = Result<Value, Fault>;

const MAX_RESULTS: i64 = 50;
const CHANGED: &str = "Playback was changed before this request finished, so it was not applied.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Pause,
    Resume,
    Toggle,
    Next,
    Previous,
}

const ACTIONS: [(&str, Action); 5] = [
    ("pause", Action::Pause),
    ("resume", Action::Resume),
    ("toggle", Action::Toggle),
    ("next", Action::Next),
    ("previous", Action::Previous),
];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Now {
    pub song: Option<Song>,
    pub playing: bool,
    pub position_ms: u64,
    /// Zero se non si sa.
    pub duration_ms: u64,
    pub queue_length: usize,
    pub queue_index: Option<usize>,
    pub title: Option<String>,
}

/// Chi suona. Il player va bene da solo; la grafica può metterci in mezzo un altro dispositivo.
pub trait Deck: Send + Sync {
    /// Cambia ogni volta che chi ascolta sceglie qualcosa.
    fn choice(&self) -> u64;
    /// Una coda nuova, se `choice` è ancora uno di `expected`. Restituisce il nuovo `choice`.
    fn play(
        &self,
        songs: Vec<Song>,
        shuffle: bool,
        title: Option<String>,
        expected: Vec<u64>,
    ) -> Option<u64>;
    fn act(&self, action: Action);
    fn now(&self) -> Now;
}

impl Deck for Player {
    fn choice(&self) -> u64 {
        self.settle();
        self.state().choice
    }
    fn play(
        &self,
        songs: Vec<Song>,
        shuffle: bool,
        title: Option<String>,
        expected: Vec<u64>,
    ) -> Option<u64> {
        self.play_if(songs, shuffle, title, expected)
    }
    fn act(&self, action: Action) {
        match action {
            Action::Pause => self.pause(),
            Action::Resume => self.resume(),
            Action::Toggle => self.toggle(),
            Action::Next => self.next(),
            Action::Previous => self.previous(),
        }
    }
    fn now(&self) -> Now {
        self.settle();
        let (state, position) = (self.state(), self.position());
        Now {
            song: state.song.clone(),
            playing: state.playing,
            position_ms: position.ms,
            duration_ms: state.duration_ms,
            queue_length: state.queue.entries().len(),
            queue_index: state.queue.current_index(),
            title: state.title.clone(),
        }
    }
}

pub(crate) struct Api {
    pub list: Vec<Operation>,
    pub data: Data,
    pub finder: Box<dyn Finder>,
    pub importer: Importer,
    pub playlists: Playlists,
    pub deck: Box<dyn Deck>,
    pub filter: Mutex<Options>,
    asked: AtomicU64,
    /// L'ultima richiesta di suonare andata a buon fine, e lo stato che ha lasciato.
    applied: Mutex<(u64, Option<u64>)>,
}

fn internal(error: impl std::fmt::Display) -> Fault {
    Fault::Internal(error.to_string())
}

fn string(arguments: &Arguments, key: &str) -> Option<String> {
    let text = match arguments.get(key)? {
        Value::String(text) => text.trim().to_string(),
        value @ (Value::Number(_) | Value::Bool(_)) => value.to_string(),
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

fn required(arguments: &Arguments, key: &str) -> Result<String, Fault> {
    let missing = || Fault::rejected(format!("Missing required argument: {key}"));
    string(arguments, key).ok_or_else(missing)
}

fn flag(arguments: &Arguments, key: &str) -> bool {
    matches!(arguments.get(key), Some(Value::Bool(true)))
        || arguments.get(key).and_then(Value::as_str) == Some("true")
}

fn tracks(arguments: &Arguments) -> Result<Vec<Track>, Fault> {
    let mut tracks = Vec::new();
    if let Some(listed) = arguments.get("tracks").filter(|t| !t.is_null()) {
        let expected = || Fault::rejected("Expected a tracks array.");
        for track in listed.as_array().ok_or_else(expected)? {
            let expected = || Fault::rejected("Expected a track object.");
            let track = track.as_object().ok_or_else(expected)?;
            let id = string(track, "video_id").and_then(|id| video_id(&id));
            let title = string(track, "title").unwrap_or_default();
            if title.is_empty() && id.is_none() {
                return Err(Fault::rejected(
                    "Each track needs a title or a valid video ID.",
                ));
            }
            tracks.push(Track {
                title,
                artist: string(track, "artist").unwrap_or_default(),
                video_id: id,
                ..Default::default()
            });
        }
    }
    if let Some(text) = string(arguments, "text") {
        // I percorsi scritti nel testo non aprono mai i file di questo computer.
        let parsed = parse(&text, &|_| None);
        let invalid = |_| Fault::rejected("The playlist text is invalid or unsupported.");
        tracks.extend(parsed.map_err(invalid)?);
    }
    if tracks.is_empty() {
        return Err(Fault::rejected("No tracks given. Pass tracks or text."));
    }
    if tracks.len() > MAX_TRACKS {
        let message = format!("Too many tracks; the limit is {MAX_TRACKS}.");
        return Err(Fault::rejected(message));
    }
    Ok(tracks)
}

fn song_json(song: &Song) -> Value {
    let mut out =
        json!({ "video_id": song.id, "title": song.title, "artists": song.artist_names() });
    if let Some(album) = &song.album {
        out["album"] = json!(album.name);
    }
    if let Some(duration) = song.duration {
        out["duration_seconds"] = json!(duration);
    }
    out
}

fn playlist_json(playlist: &Playlist, songs: Option<usize>) -> Value {
    let mut out = json!({ "playlist_id": playlist.id, "name": playlist.name });
    if let Some(songs) = songs {
        out["song_count"] = json!(songs);
    }
    out["editable"] = json!(playlist.editable);
    if let Some(id) = &playlist.remote_id {
        out["youtube_playlist_id"] = json!(id);
    }
    out
}

fn playlist_fault(error: PlaylistError) -> Fault {
    match error {
        PlaylistError::SignedOut => {
            Fault::rejected("Sign in to YouTube Music to create or edit a synced playlist.")
        }
        PlaylistError::ReadOnly => Fault::rejected("The playlist is not editable."),
        PlaylistError::Missing => Fault::rejected("The playlist no longer exists."),
        PlaylistError::OutOfDate => {
            Fault::rejected("The playlist changed on YouTube Music. Try again.")
        }
        e => internal(e),
    }
}

impl Api {
    pub fn new(
        data: Data,
        finder: Box<dyn Finder>,
        importer: Importer,
        playlists: Playlists,
        deck: Box<dyn Deck>,
        filter: Options,
    ) -> Self {
        Self {
            list: operations(),
            data,
            finder,
            importer,
            playlists,
            deck,
            filter: Mutex::new(filter),
            asked: AtomicU64::new(0),
            applied: Mutex::default(),
        }
    }

    fn search_songs(&self, arguments: &Arguments) -> Outcome {
        let query = required(arguments, "query")?;
        let limit = arguments.get("limit").and_then(Value::as_i64);
        let limit = limit.unwrap_or(10).clamp(1, MAX_RESULTS) as usize;
        let failed = |_| Fault::rejected("YouTube Music search failed.");
        let songs = self.finder.search(&query).map_err(failed)?;
        let songs = self.filter()?.songs(songs);
        Ok(songs.iter().take(limit).map(song_json).collect())
    }

    fn filter(&self) -> Result<Filter, Fault> {
        let options = self.filter.lock().unwrap().clone();
        Filter::load(&self.data, options).map_err(internal)
    }

    fn list_playlists(&self) -> Outcome {
        let all = self.data.playlists(false).map_err(internal)?;
        let row = |p: &Playlist| playlist_json(p, Some(p.song_count as usize));
        Ok(all.iter().map(row).collect())
    }

    fn find(&self, id: &str) -> Result<Playlist, Fault> {
        let missing = || {
            let hint = "Use list_playlists to find one.";
            Fault::rejected(format!("No playlist with ID {id}. {hint}"))
        };
        let found = self.data.playlist(id).map_err(internal)?;
        found.ok_or_else(missing)
    }

    fn playlist_songs(&self, playlist: &Playlist) -> Result<Vec<Song>, Fault> {
        let stored = self.data.playlist_songs(&playlist.id).map_err(internal)?;
        match &playlist.remote_id {
            // Una playlist seguita ma mai aperta qui non ha ancora i suoi brani.
            Some(remote) if stored.is_empty() => {
                let (_, _, songs) = self.finder.playlist(remote).map_err(internal)?;
                Ok(songs)
            }
            _ => Ok(stored.into_iter().map(|e| e.song).collect()),
        }
    }

    fn get_playlist(&self, arguments: &Arguments) -> Outcome {
        let playlist = self.find(&required(arguments, "playlist_id")?)?;
        let songs = self.playlist_songs(&playlist)?;
        Ok(json!({
            "playlist": playlist_json(&playlist, Some(songs.len())),
            "songs": songs.iter().map(song_json).collect::<Value>(),
        }))
    }

    /// I brani trovati, e quelli che su YouTube Music non ci sono.
    fn resolve(&self, tracks: &[Track]) -> Result<(Vec<Song>, Value), Fault> {
        let found = self.importer.resolve(tracks).map_err(|e| match e {
            ImportError::SearchFailed => Fault::rejected("YouTube Music search failed."),
            e => internal(e),
        })?;
        let missing = tracks.iter().zip(&found).filter(|(_, s)| s.is_none());
        let missing = missing.map(|(track, _)| {
            let mut out = json!({ "title": track.title, "artist": track.artist });
            if let Some(id) = &track.video_id {
                out["video_id"] = json!(id);
            }
            out
        });
        let missing = missing.collect();
        let songs: Vec<Song> = found.into_iter().flatten().collect();
        if songs.is_empty() {
            let message = "None of the tracks matched a song on YouTube Music.";
            return Err(Fault::rejected(message));
        }
        Ok((songs, missing))
    }

    fn create_playlist(&self, arguments: &Arguments) -> Outcome {
        let name = required(arguments, "name")?;
        let tracks = tracks(arguments)?;
        let on_youtube = flag(arguments, "sync_to_youtube");
        if on_youtube && !self.playlists.is_signed_in() {
            return Err(playlist_fault(PlaylistError::SignedOut));
        }
        let (songs, missing) = self.resolve(&tracks)?;
        let new = self.playlists.create(&name, &[], on_youtube);
        let id = new.map_err(playlist_fault)?.playlist;
        let added = self
            .playlists
            .add(&id, &songs, Duplicates::Add, |_, _| true);
        let playlist = playlist_json(&self.find(&id)?, None);
        match added {
            Ok(added) => Ok(json!({
                "playlist": playlist,
                "added_songs": added.entries.len(),
                "unmatched_tracks": missing,
            })),
            Err(_) => {
                // La playlist c'è: chi ha chiesto deve sapere quale, per non crearne un'altra.
                let done = self.data.playlist_songs(&id).map_err(internal)?.len();
                let message = "The playlist was created but only some songs were added. Use add_to_playlist with this playlist_id for the rest.";
                let details = [
                    ("playlist".to_string(), playlist),
                    ("added_songs".into(), json!(done)),
                    (
                        "failed_songs".into(),
                        json!(songs.len().saturating_sub(done)),
                    ),
                ];
                Err(Fault::Rejected(message.into(), Map::from_iter(details)))
            }
        }
    }

    fn add_to_playlist(&self, arguments: &Arguments) -> Outcome {
        let playlist = self.find(&required(arguments, "playlist_id")?)?;
        if !playlist.editable {
            let message = format!("Playlist {} is not editable.", playlist.id);
            return Err(Fault::rejected(message));
        }
        let (songs, missing) = self.resolve(&tracks(arguments)?)?;
        let playlist = self.find(&playlist.id)?;
        let new = self.importer.only_new(&playlist.id, songs);
        let added = self
            .playlists
            .add(
                &playlist.id,
                &new.map_err(internal)?,
                Duplicates::Add,
                |_, _| true,
            )
            .map_err(playlist_fault)?;
        Ok(json!({
            "playlist": playlist_json(&playlist, None),
            "added_songs": added.entries.len(),
            "unmatched_tracks": missing,
        }))
    }

    fn songs_of(&self, ids: &[String]) -> Result<Vec<Song>, Fault> {
        let mut known = Vec::new();
        for id in ids {
            let song = self.data.song(id).map_err(internal)?;
            known.extend(song.map(|s| s.song));
        }
        let is_known = |id: &&str| known.iter().any(|s| s.id == *id);
        let missing: Vec<&str> = ids
            .iter()
            .map(String::as_str)
            .filter(|id| !is_known(id))
            .collect();
        if !missing.is_empty() {
            known.extend(self.finder.songs(&missing).map_err(internal)?);
        }
        let find = |id: &String| known.iter().find(|s| s.id == *id).cloned();
        Ok(ids.iter().filter_map(find).collect())
    }

    fn play(&self, arguments: &Arguments) -> Outcome {
        let list = string(arguments, "playlist_id");
        let ids = arguments.get("video_ids").and_then(Value::as_array);
        let ids: Vec<String> = ids
            .into_iter()
            .flatten()
            .filter_map(|id| Some(id.as_str()?.trim().to_string()))
            .filter(|id| !id.is_empty())
            .collect();
        if list.is_none() && ids.is_empty() {
            return Err(Fault::rejected("Pass playlist_id or video_ids."));
        }
        // Mentre si cercano i brani la musica di prima continua.
        let request = self.asked.fetch_add(1, Ordering::Relaxed) + 1;
        let before = self.deck.choice();
        let (songs, title) = match list {
            Some(id) => {
                let playlist = self.find(&id)?;
                (self.playlist_songs(&playlist)?, Some(playlist.name))
            }
            None => (self.songs_of(&ids)?, None),
        };
        let mut songs = self.filter()?.songs(songs);
        songs.retain(|s| !s.unavailable);
        if songs.is_empty() {
            return Err(Fault::rejected("There are no playable songs."));
        }
        let count = songs.len();
        let mut applied = self.applied.lock().unwrap();
        // Nel frattempo può aver cambiato la coda solo una richiesta partita prima di questa.
        let expected = [Some(before), applied.1].into_iter().flatten().collect();
        let shuffle = flag(arguments, "shuffle");
        let new = if request > applied.0 {
            self.deck.play(songs, shuffle, title, expected)
        } else {
            None
        };
        let new = new.ok_or_else(|| Fault::rejected(CHANGED))?;
        *applied = (request, Some(new));
        Ok(json!({ "queued_songs": count }))
    }

    fn playback_control(&self, arguments: &Arguments) -> Outcome {
        let name = required(arguments, "action")?;
        let action = ACTIONS.iter().find(|(n, _)| *n == name);
        let unknown = || Fault::rejected(format!("Unknown action: {name}"));
        self.deck.act(action.ok_or_else(unknown)?.1);
        self.now_playing()
    }

    fn now_playing(&self) -> Outcome {
        let now = self.deck.now();
        let mut out = json!({});
        if let Some(song) = &now.song {
            out["song"] = song_json(song);
        }
        out["is_playing"] = json!(now.playing);
        out["position_seconds"] = json!(now.position_ms / 1000);
        if now.duration_ms > 0 {
            out["duration_seconds"] = json!(now.duration_ms / 1000);
        }
        out["queue_length"] = json!(now.queue_length);
        out["queue_index"] = json!(now.queue_index.map_or(-1, |i| i as i64));
        if let Some(title) = &now.title {
            out["queue_title"] = json!(title);
        }
        Ok(out)
    }
}

impl Operations for Api {
    fn list(&self) -> &[Operation] {
        &self.list
    }

    fn call(&self, name: &str, arguments: &Arguments, _: Permits) -> Outcome {
        match name {
            "search_songs" => self.search_songs(arguments),
            "list_playlists" => self.list_playlists(),
            "get_playlist" => self.get_playlist(arguments),
            "create_playlist" => self.create_playlist(arguments),
            "add_to_playlist" => self.add_to_playlist(arguments),
            "play" => self.play(arguments),
            "playback_control" => self.playback_control(arguments),
            "now_playing" => self.now_playing(),
            _ => Err(internal(tr("operation without a code"))),
        }
    }
}

fn operations() -> Vec<Operation> {
    let text = |description: &str| json!({ "type": "string", "description": description });
    let flag = |description: &str| json!({ "type": "boolean", "description": description });
    let object = |properties: Value, required: &[&str]| {
        let mut schema = json!({ "type": "object", "properties": properties });
        if !required.is_empty() {
            schema["required"] = json!(required);
        }
        schema
    };
    let operation = |name, description, input| Operation {
        name,
        description,
        input,
    };
    let playlist_id = text("Playlist ID from list_playlists or create_playlist.");
    let playlist_text = text("Playlist text, for example one \"Artist - Title\" per line.");
    let tracks = json!({
        "type": "array",
        "description": "Songs to add. Give a video ID, or a title and artist to match.",
        "items": { "type": "object", "properties": {
            "title": { "type": "string" },
            "artist": { "type": "string" },
            "video_id": { "type": "string" },
        } },
    });
    vec![
        operation(
            "search_songs",
            "Search YouTube Music for songs. Returns video IDs that other tools accept.",
            object(
                json!({
                    "query": text("Search text, for example an artist and song title."),
                    "limit": {
                        "type": "integer",
                        "description": "Maximum number of results, 1 to 50. Defaults to 10.",
                    },
                }),
                &["query"],
            ),
        ),
        operation(
            "list_playlists",
            "List the playlists in the Kalulu library with their IDs and song counts.",
            object(json!({}), &[]),
        ),
        operation(
            "get_playlist",
            "Get the songs saved in a library playlist.",
            object(json!({ "playlist_id": playlist_id }), &["playlist_id"]),
        ),
        operation(
            "create_playlist",
            "Create a library playlist. Songs without a video ID are matched on YouTube Music by title and artist. Pass tracks, text in any format the playlist importer reads (one \"Artist - Title\" per line, CSV, M3U or JSON), or both. Returns the new playlist ID and the songs that could not be matched.",
            object(
                json!({
                    "name": text("Playlist name."),
                    "tracks": tracks,
                    "text": playlist_text,
                    "sync_to_youtube": flag(
                        "Also create the playlist on the signed-in YouTube Music account. Defaults to false.",
                    ),
                }),
                &["name"],
            ),
        ),
        operation(
            "add_to_playlist",
            "Add songs to an editable library playlist. Accepts the same tracks and text as create_playlist.",
            object(
                json!({ "playlist_id": playlist_id, "tracks": tracks, "text": playlist_text }),
                &["playlist_id"],
            ),
        ),
        operation(
            "play",
            "Replace the queue and start playback, either with a library playlist or with a list of video IDs.",
            object(
                json!({
                    "playlist_id": text("Library playlist to play."),
                    "video_ids": {
                        "type": "array",
                        "description": "Video IDs to play in order, used when playlist_id is absent.",
                        "items": { "type": "string" },
                    },
                    "shuffle": flag("Shuffle the songs. Defaults to false."),
                }),
                &[],
            ),
        ),
        operation(
            "playback_control",
            "Control the current playback.",
            object(
                json!({ "action": { "type": "string", "enum": ACTIONS.map(|(name, _)| name) } }),
                &["action"],
            ),
        ),
        operation(
            "now_playing",
            "Get the current song, playback state and queue length.",
            object(json!({}), &[]),
        ),
    ]
}
