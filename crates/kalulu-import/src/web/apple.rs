//! Apple Music, con il gettone che il suo sito dà a tutti.

use super::{Loading, Pages, Web, find, json, number, page, text};
use crate::{Error, Source, Track};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use regex::Regex;
use serde_json::Value;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) const API: &str = "https://api.music.apple.com";
const SITE: &str = "https://music.apple.com";

/// Il gettone e quando scade, in secondi.
static TOKEN: Mutex<Option<(String, u64)>> = Mutex::new(None);

pub(super) fn token(web: &dyn Web) -> Result<String, Error> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut kept = TOKEN.lock().unwrap();
    if let Some((token, _)) = kept.as_ref().filter(|t| t.1 > now + 300) {
        return Ok(token.clone());
    }
    let search = |pattern: &str, text: &str| {
        Regex::new(pattern)
            .ok()
            .and_then(|r| find(&r, text))
            .ok_or(Error::Incomplete)
    };
    let html = page(web, &format!("{SITE}/browse"), &[("Accept", "text/html")])?.body;
    let path = search(r#"(/assets/index[^"'\s]*\.js)"#, &html)?;
    let script = page(web, &format!("{SITE}{path}"), &[])?.body;
    let token = search(
        r"(eyJ[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+)",
        &script,
    )?;
    let expiry = token.split('.').nth(1).and_then(|p| {
        let payload = URL_SAFE_NO_PAD.decode(p).ok()?;
        serde_json::from_slice::<Value>(&payload)
            .ok()?
            .get("exp")?
            .as_u64()
    });
    *kept = Some((token.clone(), expiry.unwrap_or(now + 86_400)));
    Ok(token)
}

pub(super) fn track(item: &Value) -> Option<Track> {
    let artist = text(item, "/attributes/artistName").unwrap_or_default();
    Some(Track::of(text(item, "/attributes/name")?, artist))
}

/// Paese, codice e se è un album.
fn parse(input: &str) -> Option<(Option<String>, String, bool)> {
    let input = input.trim();
    for (pattern, album) in [
        (
            r"(?i)music\.apple\.com(?:/([a-z]{2}))?/playlist/(?:[^/]+/)?(pl\.[a-zA-Z0-9_-]+)",
            false,
        ),
        (
            r"(?i)music\.apple\.com(?:/([a-z]{2}))?/album/(?:[^/]+/)?(\d+)",
            true,
        ),
        (r"()(pl\.[a-zA-Z0-9_-]+)", false),
    ] {
        if let Some(c) = Regex::new(pattern).ok()?.captures(input) {
            let country = c
                .get(1)
                .map(|c| c.as_str().to_lowercase())
                .filter(|c| !c.is_empty());
            return Some((country, c[2].into(), album));
        }
    }
    None
}

/// Ciò che Apple Music mette in un link e che non è una lista da importare.
#[derive(Debug, Clone, PartialEq)]
pub enum One {
    Song(Track),
    /// Di un artista basta il nome: la sua pagina è su YouTube Music.
    Artist(String),
}

/// Un brano, anche scelto dentro al suo album (`?i=`), o un artista.
pub(super) fn one(web: &dyn Web, input: &str, country: &str) -> Result<One, Error> {
    let pattern = r"(?i)music\.apple\.com(?:/([a-z]{2}))?/(?:(song|artist)/(?:[^/?#]+/)?(\d+)|album/[^?#]*\?(?:[^#]*&)?i=(\d+))";
    let found = Regex::new(pattern).ok().and_then(|r| r.captures(input.trim())).ok_or(Error::BadLink)?;
    let country = found.get(1).map_or(country, |c| c.as_str()).to_lowercase();
    let id = found.get(3).or(found.get(4)).ok_or(Error::BadLink)?.as_str();
    let artist = found.get(2).is_some_and(|k| k.as_str().eq_ignore_ascii_case("artist"));
    let bearer = format!("Bearer {}", token(web)?);
    let kind = if artist { "artists" } else { "songs" };
    let url = format!("{API}/v1/catalog/{country}/{kind}/{id}");
    let root = json(web, &url, &[("Authorization", bearer.as_str()), ("Origin", SITE)])?;
    let item = root.pointer("/data/0").ok_or(Error::NotFound)?;
    if artist {
        return text(item, "/attributes/name").map(One::Artist).ok_or(Error::Incomplete);
    }
    // Qui album e durata aiutano a trovare la versione giusta.
    Ok(One::Song(Track {
        album: text(item, "/attributes/albumName").unwrap_or_default(),
        duration: number(item, "/attributes/durationInMillis").map(|ms| (ms / 1000) as u32),
        ..track(item).ok_or(Error::Incomplete)?
    }))
}

