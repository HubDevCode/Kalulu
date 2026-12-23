//! Servizi esterni intorno alla musica.

pub mod discord;
mod http;
pub mod lastfm;
pub mod listenbrainz;
pub mod recognize;
pub mod scrobble;
pub mod sponsor;
pub mod teal;

pub use discord::Discord;
pub use http::{Error, Kind};
pub use recognize::{Recognized, Recognizer};
pub use scrobble::{Account, Listen, Scrobbler};
pub use sponsor::Sponsor;
