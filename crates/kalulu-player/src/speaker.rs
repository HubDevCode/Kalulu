//! Un altro apparecchio che suona al posto del computer, come una TV o una cassa di rete.

use crate::library::Opened;
use crate::output::Tap;
use kalulu_youtube::pages::Song;
use std::sync::Arc;

/// Un brano da far partire altrove.
pub struct Cue {
    /// Numero da ripetere negli [`SpeakerEvent`].
    pub key: u64,
    pub song: Song,
    pub opened: Arc<Opened>,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub playing: bool,
}

/// Chi suona al posto del motore. Le chiamate arrivano dal thread del player e non devono aspettare la rete.
pub trait Speaker: Send + Sync {
    /// Vuole il suono del motore, già mescolato, invece dei brani: mix, equalizzatore e coda restano di qui.
    fn takes_sound(&self) -> bool {
        false
    }
    /// Da dove prenderlo.
    fn tune(&self, _: Tap) {}
    /// Non legge Opus: servono AAC, MP3, FLAC o WAV.
    fn needs_common_format(&self) -> bool;
    fn load(&self, cue: Cue);
    /// Silenzio mentre si prepara il prossimo brano.
    fn hold(&self);
    fn stop(&self);
    fn set_playing(&self, playing: bool);
    fn seek(&self, ms: u64);
    fn set_volume(&self, volume: f32);
    /// Numero del brano che si sente e dove è arrivato.
    fn heard(&self) -> Option<(u64, u64)>;
    /// Il player ha ripreso a suonare da solo.
    fn released(&self);
}

/// Quello che succede sull'apparecchio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpeakerEvent {
    Started(u64),
    Ended(u64),
    Buffering(bool),
    /// Qualcuno ha usato il telecomando.
    Playing(bool),
    Volume(f32),
    /// Un salto chiesto da lì, per chi prende il suono del motore.
    Seek(u64),
}
