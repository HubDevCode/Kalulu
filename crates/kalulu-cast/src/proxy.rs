//! Il piccolo server da cui l'apparecchio scarica il brano: l'audio di YouTube passa dal computer.

use crate::dlna::{FEATURES, is_local};
use crate::session::invalid;
use base64::Engine;
use kalulu_player::Opened;
use kalulu_player::library::Body;
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Un apparecchio guarda il file e ne chiede più pezzi mentre ne sta già scaricando uno.
const MAX_CLIENTS: usize = 8;
const MAX_LINE: u64 = 8 << 10;
const MAX_HEADERS: usize = 100;

struct Stream {
    opened: Arc<Opened>,
    mime: String,
    len: u64,
    active: AtomicBool,
    requested: AtomicBool,
    sockets: Mutex<Vec<TcpStream>>,
}

impl Stream {
    fn close(&self) {
        self.active.store(false, Relaxed);
        for socket in self.sockets.lock().unwrap().drain(..) {
            socket.shutdown(Shutdown::Both).ok();
        }
    }
}

#[derive(Default)]
struct Shared {
    streams: Mutex<HashMap<String, Arc<Stream>>>,
    clients: AtomicUsize,
    closed: AtomicBool,
}

pub struct Proxy {
    shared: Arc<Shared>,
    address: SocketAddr,
}

/// L'indirizzo di questo computer visto da un apparecchio.
pub fn address_for(receiver: IpAddr) -> io::Result<IpAddr> {
    let any: IpAddr = if receiver.is_ipv4() {
        [0; 4].into()
    } else {
        [0u16; 8].into()
    };
    // Collegare un socket UDP non manda niente: sceglie solo la strada.
    let socket = UdpSocket::bind((any, 0))?;
    socket.connect((receiver, 9))?;
    Ok(socket.local_addr()?.ip())
}

impl Proxy {
    pub fn start(receiver: IpAddr, port: u16) -> io::Result<Self> {
        let listener = TcpListener::bind((address_for(receiver)?, port))?;
        let address = listener.local_addr()?;
        let shared = Arc::new(Shared::default());
        let server = shared.clone();
        std::thread::Builder::new()
            .name("kalulu-trasmette".into())
            .spawn(move || accept(&listener, &server, receiver))?;
        Ok(Self { shared, address })
    }

    /// Pubblica un brano a un indirizzo che non si può indovinare. Quello di prima resta fino a `keep_only`.
    pub fn add(&self, opened: Arc<Opened>, len: u64) -> String {
        let token: [u8; 24] = crate::random();
        let token = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(token);
        let mime = opened.mime();
        // Certe TV scelgono il decoder dall'estensione.
        let extension = match mime.as_str() {
            "audio/mp4" | "audio/x-m4a" => ".m4a",
            "audio/mpeg" => ".mp3",
            "audio/flac" | "audio/x-flac" => ".flac",
            "audio/wav" | "audio/x-wav" => ".wav",
            "audio/ogg" => ".ogg",
            "audio/webm" | "video/webm" => ".webm",
            "video/mp4" => ".mp4",
            _ => "",
        };
        let url = format!("http://{}/media/{token}{extension}", self.address);
        let stream = Stream {
            opened,
            mime,
            len,
            active: AtomicBool::new(true),
            requested: AtomicBool::new(false),
            sockets: Mutex::default(),
        };
        let mut streams = self.shared.streams.lock().unwrap();
        streams.insert(token, Arc::new(stream));
        url
    }

    /// Chiude tutti gli altri brani, anche se qualcuno li sta ancora scaricando.
    pub fn keep_only(&self, url: &str) {
        let token = token(url).to_owned();
        self.shared.streams.lock().unwrap().retain(|t, stream| {
            let keep = *t == token;
            if !keep {
                stream.close();
            }
            keep
        });
    }

    pub fn is_requested(&self, url: &str) -> bool {
        let streams = self.shared.streams.lock().unwrap();
        streams
            .get(token(url))
            .is_some_and(|s| s.requested.load(Relaxed))
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.shared.closed.store(true, Relaxed);
        self.keep_only("");
        // Sveglia il thread, che aspetta il prossimo collegamento.
        TcpStream::connect_timeout(&self.address, Duration::from_millis(200)).ok();
    }
}

