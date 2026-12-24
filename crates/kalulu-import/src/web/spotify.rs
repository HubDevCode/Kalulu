//! La pagina che Spotify fa vedere negli altri siti: i primi cento brani e un gettone per gli altri.

use super::{Loading, Reply, Request, USER_AGENT, Web, find, list, next_data, number, page, text};
use crate::{Error, MAX_TRACKS, Source, Track};
use regex::Regex;
use serde_json::{Value, json};
use std::time::Duration;

const CLIENT_ID: &str = "d8a5ed958d274c2e8ee717e6a4b0971d";
const APP_VERSION: &str = "1.2.96.390.gd46a85db";
const CONTENTS_HASH: &str = "e4b2953f160e58e38ac025d79b5a9b3aceee5c4c716598e9830bfceb69faff5f";
const PAGE: usize = 50;
/// La pagina incorporata si ferma qui.
const EMBEDDED: usize = 100;

fn parse(input: &str) -> Option<(&'static str, String)> {
    for (kind, pattern) in [
        (
            "playlist",
            r"spotify\.com/(?:[a-zA-Z0-9_-]+/)?playlist/([a-zA-Z0-9]+)",
        ),
        (
            "album",
            r"spotify\.com/(?:[a-zA-Z0-9_-]+/)?album/([a-zA-Z0-9]+)",
        ),
        ("playlist", r"spotify:playlist:([a-zA-Z0-9]+)"),
        ("album", r"spotify:album:([a-zA-Z0-9]+)"),
        ("playlist", r"^([a-zA-Z0-9]{22})$"),
    ] {
        if let Some(id) = find(&Regex::new(pattern).ok()?, input.trim()) {
            return Some((kind, id));
        }
    }
    None
}

pub(super) fn load(web: &dyn Web, input: &str, loading: Loading) -> Result<Source, Error> {
    let (kind, id) = parse(input).ok_or(Error::BadLink)?;
    let url = format!("https://open.spotify.com/embed/{kind}/{id}");
    let html = page(web, &url, &[("Accept", "text/html")])?.body;
    let root = next_data(&html).ok_or(Error::Incomplete)?;
    let entity = root
        .pointer("/props/pageProps/state/data/entity")
        .ok_or(Error::NotFound)?;
    let rows = entity.get("trackList").and_then(Value::as_array);
    let count = rows.map_or(0, Vec::len);
    let mut tracks: Vec<Track> = rows
        .into_iter()
        .flatten()
        .filter_map(|t| {
            Some(Track::of(
                text(t, "/title")?,
                text(t, "/subtitle").unwrap_or_default(),
            ))
        })
        .collect();
    if kind == "playlist" && count >= EMBEDDED {
        let token = text(&root, "/props/pageProps/state/settings/session/accessToken")
            .ok_or(Error::Incomplete)?;
        rest(web, &id, &token, count, &mut tracks, loading)?;
    }
    loading(tracks.len(), Some(tracks.len()));
    Ok(Source {
        title: text(entity, "/name")
            .or_else(|| text(entity, "/title"))
            .unwrap_or_default(),
        cover: text(entity, "/coverArt/sources/0/url"),
        tracks,
        ..Default::default()
    })
}

fn client_token(web: &dyn Web) -> Option<String> {
    let body = json!({ "client_data": {
        "client_version": APP_VERSION,
        "client_id": CLIENT_ID,
        "js_sdk_data": {
            "device_brand": "unknown", "device_model": "unknown", "os": "linux", "os_version": "unknown",
            "device_id": kalulu_youtube::nonce(), "device_type": "computer",
        },
    }});
    let reply = web.send(&Request {
        url: "https://clienttoken.spotify.com/v1/clienttoken",
        headers: &[
            ("Accept", "application/json"),
            ("Content-Type", "application/json"),
            ("Origin", "https://open.spotify.com"),
        ],
        body: Some(body.to_string()),
    })?;
    text(
        &serde_json::from_str(&reply.body).ok()?,
        "/granted_token/token",
    )
}

fn rest(
    web: &dyn Web,
    id: &str,
    token: &str,
    mut offset: usize,
    tracks: &mut Vec<Track>,
    loading: Loading,
) -> Result<(), Error> {
    let client = client_token(web).ok_or(Error::Incomplete)?;
    let bearer = format!("Bearer {token}");
    while tracks.len() < MAX_TRACKS {
        let body = json!({
            "operationName": "fetchPlaylistContents",
            "variables": {
                "uri": format!("spotify:playlist:{id}"), "offset": offset, "limit": PAGE,
                "includeEpisodeContentRatingsV2": true,
            },
            "extensions": { "persistedQuery": { "version": 1, "sha256Hash": CONTENTS_HASH } },
        });
        let reply = send_patiently(
            web,
            &Request {
                url: "https://api-partner.spotify.com/pathfinder/v2/query",
                headers: &[
                    ("Authorization", &bearer),
                    ("client-token", &client),
                    ("Accept", "application/json"),
                    ("Content-Type", "application/json"),
                    ("Origin", "https://open.spotify.com"),
                    ("Referer", "https://open.spotify.com/"),
                    ("app-platform", "WebPlayer"),
                    ("spotify-app-version", APP_VERSION),
                    ("User-Agent", USER_AGENT),
                ],
                body: Some(body.to_string()),
            },
        )?;
        let root: Value = serde_json::from_str(&reply.body).map_err(|_| Error::Incomplete)?;
        let content = root
            .pointer("/data/playlistV2/content")
            .ok_or(Error::Incomplete)?;
        let items = list(content, "/items")?;
        let total = number(content, "/totalCount").ok_or(Error::Incomplete)?;
        if offset >= total {
            return Ok(());
        }
        if items.is_empty() {
            return Err(Error::Incomplete);
        }
        tracks.extend(items.iter().filter_map(track));
        if !loading(tracks.len(), Some(total)) {
            return Err(Error::Cancelled);
        }
        offset += items.len();
        if offset >= total {
            return Ok(());
        }
    }
    Err(Error::TooMany)
}

