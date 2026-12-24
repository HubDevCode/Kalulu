//! Deezer, con la sua API aperta.

use super::{Loading, Pages, Web, find, json, number, page, text};
use crate::{Error, Source, Track};
use regex::Regex;
use serde_json::Value;

pub(super) const API: &str = "https://api.deezer.com";

pub(super) fn track(item: &Value) -> Option<Track> {
    Some(Track::of(
        text(item, "/title")?,
        text(item, "/artist/name").unwrap_or_default(),
    ))
}

fn parse(web: &dyn Web, input: &str) -> Option<(&'static str, String)> {
    let mut link = input.trim().to_string();
    if link.contains("deezer.page.link") {
        if !link.starts_with("https://deezer.page.link/") {
            return None;
        }
        link = page(web, &link, &[]).ok()?.url;
        let host = link
            .strip_prefix("https://")?
            .split('/')
            .next()?
            .to_string();
        if host != "deezer.com" && !host.ends_with(".deezer.com") {
            return None;
        }
    }
    let id = |kind: &str| {
        let pattern = format!(r"(?i)deezer\.com(?:/[a-z]{{2}})?/{kind}/(\d+)");
        find(&Regex::new(&pattern).ok()?, &link)
    };
    id("playlist")
        .map(|i| ("playlist", i))
        .or_else(|| Some(("album", id("album")?)))
}

pub(super) fn load(web: &dyn Web, input: &str, loading: Loading) -> Result<Source, Error> {
    let (kind, id) = parse(web, input).ok_or(Error::BadLink)?;
    let root = json(web, &format!("{API}/{kind}/{id}"), &[])?;
    if root.get("error").is_some() {
        return Err(Error::NotFound);
    }
    let total = number(&root, "/nb_tracks");
    let pages = Pages {
        web,
        headers: &[],
        origin: API,
        total,
    };
    let mut tracks = Vec::new();
    if kind == "album" {
        // Nella pagina dell'album c'è solo un assaggio, senza dire che continua.
        let artist = text(&root, "/artist/name").unwrap_or_default();
        let track = |t: &Value| {
            let track = track(t)?;
            Some(if track.artist.is_empty() {
                Track {
                    artist: artist.clone(),
                    ..track
                }
            } else {
                track
            })
        };
        pages.follow(
            Some(format!("/album/{id}/tracks")),
            &mut tracks,
            track,
            loading,
        )?;
        if total.is_some_and(|t| tracks.len() < t) {
            return Err(Error::Incomplete);
        }
    } else {
        let first = root.pointer("/tracks/data").and_then(Value::as_array);
        tracks.extend(first.into_iter().flatten().filter_map(track));
        loading(tracks.len(), total);
        pages.follow(text(&root, "/tracks/next"), &mut tracks, track, loading)?;
    }
    Ok(Source {
        title: text(&root, "/title").unwrap_or_default(),
        cover: text(&root, "/picture_xl"),
        tracks,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::load_from;
    use super::*;

    #[test]
    fn playlist_e_album() {
        let row = |t: &str| format!(r#"{{"title":"{t}","artist":{{"name":"X"}}}}"#);
        let pages = [
            ("index=1", format!(r#"{{"data":[{}]}}"#, row("b"))),
            (
                "/playlist/12",
                format!(
                    r#"{{"title":"Lista","nb_tracks":2,"picture_xl":"https://p","tracks":{{"data":[{}],"next":"https://api.deezer.com/x?index=1"}}}}"#,
                    row("a")
                ),
            ),
            (
                "/playlist/13",
                r#"{"tracks":{"data":[],"next":"https://altrove.example/x"}}"#.into(),
            ),
            ("/playlist/14", r#"{"error":{"message":"no data"}}"#.into()),
            (
                "/album/9/tracks",
                format!(r#"{{"data":[{},{{"title":"solo"}}],"total":2}}"#, row("a")),
            ),
            (
                "/album/9",
                r#"{"title":"Disco","nb_tracks":2,"artist":{"name":"Y"}}"#.into(),
            ),
            ("/album/8/tracks", format!(r#"{{"data":[{}]}}"#, row("a"))),
            ("/album/8", r#"{"title":"Disco","nb_tracks":2}"#.into()),
        ];
        let pages: Vec<(&'static str, &str)> =
            pages.iter().map(|(u, b)| (*u, b.as_str())).collect();
        let source = load_from(&pages, "https://www.deezer.com/it/playlist/12").unwrap();
        assert_eq!(source.tracks, [Track::of("a", "X"), Track::of("b", "X")]);
        let source = load_from(&pages, "https://deezer.com/album/9").unwrap();
        assert_eq!(source.tracks[1], Track::of("solo", "Y"));
        // Un indirizzo che porta fuori da Deezer non si segue.
        assert_eq!(
            load_from(&pages, "https://deezer.com/playlist/13"),
            Err(Error::Incomplete)
        );
        assert_eq!(
            load_from(&pages, "https://deezer.com/playlist/14"),
            Err(Error::NotFound)
        );
        assert_eq!(
            load_from(&pages, "https://deezer.com/album/8"),
            Err(Error::Incomplete)
        );
        assert_eq!(
            load_from(&pages, "https://deezer.page.link.example/x"),
            Err(Error::BadLink)
        );
    }
}
