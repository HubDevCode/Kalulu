//! Pacchetti con davanti la lunghezza, su un collegamento TCP o TLS.

use kalulu_lang::tr;
use crate::session::invalid;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

const CONNECT: Duration = Duration::from_secs(8);
/// Ogni apparecchio risponde ai ping: oltre questo silenzio non c'è più.
const SILENCE: Duration = Duration::from_secs(30);

pub trait Stream: Read + Write + Send {
    fn socket(&self) -> &TcpStream;
}

impl Stream for TcpStream {
    fn socket(&self) -> &TcpStream {
        self
    }
}

impl Stream for rustls::StreamOwned<rustls::ClientConnection, TcpStream> {
    fn socket(&self) -> &TcpStream {
        &self.sock
    }
}

pub struct Wire {
    stream: Box<dyn Stream>,
    big_endian: bool,
    max: usize,
    buffer: Vec<u8>,
    last_heard: Instant,
    pub alive: bool,
}

impl Wire {
    pub fn connect(to: SocketAddr, tls: bool, big_endian: bool, max: usize) -> io::Result<Self> {
        let stream = TcpStream::connect_timeout(&to, CONNECT)?;
        stream.set_nodelay(true)?;
        stream.set_write_timeout(Some(CONNECT))?;
        stream.set_read_timeout(Some(CONNECT))?;
        let stream: Box<dyn Stream> = if tls {
            Box::new(secure(stream, to)?)
        } else {
            Box::new(stream)
        };
        // Da qui si legge solo quello che c'è già.
        stream.socket().set_read_timeout(Some(Duration::from_millis(1)))?;
        Ok(Self {
            stream,
            big_endian,
            max,
            buffer: Vec::new(),
            last_heard: Instant::now(),
            alive: true,
        })
    }

    pub fn send(&mut self, body: &[u8]) -> io::Result<()> {
        if body.len() > self.max {
            return Err(invalid(tr("packet too long")));
        }
        let len = body.len() as u32;
        let mut packet = if self.big_endian {
            len.to_be_bytes()
        } else {
            len.to_le_bytes()
        }
        .to_vec();
        packet.extend(body);
        let sent = self.stream.write_all(&packet);
        let sent = sent.and_then(|()| self.stream.flush());
        self.alive &= sent.is_ok();
        sent
    }

    /// Il prossimo pacchetto, se è già arrivato.
    pub fn next(&mut self) -> io::Result<Option<Vec<u8>>> {
        // Su Windows, dopo una lettura scaduta, un collegamento può perdere pezzi: lì si legge senza aspettare.
        #[cfg(windows)]
        self.stream.socket().set_nonblocking(true)?;
        let result = self.read();
        #[cfg(windows)]
        self.stream.socket().set_nonblocking(false)?;
        self.alive &= result.is_ok();
        result
    }

    fn read(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut chunk = [0; 8192];
        loop {
            if let Some(packet) = split(&mut self.buffer, self.big_endian, self.max)? {
                return Ok(Some(packet));
            }
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => {
                    self.buffer.extend(&chunk[..n]);
                    self.last_heard = Instant::now();
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    if self.last_heard.elapsed() > SILENCE {
                        return Err(io::ErrorKind::TimedOut.into());
                    }
                    return Ok(None);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }
}

/// Stacca dal buffer il primo pacchetto intero.
fn split(buffer: &mut Vec<u8>, big_endian: bool, max: usize) -> io::Result<Option<Vec<u8>>> {
    let Some(head) = buffer.first_chunk::<4>() else {
        return Ok(None);
    };
    let len = if big_endian {
        u32::from_be_bytes(*head)
    } else {
        u32::from_le_bytes(*head)
    } as usize;
    if len == 0 || len > max {
        return Err(invalid(tr("invalid length")));
    }
    if buffer.len() < 4 + len {
        return Ok(None);
    }
    let packet = buffer[4..4 + len].to_vec();
    buffer.drain(..4 + len);
    Ok(Some(packet))
}

fn secure(
    stream: TcpStream,
    to: SocketAddr,
) -> io::Result<rustls::StreamOwned<rustls::ClientConnection, TcpStream>> {
    // Avvisa che manca la cifratura post-quantistica: nessun apparecchio Cast la conosce.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AnyCertificate(provider)))
        .with_no_client_auth();
    let name = ServerName::from(to.ip());
    let connection =
        rustls::ClientConnection::new(Arc::new(config), name).map_err(io::Error::other)?;
    let mut stream = rustls::StreamOwned::new(connection, stream);
    while stream.conn.is_handshaking() {
        stream.conn.complete_io(&mut stream.sock)?;
    }
    Ok(stream)
}

/// Gli apparecchi in casa hanno certificati fatti da sé: chi sono lo dice l'indirizzo scelto.
#[derive(Debug)]
struct AnyCertificate(Arc<rustls::crypto::CryptoProvider>);

impl rustls::client::danger::ServerCertVerifier for AnyCertificate {
    fn verify_server_cert(
        &self,
        _: &CertificateDer,
        _: &[CertificateDer],
        _: &ServerName,
        _: &[u8],
        _: UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer,
        _: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _: &[u8],
        _: &CertificateDer,
        _: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_pacchetto_alla_volta() {
        let mut buffer = vec![0, 0, 0, 2, 7, 8, 0, 0];
        assert_eq!(split(&mut buffer, true, 9).unwrap(), Some(vec![7, 8]));
        assert_eq!(split(&mut buffer, true, 9).unwrap(), None);
        buffer.extend([0, 1]);
        assert_eq!(split(&mut buffer, true, 9).unwrap(), None);
        buffer.push(5);
        assert_eq!(split(&mut buffer, true, 9).unwrap(), Some(vec![5]));
        assert_eq!(
            split(&mut vec![1, 0, 0, 0, 3], false, 9).unwrap(),
            Some(vec![3])
        );
        assert!(split(&mut vec![0, 0, 0, 0], true, 9).is_err());
        assert!(split(&mut vec![0, 0, 0, 10], true, 9).is_err());
    }
}
