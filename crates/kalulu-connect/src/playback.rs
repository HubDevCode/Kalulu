//! Lo stato dell'ascolto che i dispositivi si passano e come lo cambia ogni comando.

use kalulu_youtube::pages::{AlbumRef, ArtistRef, Song, VideoKind};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::Arc;

const ADDED: &str = "metrolist:queue-source:added-manually";
const AUTO_MIX: &str = "metrolist:queue-source:auto-mix";
const RECOMMENDED: &str = "metrolist:queue-source:recommended";
/// Dopo questo punto «precedente» torna all'inizio del brano.
const RESTART_MS: i64 = 3_000;

fn is_off(value: &bool) -> bool {
    !value
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Artist {
    pub id: Option<String>,
    pub name: String,
}

/// Un brano come lo scrive Meld. Quello che qui non serve resta in `rest` e torna indietro uguale.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub title: String,
    pub thumbnail: Option<String>,
    pub artists: Vec<Artist>,
    pub album: Option<Artist>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<i64>,
    #[serde(skip_serializing_if = "is_off")]
    pub is_explicit: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub music_video_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub podcast_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub queue_source_title: Option<String>,
    #[serde(skip_serializing_if = "is_off")]
    pub is_local: bool,
    #[serde(skip_serializing_if = "is_off")]
    pub is_unavailable: bool,
    /// Servono a salvare il brano nell'account: non escono mai da qui.
    #[serde(skip_serializing)]
    pub library_add_token: Option<String>,
    #[serde(skip_serializing)]
    pub library_remove_token: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Track {
    pub fn new(song: &Song, suggested: bool) -> Self {
        Self {
            id: song.id.clone(),
            title: song.title.clone(),
            thumbnail: song.thumbnail.clone(),
            artists: song
                .artists
                .iter()
                .map(|a| Artist {
                    id: a.id.clone(),
                    name: a.name.clone(),
                })
                .collect(),
            album: song.album.as_ref().map(|a| Artist {
                id: a.id.clone(),
                name: a.name.clone(),
            }),
            duration: song.duration.map(i64::from),
            is_explicit: song.explicit,
            music_video_type: song.kind.map(|k| kind_name(k).into()),
            podcast_id: song.podcast_id.clone(),
            queue_source_title: suggested.then(|| RECOMMENDED.into()),
            is_local: is_file_id(&song.id),
            ..Default::default()
        }
    }

    pub fn song(&self) -> Song {
        Song {
            id: self.id.clone(),
            title: self.title.clone(),
            thumbnail: self.thumbnail.clone(),
            artists: self
                .artists
                .iter()
                .map(|a| ArtistRef {
                    id: a.id.clone(),
                    name: a.name.clone(),
                })
                .collect(),
            album: self.album.as_ref().map(|a| AlbumRef {
                id: a.id.clone(),
                name: a.name.clone(),
            }),
            duration: self.duration.and_then(|d| u32::try_from(d).ok()),
            explicit: self.is_explicit,
            kind: self.music_video_type.as_deref().and_then(VideoKind::parse),
            podcast_id: self.podcast_id.clone(),
            unavailable: self.is_unavailable,
            ..Default::default()
        }
    }

    pub fn is_suggested(&self) -> bool {
        matches!(
            self.queue_source_title.as_deref(),
            Some(RECOMMENDED | "Recommended")
        )
    }

    fn is_generated(&self) -> bool {
        self.is_suggested() || self.queue_source_title.as_deref() == Some(AUTO_MIX)
    }

    /// Segna se è un consiglio, come lo dice la nostra coda.
    pub fn suggested(mut self, suggested: bool) -> Self {
        if suggested && !self.is_generated() {
            self.queue_source_title = Some(RECOMMENDED.into());
        } else if !suggested && self.is_generated() {
            self.queue_source_title = Some(ADDED.into());
        }
        self
    }

    fn is_valid(&self) -> bool {
        !self.id.trim().is_empty()
            && self
                .duration
                .is_none_or(|d| (0..=i64::MAX / 1000).contains(&d))
    }

    /// I file di questo computer un altro dispositivo non li può suonare.
    pub fn is_file(&self) -> bool {
        self.is_local || is_file_id(&self.id)
    }

    fn duration_ms(&self) -> i64 {
        self.duration.unwrap_or(0) * 1000
    }
}

fn is_file_id(id: &str) -> bool {
    // Neanche i brani di altri servizi: Meld conosce solo quelli di YouTube.
    kalulu_youtube::elsewhere::is_unknown(id)
}

fn kind_name(kind: VideoKind) -> &'static str {
    match kind {
        VideoKind::Song => "MUSIC_VIDEO_TYPE_ATV",
        VideoKind::Official => "MUSIC_VIDEO_TYPE_OMV",
        VideoKind::User => "MUSIC_VIDEO_TYPE_UGC",
        VideoKind::Live => "MUSIC_VIDEO_TYPE_LIVE",
        VideoKind::Video => "MUSIC_VIDEO_TYPE_VIDEO",
        VideoKind::Podcast => "MUSIC_VIDEO_TYPE_PODCAST_EPISODE",
        VideoKind::Uploaded => "MUSIC_VIDEO_TYPE_PRIVATELY_OWNED_TRACK",
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct QueueState {
    pub displayed_items: Arc<Vec<Track>>,
    pub original_items: Arc<Vec<Track>>,
    pub current_index: i64,
    #[serde(skip_serializing_if = "is_off")]
    pub is_shuffled: bool,
    pub original_indices: Arc<Vec<usize>>,
    #[serde(skip_serializing_if = "is_off")]
    pub recommendations_songs_only: bool,
}

impl Default for QueueState {
    fn default() -> Self {
        Self {
            displayed_items: Arc::default(),
            original_items: Arc::default(),
            current_index: -1,
            is_shuffled: false,
            original_indices: Arc::default(),
            recommendations_songs_only: false,
        }
    }
}

impl QueueState {
    pub fn current(&self) -> Option<&Track> {
        self.displayed_items
            .get(usize::try_from(self.current_index).ok()?)
    }

    pub fn index(&self) -> Option<usize> {
        usize::try_from(self.current_index).ok()
    }

    fn places(&self) -> Arc<Vec<usize>> {
        let straight = self.original_indices.is_empty()
            && !self.is_shuffled
            && self.displayed_items == self.original_items;
        if straight {
            Arc::new((0..self.displayed_items.len()).collect())
        } else {
            self.original_indices.clone()
        }
    }

    /// Gli stessi brani nello stesso ordine, qualunque sia quello attuale.
    pub fn is_same(&self, other: &Self) -> bool {
        let list = |a: &Arc<Vec<Track>>, b: &Arc<Vec<Track>>| Arc::ptr_eq(a, b) || a == b;
        list(&self.displayed_items, &other.displayed_items)
            && list(&self.original_items, &other.original_items)
            && self.is_shuffled == other.is_shuffled
            && self.recommendations_songs_only == other.recommendations_songs_only
            && self.places() == other.places()
    }

    fn is_valid(&self) -> bool {
        let (shown, original) = (&self.displayed_items, &self.original_items);
        let places = &self.original_indices;
        let good_places = places.is_empty()
            || (places.len() == shown.len()
                && places.iter().collect::<HashSet<_>>().len() == shown.len()
                && places
                    .iter()
                    .zip(shown.iter())
                    .all(|(p, song)| original.get(*p) == Some(song)));
        shown.iter().all(Track::is_valid) && good_places && same_songs(shown, original)
    }
}

/// Gli stessi brani lo stesso numero di volte, in qualunque ordine.
fn same_songs(a: &[Track], b: &[Track]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    // Quasi sempre basta il codice per trovarne uno uguale.
    let mut left: HashMap<&str, Vec<&Track>> = HashMap::new();
    a.iter()
        .for_each(|t| left.entry(&t.id).or_default().push(t));
    b.iter().all(|t| {
        let Some(list) = left.get_mut(t.id.as_str()) else {
            return false;
        };
        match list.iter().position(|o| *o == t) {
            Some(i) => {
                list.swap_remove(i);
                true
            }
            None => false,
        }
    })
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Action {
    Play,
    Pause,
    Seek,
    Next,
    Previous,
    Select,
    ReplaceQueue,
    Add,
    PlayNext,
    Remove,
    Move,
    Reorder,
    Clear,
    Shuffle,
    Repeat,
    Speed,
    Pitch,
    Volume,
    RestoreQueue,
    ReplaceCurrent,
}

/// Un comando per il dispositivo che suona. Si usano solo i campi che servono all'azione.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Command {
    pub action: Action,
    #[serde(default)]
    pub songs: Vec<Track>,
    #[serde(default = "minus_one")]
    pub index: i64,
    #[serde(default = "minus_one")]
    pub to_index: i64,
    #[serde(default)]
    pub position_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default = "yes")]
    pub preserve_history: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_mode: Option<RepeatMode>,
    #[serde(default = "one")]
    pub speed: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default = "yes")]
    pub finite: bool,
    #[serde(default)]
    pub indices: BTreeSet<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<QueueState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_track_revision: Option<i64>,
    #[serde(default)]
    pub order: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<f32>,
    #[serde(default)]
    pub preserve_current_track: bool,
    #[serde(default)]
    pub explicit_radio_queue: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_playing: Option<bool>,
    #[serde(default)]
    pub advance_current_to_successor: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub successor_index: Option<usize>,
    #[serde(default)]
    pub recommendations_locked: bool,
    #[serde(default)]
    pub prevent_duplicates: bool,
    #[serde(default)]
    pub songs_only: bool,
    #[serde(default)]
    pub promote_suggestion: bool,
}

