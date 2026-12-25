//! Una diretta: i suoi pezzi letti uno dopo l'altro, come un file senza fine.

use kalulu_lang::{tr, trf};
use crate::hls::{Master, Media, Segment};
use crate::media::Failure;
use crate::player::Tracking;
use std::collections::VecDeque;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Si comincia a tre pezzi dalla fine: abbastanza da non restare senza.
const BEHIND: usize = 3;
const ATTEMPTS: u32 = 5;
const MAX_SEGMENT: u64 = 64 << 20;
const MAX_PLAYLIST: u64 = 4 << 20;

/// Una diretta pronta da ascoltare. Non ha durata e non si può andare avanti o indietro.
pub struct Live {
    pub video_id: String,
    pub title: String,
    pub author: String,
    /// Chi l'ha data, da escludere se poi si rompe.
    pub profile: String,
    pub tracking: Option<Tracking>,
    pub(crate) source: Source,
    failure: Arc<Mutex<Option<Failure>>>,
}

#[derive(Clone)]
pub(crate) struct Source {
    pub agent: ureq::Agent,
    pub headers: Vec<(&'static str, &'static str)>,
    pub url: String,
}

impl Live {
    pub(crate) fn new(
        source: Source,
        video_id: &str,
        title: String,
        author: String,
        profile: String,
        tracking: Option<Tracking>,
    ) -> Self {
        Self {
            video_id: video_id.into(),
            title,
            author,
            profile,
            tracking,
            source,
            failure: Arc::default(),
        }
    }

    pub fn reader(&self) -> LiveReader {
        LiveReader {
            source: self.source.clone(),
            failure: self.failure.clone(),
            playlist: None,
            next: None,
            init: None,
            queue: VecDeque::new(),
            ended: false,
            wait: Duration::ZERO,
            bytes: io::Cursor::new(Vec::new()),
        }
    }

    pub fn failure(&self) -> Option<Failure> {
        self.failure.lock().unwrap().clone()
    }
}

pub struct LiveReader {
    source: Source,
    failure: Arc<Mutex<Option<Failure>>>,
    playlist: Option<String>,
    /// Numero del prossimo pezzo.
    next: Option<u64>,
    init: Option<String>,
    queue: VecDeque<Segment>,
    ended: bool,
    wait: Duration,
    bytes: io::Cursor<Vec<u8>>,
}

impl Source {
    fn get(&self, url: &str, range: Option<(u64, u64)>, limit: u64) -> Result<Vec<u8>, Failure> {
        let mut wait = Duration::from_millis(500);
        for attempt in 1.. {
            let mut request = self.agent.get(url);
            for (name, value) in &self.headers {
                request = request.header(*name, *value);
            }
            if let Some((from, length)) = range {
                let last = (from + length).saturating_sub(1);
                request = request.header("Range", format!("bytes={from}-{last}"));
            }
            let result = request
                .config()
                .timeout_global(Some(Duration::from_secs(20)))
                .build()
                .call()
                .and_then(|mut r| r.body_mut().with_config().limit(limit).read_to_vec());
            match result {
                Ok(bytes) => return Ok(bytes),
                Err(ureq::Error::StatusCode(403 | 410)) => return Err(Failure::Forbidden),
                Err(ureq::Error::StatusCode(code)) if attempt >= ATTEMPTS => {
                    return Err(Failure::Other(trf!("the live stream answered {code}", code = code)));
                }
                Err(e) if attempt >= ATTEMPTS => return Err(Failure::Network(e.to_string())),
                Err(_) => {}
            }
            std::thread::sleep(wait);
            wait *= 2;
        }
        unreachable!()
    }

    fn text(&self, url: &str) -> Result<String, Failure> {
        let bytes = self.get(url, None, MAX_PLAYLIST)?;
        String::from_utf8(bytes).map_err(|_| broken())
    }
}

fn broken() -> Failure {
    Failure::Other(tr("the live stream's playlist can't be read").into())
}

