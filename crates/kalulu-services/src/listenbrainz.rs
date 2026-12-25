//! ListenBrainz e i siti compatibili, come Sonosphere.

use kalulu_lang::tr;
use crate::http::{Error, Kind, read};
use crate::scrobble::Listen;
use serde_json::json;
use ureq::Agent;

pub const DEFAULT: &str = "https://api.listenbrainz.org/1";
pub const SONOSPHERE: &str = "https://sonosphere.fm/1";

/// L'indirizzo scritto dall'utente; vuoto è quello ufficiale.
pub fn api_root(input: &str) -> Option<String> {
    let root = input.trim().trim_end_matches('/');
    if root.is_empty() {
        return Some(DEFAULT.into());
    }
    let host = root
        .strip_prefix("https://")
        .or(root.strip_prefix("http://"))?;
    (!host.is_empty() && !host.starts_with('/')).then(|| root.into())
}

/// Controlla il codice e restituisce il nome dell'utente.
pub(crate) fn user(agent: &Agent, root: &str, token: &str) -> Result<String, Error> {
    let request = agent
        .get(format!("{root}/validate-token"))
        .header("Authorization", format!("Token {token}"));
    let body = read(request.call()?).success()?;
    let name = body["user_name"]
        .as_str()
        .filter(|n| !n.is_empty() && body["valid"] == true);
    name.map(Into::into)
        .ok_or_else(|| Error::new(Kind::SignedOut, tr("the code isn't valid")))
}

/// `at` è quando è cominciato l'ascolto; senza, è quello che si sente adesso.
pub(crate) fn submit(
    agent: &Agent,
    root: &str,
    token: &str,
    listen: &Listen,
    at: Option<u64>,
) -> Result<(), Error> {
    let mut metadata = json!({
        "artist_name": listen.artist,
        "track_name": listen.title,
        "additional_info": { "submission_client": "Kalulu" },
    });
    if let Some(album) = &listen.album {
        metadata["release_name"] = json!(album);
    }
    if let Some(duration) = listen.duration {
        metadata["additional_info"]["duration_ms"] = json!(u64::from(duration) * 1000);
    }
    let mut entry = json!({ "track_metadata": metadata });
    if let Some(at) = at {
        entry["listened_at"] = json!(at);
    }
    let kind = if at.is_some() {
        "single"
    } else {
        "playing_now"
    };
    let body = json!({ "listen_type": kind, "payload": [entry] });
    let request = agent
        .post(format!("{root}/submit-listens"))
        .header("Authorization", format!("Token {token}"));
    let reply = read(request.send_json(body)?).success()?;
    if reply["status"] == "ok" {
        Ok(())
    } else {
        Err(Error::new(Kind::Permanent, "ascolto rifiutato"))
    }
}
