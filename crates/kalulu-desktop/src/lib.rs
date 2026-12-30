//! Quello che serve a un programma del computer e non riguarda la musica.

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[cfg_attr(windows, path = "windows/awake.rs")]
pub mod awake;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[cfg_attr(windows, path = "windows/bluetooth.rs")]
pub mod bluetooth;
pub mod crashes;
#[cfg_attr(windows, path = "windows/instance.rs")]
pub mod instance;
pub mod links;
pub mod matugen;
pub mod shortcuts;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[cfg_attr(windows, path = "windows/tray.rs")]
pub mod tray;
#[cfg(target_os = "linux")]
pub mod appimage;
pub mod updates;

pub use crashes::{Crashes, Report};
pub use instance::Instance;
pub use links::{Gift, Link, register, song_link};
pub use matugen::Palette;
pub use shortcuts::{Key, Shortcut, Shortcuts};
pub use updates::{Channel, Release, Updates};