fn token(url: &str) -> &str {
    let name = url.rsplit('/').next().unwrap_or_default();
    name.split('.').next().unwrap_or_default()
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>, receiver: IpAddr) {
    for client in listener.incoming() {
        if shared.closed.load(Relaxed) {
            return;
        }
        let Ok(client) = client else {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        let known = client
            .peer_addr()
            .is_ok_and(|a| a.ip() == receiver || is_local(a.ip()));
        if !known || shared.clients.fetch_add(1, Relaxed) >= MAX_CLIENTS {
            if known {
                shared.clients.fetch_sub(1, Relaxed);
            }
            continue;
        }
        let worker = shared.clone();
        std::thread::spawn(move || {
            // Un apparecchio che si scollega a metà è normale.
            serve(client, &worker).ok();
            worker.clients.fetch_sub(1, Relaxed);
        });
    }
}

fn line(input: &mut impl BufRead) -> io::Result<String> {
    let mut line = String::new();
    input.take(MAX_LINE).read_line(&mut line)?;
    if line.ends_with('\n') {
        Ok(line.trim_end().to_owned())
    } else {
        Err(invalid("riga tagliata"))
    }
}

fn refuse(mut client: &TcpStream, status: &str, extra: &str) -> io::Result<()> {
    write!(
        client,
        "HTTP/1.1 {status}\r\nContent-Length: 0\r\n{extra}Connection: close\r\n\r\n"
    )
}

fn serve(client: TcpStream, shared: &Shared) -> io::Result<()> {
    client.set_read_timeout(Some(Duration::from_secs(15)))?;
    // In pausa l'apparecchio smette di leggere: poi richiede quello che manca.
    client.set_write_timeout(Some(Duration::from_secs(30)))?;
    let mut input = BufReader::new(&client);
    let request = line(&mut input)?;
    let mut parts = request.split(' ');
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let path = path.split('?').next().unwrap_or("");
    let stream = path
        .starts_with("/media/")
        .then(|| shared.streams.lock().unwrap().get(token(path)).cloned())
        .flatten();
    let Some(stream) = stream.filter(|_| matches!(method, "GET" | "HEAD")) else {
        return refuse(&client, "404 Not Found", "");
    };
    let mut range = None;
    for _ in 0..MAX_HEADERS {
        let header = line(&mut input)?;
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.trim().eq_ignore_ascii_case("range")
        {
            range = Some(value.trim().to_owned());
        }
    }
    stream.requested.store(true, Relaxed);
    let (start, end) = match &range {
        None => (0, stream.len - 1),
        Some(range) => match parse_range(range, stream.len) {
            Some(range) => range,
            None => {
                let size = format!("Content-Range: bytes */{}\r\n", stream.len);
                return refuse(&client, "416 Range Not Satisfiable", &size);
            }
        },
    };
    let partial = if range.is_some() {
        format!("Content-Range: bytes {start}-{end}/{}\r\n", stream.len)
    } else {
        String::new()
    };
    let head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\ntransferMode.dlna.org: Streaming\r\ncontentFeatures.dlna.org: {FEATURES}\r\n{partial}\r\n",
        if range.is_some() {
            "206 Partial Content"
        } else {
            "200 OK"
        },
        stream.mime,
        end - start + 1,
    );
    if method == "HEAD" {
        return (&client).write_all(head.as_bytes());
    }
    stream.sockets.lock().unwrap().push(client.try_clone()?);
    if !stream.active.load(Relaxed) {
        return Ok(());
    }
    if let Body::Stream(audio) = &stream.opened.body
        && start > 0
    {
        // SABR riparte da un tempo, non da un byte.
        let ms = u128::from(start) * u128::from(audio.duration_ms) / u128::from(stream.len);
        audio.download.seek_hint(ms as u64);
    }
    let mut media = stream.opened.media()?;
    media.seek(SeekFrom::Start(start))?;
    let mut left = end - start + 1;
    let mut chunk = vec![0; 64 << 10];
    let mut head = Some(head);
    while left > 0 && stream.active.load(Relaxed) {
        let most = chunk.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        let read = match media.read(&mut chunk[..most]) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) if head.is_some() => return refuse(&client, "502 Bad Gateway", ""),
            Err(e) => return Err(e),
        };
        if let Some(head) = head.take() {
            (&client).write_all(head.as_bytes())?;
        }
        (&client).write_all(&chunk[..read])?;
        left -= read as u64;
    }
    Ok(())
}

