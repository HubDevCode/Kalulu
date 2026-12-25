//! Last.fm: accesso, ascolti, brani preferiti, cronologia e notizie sugli artisti.
//! Serve una chiave dell'app, da registrare su last.fm/api.

use kalulu_lang::tr;
use crate::http::{Error, Kind, Reply, agent, read};
use crate::scrobble::Listen;
use md5::{Digest, Md5};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;
use std::time::Duration;
use ureq::Agent;

const API: &str = "https://ws.audioscrobbler.com/2.0/";
/// L'immagine che Last.fm usa quando non ne ha una.
const NO_IMAGE: &str = "2a96cbd8b46e442fc41c2b86b821562f";
const HISTORY_PAGE: usize = 200;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keys {
    pub key: String,
    pub secret: String,
}

impl Keys {
    /// Quelle dell'app da cui viene Kalulu: sono pubbliche, scritte nel suo codice apposta per chi la compila.
    pub fn built_in() -> Self {
        Self { key: "b78b45822bf96da886e41623cd85a280".into(), secret: "2194dc94997f0d60e65266c8fb832095".into() }
    }
}

#[derive(Clone)]
pub struct LastFm {
    pub(crate) agent: Agent,
    keys: Keys,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Played {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    /// In secondi; `None` se lo si sta ascoltando adesso.
    pub at: Option<u64>,
    pub thumbnail: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArtistInfo {
    pub bio: Option<String>,
    pub genres: Vec<String>,
    pub similar: Vec<String>,
    pub listeners: Option<String>,
    pub plays: Option<String>,
    pub photo: Option<String>,
}

type Params<'a> = BTreeMap<&'a str, String>;

fn reply(reply: Reply) -> Result<Value, Error> {
    let code = reply.body.as_ref().and_then(|b| b.get("error")?.as_i64());
    let Some(code) = code else {
        return reply.success();
    };
    let kind = match code {
        4 | 9 | 14 => Kind::SignedOut,
        11 | 16 | 29 => Kind::Retry,
        _ => Kind::Permanent,
    };
    let message = reply.body.as_ref().and_then(|b| b["message"].as_str());
    Err(Error {
        kind,
        code: Some(code),
        ..reply.error(message)
    })
}

fn image(list: &Value) -> Option<String> {
    let mut urls = list.as_array()?.iter().filter_map(|i| i["#text"].as_str());
    urls.rfind(|u| !u.is_empty() && !u.contains(NO_IMAGE))
        .map(full_size)
}

fn full_size(url: &str) -> String {
    static SIZE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"i/u/[a-zA-Z0-9]+/").unwrap());
    SIZE.replace(url, "i/u/ar0/").into()
}

fn played(track: &Value) -> Option<Played> {
    let name = |v: &Value| {
        v["#text"]
            .as_str()
            .or(v["name"].as_str())
            .or(v.as_str())
            .map(|t| t.trim().to_string())
    };
    let filled = |t: &String| !t.is_empty();
    Some(Played {
        title: track["name"].as_str().filter(|t| !t.is_empty())?.into(),
        artist: name(&track["artist"]).filter(filled)?,
        album: name(&track["album"]).filter(filled),
        at: track["date"]["uts"].as_str().and_then(|t| t.parse().ok()),
        thumbnail: image(&track["image"]),
    })
}

fn one_or_many(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(items) => items.iter().collect(),
        Value::Object(_) => vec![v],
        _ => Vec::new(),
    }
}

impl LastFm {
    pub fn new(keys: Keys) -> Self {
        Self {
            agent: agent(),
            keys,
        }
    }

    pub fn is_configured(&self) -> bool {
        !self.keys.key.is_empty() && !self.keys.secret.is_empty()
    }

