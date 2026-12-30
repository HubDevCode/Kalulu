//! Le playlist pubbliche di altri servizi, dal loro link, e quelle di un account con i suoi cookie.

mod accounts;
mod amazon;
mod apple;
mod deezer;
mod spotify;
mod tidal;

pub use accounts::{Login, RemotePlaylist};
pub use apple::One;

use crate::{Error, MAX_TRACKS, Source, Track};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;
use std::time::Duration;

const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";
const MAX_BODY: u64 = 16 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Provider {
    Spotify,
    AppleMusic,
    Deezer,
    YouTube,
    Tidal,
    Amazon,
}

impl Provider {
    pub fn name(self) -> &'static str {
        match self {
            Provider::Spotify => "Spotify",
            Provider::AppleMusic => "Apple Music",
            Provider::Deezer => "Deezer",
            Provider::YouTube => "YouTube Music",
            Provider::Tidal => "Tidal",
            Provider::Amazon => "Amazon Music",
        }
    }
}

pub struct Request<'a> {
    pub url: &'a str,
    pub headers: &'a [(&'a str, &'a str)],
    /// Con un corpo è una POST.
    pub body: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Reply {
    pub status: u16,
    pub body: String,
    pub retry_after: Option<u64>,
    /// L'indirizzo dopo i rimandi.
    pub url: String,
}

/// Chi fa le richieste. `None` se la risposta non arriva.
pub trait Web: Send + Sync {
    fn send(&self, request: &Request) -> Option<Reply>;
}

pub struct Http(ureq::Agent);

impl Default for Http {
    fn default() -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(15)))
            .user_agent(USER_AGENT)
            .build();
        Self(config.into())
    }
}

impl Web for Http {
    fn send(&self, request: &Request) -> Option<Reply> {
        use ureq::ResponseExt;
        let headers = request.headers;
        let mut reply = match &request.body {
            Some(body) => headers
                .iter()
                .fold(self.0.post(request.url), |r, (k, v)| r.header(*k, *v))
                .send(body.as_str()),
            None => headers
                .iter()
                .fold(self.0.get(request.url), |r, (k, v)| r.header(*k, *v))
                .call(),
        }
        .ok()?;
        let retry_after = reply
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok()?.parse().ok());
        Some(Reply {
            status: reply.status().as_u16(),
            retry_after,
            url: reply.get_uri().to_string(),
            body: reply
                .body_mut()
                .with_config()
                .limit(MAX_BODY)
                .read_to_string()
                .ok()?,
        })
    }
}

/// Quanti brani sono arrivati e quanti sono, se si sa. Con `false` si smette.
pub type Loading<'a> = &'a mut dyn FnMut(usize, Option<usize>) -> bool;

/// Di che servizio è un link.
pub fn provider_of(input: &str) -> Option<Provider> {
    let text = input.trim().to_lowercase();
    let code = |pattern: &str| Regex::new(pattern).is_ok_and(|r| r.is_match(&text));
    if text.contains("spotify.com")
        || text.starts_with("spotify:playlist:")
        || text.starts_with("spotify:album:")
        || code("^[a-z0-9]{22}$")
    {
        Some(Provider::Spotify)
    } else if text.contains("music.apple.com") || text.starts_with("pl.") {
        Some(Provider::AppleMusic)
    } else if text.contains("deezer.com") || text.contains("deezer.page.link") {
        Some(Provider::Deezer)
    } else if text.contains("youtube.com") || text.contains("youtu.be") {
        Some(Provider::YouTube)
    } else if text.contains("tidal.com") {
        Some(Provider::Tidal)
    } else if text.contains("music.amazon.") || code("^b0[a-z0-9]{8}$") {
        Some(Provider::Amazon)
    } else if code(r"^((vl)?(pl|uu|ll|fl|wl|hl|rd|tl)|olak5uy_)[a-z0-9_-]{8,}$") {
        Some(Provider::YouTube)
    } else {
        None
    }
}

