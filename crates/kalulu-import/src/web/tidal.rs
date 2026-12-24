//! Tidal, dalle pagine che si incorporano negli altri siti.

use super::{Web, find, next_data, page, text};
use crate::{Error, Source, Track};
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::BTreeSet;

/// La pagina incorporata si ferma a cinquanta brani senza dirlo.
const EMBEDDED: usize = 50;

fn search(pattern: &str, text: &str) -> Option<String> {
    find(&Regex::new(pattern).ok()?, text)
}

pub(super) fn load(web: &dyn Web, input: &str) -> Result<Source, Error> {
    let id = |kind: &str, code: &str| {
        search(
            &format!(r"(?i)tidal\.com(?:/browse)?/{kind}/({code})"),
            input.trim(),
        )
    };
    let get = |kind: &str, id: &str| {
        page(web, &format!("https://embed.tidal.com/{kind}/{id}"), &[]).map(|p| p.body)
    };
    if let Some(id) = id("playlist", "[a-f0-9-]+") {
        collection(&get("playlists", &id)?)
    } else if let Some(id) = id("album", r"\d+") {
        collection(&get("albums", &id)?)
    } else if let Some(id) = id("track", r"\d+") {
        single(&get("tracks", &id)?, &id)
    } else {
        Err(Error::BadLink)
    }
}