fn minus_one() -> i64 {
    -1
}
fn yes() -> bool {
    true
}
fn one() -> f32 {
    1.0
}

impl Command {
    pub fn new(action: Action) -> Self {
        Self {
            action,
            songs: Vec::new(),
            index: -1,
            to_index: -1,
            position_ms: 0,
            enabled: None,
            preserve_history: true,
            repeat_mode: None,
            speed: 1.0,
            pitch: None,
            title: None,
            finite: true,
            indices: BTreeSet::new(),
            queue: None,
            expected_track_revision: None,
            order: Vec::new(),
            volume: None,
            preserve_current_track: false,
            explicit_radio_queue: false,
            start_playing: None,
            advance_current_to_successor: false,
            successor_index: None,
            recommendations_locked: false,
            prevent_duplicates: false,
            songs_only: false,
            promote_suggestion: false,
        }
    }

    pub fn pause() -> Self {
        Self::new(Action::Pause)
    }

    pub fn seek(ms: u64) -> Self {
        Self {
            position_ms: ms as i64,
            ..Self::new(Action::Seek)
        }
    }

    pub fn select(index: usize) -> Self {
        Self {
            index: index as i64,
            ..Self::new(Action::Select)
        }
    }

    /// Ascolta questi brani a partire da `start`. `endless` se poi si va avanti con brani simili.
    pub fn play(songs: &[Song], start: usize, title: Option<String>, endless: bool) -> Self {
        Self {
            songs: songs.iter().map(|s| Track::new(s, false)).collect(),
            index: start as i64,
            title,
            finite: !endless,
            ..Self::new(Action::ReplaceQueue)
        }
    }

