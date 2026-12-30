//! DJ Mixer di Kalulu, portato in Rust dalla versione Go (`djmix` e `player/mix.go`).
//!
//! 1. [`analyze`] ricava tempo, battiti, tonalità, energia, intro e outro di un brano.
//! 2. [`plan`] decide dove, quanto e con che tecnica passare da un brano all'altro.
//! 3. [`Mixer`] esegue la transizione campione per campione.
//! 4. [`Console`] fa le mosse di un DJ sul brano che suona, a tempo: loop, rullate, stop, parti separate.
//! 5. [`remix`] suona uno spartito intero, con tanti brani e tante linee; [`review`] dice che cosa non torna.

mod analysis;
mod autopilot;
mod color;
mod console;
mod cues;
mod edit;
mod knobs;
mod limit;
mod mix;
mod parts;
mod plan;
mod remix;
mod review;
mod stretch;

pub use analysis::{ANALYSIS_RATE, Analysis, WAVE_RATE, analyze, camelot_distance};
pub use cues::{Kind, Section, affinity, sections};
pub use edit::{Curves, Edit, Effect, EqCurve, Look, VolumeCurve};
pub use mix::{Frame, Lane, Mixer, Source, VecSource, automation};
pub use parts::{PARTS, Part, Parted, Parts};
pub use plan::{Accent, Mode, Pick, Preset, Settings, Style, Transition, plan, plan_edited};
pub use console::{Console, Cue, Grid, Move, Now as Playhead, Stems, When};
pub use autopilot::{Flight, Moment, Trick as Gesture, accents, direct, moments};
pub use knobs::{Knob, Levels, Line};
pub use remix::{Clip, Material, Report, Score, ScoreError, Shelf as RemixShelf, Trick, TrickKind, render};
pub use review::{Review, review};
