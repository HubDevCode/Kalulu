//! I WebSocket: un thread per ogni collegamento e uno che aspetta chi si collega.

use crate::core::Msg;
use crate::net;
use crate::wire::MAX_FRAME;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv6Addr, Shutdown, SocketAddr, SocketAddrV6, TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Error, Message, WebSocket};

const CONNECT: Duration = Duration::from_secs(10);
const WRITE: Duration = Duration::from_secs(5);
/// Quanto si aspetta che l'altro legga l'ultimo messaggio.
const GOODBYE: Duration = Duration::from_millis(500);

enum Out {
    Text(String),
    /// Quando si arriva qui si avvisa che tutto quello di prima è partito.
    Mark,
}

/// Il capo del collegamento che tiene chi comanda. Lasciandolo cadere si chiude, dopo aver spedito tutto.
pub struct Handle {
    out: Sender<Out>,
    wake: UnixStream,
}

impl Handle {
    pub fn send(&self, text: String) {
        self.push(Out::Text(text));
    }

    pub fn mark(&self) {
        self.push(Out::Mark);
    }

    fn push(&self, out: Out) {
        self.out.send(out).ok();
        (&self.wake).write_all(&[1]).ok();
    }
}

fn config() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME))
        .max_frame_size(Some(MAX_FRAME))
}

/// Si collega a un altro dispositivo; il risultato arriva come [`Msg::Opened`].
pub fn dial(id: u64, host: &str, port: u16, core: Sender<Msg>) {
    let host = host.to_owned();
    start(id, core, move || {
        let ip = net::host(&host, true).ok_or(io::ErrorKind::InvalidInput)?;
        let stream = TcpStream::connect_timeout(&address(ip, &host, port), CONNECT)?;
        prepare(&stream)?;
        let host = match ip {
            IpAddr::V4(ip) => ip.to_string(),
            IpAddr::V6(ip) => format!("[{ip}]"),
        };
        let url = format!("ws://{host}:{port}/connect");
        let config = Some(config());
        tungstenite::client::client_with_config(url, stream, config)
            .map(|(socket, _)| socket)
            .map_err(io::Error::other)
    });
}

/// Risponde a chi si è collegato qui.
pub fn accept(id: u64, stream: TcpStream, core: Sender<Msg>) {
    start(id, core, move || {
        prepare(&stream)?;
        #[allow(clippy::result_large_err)]
        let path = |request: &Request, response: Response| -> Result<Response, ErrorResponse> {
            if request.uri().path() == "/connect" {
                return Ok(response);
            }
            let mut refused = ErrorResponse::new(None);
            *refused.status_mut() = tungstenite::http::StatusCode::NOT_FOUND;
            Err(refused)
        };
        tungstenite::accept_hdr_with_config(stream, path, Some(config())).map_err(io::Error::other)
    });
}

fn prepare(stream: &TcpStream) -> io::Result<()> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(CONNECT))?;
    stream.set_write_timeout(Some(WRITE))
}

/// Un indirizzo locale IPv6 vale solo insieme alla scheda di rete da cui passare.
fn address(ip: IpAddr, host: &str, port: u16) -> SocketAddr {
    let IpAddr::V6(v6) = ip else {
        return SocketAddr::new(ip, port);
    };
    let zone = host.split_once('%').map_or("", |(_, z)| z);
    let named = || {
        let list = if_addrs::get_if_addrs().unwrap_or_default();
        list.iter().find(|i| i.name == zone).and_then(|i| i.index)
    };
    let scope = zone.parse().ok().or_else(named).unwrap_or(0);
    SocketAddrV6::new(v6, port, 0, scope).into()
}

