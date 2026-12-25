//! Motore YouTube di Kalulu, portato da InnerTubeX.
//!
//! [`YouTube::open`] trova l'audio di un brano e lo dà mentre si scarica; il resto è il catalogo:
//! ricerca, home, album, artisti, playlist, code e radio.

use kalulu_lang::{tr, trf};
mod account;
mod captions;
pub mod catalog;
pub use account::*;
pub use captions::{Caption, Cue};
mod cipher;
mod client;
mod format;
pub mod elsewhere;
pub mod health;
pub mod hls;
mod live;
mod media;
pub mod names;
pub mod pages;
mod player;
mod report;
mod resolve;
mod sabr;
mod session;
mod token;
mod versions;
mod video;

pub use catalog::Hints;
pub use client::Client;
pub use format::{AudioQuality, Format};
pub use live::{Live, LiveReader};
pub use media::{Download, Failure, Reader};
pub use player::{Reason, Tracking};
pub use report::Reporter;
pub use resolve::{Audio, Opening, Options, nonce, profile_of};
pub use session::{Account, Locale};
pub use token::{TokenProvider, Tokens};
pub use video::Video;

use serde_json::Value;
use std::ops::Deref;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("rete: {0}")]
    Http(#[from] ureq::Error),
    #[error(transparent)]
    Cipher(#[from] cipher::Error),
    #[error("{}", trf!("\"{}\" isn't a YouTube link or code", _0))]
    BadId(String),
    #[error("{}", tr("YouTube didn't return the visitor data"))]
    NoVisitor,
    #[error("{message}")]
    Refused { reason: Reason, message: String },
    #[error("{}", trf!("no client worked: {}", _0))]
    Unplayable(String),
    #[error("{}", tr("you need to sign in to YouTube again"))]
    SignedOut,
    #[error("{0}")]
    Unexpected(String),
}

impl Error {
    pub fn is_not_found(&self) -> bool {
        matches!(self, Error::Http(ureq::Error::StatusCode(404)))
    }

    /// Problema di rete, non del brano: conviene riprovare più tardi e non saltare.
    pub fn is_network(&self) -> bool {
        matches!(self, Error::Http(e) if !matches!(e, ureq::Error::StatusCode(_)))
    }
}

/// Copiarlo costa poco: le copie condividono sessione, salute dei client e player.
#[derive(Clone)]
pub struct YouTube(Arc<Inner>);

pub struct Inner {
    session: session::Session,
    health: health::Health,
    cipher: cipher::Cipher,
    tokens: Mutex<Option<Arc<dyn TokenProvider>>>,
}

impl Deref for YouTube {
    type Target = Inner;

    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl YouTube {
    /// Non usa la rete finché non serve. In `cache` tiene il player web tra un avvio e l'altro.
    pub fn new(locale: Locale, cache: Option<PathBuf>) -> Self {
        let session = session::Session::new(locale);
        let cipher = cipher::Cipher::new(session.agent.clone(), cache);
        Self(Arc::new(Inner {
            session,
            cipher,
            health: Default::default(),
            tokens: Default::default(),
        }))
    }

    /// Prepara in anticipo visitatore e player web, così il primo brano parte prima.
    pub fn warm(&self) {
        let youtube = self.clone();
        std::thread::spawn(move || {
            youtube.session.visitor().ok();
            if let Ok(config) = youtube.session.watch_config("dQw4w9WgXcQ") {
                youtube.cipher.warm(&config.player);
            }
        });
    }
}

impl Inner {
    pub fn set_locale(&self, locale: Locale) {
        self.session.set_locale(locale);
    }

    pub fn locale(&self) -> Locale {
        self.session.locale()
    }

    pub fn set_account(&self, account: Option<Account>) {
        self.session.set_account(account);
        self.health.clear();
    }

    pub fn account(&self) -> Option<Account> {
        self.session.account()
    }

    /// Il codice pubblico dell'account, uguale su tutti i dispositivi. `None` senza account.
    pub fn account_id(&self) -> Result<Option<String>, Error> {
        self.session.account_id()
    }

    pub fn is_authenticated(&self) -> bool {
        self.session.authenticated()
    }

    /// Codice dell'installazione da ritrovare al prossimo avvio.
    pub fn visitor(&self) -> Option<String> {
        self.session.known_visitor()
    }

    pub fn set_visitor(&self, visitor: Option<String>) {
        self.session.set_visitor(visitor);
    }

    pub fn set_token_provider(&self, provider: Option<Arc<dyn TokenProvider>>) {
        *self.tokens.lock().unwrap() = provider;
    }

    fn tokens(&self) -> Option<Arc<dyn TokenProvider>> {
        self.tokens.lock().unwrap().clone()
    }

    /// Segnala che un profilo ha smesso di mandare audio durante l'ascolto.
    pub fn report_failure(&self, profile: &str, forbidden: bool) {
        if let Some(found) = profile_of(profile) {
            let why = if forbidden {
                health::Failure::Forbidden
            } else {
                health::Failure::Media
            };
            self.health.failure(found.id, why, None);
        }
    }

    /// La rete è cambiata: errori e indirizzi di prima non valgono più.
    pub fn network_changed(&self) {
        self.health.clear();
        self.session.forget_config();
    }
}

fn find_visitor(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if s.len() > 20 && s.starts_with("Cg") => Some(s.clone()),
        Value::Array(items) => items.iter().find_map(find_visitor),
        _ => None,
    }
}

/// Ricava il codice del video da un link di YouTube o YouTube Music.
pub fn video_id(input: &str) -> Result<&str, Error> {
    let valid = |s: &str| {
        s.len() == 11
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    let input = input.trim();
    ["?v=", "&v=", "youtu.be/", "/shorts/", "/embed/", "/live/"]
        .iter()
        .find_map(|mark| input.split_once(mark))
        .map(|(_, rest)| rest.split(['?', '&', '/', '#']).next().unwrap_or(rest))
        .or(Some(input))
        .filter(|id| valid(id))
        .ok_or_else(|| Error::BadId(input.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn riconosce_i_link() {
        for link in [
            "dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=3",
            "https://music.youtube.com/watch?list=ABC&v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ?si=x",
        ] {
            assert_eq!(video_id(link).unwrap(), "dQw4w9WgXcQ");
        }
        assert!(video_id("https://example.com/ciao").is_err());
    }
}
