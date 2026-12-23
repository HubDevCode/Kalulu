//! DJ Mixer di Kalulu, portato in Rust dalla versione Go (`djmix` e `player/mix.go`).
//!
//! 1. [`analyze`] ricava tempo, battiti, tonalità, energia, intro e outro di un brano.
//! 2. [`plan`] decide dove, quanto e con che tecnica passare da un brano all'altro.
//! 3. [`Mixer`] esegue la transizione campione per campione.

mod analysis;
mod limit;
mod mix;
mod plan;
mod stretch;

pub use analysis::{ANALYSIS_RATE, Analysis, analyze, camelot_distance};
pub use mix::{Frame, Mixer, Source, VecSource};
pub use plan::{Mode, Preset, Settings, Style, Transition, plan};
