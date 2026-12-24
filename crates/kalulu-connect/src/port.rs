//! Il player di Kalulu, come lo vedono gli altri dispositivi.

use crate::playback::{Playback, QueueState, RepeatMode, SyncError, Track};
use crate::remote::{Change, Port};
use kalulu_player::player::{Adopted, Status};
use kalulu_player::{Player, Queue, Repeat};
use std::collections::HashMap;
use std::sync::Arc;

pub struct PlayerPort {
    player: Player,
    /// I brani come sono arrivati da fuori, con i dati che il player non tiene.
    known: HashMap<String, Track>,
    /// L'ultima coda tradotta: si guarda più volte al secondo ma cambia di rado.
    seen: Option<(Arc<Queue>, QueueState)>,
}

impl PlayerPort {
    pub fn new(player: Player) -> Self {
        Self {
            player,
            known: HashMap::new(),
            seen: None,
        }
    }

    fn queue(&mut self, queue: &Arc<Queue>) -> QueueState {
        if let Some((old, state)) = &self.seen
            && Arc::ptr_eq(old, queue)
        {
            return state.clone();
        }
        let track = |e: &kalulu_player::Entry| match self.known.get(&e.song.id) {
            Some(track) => track.clone().suggested(e.suggested),
            None => Track::new(&e.song, e.suggested),
        };
        let shown: Vec<Track> = queue.entries().iter().map(track).collect();
        let places = queue.original_places();
        let mut original = vec![Track::default(); shown.len()];
        for (track, place) in shown.iter().zip(&places) {
            original[*place] = track.clone();
        }
        let state = QueueState {
            displayed_items: Arc::new(shown),
            original_items: Arc::new(original),
            current_index: queue.current_index().map_or(-1, |i| i as i64),
            is_shuffled: queue.is_shuffled(),
            original_indices: Arc::new(places),
            recommendations_songs_only: false,
        };
        self.seen = Some((queue.clone(), state.clone()));
        state
    }
}

impl Port for PlayerPort {
    fn snapshot(&mut self) -> Playback {
        let (state, position) = (self.player.state(), self.player.position());
        let failed = matches!(state.status, Status::Failed(_));
        let queue = self.queue(&state.queue);
        let has_song = queue.current_index >= 0;
        Playback {
            queue,
            title: state.title.clone(),
            repeat_mode: match state.repeat {
                Repeat::Off => RepeatMode::Off,
                Repeat::All => RepeatMode::All,
                Repeat::One => RepeatMode::One,
            },
            playing: state.playing && has_song && !failed,
            position_ms: position.ms as i64,
            duration_ms: state.duration_ms as i64,
            speed: state.speed.clamp(0.5, 2.0) as f32,
            pitch: Some(state.pitch.clamp(0.5, 2.0) as f32),
            ready: matches!(state.status, Status::Playing | Status::Paused),
            finite: !state.endless,
            volume: state.volume,
            can_extend_queue: state.endless,
            playback_error: failed.then_some(SyncError::Unavailable),
            ..Default::default()
        }
    }

    fn apply(&mut self, wanted: &Playback, change: Change) {
        let now = self.snapshot();
        if wanted.volume != now.volume {
            self.player.set_volume(wanted.volume);
        }
        if wanted.repeat_mode != now.repeat_mode {
            self.player.set_repeat(match wanted.repeat_mode {
                RepeatMode::Off => Repeat::Off,
                RepeatMode::All => Repeat::All,
                RepeatMode::One => Repeat::One,
            });
        }
        if wanted.speed != now.speed || wanted.pitch.is_some_and(|p| Some(p) != now.pitch) {
            let pitch = wanted.pitch.or(now.pitch).unwrap_or(1.0);
            self.player
                .set_tempo(f64::from(wanted.speed), f64::from(pitch));
        }
        let tracks = &wanted.queue.displayed_items;
        if change.track || !wanted.queue.is_same(&now.queue) || wanted.title != now.title {
            self.known = tracks.iter().map(|t| (t.id.clone(), t.clone())).collect();
            self.seen = None;
            let place = |i| wanted.queue.original_indices.get(i).copied().unwrap_or(i);
            self.player.adopt(Adopted {
                songs: tracks
                    .iter()
                    .map(|t| (t.song(), t.is_suggested()))
                    .collect(),
                places: (0..tracks.len()).map(place).collect(),
                current: wanted.queue.index(),
                shuffled: wanted.queue.is_shuffled,
                title: wanted.title.clone(),
                playing: wanted.playing,
                position_ms: wanted.position_ms as u64,
                keep: !change.track,
            });
        }
        if change.seek && !change.track {
            self.player.room_seek(wanted.position_ms as u64);
        }
        self.player.room_playing(wanted.playing);
    }

    fn set_playing(&mut self, playing: bool) {
        self.player.room_playing(playing);
    }

    fn is_blocked(&self) -> bool {
        self.player.state().in_room
    }
}