fn meta(html: &str, property: &str) -> Option<String> {
    let found = search(
        &format!(r#"(?i)<meta\s+property="{property}"\s+content="([^"]+)""#),
        html,
    )?;
    Some(unescape(&found))
}

fn unescape(text: &str) -> String {
    [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&#x27;", "'"),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(text.to_string(), |t, (from, to)| t.replace(from, to))
    .trim()
    .into()
}

/// I dati dei brani scritti nella pagina. Si legge solo il JSON, senza eseguire niente.
fn metadata(html: &str) -> Result<Option<Map<String, Value>>, Error> {
    let start = Regex::new(r"window\.tidalMediaSessionMetadata\s*=\s*")
        .ok()
        .and_then(|r| r.find(html));
    let Some(start) = start else {
        return Ok(None);
    };
    let first = serde_json::Deserializer::from_str(&html[start.end()..])
        .into_iter::<Value>()
        .next();
    match first {
        Some(Ok(Value::Object(all))) => Ok(Some(all)),
        _ => Err(Error::NothingRecognized),
    }
}

fn track(item: &Value) -> Option<Track> {
    Some(Track::of(
        text(item, "/title")?,
        text(item, "/artist").unwrap_or_default(),
    ))
}

fn single(html: &str, id: &str) -> Result<Source, Error> {
    let track = match metadata(html)? {
        Some(all) => all.get(id).and_then(track),
        None => meta(html, "og:title")
            .map(|t| Track::of(t, meta(html, "og:description").unwrap_or_default())),
    };
    let track = track.ok_or(Error::NothingRecognized)?;
    Ok(Source {
        title: track.title.clone(),
        tracks: vec![track],
        ..Default::default()
    })
}

fn collection(html: &str) -> Result<Source, Error> {
    let Some(all) = metadata(html)? else {
        return older_page(html);
    };
    let list = search(
        r"(?s)<media-item-list\b[^>]*>(.*?)</media-item-list\s*>",
        html,
    )
    .ok_or(Error::NothingRecognized)?;
    let entry = Regex::new(r"<list-item\b([^>]*)>").map_err(|_| Error::NothingRecognized)?;
    let entries: Vec<String> = entry.captures_iter(&list).map(|c| c[1].into()).collect();
    let closed = list.matches("</list-item").count();
    if entries.is_empty() || entries.len() >= EMBEDDED || closed != entries.len() {
        return Err(Error::Incomplete);
    }
    let mut ids = Vec::new();
    for entry in &entries {
        if search(r#"product-type="([^"]*)""#, entry).as_deref() != Some("track") {
            return Err(Error::Unsupported);
        }
        ids.push(search(r#"product-id="(\d+)""#, entry).ok_or(Error::Incomplete)?);
    }
    if all.keys().collect::<BTreeSet<_>>() != ids.iter().collect() {
        return Err(Error::Incomplete);
    }
    let tracks: Option<Vec<Track>> = ids.iter().map(|id| track(&all[id])).collect();
    let heading = search(r"(?s)<h1\b[^>]*>(.*?)</h1\s*>", html).ok_or(Error::NothingRecognized)?;
    let title = Regex::new("<[^>]*>").map_or(heading.clone(), |r| {
        r.replace_all(&heading, "").into_owned()
    });
    Ok(Source {
        title: unescape(&title),
        cover: meta(html, "og:image"),
        tracks: tracks.ok_or(Error::Incomplete)?,
        ..Default::default()
    })
}

fn older_page(html: &str) -> Result<Source, Error> {
    let root = next_data(html).ok_or(Error::NothingRecognized)?;
    let rows = ["playlist/tracks", "album/tracks", "tracks"]
        .iter()
        .find_map(|p| root.pointer(&format!("/props/pageProps/{p}"))?.as_array())
        .ok_or(Error::NothingRecognized)?;
    let tracks = rows.iter().filter_map(|t| {
        let artist = text(t, "/artists/0/name").or_else(|| text(t, "/artist/name"));
        Some(Track::of(text(t, "/title")?, artist.unwrap_or_default()))
    });
    Ok(Source {
        tracks: tracks.collect(),
        title: meta(html, "og:title").unwrap_or_default(),
        cover: meta(html, "og:image"),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::load_from;
    use super::*;

    const LIST: &str = "https://tidal.com/playlist/abcd";
    const TRACK: &str = "https://tidal.com/track/112126943";

    fn embed(ids: &[usize], known: &[usize]) -> String {
        let known: Vec<String> = known
            .iter()
            .map(|i| format!(r#""{i}":{{"title":"Song {i}","artist":"Artist"}}"#))
            .collect();
        let rows: String = ids
            .iter()
            .map(|i| format!(r#"<list-item product-id="{i}" product-type="track"></list-item>"#))
            .collect();
        format!(
            r#"<script>window.tidalMediaSessionMetadata={{{}}};</script><h1 class="x"><a href="y">A &amp; B</a></h1>
               <media-item-list>{rows}</media-item-list>"#,
            known.join(",")
        )
    }

    #[test]
    fn raccolte() {
        let load = |html: &str| load_from(&[("embed.tidal.com", html)], LIST);
        let source = load(&embed(&[2, 1, 2], &[1, 2])).unwrap();
        assert_eq!(source.title, "A & B");
        let titles: Vec<&str> = source.tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["Song 2", "Song 1", "Song 2"]);
        let many: Vec<usize> = (1..=50).collect();
        assert_eq!(load(&embed(&many, &many)), Err(Error::Incomplete));
        assert_eq!(
            load(&embed(&many[..49], &many[..49])).unwrap().tracks.len(),
            49
        );
        assert_eq!(load(&embed(&[1, 2], &[1])), Err(Error::Incomplete));
        assert_eq!(load(&embed(&[1], &[1, 2])), Err(Error::Incomplete));
        let one = embed(&[1], &[1]);
        assert!(load(&one.replace("product-id=\"1\"", "product-id=\"\"")).is_err());
        assert!(load(&one.replace("</list-item>", "")).is_err());
        assert!(load(&one.replace("\"Song 1\"", "null")).is_err());
        assert_eq!(
            load(&one.replace("\"track\"", "\"video\"")),
            Err(Error::Unsupported)
        );
        let old = r#"<meta property="og:title" content="Legacy"><script id="__NEXT_DATA__">
            {"props":{"pageProps":{"tracks":[{"title":"Song","artists":[{"name":"Artist"}]}]}}}</script>"#;
        assert_eq!(load(old).unwrap().tracks, [Track::of("Song", "Artist")]);
    }

    #[test]
    fn un_brano_solo() {
        let load = |html: &str| load_from(&[("embed.tidal.com", html)], TRACK);
        let old = r#"<meta property="og:title" content="Original"><meta property="og:description" content="Artist">"#;
        assert_eq!(load(old).unwrap().tracks, [Track::of("Original", "Artist")]);
        let page = |data: &str| {
            format!("{old}<script>window.tidalMediaSessionMetadata = {data};altro()</script>")
        };
        let good = r#"{"1":{"title":"No"},"112126943":{"title":"A \"quote\" }; { \\ end","artist":"A & B"}}"#;
        assert_eq!(
            load(&page(good)).unwrap().tracks,
            [Track::of("A \"quote\" }; { \\ end", "A & B")]
        );
        for data in [
            "{}",
            r#"{"1":{"title":"Other"}}"#,
            r#"{"112126943":{"title":null}}"#,
            r#"{"112126943":{"title":"  "}}"#,
            r#"{"112126943":{"title":"unclosed"}"#,
            "(() => dangerous())()",
        ] {
            assert!(load(&page(data)).is_err(), "{data}");
        }
        assert!(load("<html><title>TIDAL Embed Player</title></html>").is_err());
    }
}
