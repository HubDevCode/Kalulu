//! Un server HTTP piccolo: una richiesta per collegamento, senza cifratura.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

pub const MAX_BODY: usize = 4 * 1024 * 1024;
const MAX_HEAD: u64 = 16 * 1024;
const MAX_CONNECTIONS: usize = 32;
const WAIT: Duration = Duration::from_secs(10);
/// Per ricevere una richiesta intera, contro chi manda un byte alla volta.
const WHOLE: Duration = Duration::from_secs(60);

pub type Headers = Vec<(String, String)>;

pub struct Request<'a> {
    pub method: String,
    pub path: String,
    /// Arriva da questo computer: lo dice il collegamento, non un'intestazione.
    pub from_here: bool,
    pub headers: Headers,
    /// Si legge solo dopo aver controllato chi chiede. In errore il codice della risposta.
    pub body: Box<dyn FnMut() -> Result<String, u16> + 'a>,
}

impl Request<'_> {
    pub fn header(&self, name: &str) -> Option<&str> {
        header(&self.headers, name)
    }
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let found = headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name));
    found.map(|(_, value)| value.as_str())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    pub status: u16,
    /// Un documento JSON.
    pub body: Option<String>,
}

impl From<u16> for Response {
    fn from(status: u16) -> Self {
        Self { status, body: None }
    }
}

type Handler = dyn Fn(&mut Request) -> Response + Send + Sync;

/// Quanto si aspetta che la porta si liberi, prima di lasciar perdere.
const CLOSING: Duration = Duration::from_secs(2);

/// Smette di ascoltare quando viene buttato: dopo, la porta è già libera.
pub struct Server {
    pub port: u16,
    stop: Arc<AtomicBool>,
    /// Si chiude quando chi ascoltava ha lasciato la porta.
    closed: Receiver<()>,
}

impl Server {
    /// Con `port` a zero ne sceglie una libera.
    pub fn start(port: u16, network: bool, handler: Arc<Handler>) -> io::Result<Self> {
        let host = if network {
            Ipv4Addr::UNSPECIFIED
        } else {
            Ipv4Addr::LOCALHOST
        };
        let listener = TcpListener::bind((host, port))?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let (open, closed) = channel::<()>();
        std::thread::spawn(move || {
            accept(&listener, &stopped, &handler);
            // Prima la porta, poi l'avviso.
            drop(listener);
            drop(open);
        });
        Ok(Self { port, stop, closed })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Sveglia chi aspetta un collegamento, e così la porta si libera.
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        TcpStream::connect_timeout(&address, Duration::from_secs(1)).ok();
        self.closed.recv_timeout(CLOSING).ok();
    }
}

fn accept(listener: &TcpListener, stop: &AtomicBool, handler: &Arc<Handler>) {
    let open = Arc::new(AtomicUsize::new(0));
    loop {
        let stream = listener.accept();
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let Ok((stream, from)) = stream else {
            // Per esempio troppi file aperti: non serve riprovare subito.
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        if open.load(Ordering::Relaxed) >= MAX_CONNECTIONS {
            continue;
        }
        open.fetch_add(1, Ordering::Relaxed);
        let (open, handler) = (open.clone(), handler.clone());
        std::thread::spawn(move || {
            let _slot = Slot(open);
            serve(stream, from, &*handler).ok();
        });
    }
}

struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Legge finché non scade il tempo di tutta la richiesta.
struct Timed(TcpStream, Instant);

impl Read for Timed {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = self.1.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.0.set_read_timeout(Some(left.min(WAIT)))?;
        self.0.read(buffer)
    }
}

fn line(reader: &mut impl BufRead) -> io::Result<String> {
    let mut bytes = Vec::new();
    reader.take(MAX_HEAD).read_until(b'\n', &mut bytes)?;
    if bytes.pop() != Some(b'\n') {
        return Err(io::ErrorKind::InvalidData.into());
    }
    bytes.pop_if(|b| *b == b'\r');
    String::from_utf8(bytes).map_err(|_| io::ErrorKind::InvalidData.into())
}