pub(super) fn load(
    web: &dyn Web,
    input: &str,
    country: &str,
    loading: Loading,
) -> Result<Source, Error> {
    let (link_country, id, album) = parse(input).ok_or(Error::BadLink)?;
    let country = link_country.unwrap_or_else(|| country.to_lowercase());
    let bearer = format!("Bearer {}", token(web)?);
    let headers = [("Authorization", bearer.as_str()), ("Origin", SITE)];
    let kind = if album { "albums" } else { "playlists" };
    let url = format!("{API}/v1/catalog/{country}/{kind}/{id}");
    let root = json(web, &url, &headers)?;
    let item = root.pointer("/data/0").ok_or(Error::NotFound)?;
    let total = number(item, "/attributes/trackCount");
    let pages = Pages {
        web,
        headers: &headers,
        origin: API,
        total,
    };
    let mut tracks = Vec::new();
    if album {
        let embedded = item
            .pointer("/relationships/tracks")
            .ok_or(Error::Incomplete)?;
        let artist = text(item, "/attributes/artistName").unwrap_or_default();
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
        tracks.extend(super::list(embedded, "/data")?.iter().filter_map(track));
        pages.follow(text(embedded, "/next"), &mut tracks, track, loading)?;
        // Un album si sa quanto è lungo: a metà non si importa.
        if total.is_some_and(|t| t != tracks.len()) {
            return Err(Error::Incomplete);
        }
    } else {
        let first = format!("/v1/catalog/{country}/{kind}/{id}/tracks?limit=100");
        pages.follow(Some(first), &mut tracks, track, loading)?;
    }
    let cover = text(item, "/attributes/artwork/url").filter(|_| !album);
    Ok(Source {
        title: text(item, "/attributes/name").unwrap_or_default(),
        cover: cover.map(|c| c.replace("{w}", "1000").replace("{h}", "1000")),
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
        // {"exp":99999999999}
        let script = "x=\"eyJhbGciOiJFUzI1NiIsInR5cCI6Ikp.eyJleHAiOjk5OTk5OTk5OTk5fQ.abc\"";
        let site = [
            ("/browse", "<script src=\"/assets/index-1.js\">"),
            ("/assets/index-1.js", script),
        ];
        let song = |n: &str| format!(r#"{{"attributes":{{"name":"{n}","artistName":"X"}}}}"#);
        let list = [
            ("offset=1", format!(r#"{{"data":[{}]}}"#, song("b"))),
            ("playlists/pl.abc/tracks", format!(r#"{{"data":[{}],"next":"/v1/n?offset=1"}}"#, song("a"))),
            (
                "catalog/fr/playlists/pl.abc",
                r#"{"data":[{"attributes":{"name":"Lista","trackCount":2,"artwork":{"url":"https://a/{w}x{h}.jpg"}}}]}"#.into(),
            ),
            (
                "albums/12",
                format!(
                    r#"{{"data":[{{"attributes":{{"name":"Disco","artistName":"Y","trackCount":2}},
                        "relationships":{{"tracks":{{"data":[{{"attributes":{{"name":"solo"}}}}],"next":"/v1/n?offset=1"}}}}}}]}}"#
                ),
            ),
            (
                "albums/13",
                r#"{"data":[{"attributes":{"name":"Disco","trackCount":3},"relationships":{"tracks":{"data":[]}}}]}"#.into(),
            ),
        ];
        let pages: Vec<(&'static str, &str)> = site
            .into_iter()
            .chain(list.iter().map(|(u, b)| (*u, b.as_str())))
            .collect();
        let source = load_from(&pages, "https://music.apple.com/fr/playlist/lista/pl.abc").unwrap();
        assert_eq!((source.title.as_str(), source.tracks.len()), ("Lista", 2));
        assert_eq!(source.cover.as_deref(), Some("https://a/1000x1000.jpg"));
        let source = load_from(&pages, "https://music.apple.com/it/album/disco/12").unwrap();
        assert_eq!(source.tracks, [Track::of("solo", "Y"), Track::of("b", "X")]);
        assert_eq!(
            load_from(&pages, "https://music.apple.com/it/album/13"),
            Err(Error::Incomplete)
        );
    }

    #[test]
    fn brani_e_artisti() {
        let script = "x=\"eyJhbGciOiJFUzI1NiIsInR5cCI6Ikp.eyJleHAiOjk5OTk5OTk5OTk5fQ.abc\"";
        let web = super::super::tests::Fake::new(&[
            ("/browse", "<script src=\"/assets/index-1.js\">"),
            ("/assets/index-1.js", script),
            (
                "catalog/fr/songs/77",
                r#"{"data":[{"attributes":{"name":"Uno","artistName":"X","albumName":"Disco","durationInMillis":200900}}]}"#,
            ),
            ("catalog/it/artists/5", r#"{"data":[{"attributes":{"name":"Mina"}}]}"#),
        ]);
        let song = One::Song(Track { album: "Disco".into(), duration: Some(200), ..Track::of("Uno", "X") });
        for link in [
            "https://music.apple.com/fr/album/disco/12?i=77",
            "https://music.apple.com/fr/album/disco/12?uo=4&i=77#x",
            "https://geo.music.apple.com/FR/song/uno/77",
            "https://music.apple.com/fr/song/77",
        ] {
            assert_eq!(one(&web, link, "IT"), Ok(song.clone()), "{link}");
        }
        assert_eq!(one(&web, "https://music.apple.com/artist/mina/5", "IT"), Ok(One::Artist("Mina".into())));
        assert_eq!(one(&web, "https://music.apple.com/fr/song/78", "IT"), Err(Error::NotFound));
        assert_eq!(one(&web, "https://music.apple.com/fr/album/disco/12", "IT"), Err(Error::BadLink));
    }
}