    /// Un brano e poi quelli simili.
    pub fn radio(song: &Song) -> Self {
        Self {
            explicit_radio_queue: true,
            ..Self::play(std::slice::from_ref(song), 0, None, true)
        }
    }

    /// Aggiunge in fondo o subito dopo il brano attuale.
    pub fn add(songs: &[Song], next: bool, no_duplicates: bool) -> Self {
        Self {
            songs: songs.iter().map(|s| Track::new(s, false)).collect(),
            prevent_duplicates: no_duplicates,
            ..Self::new(if next { Action::PlayNext } else { Action::Add })
        }
    }

    pub fn move_song(from: usize, to: usize) -> Self {
        Self {
            index: from as i64,
            to_index: to as i64,
            ..Self::new(Action::Move)
        }
    }

    pub fn remove(indices: impl IntoIterator<Item = usize>) -> Self {
        Self {
            indices: indices.into_iter().collect(),
            ..Self::new(Action::Remove)
        }
    }

    pub fn repeat(mode: RepeatMode) -> Self {
        Self {
            repeat_mode: Some(mode),
            ..Self::new(Action::Repeat)
        }
    }

    pub fn volume(volume: f32) -> Self {
        Self {
            volume: Some(volume),
            ..Self::new(Action::Volume)
        }
    }

    pub fn speed(speed: f32) -> Self {
        Self {
            speed,
            ..Self::new(Action::Speed)
        }
    }

    pub fn pitch(pitch: f32) -> Self {
        Self {
            pitch: Some(pitch),
            ..Self::new(Action::Pitch)
        }
    }

