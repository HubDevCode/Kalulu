//! Spotify senza Spotify: la libreria viene da lì, l'audio da YouTube Music.

mod api;
mod auth;
mod hashes;
pub mod matching;
pub mod model;
mod net;
mod parse;
mod resolver;

pub use api::{Range, Save, Spotify};
pub use auth::Session;
pub use resolver::{Match, Resolver};
