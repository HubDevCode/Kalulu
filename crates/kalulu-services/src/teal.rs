//! teal.fm: gli ascolti finiscono nell'archivio personale dell'utente su AT Protocol.

use kalulu_lang::tr;
use crate::http::{Error, Kind, iso, read};
use crate::scrobble::Listen;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ureq::Agent;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub did: String,
    pub handle: String,
    pub server: String,
}

/// La chiave temporanea, per non fare l'accesso a ogni brano.
#[derive(Default)]
pub(crate) struct Token(Mutex<Option<(String, String)>>);

fn refused(message: &str) -> Error {
    Error::new(Kind::Permanent, message)
}

fn server_of(agent: &Agent, did: &str) -> Result<String, Error> {
    let url = if did.starts_with("did:plc:") {
        format!("https://plc.directory/{did}")
    } else if let Some(host) = did.strip_prefix("did:web:") {
        format!("https://{host}/.well-known/did.json")
    } else {
        return Err(refused(tr("unknown account")));
    };
    let document = read(agent.get(url).call()?).success()?;
    let services = document["service"].as_array().into_iter().flatten();
    let service = services.into_iter().find(|s| {
        s["id"]
            .as_str()
            .is_some_and(|id| id.ends_with("#atproto_pds"))
    });
    let server = service
        .and_then(|s| s["serviceEndpoint"].as_str())
        .map(|s| s.trim_end_matches('/'));
    let server = server.filter(|s| s.len() > 8 && s.starts_with("https://"));
    server
        .map(Into::into)
        .ok_or_else(|| refused(tr("the account has no server")))
}

fn sign_in(agent: &Agent, server: &str, did: &str, password: &str) -> Result<Value, Error> {
    let url = format!("{server}/xrpc/com.atproto.server.createSession");
    read(
        agent
            .post(url)
            .send_json(json!({ "identifier": did, "password": password }))?,
    )
    .success()
}

fn jwt(session: &Value) -> Result<String, Error> {
    let token = session["accessJwt"].as_str().map(Into::into);
    token.ok_or_else(|| Error::new(Kind::Retry, "accesso incompleto"))
}

/// Accesso con il nome utente e una password per app.
pub(crate) fn login(agent: &Agent, name: &str, password: &str) -> Result<Session, Error> {
    let name = name.trim().trim_start_matches('@');
    if name.is_empty() || password.is_empty() {
        return Err(refused(tr("a username and password are needed")));
    }
    let did = if name.starts_with("did:") {
        name.to_string()
    } else {
        let url = "https://public.api.bsky.app/xrpc/com.atproto.identity.resolveHandle";
        let body = read(agent.get(url).query("handle", name).call()?).success()?;
        let did = body["did"].as_str().filter(|d| d.starts_with("did:"));
        did.ok_or_else(|| refused(tr("username not found")))?
            .to_string()
    };
    let server = server_of(agent, &did)?;
    let session = sign_in(agent, &server, &did, password)?;
    if session["did"].as_str().is_some_and(|d| d != did) {
        return Err(refused(tr("the sign-in belongs to another account")));
    }
    jwt(&session)?;
    let handle = session["handle"].as_str().unwrap_or(name).to_string();
    Ok(Session {
        did,
        handle,
        server,
    })
}

fn short(text: &str) -> &str {
    let text = text.trim();
    &text[..text.floor_char_boundary(256)]
}

fn play(listen: &Listen, at: SystemTime) -> Value {
    let mut record = json!({
        "trackName": short(&listen.title),
        "artists": [{ "artistName": short(&listen.artist) }],
        "playedTime": iso(at),
        "submissionClientAgent": concat!("kalulu/", env!("CARGO_PKG_VERSION")),
        "musicServiceUri": "https://music.youtube.com",
    });
    if let Some(duration) = listen.duration {
        record["duration"] = json!(duration);
    }
    if let Some(album) = &listen.album {
        record["releaseName"] = json!(short(album));
    }
    record
}

/// Un codice che segue l'ordine nel tempo.
fn tid(at: SystemTime) -> String {
    const LETTERS: &[u8] = b"234567abcdefghijklmnopqrstuvwxyz";
    let value = (at
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as u64)
        << 10;
    (0..13)
        .map(|i| char::from(LETTERS[(value >> (5 * (12 - i)) & 31) as usize]))
        .collect()
}

pub(crate) fn scrobble(
    agent: &Agent,
    token: &Token,
    session: &Session,
    password: &str,
    listen: &Listen,
    at: u64,
) -> Result<(), Error> {
    let at = UNIX_EPOCH + Duration::from_secs(at);
    let mut record = play(listen, at);
    record["$type"] = json!("fm.teal.feed.play");
    write(
        agent,
        token,
        session,
        password,
        "fm.teal.feed.play",
        &tid(at),
        record,
    )
}

pub(crate) fn now_playing(
    agent: &Agent,
    token: &Token,
    session: &Session,
    password: &str,
    listen: &Listen,
    left: Duration,
) -> Result<(), Error> {
    let now = SystemTime::now();
    let left = if left.is_zero() {
        Duration::from_secs(600)
    } else {
        left
    };
    let kind = "fm.teal.actor.status";
    let record = json!({ "$type": kind, "time": iso(now), "expiry": iso(now + left), "item": play(listen, now) });
    write(agent, token, session, password, kind, "self", record)
}

fn write(
    agent: &Agent,
    token: &Token,
    session: &Session,
    password: &str,
    collection: &str,
    key: &str,
    record: Value,
) -> Result<(), Error> {
    let body =
        json!({ "repo": session.did, "collection": collection, "rkey": key, "record": record });
    let url = format!("{}/xrpc/com.atproto.repo.putRecord", session.server);
    let send = |jwt: &str| {
        Ok::<_, Error>(read(
            agent
                .post(&url)
                .header("Authorization", format!("Bearer {jwt}"))
                .send_json(&body)?,
        ))
    };
    let mut known = token.0.lock().unwrap();
    if let Some((_, jwt)) = known.as_ref().filter(|t| t.0 == session.did) {
        let reply = send(jwt)?;
        let expired = reply.status == 401
            || reply
                .body
                .as_ref()
                .is_some_and(|b| b["error"] == "ExpiredToken");
        if !expired {
            return reply.success().map(drop);
        }
    }
    *known = None;
    // Prima di mandare la password si controlla che il server sia ancora quello.
    if server_of(agent, &session.did)? != session.server {
        return Err(Error::new(
            Kind::SignedOut,
            tr("the account has moved to another server"),
        ));
    }
    let new = jwt(&sign_in(agent, &session.server, &session.did, password)?)?;
    let reply = send(&new)?;
    *known = Some((session.did.clone(), new));
    reply.success().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codici_in_ordine() {
        let at = |s| UNIX_EPOCH + Duration::from_secs(s);
        assert!(tid(at(1_700_000_000)) < tid(at(1_700_000_001)));
        assert_eq!(tid(at(0)), "2222222222222");
        assert_eq!(short(&"è".repeat(200)).len(), 256);
    }
}