/// Legge la playlist o l'album di un link. YouTube si legge altrove. `country` serve ad Apple Music.
pub fn load(web: &dyn Web, input: &str, country: &str, loading: Loading) -> Result<Source, Error> {
    let provider = provider_of(input).ok_or(Error::BadLink)?;
    let source = match provider {
        Provider::Spotify => spotify::load(web, input, loading),
        Provider::AppleMusic => apple::load(web, input, country, loading),
        Provider::Deezer => deezer::load(web, input, loading),
        Provider::Tidal => tidal::load(web, input),
        Provider::Amazon => amazon::load(web, input),
        Provider::YouTube => Err(Error::BadLink),
    }?;
    if source.tracks.is_empty() {
        return Err(Error::Empty);
    }
    Ok(Source {
        provider: Some(provider),
        ..source
    })
}

/// Un brano o un artista da un link di Apple Music.
pub(crate) fn apple_one(web: &dyn Web, input: &str, country: &str) -> Result<One, Error> {
    apple::one(web, input, country)
}

/// Dove porta un link accorciato di Spotify.
pub(crate) fn follow(web: &dyn Web, link: &str) -> Option<String> {
    let reply = web.send(&Request { url: link, headers: &[("Accept", "text/html")], body: None })?;
    let pattern = Regex::new(r"(https://open\.spotify\.com/[A-Za-z0-9/_-]+)").ok()?;
    // A volte il rimando non è vero: l'indirizzo sta scritto nella pagina.
    find(&pattern, &reply.url).or_else(|| find(&pattern, &reply.body))
}

/// Una pagina, che deve esserci.
fn page(web: &dyn Web, url: &str, headers: &[(&str, &str)]) -> Result<Reply, Error> {
    let reply = web
        .send(&Request {
            url,
            headers,
            body: None,
        })
        .ok_or(Error::Incomplete)?;
    match reply.status {
        200..300 => Ok(reply),
        404 | 410 => Err(Error::NotFound),
        401 | 403 => Err(Error::SignedOut),
        _ => Err(Error::Incomplete),
    }
}

fn json(web: &dyn Web, url: &str, headers: &[(&str, &str)]) -> Result<Value, Error> {
    serde_json::from_str(&page(web, url, headers)?.body).map_err(|_| Error::Incomplete)
}

/// Un testo non vuoto, seguendo un percorso come `/artist/name`.
fn text(value: &Value, path: &str) -> Option<String> {
    let text = value.pointer(path)?.as_str()?.trim().replace('\u{a0}', " ");
    (!text.is_empty()).then_some(text)
}

fn number(value: &Value, path: &str) -> Option<usize> {
    match value.pointer(path)? {
        Value::String(s) => s.parse().ok(),
        n => n.as_u64().map(|n| n as usize),
    }
}

fn list<'a>(value: &'a Value, path: &str) -> Result<&'a Vec<Value>, Error> {
    value
        .pointer(path)
        .and_then(Value::as_array)
        .ok_or(Error::Incomplete)
}

/// La prima parte trovata di un testo.
fn find(pattern: &Regex, text: &str) -> Option<String> {
    Some(pattern.captures(text)?.get(1)?.as_str().trim().into())
}

static NEXT_DATA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?s)<script id="__NEXT_DATA__"[^>]*>(.*?)</script>"#).unwrap());

fn next_data(html: &str) -> Option<Value> {
    serde_json::from_str(NEXT_DATA.captures(html)?.get(1)?.as_str()).ok()
}

/// Un elenco a pagine: `next` dice dov'è la prossima, `track` legge una riga.
struct Pages<'a> {
    web: &'a dyn Web,
    headers: &'a [(&'a str, &'a str)],
    /// L'unico inizio che può avere un indirizzo dato dal server.
    origin: &'a str,
    total: Option<usize>,
}

