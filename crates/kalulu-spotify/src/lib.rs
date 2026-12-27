//! Spotify senza Spotify: la libreria viene da lì, l'audio da YouTube Music.

mod api;
mod auth;
mod dates;
mod hashes;
pub mod library;
pub mod likes;
pub mod matching;
pub mod model;
mod net;
mod parse;
mod playback;
mod resolver;
mod search;

pub use api::{Range, Save, Spotify};
pub use auth::Session;
pub use library::{Library, Source, Target};
pub use likes::{Likes, Link};
pub use playback::{Pages, Playback, Request, Summary};
pub use resolver::{Finder, Found, Match, Resolver};
pub use search::{Kind, Results};
