pub mod cache;
pub mod capture;
pub mod decoder;
pub mod engine;
pub mod equalizer;
pub mod film;
pub mod gain;
pub mod library;
#[cfg(not(target_os = "android"))]
pub mod mpris;
pub mod output;
pub mod player;
pub mod queue;
pub mod record;
pub mod recovery;
pub mod silence;
pub mod sleep;
pub mod speaker;
pub mod split;
pub mod tags;
mod tempo;
pub mod track;
#[cfg(any(target_os = "android", test))]
mod web;

pub use equalizer::{Equalizer, Spectrum};
pub use library::{Library, More, Online, OpenError, Opened, Preferences};
#[cfg(not(target_os = "android"))]
pub use mpris::Mpris;
pub use output::{Output, Silent, SystemOutput};
pub use player::{Continuation, DjStatus, Event, Player, Position, Repeat, Separation, Session, Settings, State, Status};
pub use queue::{Entry, Queue};
pub use speaker::{Cue, Speaker, SpeakerEvent};
pub use decoder::RATE;
pub use split::{SPLIT_RATE, Splitter};
pub use tempo::RANGE as SPEED_RANGE;
