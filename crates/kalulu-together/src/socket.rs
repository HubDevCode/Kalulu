//! Il collegamento con il server, in un thread suo.

use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;
use tungstenite::client::IntoClientRequest;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error, Message};

const CONNECT: Duration = Duration::from_secs(10);
/// Quanto si aspetta un messaggio prima di guardare se c'è qualcosa da mandare.
const POLL: Duration = Duration::from_millis(15);
const MAX_MESSAGE: usize = 256 * 1024;

fn connect(url: &str) -> Result<tungstenite::WebSocket<MaybeTlsStream<TcpStream>>, Error> {
    // Nel programma ci sono due librerie di cifratura e rustls non sa quale usare: si sceglie qui.
    // Se qualcuno ha già scelto va bene quella.
    rustls::crypto::aws_lc_rs::default_provider().install_default().ok();
    let request = url.into_client_request()?;
    let (uri, bad) = (request.uri(), || {
        Error::Io(io::ErrorKind::InvalidInput.into())
    });
    let port = uri
        .port_u16()
        .unwrap_or(if uri.scheme_str() == Some("wss") {
            443
        } else {
            80
        });
    let host = uri
        .host()
        .ok_or_else(bad)?
        .trim_matches(['[', ']'])
        .to_string();
    let mut last = bad();
    for address in (host.as_str(), port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&address, CONNECT) {
            Ok(stream) => {
                stream.set_nodelay(true)?;
                stream.set_read_timeout(Some(CONNECT))?;
                stream.set_write_timeout(Some(Duration::from_secs(5)))?;
                let config = tungstenite::protocol::WebSocketConfig::default()
                    .max_message_size(Some(MAX_MESSAGE));
                let done = tungstenite::client_tls_with_config(request, stream, Some(config), None);
                return match done {
                    Ok((socket, _)) => Ok(socket),
                    Err(tungstenite::HandshakeError::Failure(e)) => Err(e),
                    Err(_) => Err(Error::Io(io::ErrorKind::TimedOut.into())),
                };
            }
            Err(e) => last = Error::Io(e),
        }
    }
    Err(last)
}

/// Resta collegato finché chi manda i messaggi non sparisce o cade la linea.
pub fn run(
    url: &str,
    outgoing: &Receiver<Vec<u8>>,
    mut incoming: impl FnMut(Vec<u8>) -> bool,
) -> Result<(), Error> {
    let mut socket = connect(url)?;
    match socket.get_ref() {
        MaybeTlsStream::Plain(stream) => stream.set_read_timeout(Some(POLL))?,
        MaybeTlsStream::Rustls(stream) => stream.sock.set_read_timeout(Some(POLL))?,
        _ => {}
    }
    loop {
        loop {
            match outgoing.try_recv() {
                Ok(bytes) => socket.send(Message::Binary(bytes.into()))?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    socket.close(None).ok();
                    return socket.flush();
                }
            }
        }
        match socket.read() {
            Ok(Message::Binary(bytes)) => {
                if !incoming(bytes.into()) {
                    return Ok(());
                }
            }
            Ok(Message::Close(_)) => return Ok(()),
            Ok(_) => {}
            Err(Error::Io(e))
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secure_address_never_panics() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("wss://127.0.0.1:{}/", server.local_addr().unwrap().port());
        // Chi risponde non parla TLS: deve uscirne un errore, non un arresto.
        std::thread::spawn(move || {
            use std::io::Write;
            let (mut stream, _) = server.accept().unwrap();
            stream.write_all(b"HTTP/1.1 400 no\r\n\r\n").ok();
        });
        assert!(connect(&url).is_err());
    }

    /// Il server vero delle stanze: solo il collegamento, senza entrare da nessuna parte.
    #[test]
    #[ignore = "usa la rete"]
    fn the_real_server_answers() {
        assert!(connect(crate::rules::DEFAULT_SERVER).is_ok());
    }
}
