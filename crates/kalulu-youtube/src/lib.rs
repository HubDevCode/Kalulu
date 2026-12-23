//! Motore YouTube di Kalulu, portato da InnerTubeX.
//!
//! Per ora c'è solo la via diretta senza account: si chiede il brano a più client,
//! in ordine di priorità, e si usa il primo che dà un indirizzo audio che risponde.
//! Mancano ancora SABR, token e decifrazione delle firme.

mod client;
mod format;

pub use client::{CLIENTS, Client};
pub use format::{AudioQuality, Format, best_audio};

use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Read;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("rete: {0}")]
    Http(#[from] ureq::Error),
    #[error("lettura dell'audio: {0}")]
    Io(#[from] std::io::Error),
    #[error("\"{0}\" non è un link o un codice di YouTube")]
    BadId(String),
    #[error("YouTube non ha dato i dati del visitatore")]
    NoVisitor,
    #[error("nessun client ha funzionato: {0}")]
    Unplayable(String),
}

#[derive(Debug, Clone)]
pub struct Stream {
    pub title: String,
    pub author: String,
    pub client: &'static Client,
    pub format: Format,
    pub url: String,
    pub size: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlayerResponse {
    playability_status: Playability,
    #[serde(default)]
    streaming_data: StreamingData,
    video_details: Option<VideoDetails>,
}

#[derive(Deserialize)]
struct Playability {
    status: String,
    reason: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct StreamingData {
    adaptive_formats: Vec<Format>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VideoDetails {
    video_id: String,
    title: String,
    author: String,
}

pub struct YouTube {
    agent: ureq::Agent,
    visitor: String,
}

impl YouTube {
    /// Apre una sessione anonima.
    pub fn connect() -> Result<Self, Error> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_connect(Some(std::time::Duration::from_secs(10)))
            .timeout_global(Some(std::time::Duration::from_secs(60)))
            .build()
            .into();
        let body = agent
            .get("https://www.youtube.com/sw.js_data")
            .header("User-Agent", client::WEB_AGENT)
            .call()?
            .body_mut()
            .read_to_string()?;
        let visitor = body
            .find('[')
            .and_then(|i| serde_json::from_str::<Value>(&body[i..]).ok())
            .and_then(|v| find_visitor(&v))
            .ok_or(Error::NoVisitor)?;
        Ok(Self { agent, visitor })
    }

    /// Trova l'audio di un brano, provando i client uno dopo l'altro.
    pub fn resolve(&self, video_id: &str, quality: AudioQuality) -> Result<Stream, Error> {
        self.first_working(video_id, quality, Ok)
    }

    /// Trova e scarica un brano. Se un indirizzo smette di rispondere a metà, passa al client dopo.
    pub fn fetch(&self, video_id: &str, quality: AudioQuality) -> Result<(Stream, Vec<u8>), Error> {
        self.first_working(video_id, quality, |stream| {
            let data = self.download(&stream).map_err(|e| e.to_string())?;
            Ok((stream, data))
        })
    }

    fn first_working<T>(
        &self,
        video_id: &str,
        quality: AudioQuality,
        then: impl Fn(Stream) -> Result<T, String>,
    ) -> Result<T, Error> {
        let mut failures = Vec::new();
        for client in CLIENTS {
            match self.try_client(client, video_id, quality).and_then(&then) {
                Ok(found) => return Ok(found),
                Err(why) => failures.push(format!("{} ({why})", client.id)),
            }
        }
        Err(Error::Unplayable(failures.join(", ")))
    }

    fn try_client(&self, client: &'static Client, video_id: &str, quality: AudioQuality) -> Result<Stream, String> {
        let response: PlayerResponse = self
            .agent
            .post("https://music.youtube.com/youtubei/v1/player?prettyPrint=false")
            .header("User-Agent", client.user_agent)
            .header("X-Goog-Api-Format-Version", "1")
            .header("X-YouTube-Client-Name", client.number)
            .header("X-YouTube-Client-Version", client.version)
            .header("X-Goog-Visitor-Id", &self.visitor)
            .header("Origin", "https://music.youtube.com")
            .header("Referer", "https://music.youtube.com/")
            .send_json(json!({
                "context": client.context(&self.visitor),
                "videoId": video_id,
                "contentCheckOk": true,
                "racyCheckOk": true,
            }))
            .and_then(|mut r| r.body_mut().read_json())
            .map_err(|e| e.to_string())?;
        let status = response.playability_status;
        if status.status != "OK" {
            return Err(status.reason.unwrap_or(status.status));
        }
        let details = response.video_details.ok_or("risposta senza dettagli")?;
        // YouTube a volte risponde con un altro video al posto di quello chiesto.
        if details.video_id != video_id {
            return Err("risposta per un altro video".into());
        }
        let format = best_audio(&response.streaming_data.adaptive_formats, quality).ok_or("nessun indirizzo diretto")?;
        let url = format.url.clone().ok_or("nessun indirizzo diretto")?;
        // Un indirizzo può esserci e rispondere comunque 403: si prova prima di sceglierlo.
        let probe = self.range(client, &url, 0, 1).map_err(|e| e.to_string())?;
        let size = probe
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok()?.rsplit('/').next()?.parse().ok())
            .or(format.content_length)
            .ok_or("lunghezza sconosciuta")?;
        Ok(Stream { title: details.title, author: details.author, client, format: format.clone(), url, size })
    }

    fn range(&self, client: &Client, url: &str, from: u64, to: u64) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
        self.agent
            .get(url)
            .header("User-Agent", client.user_agent)
            .header("Range", format!("bytes={from}-{to}"))
            .call()
    }

    /// Scarica l'audio a pezzi: chiederlo tutto insieme fa rallentare YouTube.
    pub fn download(&self, stream: &Stream) -> Result<Vec<u8>, Error> {
        const CHUNK: u64 = 1 << 20;
        let mut data = Vec::with_capacity(stream.size as usize);
        while (data.len() as u64) < stream.size {
            let from = data.len() as u64;
            let to = (from + CHUNK).min(stream.size) - 1;
            let mut response = self.range(stream.client, &stream.url, from, to)?;
            let got = response.body_mut().as_reader().take(to - from + 1).read_to_end(&mut data)?;
            if got == 0 {
                return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof).into());
            }
        }
        Ok(data)
    }
}

fn find_visitor(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if s.len() > 20 && s.starts_with("Cg") => Some(s.clone()),
        Value::Array(items) => items.iter().find_map(find_visitor),
        _ => None,
    }
}

/// Ricava il codice del video da un link di YouTube o YouTube Music.
pub fn video_id(input: &str) -> Result<&str, Error> {
    let valid = |s: &str| s.len() == 11 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    let input = input.trim();
    ["?v=", "&v=", "youtu.be/", "/shorts/", "/embed/"]
        .iter()
        .find_map(|mark| input.split_once(mark))
        .map(|(_, rest)| rest.split(['?', '&', '/', '#']).next().unwrap_or(rest))
        .or(Some(input))
        .filter(|id| valid(id))
        .ok_or_else(|| Error::BadId(input.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn riconosce_i_link() {
        for link in [
            "dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=3",
            "https://music.youtube.com/watch?list=ABC&v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ?si=x",
        ] {
            assert_eq!(video_id(link).unwrap(), "dQw4w9WgXcQ");
        }
        assert!(video_id("https://example.com/ciao").is_err());
    }
}
