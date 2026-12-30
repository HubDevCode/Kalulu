//! Un file della rete letto a pezzi, per i filmati su Android: lì FFmpeg non ha la rete.

use kalulu_lang::tr;
use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom};
use std::time::Duration;

/// Quanto si chiede per volta: qualche secondo di filmato.
const PIECE: u64 = 512 << 10;
const TIMEOUT: Duration = Duration::from_secs(20);
/// Un elenco di pezzi è di pochi kB.
const MAX_LIST: u64 = 1 << 20;

pub(crate) struct Web {
    agent: ureq::Agent,
    url: String,
    headers: Vec<(String, String)>,
    len: u64,
    at: u64,
    piece: Vec<u8>,
    /// Dove comincia `piece`.
    from: u64,
}

fn failed(e: impl std::fmt::Display) -> Error {
    Error::other(e.to_string())
}

/// Il file di cui parla un elenco HLS, se è uno solo: le copertine animate di Apple sono fatte così.
fn only_file(list: &str, base: &str) -> Option<String> {
    let map = list.lines().find_map(|l| l.strip_prefix("#EXT-X-MAP:URI=\"")?.split('"').next());
    let mut names = map.into_iter().chain(list.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')));
    let first = names.next()?;
    if list.contains("#EXT-X-KEY") || names.any(|n| n != first) {
        return None;
    }
    let url = if first.contains("://") { first.to_owned() } else { format!("{}/{first}", base.split('?').next()?.rsplit_once('/')?.0) };
    url.starts_with("https://").then_some(url)
}

impl Web {
    pub(crate) fn open(url: &str, headers: &[(String, String)]) -> Result<Self> {
        let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).build().into();
        let mut web = Self { agent, url: url.into(), headers: headers.to_vec(), len: 0, at: 0, piece: Vec::new(), from: 0 };
        if url.split('?').next().is_some_and(|path| path.ends_with(".m3u8")) {
            let list = web.request().call().map_err(failed)?.body_mut().with_config().limit(MAX_LIST).read_to_string().map_err(failed)?;
            web.url = only_file(&list, url).ok_or_else(|| failed(tr("clip split into several files")))?;
        }
        web.fetch()?;
        Ok(web)
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    pub(crate) fn len(&self) -> u64 {
        self.len
    }

    fn request(&self) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        self.headers.iter().fold(self.agent.get(&self.url), |request, (name, value)| request.header(name, value))
    }

    /// Il pezzo che comincia da `at`.
    fn fetch(&mut self) -> Result<()> {
        let mut reply = self.request().header("Range", format!("bytes={}-{}", self.at, self.at + PIECE - 1)).call().map_err(failed)?;
        let total = reply.headers().get("content-range").and_then(|v| v.to_str().ok()?.rsplit('/').next()?.parse().ok());
        self.len = total.filter(|_| reply.status() == 206).ok_or_else(|| failed(tr("the server doesn't serve parts of the file")))?;
        self.piece.clear();
        reply.body_mut().as_reader().take(PIECE).read_to_end(&mut self.piece)?;
        self.from = self.at;
        if self.piece.is_empty() { Err(ErrorKind::UnexpectedEof.into()) } else { Ok(()) }
    }
}

impl Read for Web {
    fn read(&mut self, out: &mut [u8]) -> Result<usize> {
        if self.at >= self.len {
            return Ok(0);
        }
        if !(self.from..self.from + self.piece.len() as u64).contains(&self.at) {
            // Una rete che cade un attimo non ferma il filmato.
            self.fetch().or_else(|_| self.fetch())?;
        }
        let mut left = &self.piece[(self.at - self.from) as usize..];
        let read = left.read(out)?;
        self.at += read as u64;
        Ok(read)
    }
}

impl Seek for Web {
    fn seek(&mut self, to: SeekFrom) -> Result<u64> {
        let to = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.at.checked_add_signed(n),
            SeekFrom::End(n) => self.len.checked_add_signed(n),
        };
        self.at = to.ok_or(ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    #[test]
    fn a_list_of_one_file_becomes_that_file() {
        let list = "#EXTM3U\n#EXT-X-MAP:URI=\"a-.mp4\",BYTERANGE=\"896@0\"\n#EXTINF:4.5,\n#EXT-X-BYTERANGE:10@896\na-.mp4\n#EXT-X-ENDLIST\n";
        assert_eq!(only_file(list, "https://x.y/v/a.m3u8?k=1").as_deref(), Some("https://x.y/v/a-.mp4"));
        assert_eq!(only_file(&format!("{list}b.mp4\n"), "https://x.y/v/a.m3u8"), None);
        assert_eq!(only_file(&list.replace("#EXTINF", "#EXT-X-KEY:METHOD=AES-128\n#EXTINF"), "https://x.y/v/a.m3u8"), None);
        assert_eq!(only_file("#EXTM3U\nhttp://x.y/a.mp4\n", "https://x.y/v/a.m3u8"), None);
    }

    /// Un server che dà i pezzi chiesti.
    fn serve(data: Vec<u8>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/f", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut range = None;
                for line in BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok).take_while(|l| !l.is_empty()) {
                    if let Some(asked) = line.to_lowercase().strip_prefix("range: bytes=") {
                        let (from, to) = asked.split_once('-').unwrap();
                        range = Some((from.parse::<usize>().unwrap(), to.parse::<usize>().unwrap()));
                    }
                }
                let (from, to) = range.unwrap();
                let part = &data[from..(to + 1).min(data.len())];
                let head = format!("HTTP/1.1 206 OK\r\nContent-Range: bytes {from}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", from + part.len() - 1, data.len(), part.len());
                let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(part));
            }
        });
        address
    }

    #[test]
    fn reads_and_jumps_across_pieces() {
        let data: Vec<u8> = (0..PIECE as usize * 2 + 77).map(|i| (i / 251) as u8).collect();
        let mut web = Web::open(&serve(data.clone()), &[]).unwrap();
        let mut all = Vec::new();
        web.read_to_end(&mut all).unwrap();
        assert!(all == data);
        web.seek(SeekFrom::End(-10)).unwrap();
        all.clear();
        web.read_to_end(&mut all).unwrap();
        assert_eq!(all, data[data.len() - 10..]);
    }
}