fn start(
    id: u64,
    core: Sender<Msg>,
    open: impl FnOnce() -> io::Result<WebSocket<TcpStream>> + Send + 'static,
) {
    let run = move || {
        let ready = open().and_then(|socket| {
            let (wake, waker) = UnixStream::pair()?;
            wake.set_nonblocking(true)?;
            waker.set_nonblocking(true)?;
            Ok((socket, wake, waker))
        });
        let (socket, wake, waker) = match ready {
            Ok(ready) => ready,
            Err(e) => {
                core.send(Msg::Opened(id, Err(e.to_string()))).ok();
                return;
            }
        };
        let (out, outgoing) = channel();
        let handle = Handle { out, wake: waker };
        if core.send(Msg::Opened(id, Ok(handle))).is_err() {
            return;
        }
        talk(id, socket, &wake, &outgoing, &core).ok();
        core.send(Msg::Closed(id)).ok();
    };
    std::thread::Builder::new()
        .name("kalulu-dispositivo".into())
        .spawn(run)
        .expect("impossibile creare un thread");
}

fn talk(
    id: u64,
    mut socket: WebSocket<TcpStream>,
    mut wake: &UnixStream,
    outgoing: &Receiver<Out>,
    core: &Sender<Msg>,
) -> Result<(), Error> {
    // Si legge solo quando c'è qualcosa: questo serve per i messaggi arrivati a metà.
    socket
        .get_ref()
        .set_read_timeout(Some(Duration::from_millis(1)))?;
    loop {
        loop {
            match outgoing.try_recv() {
                Ok(Out::Text(text)) => socket.send(Message::text(text))?,
                Ok(Out::Mark) => {
                    core.send(Msg::Sent(id)).ok();
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    socket.close(None).ok();
                    socket.flush().ok();
                    return Ok(linger(socket.get_mut())?);
                }
            }
        }
        loop {
            match socket.read() {
                Ok(Message::Text(text)) => {
                    core.send(Msg::Text(id, text.to_string())).ok();
                }
                Ok(Message::Close(_)) => return Ok(()),
                Ok(_) => {}
                Err(Error::Io(e))
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    break;
                }
                Err(e) => return Err(e),
            }
        }
        wait(socket.get_ref(), wake)?;
        while wake.read(&mut [0; 64]).is_ok_and(|n| n > 0) {}
    }
}

/// Dorme finché non arriva qualcosa dalla rete o da chi comanda.
fn wait(stream: &TcpStream, wake: &UnixStream) -> io::Result<()> {
    let watch = |fd| libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    let mut fds = [watch(stream.as_raw_fd()), watch(wake.as_raw_fd())];
    // SAFETY: i due descrittori restano aperti per tutta la chiamata e la lunghezza è quella giusta.
    if unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) } < 0 {
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
    Ok(())
}

/// Chiudendo di colpo, quello che l'altro non ha ancora letto andrebbe perso.
fn linger(stream: &mut TcpStream) -> io::Result<()> {
    stream.shutdown(Shutdown::Write)?;
    stream.set_read_timeout(Some(GOODBYE))?;
    let start = Instant::now();
    while start.elapsed() < GOODBYE && stream.read(&mut [0; 1024])? > 0 {}
    Ok(())
}

/// Aspetta chi si collega, finché non viene lasciato cadere.
pub struct Server {
    pub port: u16,
    stop: Arc<AtomicBool>,
}

impl Server {
    pub fn start(port: u16, core: Sender<Msg>) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv6Addr::UNSPECIFIED, port))
            .or_else(|_| TcpListener::bind(("0.0.0.0", port)))?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        std::thread::Builder::new()
            .name("kalulu-ascolta".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    if stopped.load(Relaxed) {
                        return;
                    }
                    let Ok(stream) = stream else {
                        // Troppi file aperti o simili: inutile riprovare subito.
                        std::thread::sleep(Duration::from_millis(200));
                        continue;
                    };
                    let Ok(peer) = stream.peer_addr() else {
                        continue;
                    };
                    let ip = peer.ip().to_canonical();
                    if net::is_allowed_client(ip) {
                        core.send(Msg::Incoming(stream, ip)).ok();
                    }
                }
            })?;
        Ok(Self { port, stop })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        // Sveglia il thread, che aspetta il prossimo collegamento.
        let near = SocketAddr::from(([127, 0, 0, 1], self.port));
        TcpStream::connect_timeout(&near, Duration::from_millis(200)).ok();
    }
}