impl Pages<'_> {
    fn url(&self, next: &str) -> Result<String, Error> {
        if next.starts_with('/') {
            Ok(format!("{}{next}", self.origin))
        } else if next
            .strip_prefix(self.origin)
            .is_some_and(|r| r.starts_with('/'))
        {
            Ok(next.into())
        } else {
            Err(Error::Incomplete)
        }
    }

    fn follow(
        &self,
        first: Option<String>,
        tracks: &mut Vec<Track>,
        track: impl Fn(&Value) -> Option<Track>,
        loading: Loading,
    ) -> Result<(), Error> {
        let (mut next, mut visited) = (first, Vec::new());
        while let Some(path) = next {
            let url = self.url(&path)?;
            if visited.contains(&url) {
                return Err(Error::Incomplete);
            }
            let page = json(self.web, &url, self.headers)?;
            if page.get("error").is_some() {
                return Err(Error::Incomplete);
            }
            tracks.extend(list(&page, "/data")?.iter().filter_map(&track));
            if tracks.len() > MAX_TRACKS {
                return Err(Error::TooMany);
            }
            if !loading(tracks.len(), self.total.or_else(|| number(&page, "/total"))) {
                return Err(Error::Cancelled);
            }
            next = text(&page, "/next");
            visited.push(url);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Risponde con il testo della prima voce contenuta nell'indirizzo, e ricorda che cosa è stato chiesto.
    pub struct Fake {
        pages: Vec<(&'static str, u16, String)>,
        pub asked: Mutex<Vec<String>>,
    }

    impl Fake {
        pub fn new(pages: &[(&'static str, &str)]) -> Self {
            let pages = pages
                .iter()
                .map(|(url, body)| (*url, 200, body.to_string()));
            Self {
                pages: pages.collect(),
                asked: Mutex::default(),
            }
        }
    }

    impl Web for Fake {
        fn send(&self, request: &Request) -> Option<Reply> {
            let body = request.body.clone().unwrap_or_default();
            self.asked
                .lock()
                .unwrap()
                .push(format!("{} {body}", request.url));
            let key = format!("{} {body}", request.url);
            let page = self.pages.iter().find(|p| key.contains(p.0));
            let (status, body) = page.map_or((404, String::new()), |p| (p.1, p.2.clone()));
            Some(Reply {
                status,
                body,
                url: request.url.into(),
                retry_after: None,
            })
        }
    }

    pub fn load_from(pages: &[(&'static str, &str)], input: &str) -> Result<Source, Error> {
        load(&Fake::new(pages), input, "it", &mut |_, _| true)
    }

    #[test]
    fn riconosce_i_link() {
        for (link, provider) in [
            (
                "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M",
                Provider::Spotify,
            ),
            ("37i9dQZF1DXcBWIGoYBM5M", Provider::Spotify),
            (
                "https://music.apple.com/us/playlist/x/pl.f4d106fed2bd41149aaacabb233eb5eb",
                Provider::AppleMusic,
            ),
            (
                "https://www.deezer.com/playlist/3155776842",
                Provider::Deezer,
            ),
            (
                "https://music.youtube.com/playlist?list=RDCLAK5uy_kset8DisdE7LSD4TNj",
                Provider::YouTube,
            ),
            ("PL1234567890", Provider::YouTube),
            ("https://tidal.com/browse/playlist/12345", Provider::Tidal),
            (
                "https://music.amazon.com/playlists/B012345",
                Provider::Amazon,
            ),
        ] {
            assert_eq!(provider_of(link), Some(provider), "{link}");
        }
        assert_eq!(provider_of("Mina - Se telefonando"), None);
    }

    #[test]
    fn segue_un_link_accorciato() {
        let web = Fake::new(&[("spotify.link/a", r#"<a href="https://open.spotify.com/track/4aawyAB9vmqN3uQ7FjRGTy?si=x">"#)]);
        assert_eq!(follow(&web, "https://spotify.link/a").as_deref(), Some("https://open.spotify.com/track/4aawyAB9vmqN3uQ7FjRGTy"));
        assert_eq!(follow(&web, "https://spotify.link/b"), None);
    }

    #[test]
    #[ignore = "usa la rete"]
    fn link_pubblici_dal_vivo() {
        for link in [
            "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M",
            // Più di cento brani: serve anche la seconda pagina.
            "https://open.spotify.com/playlist/37i9dQZF1DX4o1oenSJRJd",
            "https://open.spotify.com/album/4aawyAB9vmqN3uQ7FjRGTy",
            "https://music.apple.com/us/playlist/todays-hits/pl.f4d106fed2bd41149aaacabb233eb5eb",
            "https://www.deezer.com/playlist/3155776842",
            "https://www.deezer.com/album/302127",
            "https://tidal.com/playlist/72d9ce98-87ae-4eea-b470-b72b2f543db0",
        ] {
            match load(&Http::default(), link, "us", &mut |_, _| true) {
                Ok(s) => println!(
                    "{link}: {} con {} brani, primo {:?}",
                    s.title,
                    s.tracks.len(),
                    s.tracks[0]
                ),
                Err(e) => println!("{link}: {e}"),
            }
        }
    }
}