/// `bytes=10-20`, `bytes=10-` o `bytes=-10`: primo e ultimo byte, compresi.
fn parse_range(text: &str, len: u64) -> Option<(u64, u64)> {
    let (unit, range) = text.split_once('=')?;
    let (start, end) = range.trim().split_once('-')?;
    if !unit.trim().eq_ignore_ascii_case("bytes") || len == 0 {
        return None;
    }
    if start.is_empty() {
        let last: u64 = end.parse().ok().filter(|n| *n > 0)?;
        return Some((len.saturating_sub(last), len - 1));
    }
    let start: u64 = start.parse().ok().filter(|s| *s < len)?;
    let end = if end.is_empty() {
        len - 1
    } else {
        end.parse::<u64>().ok()?.min(len - 1)
    };
    (start <= end).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalulu_player::cache::Meta;

    #[test]
    fn i_pezzi_stanno_dentro_al_file() {
        for (text, expected) in [
            ("bytes=0-9", Some((0, 9))),
            ("bytes=90-", Some((90, 99))),
            ("Bytes=90-500", Some((90, 99))),
            ("bytes=-10", Some((90, 99))),
            ("bytes=-500", Some((0, 99))),
            ("bytes=100-", None),
            ("bytes=9-3", None),
            ("bytes=-0", None),
            ("bytes=-", None),
            ("bytes=0-1,3-4", None),
            ("righe=0-1", None),
        ] {
            assert_eq!(parse_range(text, 100), expected, "{text}");
        }
    }

    fn ask(url: &str, method: &str, range: Option<&str>) -> (u16, Vec<u8>, String) {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .into();
        let request = ureq::http::Request::builder().method(method).uri(url);
        let request = match range {
            Some(range) => request.header("Range", range),
            None => request,
        };
        let response = agent.run(request.body(()).unwrap()).unwrap();
        let header = |name: &str| {
            let value = response.headers().get(name);
            value.map(|v| v.to_str().unwrap().to_owned())
        };
        let range = header("Content-Range").unwrap_or_default();
        let status = response.status().as_u16();
        (status, response.into_body().read_to_vec().unwrap(), range)
    }

    #[test]
    fn da_il_file_a_pezzi_finche_serve() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brano.mp3");
        let data: Vec<u8> = (0..200_000u32).map(|n| n as u8).collect();
        std::fs::write(&path, &data).unwrap();
        let opened = Arc::new(Opened {
            meta: Meta::default(),
            body: Body::File(path),
        });
        let proxy = Proxy::start([127, 0, 0, 1].into(), 0).unwrap();
        let url = proxy.add(opened.clone(), data.len() as u64);
        assert!(url.ends_with(".mp3") && !proxy.is_requested(&url));
        assert_eq!(ask(&url, "GET", None).1, data);
        assert!(proxy.is_requested(&url));
        let (status, part, range) = ask(&url, "GET", Some("bytes=1000-70999"));
        assert_eq!((status, &*range), (206, "bytes 1000-70999/200000"));
        assert_eq!(part, data[1000..71_000]);
        assert_eq!(ask(&url, "HEAD", None).0, 200);
        let (status, _, range) = ask(&url, "GET", Some("bytes=200000-"));
        assert_eq!((status, &*range), (416, "bytes */200000"));
        assert_eq!(ask(&url, "DELETE", None).0, 404);

        let next = proxy.add(opened, data.len() as u64);
        assert_eq!(ask(&url, "GET", Some("bytes=0-0")).0, 206);
        proxy.keep_only(&next);
        assert_eq!(ask(&url, "GET", None).0, 404);
        assert_eq!(ask(&next, "GET", None).0, 200);
        let address = proxy.address;
        drop(proxy);
        std::thread::sleep(Duration::from_millis(50));
        assert!(TcpStream::connect(address).is_err());
    }
}
