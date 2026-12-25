//! Aspettare insieme la rete e chi comanda.

use std::io;
use std::net::{Ipv6Addr, TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::time::Duration;

/// Un capo del filo che sveglia chi dorme in [`wait`].
pub type Wake = std::os::unix::net::UnixStream;

pub fn pair() -> io::Result<(Wake, Wake)> {
    Wake::pair()
}

/// Si legge solo quando c'è qualcosa: questo serve per i messaggi arrivati a metà.
pub fn prepare(stream: &TcpStream) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_millis(1)))
}

/// Qui non serve: basta l'attesa breve di [`prepare`].
pub fn reading(_: &TcpStream, _: bool) -> io::Result<()> {
    Ok(())
}

/// Dorme finché non arriva qualcosa dalla rete o da chi comanda.
pub fn wait(stream: &TcpStream, wake: &Wake) -> io::Result<()> {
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

/// Ascolta chi arriva sia con IPv6 sia con IPv4.
pub fn listen_everywhere(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind((Ipv6Addr::UNSPECIFIED, port))
}