    fn sign(&self, params: &Params) -> String {
        let text: String = params.iter().map(|(k, v)| format!("{k}{v}")).collect();
        Md5::digest(text + &self.keys.secret)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn post(&self, method: &str, mut params: Params) -> Result<Value, Error> {
        if !self.is_configured() {
            return Err(Error::new(Kind::Permanent, tr("the Last.fm key is missing")));
        }
        params.insert("method", method.into());
        params.insert("api_key", self.keys.key.clone());
        let signature = self.sign(&params);
        params.insert("api_sig", signature);
        params.insert("format", "json".into());
        reply(read(self.agent.post(API).send_form(params)?))
    }

    fn get(&self, method: &str, params: &[(&str, &str)]) -> Result<Value, Error> {
        let common = [
            ("method", method),
            ("api_key", self.keys.key.as_str()),
            ("format", "json"),
        ];
        let request = self
            .agent
            .get(API)
            .query_pairs(common)
            .query_pairs(params.iter().copied());
        reply(read(request.call()?))
    }

    /// Restituisce il nome e la chiave da conservare. La password non si salva.
    pub fn login(&self, name: &str, password: &str) -> Result<(String, String), Error> {
        let params = Params::from([("username", name.into()), ("password", password.into())]);
        let body = self.post("auth.getMobileSession", params)?;
        let get = |key: &str| {
            body["session"][key]
                .as_str()
                .filter(|v| !v.is_empty())
                .map(String::from)
        };
        get("name")
            .zip(get("key"))
            .ok_or_else(|| Error::new(Kind::Retry, "accesso incompleto"))
    }

    pub(crate) fn now_playing(&self, session: &str, listen: &Listen) -> Result<(), Error> {
        self.post("track.updateNowPlaying", params(session, listen))
            .map(drop)
    }

    pub(crate) fn scrobble(&self, session: &str, listen: &Listen, at: u64) -> Result<(), Error> {
        let mut params = params(session, listen);
        params.insert("timestamp", at.to_string());
        params.insert("chosenByUser", "1".into());
        let body = self.post("track.scrobble", params)?;
        let accepted = &body["scrobbles"]["@attr"]["accepted"];
        let accepted = accepted
            .as_i64()
            .or_else(|| accepted.as_str()?.parse().ok());
        if accepted > Some(0) {
            Ok(())
        } else {
            Err(Error::new(Kind::Permanent, "ascolto rifiutato"))
        }
    }

    pub fn love(&self, session: &str, artist: &str, title: &str, love: bool) -> Result<(), Error> {
        let params = Params::from([
            ("artist", artist.into()),
            ("track", title.into()),
            ("sk", session.into()),
        ]);
        self.post(if love { "track.love" } else { "track.unlove" }, params)
            .map(drop)
    }

    /// Gli ultimi ascolti, compreso quello in corso.
    pub fn recent(&self, user: &str, limit: u32) -> Result<Vec<Played>, Error> {
        let body = self.get(
            "user.getRecentTracks",
            &[("user", user), ("limit", &limit.to_string())],
        )?;
        Ok(one_or_many(&body["recenttracks"]["track"])
            .into_iter()
            .filter_map(played)
            .collect())
    }

    /// I brani più ascoltati e quante volte. `period`: `7day`, `1month`, `3month`, `6month`, `12month`, `overall`.
    pub fn top(&self, user: &str, period: &str, limit: u32) -> Result<Vec<(Played, u64)>, Error> {
        let body = self.get(
            "user.getTopTracks",
            &[
                ("user", user),
                ("period", period),
                ("limit", &limit.to_string()),
            ],
        )?;
        let count = |t: &Value| {
            t["playcount"]
                .as_str()
                .and_then(|c| c.parse().ok())
                .unwrap_or(0)
        };
        Ok(one_or_many(&body["toptracks"]["track"])
            .into_iter()
            .filter_map(|t| Some((played(t)?, count(t))))
            .collect())
    }

    /// Tutti gli ascolti tra due istanti, in secondi. `progress` riceve pagina e totale.
    pub fn history(
        &self,
        user: &str,
        since: u64,
        until: u64,
        mut progress: impl FnMut(u64, u64) -> bool,
    ) -> Result<Vec<Played>, Error> {
        let (from, to) = (since.saturating_sub(1).to_string(), (until + 1).to_string());
        let mut found = Vec::new();
        let (mut page, mut pages) = (1, 1);
        while page <= pages {
            let (number, limit) = (page.to_string(), HISTORY_PAGE.to_string());
            let body = self.get(
                "user.getRecentTracks",
                &[
                    ("user", user),
                    ("limit", &limit),
                    ("page", &number),
                    ("from", &from),
                    ("to", &to),
                ],
            )?;
            let total = body["recenttracks"]["@attr"]["totalPages"]
                .as_str()
                .and_then(|t| t.parse().ok());
            pages = total.unwrap_or(0u64).min(1250);
            let tracks = one_or_many(&body["recenttracks"]["track"]);
            found.extend(
                tracks
                    .into_iter()
                    .filter_map(played)
                    .filter(|p| p.at.is_some_and(|at| (since..=until).contains(&at))),
            );
            if !progress(page, pages) {
                break;
            }
            page += 1;
            if page <= pages {
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        Ok(found)
    }

    /// Notizie su un artista. `titles` sono alcuni suoi brani, per non confonderlo con un omonimo.
    pub fn artist(
        &self,
        name: &str,
        language: &str,
        titles: &[String],
    ) -> Result<Option<ArtistInfo>, Error> {
        if !self.keys.key.is_empty() {
            let params = [("artist", name), ("autocorrect", "1"), ("lang", language)];
            if let Ok(body) = self.get("artist.getInfo", &params) {
                let mut known = Vec::new();
                for (method, root, item) in [
                    ("artist.getTopTracks", "toptracks", "track"),
                    ("artist.getTopAlbums", "topalbums", "album"),
                ] {
                    if let Ok(body) = self.get(method, &[("artist", name), ("limit", "50")]) {
                        known.extend(names(&body[root][item]));
                    }
                }
                if !known.is_empty() {
                    return Ok(same_artist(titles, &known).then(|| from_api(&body["artist"])));
                }
            }
        }
        let page = self.page(&artist_url(name), language)?;
        Ok(page
            .filter(|p| same_artist(titles, &page_titles(p, name)))
            .map(|p| from_page(&p)))
    }

    /// Le fotografie di un artista.
    pub fn photos(&self, name: &str, language: &str) -> Result<Vec<String>, Error> {
        let url = artist_url(name);
        let found = self
            .page(&format!("{url}/+images"), language)?
            .map(|p| gallery(&p))
            .unwrap_or_default();
        if !found.is_empty() {
            return Ok(found);
        }
        Ok(self
            .page(&url, language)?
            .map(|p| gallery(&p))
            .unwrap_or_default())
    }

    fn page(&self, url: &str, language: &str) -> Result<Option<String>, Error> {
        let mut response = self
            .agent
            .get(url)
            .header("Accept", "text/html")
            .header("Accept-Language", language)
            .call()?;
        let html = response
            .body_mut()
            .with_config()
            .limit(2 * 1024 * 1024)
            .read_to_string()?;
        let blocked = html.contains("Client Challenge")
            || html.contains("cf-chl-")
            || html.contains("Rate Limited");
        Ok((response.status().is_success() && !blocked).then_some(html))
    }
}

fn params(session: &str, listen: &Listen) -> Params<'static> {
    let mut params = Params::from([
        ("artist", listen.artist.clone()),
        ("albumArtist", listen.artist.clone()),
        ("track", listen.title.clone()),
        ("sk", session.into()),
    ]);
    params.extend(listen.album.clone().map(|a| ("album", a)));
    params.extend(listen.duration.map(|d| ("duration", d.to_string())));
    params
}

// --- Artisti ---

macro_rules! regex {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).unwrap());
    };
}
regex!(TAGS, r"<[^>]+>");
regex!(
    MORE,
    r"(?i)\s*\(?…?\)?\s*(read more( on last\.fm)?)?\s*\.?\s*$"
);
regex!(NOTES, r"\s*[(\[][^)\]]*[)\]]");
regex!(SUFFIX, r"\s+-\s+.*$");
regex!(
    TITLE_LINK,
    r#"href="/music/([^"/]+)/([^"/?#]+)(?:/([^"/?#]+))?""#
);
regex!(TAG_LINK, r#"href="/tag/([^"]+)""#);
regex!(BIO, r"(?s)truncate-4-lines[^>]*>(.*?)</(?:p|div)");
regex!(
    COUNTS,
    r#"(?s)header-metadata-tnew-title[^>]*>\s*(\w+)\s*</h4.*?intabbr[^"]*"\s*title="([^"]+)"#
);
regex!(
    GALLERY,
    r#"(?s)<li[^>]*class="[^"]*image-list-item[^"]*"[^>]*>.*?<img[^>]*src="([^"]+)""#
);
regex!(
    PHOTO,
    r"https://lastfm(?:-img)?\.freetls\.fastly\.net/i/u/[a-zA-Z0-9]+/[a-zA-Z0-9]+(?:\.(?:jpg|png|webp|jpeg))?"
);

fn names(list: &Value) -> Vec<String> {
    let names = one_or_many(list)
        .into_iter()
        .filter_map(|v| v["name"].as_str());
    names
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .collect()
}

fn clean(html: &str) -> Option<String> {
    let text = TAGS
        .replace_all(html, "")
        .replace("&amp;", "&")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&quot;", "\"");
    let text = MORE.replace_all(&text, "").trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn from_api(artist: &Value) -> ArtistInfo {
    let count = |key: &str| {
        artist["stats"][key]
            .as_str()
            .filter(|c| c.parse::<u64>().is_ok())
            .map(Into::into)
    };
    ArtistInfo {
        bio: artist["bio"]["summary"].as_str().and_then(clean),
        genres: names(&artist["tags"]["tag"]),
        similar: names(&artist["similar"]["artist"]),
        listeners: count("listeners"),
        plays: count("playcount"),
        photo: image(&artist["image"]),
    }
}

fn from_page(html: &str) -> ArtistInfo {
    let count = |name: &str| {
        COUNTS
            .captures_iter(html)
            .find(|c| c[1].eq_ignore_ascii_case(name))
            .map(|c| c[2].to_string())
    };
    let mut genres: Vec<String> = Vec::new();
    for tag in TAG_LINK.captures_iter(html).map(|c| c[1].replace('+', " ")) {
        if !genres.contains(&tag) && genres.len() < 20 {
            genres.push(tag);
        }
    }
    ArtistInfo {
        bio: BIO.captures(html).and_then(|c| clean(&c[1])),
        genres,
        similar: Vec::new(),
        listeners: count("listeners"),
        plays: count("scrobbles"),
        photo: gallery(html).into_iter().next(),
    }
}

fn gallery(html: &str) -> Vec<String> {
    let mut found: Vec<&str> = GALLERY
        .captures_iter(html)
        .map(|c| c.get(1).unwrap().as_str())
        .collect();
    if found.is_empty() {
        found = PHOTO.find_iter(html).take(5).map(|m| m.as_str()).collect();
    }
    let mut seen = HashSet::new();
    let good = found
        .into_iter()
        .filter(|u| PHOTO.is_match(u) && !u.contains(NO_IMAGE))
        .map(full_size);
    good.filter(|u| seen.insert(u.clone())).take(20).collect()
}

fn artist_url(name: &str) -> String {
    let byte = |b: u8| match b {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' => char::from(b).to_string(),
        b' ' => "+".into(),
        _ => format!("%{b:02X}"),
    };
    format!(
        "https://www.last.fm/music/{}",
        name.trim().bytes().map(byte).collect::<String>()
    )
}

fn unescape(text: &str) -> String {
    let (mut out, mut bytes) = (Vec::new(), text.bytes());
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'+' => b' ',
            b'%' => {
                let hex: String = bytes.by_ref().take(2).map(char::from).collect();
                u8::from_str_radix(&hex, 16).unwrap_or(b'?')
            }
            _ => b,
        });
    }
    String::from_utf8_lossy(&out).into()
}

