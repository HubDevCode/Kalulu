//! Aspettare insieme la rete e chi comanda. Windows sa aspettare solo i collegamenti di rete: anche il
//! filo che sveglia ne è uno, dentro a questo computer.

use std::io::{self, ErrorKind};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::windows::io::{AsRawSocket, FromRawSocket};
use windows::Win32::Networking::WinSock::{
    AF_INET6, IN6_ADDR, IPPROTO_IPV6, IPPROTO_TCP, IPV6_V6ONLY, POLLRDNORM, SO_EXCLUSIVEADDRUSE, SOCK_STREAM, SOCKADDR, SOCKADDR_IN6, SOCKET, SOL_SOCKET, SOMAXCONN, WSA_FLAG_NO_HANDLE_INHERIT,
    WSA_FLAG_OVERLAPPED, WSAGetLastError, WSAPOLLFD, WSAPoll, WSASocketW, bind, listen, setsockopt,
};

/// Un capo del filo che sveglia chi dorme in [`wait`].
pub type Wake = TcpStream;

pub fn pair() -> io::Result<(Wake, Wake)> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let one = TcpStream::connect(listener.local_addr()?)?;
    let (two, from) = listener.accept()?;
    // Un altro programma potrebbe essersi infilato prima di noi.
    if from != one.local_addr()? {
        return Err(ErrorKind::ConnectionRefused.into());
    }
    two.set_nodelay(true)?;
    one.set_nodelay(true)?;
    Ok((one, two))
}

/// Le attese brevi di Windows possono far perdere dei pezzi: si legge senza aspettare, vedi [`reading`].
pub fn prepare(_: &TcpStream) -> io::Result<()> {
    Ok(())
}

pub fn reading(stream: &TcpStream, on: bool) -> io::Result<()> {
    stream.set_nonblocking(on)
}

/// Dorme finché non arriva qualcosa dalla rete o da chi comanda.
pub fn wait(stream: &TcpStream, wake: &Wake) -> io::Result<()> {
    let watch = |stream: &TcpStream| WSAPOLLFD { fd: SOCKET(stream.as_raw_socket() as usize), events: POLLRDNORM, revents: Default::default() };
    let mut both = [watch(stream), watch(wake)];
    // SAFETY: i due collegamenti restano aperti per tutta la chiamata.
    if unsafe { WSAPoll(both.as_mut_ptr(), 2, -1) } < 0 { Err(last()) } else { Ok(()) }
}

fn last() -> io::Error {
    // SAFETY: chiede solo un numero.
    io::Error::from_raw_os_error(unsafe { WSAGetLastError() }.0)
}

/// Ascolta chi arriva sia con IPv6 sia con IPv4: Windows, se non glielo si dice, sente solo il primo.
pub fn listen_everywhere(port: u16) -> io::Result<TcpListener> {
    // La prima volta la rete va accesa: ci pensa la libreria standard.
    drop(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?);
    // SAFETY: il collegamento appena creato è solo nostro, e `TcpListener` lo chiude anche se poi va male.
    unsafe {
        let raw = WSASocketW(AF_INET6.0.into(), SOCK_STREAM.0, IPPROTO_TCP.0, None, 0, WSA_FLAG_OVERLAPPED | WSA_FLAG_NO_HANDLE_INHERIT).map_err(|_| last())?;
        let listener = TcpListener::from_raw_socket(raw.0 as _);
        let set = |level, name, value: i32| if setsockopt(raw, level, name, Some(&value.to_ne_bytes())) == 0 { Ok(()) } else { Err(last()) };
        set(IPPROTO_IPV6.0, IPV6_V6ONLY, 0)?;
        // Nessun altro programma può prendere la stessa porta e rispondere al posto nostro.
        set(SOL_SOCKET, SO_EXCLUSIVEADDRUSE, 1)?;
        let here = SOCKADDR_IN6 { sin6_family: AF_INET6, sin6_port: port.to_be(), sin6_addr: IN6_ADDR::default(), ..Default::default() };
        if bind(raw, (&raw const here).cast::<SOCKADDR>(), size_of::<SOCKADDR_IN6>() as i32) != 0 || listen(raw, SOMAXCONN as i32) != 0 {
            return Err(last());
        }
        Ok(listener)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::time::{Duration, Instant};

    #[test]
    fn whoever_comes_is_heard() {
        let listener = listen_everywhere(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        for host in ["127.0.0.1", "::1"] {
            // Dove IPv6 è spento il secondo non c'è.
            if let Ok(stream) = TcpStream::connect((host, port)) {
                assert_eq!(listener.accept().unwrap().1.ip().to_canonical(), stream.local_addr().unwrap().ip(), "{host}");
            } else {
                assert_eq!(host, "::1");
            }
        }
        assert!(listen_everywhere(port).is_err());
    }

    #[test]
    fn the_wire_wakes() {
        let (network, _other) = pair().unwrap();
        let (wake, waker) = pair().unwrap();
        let start = Instant::now();
        let sleeper = std::thread::spawn(move || wait(&network, &wake));
        std::thread::sleep(Duration::from_millis(100));
        (&waker).write_all(&[1]).unwrap();
        sleeper.join().unwrap().unwrap();
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