impl LiveReader {
    /// Rilegge l'elenco e mette in fila i pezzi nuovi.
    fn refresh(&mut self) -> Result<(), Failure> {
        let mut text = None;
        if self.playlist.is_none() {
            let first = self.source.text(&self.source.url)?;
            match Master::parse(&first, &self.source.url) {
                Some(master) => self.playlist = master.audio_url().map(Into::into),
                None => {
                    self.playlist = Some(self.source.url.clone());
                    text = Some(first);
                }
            }
        }
        let url = self.playlist.clone().ok_or_else(broken)?;
        let text = match text {
            Some(text) => text,
            None => self.source.text(&url)?,
        };
        let media = Media::parse(&text, &url).ok_or_else(broken)?;
        let start = media.segments.len().saturating_sub(BEHIND);
        let first = media.segments.get(start).map_or(0, |s| s.sequence);
        // Chi è rimasto molto indietro riparte dai pezzi che ci sono ancora.
        let next = self.next.unwrap_or(if media.ended { 0 } else { first });
        self.ended = media.ended;
        self.wait = Duration::from_secs_f64((media.target_seconds / 2.0).clamp(0.5, 5.0));
        self.queue
            .extend(media.segments.into_iter().filter(|s| s.sequence >= next));
        if let Some(last) = self.queue.back() {
            self.next = Some(last.sequence + 1);
        }
        Ok(())
    }

    /// Falso alla fine della diretta.
    fn advance(&mut self) -> Result<bool, Failure> {
        let mut idle = 0;
        let segment = loop {
            if let Some(segment) = self.queue.pop_front() {
                break segment;
            }
            if self.ended {
                return Ok(false);
            }
            if idle > 0 {
                std::thread::sleep(self.wait);
            }
            // Un minuto senza niente di nuovo: è finita, anche se nessuno lo ha detto.
            if self.wait.as_secs_f64() * f64::from(idle) > 60.0 {
                return Ok(false);
            }
            self.refresh()?;
            idle += 1;
        };
        let mut bytes = Vec::new();
        if let Some(init) = segment.init.filter(|i| self.init.as_ref() != Some(i)) {
            bytes = self.source.get(&init, None, MAX_SEGMENT)?;
            self.init = Some(init);
        }
        bytes.extend(self.source.get(&segment.url, segment.range, MAX_SEGMENT)?);
        self.bytes = io::Cursor::new(bytes);
        Ok(true)
    }
}

impl Read for LiveReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            let n = self.bytes.read(buf)?;
            if n > 0 || buf.is_empty() {
                return Ok(n);
            }
            match self.advance() {
                Ok(true) => {}
                Ok(false) => return Ok(0),
                Err(failure) => {
                    let text = failure.to_string();
                    *self.failure.lock().unwrap() = Some(failure);
                    return Err(io::Error::other(text));
                }
            }
        }
    }
}

impl Seek for LiveReader {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    /// Un server che a ogni richiesta dell'elenco ne aggiunge un pezzo.
    fn server() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut asked = 0;
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let first = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|l| l.is_ok_and(|l| !l.is_empty())) {}
                let path = first.split(' ').nth(1).unwrap().to_string();
                let body = if path == "/m" {
                    "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\np\n".to_string()
                } else if path == "/p" {
                    asked += 1;
                    let mut text = format!(
                        "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:{asked}\n"
                    );
                    for i in 0..5 {
                        text += &format!("#EXTINF:1,\ns{}\n", asked + i);
                    }
                    if asked == 3 {
                        text += "#EXT-X-ENDLIST\n";
                    }
                    text
                } else {
                    format!("<{}>", &path[2..])
                };
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        format!("http://{address}/m")
    }

    #[test]
    fn segue_la_diretta_fino_alla_fine() {
        let source = Source {
            agent: ureq::Agent::new_with_defaults(),
            headers: vec![],
            url: server(),
        };
        let live = Live::new(source, "x", "".into(), "".into(), "".into(), None);
        let mut text = String::new();
        live.reader().read_to_string(&mut text).unwrap();
        // Parte da tre pezzi dalla fine e non ne salta né ripete.
        assert_eq!(text, "<3><4><5><6><7>");
        assert!(live.failure().is_none());
        assert!(live.reader().seek(SeekFrom::Start(0)).is_err());
    }
}