fn bare(title: &str) -> String {
    let title = title.to_lowercase();
    let title = NOTES.replace_all(&title, "");
    SUFFIX
        .replace(&title, "")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn page_titles(html: &str, artist: &str) -> Vec<String> {
    let links = TITLE_LINK
        .captures_iter(html)
        .filter(|c| bare(&unescape(&c[1])) == bare(artist));
    links
        .filter_map(|c| match (&c[2], c.get(3)) {
            ("_", Some(title)) => Some(unescape(title.as_str())),
            (album, None) if !album.starts_with('+') && album != "_" => Some(unescape(album)),
            _ => None,
        })
        .take(100)
        .collect()
}

/// Almeno due titoli in comune, o uno se ne conosciamo solo uno.
fn same_artist(ours: &[String], theirs: &[String]) -> bool {
    let set = |titles: &[String]| {
        titles
            .iter()
            .map(|t| bare(t))
            .filter(|t| !t.is_empty())
            .collect::<HashSet<_>>()
    };
    let (ours, theirs) = (set(ours), set(theirs));
    let needed = 2.min(ours.len()).min(theirs.len());
    needed > 0 && ours.intersection(&theirs).count() >= needed
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn firma_ed_errori() {
        let lastfm = LastFm::new(Keys {
            key: "k".into(),
            secret: "segreto".into(),
        });
        let params = Params::from([
            ("method", "track.love".into()),
            ("api_key", "k".into()),
            ("track", "è".into()),
        ]);
        // md5("api_keykmethodtrack.lovetrackèsegreto")
        let expected: String = Md5::digest("api_keykmethodtrack.lovetrackèsegreto")
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(lastfm.sign(&params), expected);
        let failed = |code: i64| {
            let body = Some(json!({ "error": code, "message": "no" }));
            super::reply(Reply {
                status: ureq::http::StatusCode::OK,
                body,
                retry_after: None,
            })
            .unwrap_err()
            .kind
        };
        assert_eq!(
            [failed(9), failed(29), failed(6)],
            [Kind::SignedOut, Kind::Retry, Kind::Permanent]
        );
    }

    #[test]
    fn legge_gli_ascolti() {
        let track = json!({ "name": "Hello", "artist": { "#text": "Adele" }, "album": { "#text": "" }, "date": { "uts": "12" },
            "image": [{ "#text": "https://lastfm.freetls.fastly.net/i/u/34s/a.jpg" }, { "#text": "" }] });
        let found = played(&track).unwrap();
        assert_eq!(
            (found.artist.as_str(), found.album, found.at),
            ("Adele", None, Some(12))
        );
        assert_eq!(
            found.thumbnail.unwrap(),
            "https://lastfm.freetls.fastly.net/i/u/ar0/a.jpg"
        );
    }

    #[test]
    fn riconosce_gli_omonimi() {
        let html = r#"<a href="/music/Nirvana/_/Come+As+You+Are"></a><a href="/music/Nirvana/Nevermind"></a>
            <a href="/music/Nirvana/+images"></a><a href="/tag/grunge"></a>
            <li class="image-list-item-wrapper"><a><img src="https://lastfm.freetls.fastly.net/i/u/avatar170s/abc.jpg"></a></li>
            <p class="wiki truncate-4-lines">Una <b>band</b>… read more</p>"#;
        let titles = page_titles(html, "nirvana");
        assert_eq!(titles, ["Come As You Are", "Nevermind"]);
        let ours = |t: &[&str]| t.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        assert!(same_artist(
            &ours(&["Come as You Are (Remastered)", "Nevermind"]),
            &titles
        ));
        assert!(!same_artist(
            &ours(&["Rainbow Chaser", "Pentecost Hotel"]),
            &titles
        ));
        let info = from_page(html);
        assert_eq!(
            (info.bio.as_deref(), info.genres.as_slice()),
            (Some("Una band"), ["grunge".to_string()].as_slice())
        );
        assert_eq!(
            info.photo.as_deref(),
            Some("https://lastfm.freetls.fastly.net/i/u/ar0/abc.jpg")
        );
        assert_eq!(
            artist_url("AC/DC è"),
            "https://www.last.fm/music/AC%2FDC+%C3%A8"
        );
    }

    #[test]
    #[ignore = "usa la rete"]
    fn dal_vivo() {
        let lastfm = LastFm::new(Keys::default());
        let titles = ["Come as You Are".to_string(), "Lithium".into()];
        println!("{:?}", lastfm.artist("Nirvana", "it", &titles));
        println!("{:?}", lastfm.photos("Nirvana", "it").map(|p| p.len()));
    }
}