    /// Vale solo se la coda è ancora quella che si vedeva.
    pub(crate) fn uses_places(&self) -> bool {
        matches!(
            self.action,
            Action::Select
                | Action::Remove
                | Action::Move
                | Action::Reorder
                | Action::RestoreQueue
                | Action::ReplaceCurrent
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SyncError {
    /// Un altro dispositivo comanda già.
    Conflict,
    /// Nella coda ci sono file che stanno solo qui.
    UnshareableQueue,
    NotAllowed,
    /// Intanto la coda è cambiata.
    StaleQueue,
    Unavailable,
    TooLarge,
    InvalidMessage,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Playback {
    pub queue: QueueState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub repeat_mode: RepeatMode,
    pub playing: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub speed: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch: Option<f32>,
    /// Falso mentre il brano si carica.
    pub ready: bool,
    pub finite: bool,
    pub volume: f32,
    pub explicit_radio_queue: bool,
    pub recommendations_locked: bool,
    pub can_extend_queue: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playback_error: Option<SyncError>,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            queue: QueueState::default(),
            title: None,
            repeat_mode: RepeatMode::Off,
            playing: false,
            position_ms: 0,
            duration_ms: 0,
            speed: 1.0,
            pitch: None,
            ready: false,
            finite: true,
            volume: 1.0,
            explicit_radio_queue: false,
            recommendations_locked: false,
            can_extend_queue: false,
            playback_error: None,
        }
    }
}

fn is_rate(value: f32) -> bool {
    (0.5..=2.0).contains(&value)
}

impl Playback {
    pub(crate) fn has_valid_numbers(&self) -> bool {
        self.position_ms >= 0
            && self.duration_ms >= 0
            && is_rate(self.speed)
            && self.pitch.is_none_or(is_rate)
            && (0.0..=1.0).contains(&self.volume)
            && self.queue.current_index >= -1
            && self.queue.current_index < self.queue.displayed_items.len() as i64
            && (!self.playing || self.queue.current_index >= 0)
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.has_valid_numbers() && self.queue.is_valid()
    }

    pub(crate) fn is_shareable(&self) -> bool {
        !self.queue.displayed_items.iter().any(Track::is_file)
    }

    fn load(&mut self, position: i64, playing: bool) {
        self.position_ms = position.max(0);
        self.duration_ms = self.queue.current().map_or(0, Track::duration_ms);
        self.playing = playing;
        self.ready = false;
    }
}

/// Lo stato di chi suona in un certo momento del suo orologio.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub session_id: String,
    pub revision: i64,
    pub queue_revision: i64,
    pub track_revision: i64,
    pub playback: Playback,
    #[serde(default)]
    pub anchor_time_ms: i64,
    #[serde(default)]
    pub queue_state_id: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SyncKind {
    #[default]
    Attach,
    Transfer,
    Pull,
    State,
    Update,
    Command,
    Release,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncMessage {
    #[serde(rename = "type")]
    pub kind: SyncKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<Snapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<Command>,
    #[serde(default)]
    pub revision: i64,
    #[serde(default)]
    pub queue_revision: i64,
    #[serde(default)]
    pub track_revision: i64,
    #[serde(default = "minus_one")]
    pub index: i64,
    #[serde(default)]
    pub position_ms: i64,
    #[serde(default)]
    pub duration_ms: i64,
    #[serde(default)]
    pub playing: bool,
    #[serde(default = "one")]
    pub speed: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch: Option<f32>,
    #[serde(default)]
    pub repeat_mode: RepeatMode,
    #[serde(default)]
    pub seek: bool,
    #[serde(default = "yes")]
    pub ready: bool,
    #[serde(default = "one")]
    pub volume: f32,
    #[serde(default)]
    pub auto: bool,
    #[serde(default)]
    pub pause: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<SyncError>,
    #[serde(default)]
    pub queue_state_id: String,
    #[serde(default)]
    pub can_extend_queue: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playback_error: Option<SyncError>,
    #[serde(default)]
    pub selection_revision: i64,
}

impl SyncMessage {
    pub fn new(kind: SyncKind) -> Self {
        Self {
            kind,
            session_id: None,
            snapshot: None,
            command: None,
            revision: 0,
            queue_revision: 0,
            track_revision: 0,
            index: -1,
            position_ms: 0,
            duration_ms: 0,
            playing: false,
            speed: 1.0,
            pitch: None,
            repeat_mode: RepeatMode::Off,
            seek: false,
            ready: true,
            volume: 1.0,
            auto: false,
            pause: false,
            error: None,
            queue_state_id: String::new(),
            can_extend_queue: false,
            playback_error: None,
            selection_revision: 0,
        }
    }

    /// Prende il posto di un aggiornamento ancora da mandare, se è cambiata solo la posizione.
    pub(crate) fn replaces(&self, last: &Self) -> bool {
        let same = |m: &Self| Self {
            position_ms: 0,
            duration_ms: 0,
            selection_revision: 0,
            can_extend_queue: false,
            playback_error: None,
            ..m.clone()
        };
        self.kind == SyncKind::Update && !self.seek && !last.seek && same(self) == same(last)
    }
}

/// La coda durante un comando: i brani stanno in `pool`, il resto sono numeri.
struct Line {
    pool: Vec<Track>,
    shown: Vec<usize>,
    original: Vec<usize>,
    current: Option<usize>,
    shuffled: bool,
    songs_only: bool,
}

impl Line {
    fn new(queue: &QueueState) -> Self {
        let shown_items = &queue.displayed_items;
        let known = same_songs(&queue.original_items, shown_items);
        let canonical = if known {
            &queue.original_items
        } else {
            shown_items
        };
        let good = known
            && queue.original_indices.len() == shown_items.len()
            && queue.original_indices.iter().collect::<HashSet<_>>().len() == shown_items.len()
            && queue
                .original_indices
                .iter()
                .zip(shown_items.iter())
                .all(|(p, t)| canonical.get(*p) == Some(t));
        let shown = if good {
            queue.original_indices.to_vec()
        } else {
            let mut places: HashMap<&str, VecDeque<usize>> = HashMap::new();
            for (i, t) in canonical.iter().enumerate() {
                places.entry(&t.id).or_default().push_back(i);
            }
            let mut place = |t: &Track| {
                let list = places.get_mut(t.id.as_str())?;
                let at = list.iter().position(|i| canonical[*i] == *t)?;
                list.remove(at)
            };
            shown_items.iter().filter_map(&mut place).collect()
        };
        let playable = |i: &usize| !canonical[*i].is_unavailable;
        let current = queue.index().and_then(|i| shown.get(i).copied());
        let mut line = Self {
            pool: canonical.to_vec(),
            original: (0..canonical.len()).filter(playable).collect(),
            shown: shown.into_iter().filter(playable).collect(),
            current: current.filter(playable),
            shuffled: queue.is_shuffled,
            songs_only: queue.recommendations_songs_only,
        };
        line.shuffled &= !line.shown.is_empty();
        line
    }

    fn snapshot(&self) -> QueueState {
        let items = |list: &[usize]| Arc::new(list.iter().map(|i| self.pool[*i].clone()).collect());
        let places: HashMap<usize, usize> = self
            .original
            .iter()
            .enumerate()
            .map(|(p, i)| (*i, p))
            .collect();
        QueueState {
            displayed_items: items(&self.shown),
            original_items: items(&self.original),
            current_index: self.index().map_or(-1, |i| i as i64),
            is_shuffled: self.shuffled,
            original_indices: Arc::new(self.shown.iter().map(|i| places[i]).collect()),
            recommendations_songs_only: self.songs_only,
        }
    }

    fn index(&self) -> Option<usize> {
        let current = self.current?;
        self.shown.iter().position(|i| *i == current)
    }

    fn track(&self) -> Option<&Track> {
        self.current.map(|i| &self.pool[i])
    }

    fn put(&mut self, songs: &[Track]) -> Vec<usize> {
        let first = self.pool.len();
        self.pool
            .extend(songs.iter().filter(|s| !s.is_unavailable).cloned());
        (first..self.pool.len()).collect()
    }

    fn set(&mut self, songs: &[Track], start: usize, songs_only: bool) {
        let before = songs
            .iter()
            .take(start)
            .filter(|s| !s.is_unavailable)
            .count();
        self.pool.clear();
        self.shown = self.put(songs);
        self.original = self.shown.clone();
        self.current = self
            .shown
            .get(before.min(self.shown.len().saturating_sub(1)))
            .copied();
        (self.shuffled, self.songs_only) = (false, songs_only);
    }

    /// Toglie i doppioni già in coda e dà quelli da aggiungere.
    fn unique(&mut self, songs: &[Track]) -> Vec<Track> {
        let mut seen: HashSet<&str> = self.track().map(|t| t.id.as_str()).into_iter().collect();
        let new = songs.iter().filter(|s| seen.insert(&s.id)).cloned();
        let new: Vec<Track> = new.collect();
        let ids: HashSet<&str> = songs.iter().map(|s| s.id.as_str()).collect();
        let keep: HashSet<usize> = self
            .shown
            .iter()
            .copied()
            .filter(|i| Some(*i) == self.current || !ids.contains(self.pool[*i].id.as_str()))
            .collect();
        self.shown.retain(|i| keep.contains(i));
        self.original.retain(|i| keep.contains(i));
        new
    }

    fn add(&mut self, songs: &[Track], unique: bool) {
        let songs = if unique {
            self.unique(songs)
        } else {
            songs.to_vec()
        };
        let new = self.put(&songs);
        self.shown.extend(&new);
        self.original.extend(&new);
    }

    fn play_next(&mut self, songs: &[Track], unique: bool) {
        let songs = if unique {
            self.unique(songs)
        } else {
            songs.to_vec()
        };
        let new = self.put(&songs);
        let at = self.index().map_or(0, |i| i + 1);
        let place = if self.shuffled {
            let current = self.current;
            let found = self.original.iter().position(|i| Some(*i) == current);
            found.map_or(0, |i| i + 1)
        } else {
            at
        };
        self.shown.splice(at..at, new.iter().copied());
        self.original.splice(place..place, new);
    }

    fn move_to(&mut self, from: usize, to: usize) {
        let moved = self.shown.remove(from);
        self.shown.insert(to, moved);
        self.settle();
    }

    /// Senza casuale l'ordine mostrato è quello di partenza.
    fn settle(&mut self) {
        if !self.shuffled {
            self.original = self.shown.clone();
        }
    }

    fn remove(&mut self, places: &BTreeSet<usize>, successor: Option<Option<usize>>) {
        let before = self.index();
        let next = successor
            .flatten()
            .filter(|i| !places.contains(i))
            .and_then(|i| self.shown.get(i).copied());
        let gone: HashSet<usize> = places
            .iter()
            .filter_map(|p| self.shown.get(*p))
            .copied()
            .collect();
        self.shown.retain(|i| !gone.contains(i));
        self.original.retain(|i| !gone.contains(i));
        if self.current.is_some_and(|c| gone.contains(&c)) {
            self.current = if successor.is_some() {
                next
            } else {
                let index = before.unwrap_or(0);
                let index = index - places.iter().filter(|p| **p < index).count();
                self.shown
                    .get(index.min(self.shown.len().saturating_sub(1)))
                    .copied()
            };
        }
    }

    fn toggle_shuffle(&mut self, keep_history: bool) {
        if self.shown.is_empty() {
            return;
        }
        let end = self.index().map_or(0, |i| i + 1);
        let mut prefix = if keep_history || self.shuffled {
            self.shown[..end].to_vec()
        } else {
            self.current.into_iter().collect()
        };
        let kept: HashSet<usize> = prefix.iter().copied().collect();
        let rest = self.original.iter().copied().filter(|i| !kept.contains(i));
        self.shuffled = !self.shuffled;
        if self.shuffled {
            let (suggested, mut chosen): (Vec<_>, Vec<_>) =
                rest.partition(|i| self.pool[*i].is_generated());
            fastrand::shuffle(&mut chosen);
            prefix.extend(chosen);
            prefix.extend(suggested);
        } else {
            prefix.extend(rest);
        }
        self.shown = prefix;
        self.settle();
    }
}

/// Che cosa diventa l'ascolto dopo un comando, e se è cominciato un altro brano. `None` se il comando non ha senso.
pub fn reduce(state: &Playback, command: &Command) -> Option<(Playback, bool)> {
    let mut next = state.clone();
    match command.action {
        Action::Play => {
            state.queue.index()?;
            next.playing = true;
        }
        Action::Pause => next.playing = false,
        Action::Seek => {
            state.queue.index().filter(|_| command.position_ms >= 0)?;
            next.position_ms = limit(command.position_ms, state.duration_ms);
        }
        Action::Speed => next.speed = Some(command.speed).filter(|s| is_rate(*s))?,
        Action::Pitch => next.pitch = Some(command.pitch.filter(|p| is_rate(*p))?),
        Action::Volume => next.volume = command.volume.filter(|v| (0.0..=1.0).contains(v))?,
        Action::Repeat => {
            next.repeat_mode = command.repeat_mode.unwrap_or(match state.repeat_mode {
                RepeatMode::Off => RepeatMode::All,
                RepeatMode::All => RepeatMode::One,
                RepeatMode::One => RepeatMode::Off,
            });
        }
        _ => return edit(state, command),
    }
    Some((next, false))
}

fn limit(position: i64, duration: i64) -> i64 {
    if duration > 0 {
        position.min(duration)
    } else {
        position
    }
}

fn edit(state: &Playback, command: &Command) -> Option<(Playback, bool)> {
    let mut line = Line::new(&state.queue);
    let mut next = state.clone();
    let place = |index: i64, line: &Line| {
        usize::try_from(index)
            .ok()
            .filter(|i| *i < line.shown.len())
    };
    let start = command.start_playing.unwrap_or(true);
    let valid = |songs: &[Track]| songs.iter().all(Track::is_valid);
    // Il punto e se suona, quando comincia un altro brano.
    let mut begin: Option<(i64, bool)> = None;
    match command.action {
        Action::Next => {
            let after = line.index().map_or(0, |i| i + 1);
            let first = state.repeat_mode == RepeatMode::All;
            let wanted = line
                .shown
                .get(after)
                .or_else(|| line.shown.first().filter(|_| first));
            if let Some(i) = wanted.copied() {
                line.current = Some(i);
                begin = Some((0, start));
            } else {
                next.playing = false;
            }
        }
        Action::Previous => {
            let index = line.index()?;
            if state.position_ms > RESTART_MS {
                next.position_ms = 0;
            } else {
                let last = line.shown.len() - 1;
                let around = state.repeat_mode == RepeatMode::All;
                let to = index
                    .checked_sub(1)
                    .unwrap_or(if around { last } else { 0 });
                line.current = Some(line.shown[to]);
                begin = Some((0, start));
            }
        }
        Action::Select => {
            let from = place(command.index, &line).filter(|_| command.position_ms >= 0)?;
            let to = match command.to_index {
                -1 => None,
                to => Some(place(to, &line)?),
            };
            let song = &mut line.pool[line.shown[from]];
            if command.promote_suggestion {
                to.filter(|to| *to <= from && song.is_suggested())?;
                *song = song.clone().suggested(false);
            }
            if let Some(to) = to {
                line.move_to(from, to);
            }
            line.current = Some(line.shown[to.unwrap_or(from)]);
            begin = Some((command.position_ms, start));
        }
        Action::ReplaceQueue => {
            let index = usize::try_from(command.index).ok()?;
            let chosen = command.songs.get(index)?;
            if !valid(&command.songs) || command.position_ms < 0 {
                return None;
            }
            let keep = command.preserve_current_track
                && state.ready
                && line.track().is_some_and(|t| t.id == chosen.id);
            line.set(&command.songs, index, command.songs_only);
            if command.enabled == Some(true) {
                line.toggle_shuffle(command.preserve_history);
            }
            if !keep {
                let from_start = command.preserve_current_track;
                begin = Some((if from_start { 0 } else { command.position_ms }, start));
            }
            next.title.clone_from(&command.title);
            next.finite = command.finite;
            next.explicit_radio_queue = command.explicit_radio_queue;
            next.recommendations_locked = command.recommendations_locked;
            next.repeat_mode = command.repeat_mode.unwrap_or(next.repeat_mode);
        }
        Action::ReplaceCurrent => {
            let [song] = &command.songs[..] else {
                return None;
            };
            if !song.is_valid() || command.position_ms < 0 {
                return None;
            }
            line.pool[line.current?] = song.clone();
            let position = limit(command.position_ms, song.duration_ms());
            begin = Some((position, next.playing));
        }
        Action::Add | Action::PlayNext => {
            if command.songs.is_empty() || !valid(&command.songs) {
                return None;
            }
            if command.action == Action::Add {
                line.add(&command.songs, command.prevent_duplicates);
            } else {
                line.play_next(&command.songs, command.prevent_duplicates);
            }
        }
        Action::Remove => {
            let places = if command.indices.is_empty() {
                BTreeSet::from([place(command.index, &line)?])
            } else {
                command.indices.clone()
            };
            if places.iter().any(|p| *p >= line.shown.len()) {
                return None;
            }
            let removes_current = line.index().is_some_and(|i| places.contains(&i));
            let successor = command
                .advance_current_to_successor
                .then_some(command.successor_index);
            line.remove(&places, successor);
            if removes_current {
                begin = Some((0, next.playing && line.current.is_some()));
            }
        }
        Action::Move => {
            let (from, to) = (
                place(command.index, &line)?,
                place(command.to_index, &line)?,
            );
            match &command.songs[..] {
                [] => {}
                [song] if song.is_valid() && song.id == line.pool[line.shown[from]].id => {
                    let at = line.shown[from];
                    line.pool[at] = song.clone();
                }
                _ => return None,
            }
            line.move_to(from, to);
        }
        Action::Reorder => {
            let all: BTreeSet<usize> = command.order.iter().copied().collect();
            if command.order.len() != line.shown.len()
                || !all.iter().copied().eq(0..line.shown.len())
            {
                return None;
            }
            line.shown = command.order.iter().map(|i| line.shown[*i]).collect();
            line.settle();
        }
        Action::Clear => {
            line.set(&[], 0, false);
            next.title = None;
            begin = Some((0, false));
        }
        Action::Shuffle => {
            if command.enabled.unwrap_or(!line.shuffled) != line.shuffled {
                line.toggle_shuffle(true);
            }
        }
        Action::RestoreQueue => {
            let wanted = command.queue.as_ref()?;
            let len = wanted.displayed_items.len();
            if !wanted.is_valid() || command.indices.iter().any(|i| *i >= len) {
                return None;
            }
            let old = line.track().cloned();
            line = Line::new(wanted);
            if command.preserve_current_track {
                // Annulla un'eliminazione: la coda deve essere quella che ne era uscita.
                let mut expected = Line::new(wanted);
                expected.remove(&command.indices, None);
                if !expected.snapshot().is_same(&state.queue) {
                    return None;
                }
                line.current = match state.queue.index() {
                    None => None,
                    Some(i) => {
                        let mut left = (0..len).filter(|p| !command.indices.contains(p));
                        Some(*line.shown.get(left.nth(i)?)?)
                    }
                };
            } else if old.as_ref() != line.track()
                || wanted.index().is_some_and(|i| command.indices.contains(&i))
            {
                let playing = command.start_playing.unwrap_or(next.playing);
                begin = Some((command.position_ms, playing));
            }
        }
        _ => return None,
    }
    next.queue = line.snapshot();
    if let Some((position, playing)) = begin {
        next.load(position, playing);
    }
    Some((next, begin.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str) -> Track {
        Track {
            id: id.into(),
            title: id.into(),
            ..Default::default()
        }
    }

    fn tip(id: &str) -> Track {
        track(id).suggested(true)
    }

    fn queue(songs: &[Track], index: i64) -> QueueState {
        QueueState {
            displayed_items: Arc::new(songs.to_vec()),
            original_items: Arc::new(songs.to_vec()),
            current_index: index,
            ..Default::default()
        }
    }

    fn state(songs: &[Track], index: i64) -> Playback {
        Playback {
            queue: queue(songs, index),
            ready: true,
            ..Default::default()
        }
    }

    fn ids(p: &Playback) -> String {
        let ids: Vec<&str> = p.queue.displayed_items.iter().map(|t| &*t.id).collect();
        ids.join(" ")
    }

    /// Come lo riceve l'altro dispositivo.
    fn sent(c: Command) -> Command {
        serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap()
    }

    fn run(p: &Playback, c: Command) -> Playback {
        reduce(p, &sent(c)).unwrap().0
    }

    #[test]
    fn legge_i_messaggi_vecchi() {
        let old: Playback = serde_json::from_str(r#"{"speed":1.25,"ready":false}"#).unwrap();
        assert!(old.pitch.is_none() && old.finite && !old.recommendations_locked);
        assert_eq!(old.queue.current_index, -1);
        let update: SyncMessage =
            serde_json::from_str(r#"{"type":"UPDATE","speed":1.25}"#).unwrap();
        assert_eq!(
            (update.kind, update.ready, update.volume),
            (SyncKind::Update, true, 1.0)
        );
        let c: Command = serde_json::from_str(r#"{"action":"SPEED","speed":1.25}"#).unwrap();
        assert_eq!(c, Command::speed(1.25));
    }

    #[test]
    fn i_campi_che_non_conosce_tornano_indietro() {
        let raw = r#"{"id":"a","title":"A","thumbnail":null,"artists":[{"id":null,"name":"X"}],"album":null,"year":1999,"libraryAddToken":"t"}"#;
        let t: Track = serde_json::from_str(raw).unwrap();
        let back = serde_json::to_value(&t).unwrap();
        assert_eq!(back["year"], 1999);
        assert!(back["thumbnail"].is_null() && back["album"].is_null());
        assert!(back.as_object().unwrap().contains_key("album"));
        assert!(back.get("libraryAddToken").is_none());
    }

    #[test]
    fn i_messaggi_tornano_uguali() {
        let snapshot = Snapshot {
            session_id: "s".into(),
            revision: 1,
            queue_revision: 1,
            track_revision: 1,
            playback: Playback {
                pitch: Some(0.75),
                playback_error: Some(SyncError::Unavailable),
                ..state(&[track("a")], 0)
            },
            anchor_time_ms: 5,
            queue_state_id: "q".into(),
        };
        let message = SyncMessage {
            snapshot: Some(snapshot),
            command: Some(Command::pitch(0.75)),
            ..SyncMessage::new(SyncKind::State)
        };
        let text = serde_json::to_string(&message).unwrap();
        assert!(text.contains(r#""type":"STATE""#) && text.contains(r#""action":"PITCH""#));
        assert_eq!(serde_json::from_str::<SyncMessage>(&text).unwrap(), message);
    }

    #[test]
    fn una_coda_nuova_porta_le_sue_regole() {
        let all = Playback {
            repeat_mode: RepeatMode::All,
            ..Default::default()
        };
        let play = Command {
            songs: vec![track("a")],
            index: 0,
            recommendations_locked: true,
            songs_only: true,
            ..Command::new(Action::ReplaceQueue)
        };
        let next = run(
            &all,
            Command {
                repeat_mode: Some(RepeatMode::Off),
                ..play.clone()
            },
        );
        assert!(next.recommendations_locked && next.queue.recommendations_songs_only);
        assert_eq!(next.repeat_mode, RepeatMode::Off);
        let next = run(
            &Playback {
                recommendations_locked: true,
                ..all
            },
            Command {
                recommendations_locked: false,
                songs_only: false,
                ..play
            },
        );
        assert!(!next.recommendations_locked && !next.queue.recommendations_songs_only);
        assert_eq!(next.repeat_mode, RepeatMode::All);
    }

    #[test]
    fn un_consiglio_scelto_viene_subito_dopo() {
        let songs = [track("a"), track("b"), tip("c"), tip("d")];
        let choose = Command {
            to_index: 1,
            promote_suggestion: true,
            ..Command::select(3)
        };
        let next = run(
            &run(&state(&songs, 0), Command::new(Action::Next)),
            choose.clone(),
        );
        assert_eq!(
            (ids(&next).as_str(), next.queue.current_index),
            ("a d b c", 1)
        );
        assert!(
            !next.queue.displayed_items[1].is_suggested()
                && next.queue.displayed_items[3].is_suggested()
        );
        assert!(reduce(&state(&songs, 0), &Command { index: 1, ..choose }).is_none());
        let plain = run(&state(&songs, 0), Command::select(3));
        assert!(plain.queue.displayed_items[3].is_suggested());
    }

    #[test]
    fn in_pausa_si_puo_cambiare_brano_senza_partire() {
        let s = state(&[track("a"), track("b")], 0);
        for start in [Some(false), Some(true), None] {
            let c = Command {
                start_playing: start,
                ..Command::select(1)
            };
            let next = run(&s, c);
            assert_eq!(
                (next.queue.current_index, next.playing, next.ready),
                (1, start != Some(false), false)
            );
        }
        let around = Playback {
            position_ms: 1000,
            repeat_mode: RepeatMode::All,
            ..s.clone()
        };
        assert_eq!(
            run(&around, Command::new(Action::Previous))
                .queue
                .current_index,
            1
        );
        let late = Playback {
            position_ms: 4000,
            playing: true,
            ..around
        };
        let again = run(&late, Command::new(Action::Previous));
        assert_eq!(
            (again.queue.current_index, again.position_ms, again.ready),
            (0, 0, true)
        );
        let last = run(
            &Playback {
                playing: true,
                ..state(&[track("a")], 0)
            },
            Command::new(Action::Next),
        );
        assert!(!last.playing);
    }

    #[test]
    fn la_stessa_coda_intorno_al_brano_non_lo_ferma() {
        let s = Playback {
            playing: true,
            position_ms: 9,
            ..state(&[track("a")], 0)
        };
        let c = Command {
            songs: vec![track("x"), track("a")],
            index: 1,
            preserve_current_track: true,
            start_playing: Some(false),
            ..Command::new(Action::ReplaceQueue)
        };
        let next = run(&s, c);
        assert!(next.playing && next.ready && next.position_ms == 9);
        assert_eq!(next.queue.current_index, 1);
    }

    #[test]
    fn annullare_un_eliminazione_non_tocca_l_ascolto() {
        let songs = [track("a"), track("r"), track("a"), track("s")];
        let original = QueueState {
            original_items: Arc::new(vec![
                songs[1].clone(),
                track("a"),
                songs[3].clone(),
                track("a"),
            ]),
            is_shuffled: true,
            original_indices: Arc::new(vec![1, 0, 3, 2]),
            ..queue(&songs, 0)
        };
        let undo = Command {
            queue: Some(original.clone()),
            indices: BTreeSet::from([1, 3]),
            preserve_current_track: true,
            ..Command::new(Action::RestoreQueue)
        };
        let live = Playback {
            queue: QueueState {
                is_shuffled: true,
                original_indices: Arc::new(vec![0, 1]),
                ..queue(&[track("a"), track("a")], 1)
            },
            position_ms: 4200,
            duration_ms: 9000,
            ready: true,
            ..Default::default()
        };
        let (back, changed) = reduce(&live, &sent(undo.clone())).unwrap();
        assert!(!changed && back.ready && back.position_ms == 4200);
        assert_eq!(
            back.queue,
            QueueState {
                current_index: 2,
                ..original
            }
        );
        let other = Playback {
            queue: queue(&[track("a")], 0),
            ..live
        };
        assert!(reduce(&other, &undo).is_none());
    }

    #[test]
    fn senza_doppioni_i_brani_si_spostano() {
        let s = state(&[track("a"), track("b"), track("c"), track("b")], 0);
        let songs = vec![track("a"), track("b"), track("b")];
        let add = |action, unique| {
            let c = Command {
                songs: songs.clone(),
                prevent_duplicates: unique,
                ..Command::new(action)
            };
            ids(&run(&s, c))
        };
        assert_eq!(add(Action::Add, true), "a c b");
        assert_eq!(add(Action::Add, false), "a b c b a b b");
        assert_eq!(add(Action::PlayNext, true), "a b c");
        assert_eq!(add(Action::PlayNext, false), "a a b b b c b");
    }

    #[test]
    fn togliere_spostare_e_svuotare() {
        let s = Playback {
            playing: true,
            ..state(&[track("a"), track("b"), track("c")], 1)
        };
        let next = run(&s, Command::remove([1]));
        assert_eq!(
            (ids(&next).as_str(), next.queue.current_index, next.playing),
            ("a c", 1, true)
        );
        let next = run(&s, Command::move_song(1, 0));
        assert_eq!(
            (ids(&next).as_str(), next.queue.current_index),
            ("b a c", 0)
        );
        let order = Command {
            order: vec![2, 1, 0],
            ..Command::new(Action::Reorder)
        };
        assert_eq!(ids(&run(&s, order)), "c b a");
        let bad = Command {
            order: vec![2, 2, 0],
            ..Command::new(Action::Reorder)
        };
        assert!(reduce(&s, &bad).is_none());
        let empty = run(&s, Command::new(Action::Clear));
        assert_eq!((ids(&empty).as_str(), empty.queue.current_index), ("", -1));
        assert_eq!(
            run(&empty, Command::add(&[track("z").song()], false, false))
                .queue
                .current_index,
            -1
        );
        let mixed = run(&s, Command::new(Action::Shuffle));
        assert!(mixed.queue.is_shuffled && mixed.is_valid());
        assert_eq!(ids(&run(&mixed, Command::new(Action::Shuffle))), "a b c");
        for bad in [
            Command::speed(3.0),
            Command::volume(2.0),
            Command::select(9),
            Command::remove([7]),
        ] {
            assert!(reduce(&s, &bad).is_none());
        }
    }
}