/// Aspetta se Spotify chiede pochi secondi di pazienza, al massimo due volte.
fn send_patiently(web: &dyn Web, request: &Request) -> Result<Reply, Error> {
    for _ in 0..3 {
        let reply = web.send(request).ok_or(Error::Incomplete)?;
        match reply.status {
            200..300 => return Ok(reply),
            429 if (1..=5).contains(&reply.retry_after.unwrap_or(2)) => {
                std::thread::sleep(Duration::from_secs(reply.retry_after.unwrap_or(2)));
            }
            _ => break,
        }
    }
    Err(Error::Incomplete)
}

fn track(item: &Value) -> Option<Track> {
    let wrapper = item.get("itemV2").or(item.get("track")).unwrap_or(item);
    let track = wrapper.get("data").unwrap_or(wrapper);
    let uri = text(track, "/uri")
        .or_else(|| text(wrapper, "/_uri"))
        .or_else(|| text(wrapper, "/uri"));
    if uri.is_some_and(|u| u.starts_with("spotify:local:")) {
        return None;
    }
    let artists: Vec<String> = track
        .pointer("/artists/items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|a| text(a, "/profile/name"))
        .collect();
    Some(Track::of(text(track, "/name")?, artists.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::super::tests::load_from;
    use super::*;

    fn embed(count: usize, token: &str) -> String {
        let rows: Vec<Value> = (0..count)
            .map(|i| json!({ "title": format!("T{i}"), "subtitle": "A,\u{a0}B" }))
            .collect();
        let data = json!({ "props": { "pageProps": { "state": {
            "data": { "entity": { "name": "Lista", "trackList": rows, "coverArt": { "sources": [{ "url": "https://c" }] } } },
            "settings": { "session": { "accessToken": token } },
        }}}});
        format!(
            r#"<html><script id="__NEXT_DATA__" type="application/json">{data}</script></html>"#
        )
    }

    const LINK: &str = "https://open.spotify.com/intl-it/playlist/37i9dQZF1DXcBWIGoYBM5M?si=x";

    #[test]
    fn breve() {
        let source = load_from(
            &[("embed/playlist/37i9dQZF1DXcBWIGoYBM5M", &embed(3, ""))],
            LINK,
        )
        .unwrap();
        assert_eq!((source.title.as_str(), source.tracks.len()), ("Lista", 3));
        assert_eq!(source.tracks[0].artist, "A, B");
        assert_eq!(source.cover.as_deref(), Some("https://c"));
        assert_eq!(load_from(&[], LINK), Err(Error::NotFound));
    }

    #[test]
    fn lunga() {
        let page = |rows: Vec<Value>, total: usize| {
            json!({ "data": { "playlistV2": { "content": { "items": rows, "totalCount": total } } } }).to_string()
        };
        let row = |name: &str, uri: &str| {
            json!({ "itemV2": { "data": { "name": name, "uri": uri, "artists": { "items": [
                { "profile": { "name": "X" } }, { "profile": { "name": "Y" } }] } } } })
        };
        let one = page(
            vec![row("a", "spotify:track:1"), row("b", "spotify:local:x")],
            103,
        );
        let two = page(vec![row("c", "spotify:track:2")], 103);
        let token = ("clienttoken", r#"{"granted_token":{"token":"C"}}"#);
        let html = embed(100, "T");
        let source = load_from(
            &[
                ("embed", &html),
                token,
                (r#""offset":100"#, &one),
                (r#""offset":102"#, &two),
            ],
            LINK,
        )
        .unwrap();
        assert_eq!(source.tracks.len(), 102);
        assert_eq!(source.tracks[101], Track::of("c", "X, Y"));
        // Se una pagina manca non si importa mezza playlist.
        assert_eq!(
            load_from(&[("embed", &html), token, (r#""offset":100"#, &one)], LINK),
            Err(Error::Incomplete)
        );
        assert_eq!(
            load_from(&[("embed", &embed(100, ""))], LINK),
            Err(Error::Incomplete)
        );
    }
}
