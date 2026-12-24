//! Le richieste, separate da chi le manda: i test usano risposte finte.

use std::io::Read;
use std::time::Duration;
use url::Url;

#[derive(Debug, Clone, Default)]
pub struct Reply {
    pub status: u16,
    pub content_range: Option<String>,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json(&self) -> Option<serde_json::Value> {
        serde_json::from_slice(&self.body).ok()
    }

    pub fn ok(self) -> Option<Self> {
        (200..300).contains(&self.status).then_some(self)
    }
}

pub trait Web: Send + Sync {
    /// `None` se la risposta non arriva o supera `max` byte.
    fn get(&self, url: &str, headers: &[(&str, &str)], max: u64) -> Option<Reply>;
}

pub struct Http(ureq::Agent);

impl Default for Http {
    fn default() -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(30)))
            .timeout_recv_response(Some(Duration::from_secs(15)))
            .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36")
            .build();
        Self(config.into())
    }
}

impl Web for Http {
    fn get(&self, url: &str, headers: &[(&str, &str)], max: u64) -> Option<Reply> {
        let ask = |url: &str| {
            let request = self.0.get(url);
            let request = headers.iter().fold(request, |r, (k, v)| r.header(*k, *v));
            request.call().ok()
        };
        let (mut url, mut response) = (Url::parse(url).ok()?, ask(url)?);
        // Si segue solo chi resta sullo stesso server: le pagine di Apple cambiano nome.
        for _ in 0..3 {
            if !response.status().is_redirection() {
                break;
            }
            let next = url.join(response.headers().get("location")?.to_str().ok()?);
            let next = next.ok()?;
            if next.origin() != url.origin() {
                return None;
            }
            response = ask(next.as_str())?;
            url = next;
        }
        let content_range = response.headers().get("content-range");
        let content_range = content_range.and_then(|v| v.to_str().ok()).map(Into::into);
        let mut body = Vec::new();
        let reader = response.body_mut().as_reader();
        reader.take(max + 1).read_to_end(&mut body).ok()?;
        (body.len() as u64 <= max).then_some(Reply {
            status: response.status().as_u16(),
            content_range,
            body,
        })
    }
}

/// HTTPS, senza credenziali, porta normale e su uno di questi domini.
pub fn trusted(url: &str, domains: &[&str]) -> bool {
    let Ok(url) = Url::parse(url) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && domains
            .iter()
            .any(|d| host == *d || host.strip_suffix(d).is_some_and(|h| h.ends_with('.')))
}

/// I server di Apple da cui arrivano immagini e filmati.
pub fn is_apple(url: &str) -> bool {
    trusted(url, &["apple.com", "mzstatic.com", "akamaized.net"])
}

/// I server di Spotify da cui arrivano i filmati.
pub fn is_spotify(url: &str) -> bool {
    trusted(url, &["scdn.co"])
}
