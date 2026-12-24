//! DJ Mixer di Kalulu, portato in Rust dalla versione Go (`djmix` e `player/mix.go`).
//!
//! 1. [`analyze`] ricava tempo, battiti, tonalità, energia, intro e outro di un brano.
//! 2. [`plan`] decide dove, quanto e con che tecnica passare da un brano all'altro.
//! 3. [`Mixer`] esegue la transizione campione per campione.

mod analysis;
mod cues;
mod edit;
mod limit;
mod mix;
mod parts;
mod plan;
mod stretch;

pub use analysis::{ANALYSIS_RATE, Analysis, WAVE_RATE, analyze, camelot_distance};
pub use cues::{Kind, Section, affinity, sections};
pub use edit::{Curves, Edit, Effect, EqCurve, Look, VolumeCurve};
pub use mix::{Frame, Lane, Mixer, Source, VecSource, automation};
pub use parts::{PARTS, Part, Parted, Parts};
pub use plan::{Mode, Pick, Preset, Settings, Style, Transition, plan, plan_edited};