fn head(reader: &mut impl BufRead) -> io::Result<(String, String, Headers)> {
    let mut reader = reader.take(MAX_HEAD);
    let first = line(&mut reader)?;
    let mut parts = first.split(' ');
    let (method, path) = match (parts.next(), parts.next(), parts.next()) {
        (Some(method), Some(path), Some("HTTP/1.1" | "HTTP/1.0")) => (method, path),
        _ => return Err(io::ErrorKind::InvalidData.into()),
    };
    let mut headers = Vec::new();
    loop {
        let line = line(&mut reader)?;
        if line.is_empty() {
            return Ok((method.into(), path.into(), headers));
        }
        let (name, value) = line.split_once(':').ok_or(io::ErrorKind::InvalidData)?;
        headers.push((name.into(), value.trim().into()));
    }
}

/// La lunghezza dichiarata è solo un'indicazione: il limite vale sui byte letti davvero.
fn read_body(reader: &mut impl BufRead, headers: &[(String, String)]) -> Result<String, u16> {
    let chunked = header(headers, "Transfer-Encoding");
    let mut body = Vec::new();
    if let Some(encoding) = chunked {
        if !encoding.eq_ignore_ascii_case("chunked") {
            return Err(501);
        }
        loop {
            let size = line(reader).map_err(|_| 400u16)?;
            let size = size.split(';').next().unwrap_or_default().trim();
            let size = usize::from_str_radix(size, 16).map_err(|_| 400u16)?;
            if size == 0 {
                break;
            }
            if size > MAX_BODY - body.len() {
                return Err(413);
            }
            let start = body.len();
            body.resize(start + size, 0);
            reader.read_exact(&mut body[start..]).map_err(|_| 400u16)?;
            if !line(reader).map_err(|_| 400u16)?.is_empty() {
                return Err(400);
            }
        }
    } else if let Some(length) = header(headers, "Content-Length") {
        let length: u64 = length.parse().map_err(|_| 400u16)?;
        if length > MAX_BODY as u64 {
            return Err(413);
        }
        body.resize(length as usize, 0);
        reader.read_exact(&mut body).map_err(|_| 400u16)?;
    }
    String::from_utf8(body).map_err(|_| 400)
}

fn serve(stream: TcpStream, from: SocketAddr, handler: &Handler) -> io::Result<()> {
    stream.set_write_timeout(Some(WAIT))?;
    let mut reader = BufReader::new(Timed(stream.try_clone()?, Instant::now() + WHOLE));
    let mut output = stream.try_clone()?;
    let response = match head(&mut reader) {
        Ok((method, path, headers)) => {
            let shared = headers.clone();
            let mut waiting = header(&headers, "Expect").is_some();
            let mut request = Request {
                method,
                path,
                from_here: from.ip().to_canonical().is_loopback(),
                headers,
                body: Box::new(|| {
                    if std::mem::take(&mut waiting) {
                        let go = output.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
                        go.map_err(|_| 400u16)?;
                    }
                    read_body(&mut reader, &shared)
                }),
            };
            handler(&mut request)
        }
        Err(e) if e.kind() == io::ErrorKind::InvalidData => 400.into(),
        Err(e) => return Err(e),
    };
    write_response(&mut output, &response)?;
    // Chiudere con dei byte ancora da leggere farebbe perdere la risposta a chi sta scrivendo.
    stream.shutdown(Shutdown::Write)?;
    reader.get_mut().1 = Instant::now() + Duration::from_secs(2);
    io::copy(&mut reader.take(2 * MAX_BODY as u64), &mut io::sink())?;
    Ok(())
}

fn write_response(output: &mut impl Write, response: &Response) -> io::Result<()> {
    let reason = match response.status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        501 => "Not Implemented",
        _ => "Internal Server Error",
    };
    let body = response.body.as_deref().unwrap_or_default();
    let kind = if response.body.is_some() {
        "Content-Type: application/json\r\n"
    } else {
        ""
    };
    let head = format!(
        "HTTP/1.1 {} {reason}\r\n{kind}Content-Length: {}\r\nConnection: close\r\n\r\n",
        response.status,
        body.len()
    );
    output.write_all((head + body).as_bytes())
}
