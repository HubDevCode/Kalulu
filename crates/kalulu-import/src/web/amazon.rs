//! Amazon Music, dai dati per i motori di ricerca scritti nelle sue pagine.

use super::{Web, find, page, text};
use crate::{Error, Source, Track};
use regex::Regex;
use serde_json::Value;
use url::Url;

const HOSTS: [&str; 23] = [
    "com", "co.uk", "de", "fr", "it", "es", "co.jp", "ca", "com.au", "com.br", "com.mx", "ie",
    "in", "nl", "se", "pl", "com.tr", "ae", "sa", "sg", "co.za", "com.be", "com.eg",
];

pub(super) fn is_host(host: &str) -> bool {
    host.strip_prefix("music.amazon.")
        .is_some_and(|h| HOSTS.contains(&h))
}

fn parse(input: &str) -> Option<String> {
    let input = input.trim();
    if Regex::new("^(?i)B0[A-Z0-9]{8}$").ok()?.is_match(input) {
        return Some(format!(
            "https://music.amazon.com/albums/{}",
            input.to_uppercase()
        ));
    }
    let full = if input.contains("://") {
        input.into()
    } else {
        format!("https://{input}")
    };
    let url = Url::parse(&full).ok()?;
    let host = url.host_str()?;
    let safe = url.scheme() == "https" && url.port().is_none() && is_host(host);
    let bare = url.username().is_empty() && url.password().is_none() && url.fragment().is_none();
    let list =
        Regex::new(r"(?i)^/(user-?playlists|playlists)/([A-Z0-9]{10,}|[a-f0-9-]+)/?$").ok()?;
    let album = Regex::new(r"(?i)^/albums/[A-Z0-9]{10,}/?$").ok()?;
    let known = list.is_match(url.path()) || album.is_match(url.path());
    (safe && bare && known).then(|| format!("https://{host}{}", url.path()))
}

pub(super) fn load(web: &dyn Web, input: &str) -> Result<Source, Error> {
    let html = page(web, &parse(input).ok_or(Error::BadLink)?, &[])?.body;
    let data = Regex::new(r#"(?s)<script type="application/ld\+json">(.*?)</script>"#)
        .ok()
        .and_then(|r| find(&r, &html));
    let root: Value = data
        .and_then(|d| serde_json::from_str(&d).ok())
        .ok_or(Error::Incomplete)?;
    let artist = text(&root, "/byArtist/name").unwrap_or_default();
    let rows = ["trackList", "tracks", "itemListElement"]
        .iter()
        .find_map(|k| root.get(*k)?.as_array());
    let tracks = rows.into_iter().flatten().filter_map(|t| {
        let by = text(t, "/byArtist/name").or_else(|| text(t, "/artist"));
        Some(Track::of(
            text(t, "/name")?,
            by.unwrap_or_else(|| artist.clone()),
        ))
    });
    let tracks: Vec<Track> = tracks.collect();
    if tracks.is_empty() {
        return Err(Error::Incomplete);
    }
    Ok(Source {
        title: text(&root, "/name").unwrap_or_default(),
        cover: ["/image", "/image/0", "/image/url"]
            .iter()
            .find_map(|p| text(&root, p)),
        tracks,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::load_from;
    use super::*;

    #[test]
    fn dati_nella_pagina() {
        let html = r#"<script type="application/ld+json">{"name":"Disco","image":["https://i"],"byArtist":{"name":"Y"},
            "tracks":[{"name":"a"},{"name":"b","byArtist":{"name":"X"}}]}</script>"#;
        let pages = [
            ("music.amazon.it/albums/B0ABCDEFGH", html),
            ("playlists", "<html>"),
        ];
        let source = load_from(&pages, "music.amazon.it/albums/B0ABCDEFGH?x=1").unwrap();
        assert_eq!(source.tracks, [Track::of("a", "Y"), Track::of("b", "X")]);
        assert_eq!(source.cover.as_deref(), Some("https://i"));
        // Senza i dati non si inventa una playlist vuota.
        assert_eq!(
            load_from(&pages, "https://music.amazon.com/user-playlists/ab12-34"),
            Err(Error::Incomplete)
        );
        for bad in [
            "https://music.amazon.example/albums/B0ABCDEFGH",
            "http://music.amazon.com/albums/B0ABCDEFGH",
            "https://u@music.amazon.com/albums/B0ABCDEFGH",
        ] {
            assert_eq!(load_from(&pages, bad), Err(Error::BadLink), "{bad}");
        }
    }
}
