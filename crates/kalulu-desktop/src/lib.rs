//! Quello che serve a un programma del computer e non riguarda la musica.

#[cfg(target_os = "linux")]
pub mod awake;
#[cfg(target_os = "linux")]
pub mod bluetooth;
pub mod crashes;
pub mod instance;
pub mod links;
pub mod matugen;
pub mod shortcuts;
pub mod updates;

pub use crashes::{Crashes, Report};
pub use instance::Instance;
pub use links::{Link, register, song_link};
pub use matugen::Palette;
pub use shortcuts::{Key, Shortcut, Shortcuts};
pub use updates::{Channel, Release, Updates};
