//! Il collegamento: WebSocket, stretta di mano e messaggi cifrati.
//! Portato da Meld 1.1.0, `cast/sendspin/SendspinChannel.kt` (GPL-3.0).

use super::clock::now_us;
use super::curve;
use super::keys::{Category, Psk};
use super::noise::{Half, Initiator, Key, Suite, Transport, respond};
use super::{Fault, wrong};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use ring::digest;
use serde_json::{Map, Value, json};
use std::io::{self, BufReader, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const VERSION: i64 = 1;
const CONNECT: Duration = Duration::from_secs(10);
/// Chi c'è chiede l'ora almeno ogni dieci secondi: oltre questo silenzio non c'è più.
const SILENCE: Duration = Duration::from_secs(30);
const HANDSHAKE_TIME: Duration = Duration::from_secs(30);
const MAX_HEADER: usize = 16_384;
const MAX_HANDSHAKE: usize = 16_384;
const MAX_PLAINTEXT: usize = 65_519;
const MAX_MESSAGE: usize = 1 << 20;
const HANDSHAKE: &str = "noise/handshake";
const FRAGMENT: u8 = 1;

pub fn encode(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// `None` se non sono esattamente `N` byte scritti nell'unico modo giusto.
pub fn decode<const N: usize>(text: &str) -> Option<[u8; N]> {
    URL_SAFE_NO_PAD.decode(text).ok()?.try_into().ok()
}

/// I campi di un messaggio, che devono esserci ed essere del tipo giusto.
pub trait Fields {
    fn text(&self, key: &str) -> Result<&str, Fault>;
    fn number(&self, key: &str) -> Result<i64, Fault>;
    fn flag(&self, key: &str) -> Result<bool, Fault>;
    fn texts(&self, key: &str) -> Result<Vec<&str>, Fault>;
    /// `None` se manca.
    fn object(&self, key: &str) -> Result<Option<&Value>, Fault>;
    fn bytes<const N: usize>(&self, key: &str) -> Result<[u8; N], Fault>;
    fn has(&self, key: &str) -> bool;
}

impl Fields for Value {
    fn text(&self, key: &str) -> Result<&str, Fault> {
        self[key].as_str().ok_or_else(wrong)
    }
    fn number(&self, key: &str) -> Result<i64, Fault> {
        let whole = |n: f64| (n.fract() == 0.0).then_some(n as i64);
        self[key].as_i64().or_else(|| self[key].as_f64().and_then(whole)).ok_or_else(wrong)
    }
    fn flag(&self, key: &str) -> Result<bool, Fault> {
        self[key].as_bool().ok_or_else(wrong)
    }
    fn texts(&self, key: &str) -> Result<Vec<&str>, Fault> {
        self[key].as_array().ok_or_else(wrong)?.iter().map(|v| v.as_str().ok_or_else(wrong)).collect()
    }
    fn object(&self, key: &str) -> Result<Option<&Value>, Fault> {
        match self.get(key) {
            Some(value) if !value.is_object() => Err(wrong()),
            other => Ok(other),
        }
    }
    fn bytes<const N: usize>(&self, key: &str) -> Result<[u8; N], Fault> {
        decode(self.text(key)?).ok_or_else(wrong)
    }
    fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }
}

pub struct Message {
    pub kind: String,
    pub payload: Value,
    /// Quando è arrivato.
    pub at: i64,
}

impl Message {
    fn read(bytes: &[u8], at: i64) -> Result<Self, Fault> {
        let mut message: Value = serde_json::from_slice(bytes).map_err(|_| wrong())?;
        let kind = message.text("type")?.to_owned();
        message.object("payload")?.ok_or_else(wrong)?;
        Ok(Self { kind, payload: message["payload"].take(), at })
    }

    pub fn is_pairing(&self) -> bool {
        self.kind.contains("/pair-") || self.kind == "pair/abort"
    }
}

fn written(kind: &str, payload: &Value) -> Vec<u8> {
    json!({"type": kind, "payload": payload}).to_string().into_bytes()
}

/// Un messaggio cifrato: zero davanti, poi il JSON.
fn plain(kind: &str, payload: &Value) -> Vec<u8> {
    let mut out = vec![0];
    out.extend(written(kind, payload));
    out
}

// ---- WebSocket ----

const TEXT: u8 = 1;
const BINARY: u8 = 2;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;

/// Chi scrive. Un messaggio alla volta, da qualsiasi thread.
struct Writer {
    stream: Mutex<TcpStream>,
    /// Per chiudere anche mentre un altro sta scrivendo.
    handle: TcpStream,
    /// Chi si collega copre i suoi messaggi, chi risponde no.
    masks: bool,
}

impl Writer {
    fn send(&self, kind: u8, data: &[u8]) -> io::Result<()> {
        let mask = if self.masks { 0x80 } else { 0 };
        let mut frame = vec![0x80 | kind];
        match data.len() {
            len @ 0..=125 => frame.push(mask | len as u8),
            len @ 126..=0xFFFF => {
                frame.push(mask | 126);
                frame.extend((len as u16).to_be_bytes());
            }
            len => {
                frame.push(mask | 127);
                frame.extend((len as u64).to_be_bytes());
            }
        }
        if self.masks {
            let key: [u8; 4] = crate::random();
            frame.extend(key);
            frame.extend(data.iter().zip(key.iter().cycle()).map(|(b, k)| b ^ k));
        } else {
            frame.extend(data);
        }
        self.stream.lock().unwrap().write_all(&frame)
    }
}

pub struct Socket {
    input: BufReader<TcpStream>,
    output: Arc<Writer>,
}

impl Socket {
    fn new(input: BufReader<TcpStream>, masks: bool) -> io::Result<Self> {
        let (stream, handle) = (input.get_ref().try_clone()?, input.get_ref().try_clone()?);
        let output = Arc::new(Writer { stream: Mutex::new(stream), handle, masks });
        Ok(Self { input, output })
    }

    pub fn connect(to: SocketAddr, path: &str) -> io::Result<Self> {
        let stream = TcpStream::connect_timeout(&to, CONNECT)?;
        stream.set_nodelay(true)?;
        stream.set_write_timeout(Some(CONNECT))?;
        stream.set_read_timeout(Some(CONNECT))?;
        let key = STANDARD.encode(crate::random::<16>());
        (&stream).write_all(
            format!(
                "GET {path} HTTP/1.1\r\nHost: {to}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
            )
            .as_bytes(),
        )?;
        let mut input = BufReader::new(stream);
        let header = header(&mut input)?;
        let accepted = header.split_whitespace().nth(1) == Some("101") && field(&header, "sec-websocket-accept") == Some(&accept(&key));
        if !accepted {
            return Err(crate::session::invalid("non è un WebSocket"));
        }
        input.get_ref().set_read_timeout(Some(SILENCE))?;
        Self::new(input, true)
    }

    /// L'altro capo, per gli apparecchi finti.
    #[cfg(test)]
    pub fn answer(stream: TcpStream) -> io::Result<Self> {
        stream.set_nodelay(true)?;
        let mut input = BufReader::new(stream);
        let header = header(&mut input)?;
        let key = accept(field(&header, "sec-websocket-key").unwrap());
        write!(input.get_mut(), "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {key}\r\n\r\n")?;
        Self::new(input, false)
    }

    /// Il prossimo messaggio intero, e se era testo.
    fn next(&mut self) -> io::Result<(bool, Vec<u8>)> {
        let mut open: Option<(bool, Vec<u8>)> = None;
        loop {
            let [first, second] = self.take()?;
            let len = match second & 0x7F {
                126 => u16::from_be_bytes(self.take()?).into(),
                127 => u64::from_be_bytes(self.take()?),
                len => len.into(),
            };
            let mask: Option<[u8; 4]> = if second & 0x80 != 0 { Some(self.take()?) } else { None };
            let gathered = open.as_ref().map_or(0, |o| o.1.len());
            if len > (MAX_MESSAGE - gathered) as u64 {
                return Err(crate::session::invalid("messaggio troppo lungo"));
            }
            let mut data = vec![0; len as usize];
            self.input.read_exact(&mut data)?;
            if let Some(mask) = mask {
                data.iter_mut().zip(mask.iter().cycle()).for_each(|(b, k)| *b ^= k);
            }
            match (first & 0x0F, &mut open) {
                (PING, _) => self.output.send(PONG, &data)?,
                (PONG, _) => {}
                (kind @ (TEXT | BINARY), None) => open = Some((kind == TEXT, data)),
                (0, Some((_, all))) => all.extend(data),
                (CLOSE, _) => return Err(io::ErrorKind::ConnectionAborted.into()),
                _ => return Err(crate::session::invalid("messaggio fuori posto")),
            }
            if first & 0x80 != 0 && first & 0x0F < CLOSE
                && let Some(whole) = open.take()
            {
                return Ok(whole);
            }
        }
    }

    fn take<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let mut out = [0; N];
        self.input.read_exact(&mut out)?;
        Ok(out)
    }

    /// Un messaggio in chiaro, prima della cifratura.
    fn clear(&mut self) -> Result<Vec<u8>, Fault> {
        match self.next()? {
            (true, data) if data.len() <= MAX_HANDSHAKE => Ok(data),
            _ => Err(wrong()),
        }
    }
}

fn header(input: &mut impl Read) -> io::Result<String> {
    let mut out = Vec::new();
    while !out.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        input.read_exact(&mut byte)?;
        out.push(byte[0]);
        if out.len() > MAX_HEADER {
            return Err(crate::session::invalid("intestazione troppo lunga"));
        }
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

fn field<'a>(header: &'a str, name: &str) -> Option<&'a str> {
    let mut fields = header.lines().filter_map(|l| l.split_once(':'));
    fields.find(|(key, _)| key.trim().eq_ignore_ascii_case(name)).map(|(_, value)| value.trim())
}

fn accept(key: &str) -> String {
    let text = format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    STANDARD.encode(digest::digest(&digest::SHA1_FOR_LEGACY_USE_ONLY, text.as_bytes()))
}

// ---- Canale cifrato ----

/// Sceglie la chiave che il server propone, da nome e tipo. `None` se qui non c'è.
type Select = Box<dyn Fn(&str, &str) -> Option<Psk> + Send>;

struct Sealer {
    half: Half,
    hash: Key,
    psk: Psk,
    /// Si stanno cambiando le chiavi: intanto nessuno spedisce.
    frozen: bool,
    closed: bool,
    pending: Option<(Initiator, Psk)>,
    /// Le chiavi nuove, appena l'altro ha risposto.
    fresh: Option<(Half, Key)>,
}

/// Chi spedisce. Lo usano tutti i thread; a leggere è uno solo, con [`Incoming`].
pub struct Channel {
    output: Arc<Writer>,
    suite: Suite,
    secret: Key,
    pub peer_key: Key,
    pub peer: String,
    sealer: Mutex<Sealer>,
    thaw: Condvar,
}

impl Channel {
    fn new(socket: &Socket, suite: Suite, secret: Key, peer_key: Key, half: Half, hash: Key, psk: Psk) -> Arc<Self> {
        let sealer = Sealer { half, hash, psk, frozen: false, closed: false, pending: None, fresh: None };
        Arc::new(Self {
            output: socket.output.clone(),
            suite,
            secret,
            peer_key,
            peer: encode(&peer_key),
            sealer: Mutex::new(sealer),
            thaw: Condvar::new(),
        })
    }

    pub fn hash(&self) -> Key {
        self.sealer.lock().unwrap().hash
    }

    /// La chiave che vale adesso.
    pub fn psk(&self) -> Psk {
        self.sealer.lock().unwrap().psk
    }

    pub fn seal(&self, key: &Key, text: &[u8]) -> Vec<u8> {
        self.suite.seal(key, 0, &[], text)
    }

    pub fn open(&self, key: &Key, sealed: &[u8]) -> Result<Key, Fault> {
        self.suite.open(key, 0, &[], sealed)?.try_into().map_err(|_| wrong())
    }

    fn turn(&self) -> Result<MutexGuard<'_, Sealer>, Fault> {
        let sealer = self.sealer.lock().unwrap();
        let sealer = self.thaw.wait_while(sealer, |s| s.frozen && !s.closed).unwrap();
        if sealer.closed { Err(wrong()) } else { Ok(sealer) }
    }

    fn transmit(&self, sealer: &mut Sealer, text: Vec<u8>) -> Result<(), Fault> {
        if text.len() > MAX_PLAINTEXT {
            return Err(wrong());
        }
        let sealed = sealer.half.seal(text)?;
        Ok(self.output.send(BINARY, &sealed)?)
    }

    pub fn say(&self, kind: &str, payload: Value) -> Result<(), Fault> {
        self.say_at(kind, |_| payload)
    }

    /// `payload` riceve l'ora di partenza, presa quando è il suo turno.
    pub fn say_at(&self, kind: &str, payload: impl FnOnce(i64) -> Value) -> Result<(), Fault> {
        let mut sealer = self.turn()?;
        self.transmit(&mut sealer, plain(kind, &payload(now_us())))
    }

    pub fn binary(&self, message: impl FnOnce(i64) -> Vec<u8>) -> Result<(), Fault> {
        let mut sealer = self.turn()?;
        self.transmit(&mut sealer, message(now_us()))
    }

    /// Solo per chi fa il server: passa alla chiave `psk` e manda per prima `activation`.
    pub fn rekey(&self, psk: Psk, activation: &Value) -> Result<(), Fault> {
        let mut sealer = self.turn()?;
        let (start, first) = Initiator::start(self.suite, &sealer.hash, &self.secret, &self.peer_key, &offer(&psk))?;
        (sealer.pending, sealer.frozen) = (Some((start, psk)), true);
        self.transmit(&mut sealer, plain(HANDSHAKE, &json!({"data": encode(&first)})))?;
        let waiting = |s: &mut Sealer| s.fresh.is_none() && !s.closed;
        let (mut sealer, _) = self.thaw.wait_timeout_while(sealer, HANDSHAKE_TIME, waiting).unwrap();
        let (half, hash) = sealer.fresh.take().ok_or_else(wrong)?;
        (sealer.half, sealer.hash, sealer.psk) = (half, hash, psk);
        let sent = self.transmit(&mut sealer, plain("server/activate", activation));
        sealer.frozen = false;
        self.thaw.notify_all();
        sent
    }

    pub fn close(&self) {
        // Prima si chiude il filo: chi stesse scrivendo lascia subito il posto.
        if let Ok(mut sealer) = self.sealer.try_lock() {
            if !sealer.closed {
                self.output.send(CLOSE, &1000u16.to_be_bytes()).ok();
            }
            sealer.closed = true;
        }
        self.output.handle.shutdown(Shutdown::Both).ok();
        self.sealer.lock().unwrap().closed = true;
        self.thaw.notify_all();
    }
}

fn offer(psk: &Psk) -> Vec<u8> {
    json!({"psk_id": psk.id(), "psk_category": psk.category.code()}).to_string().into_bytes()
}

fn handshake_data(payload: &Value) -> Result<Vec<u8>, Fault> {
    URL_SAFE_NO_PAD.decode(payload.text("data")?).map_err(|_| wrong())
}

/// Chi legge, da un thread solo.
pub struct Incoming {
    socket: Socket,
    channel: Arc<Channel>,
    half: Half,
    fragments: Option<Vec<u8>>,
    /// C'è solo per chi fa il client.
    select: Option<Select>,
    awaits_activation: bool,
}

impl Incoming {
    /// Aspetta il prossimo messaggio.
    pub fn next(&mut self) -> Result<Message, Fault> {
        loop {
            let (text, sealed) = self.socket.next()?;
            let at = now_us();
            if text {
                return Err(wrong());
            }
            let opened = self.half.open(sealed)?;
            let Some(body) = self.gather(opened)? else { continue };
            // Gli altri tipi sono suono o immagini, che qui non arrivano.
            let Some(body) = body.strip_prefix(&[0]) else {
                if body.is_empty() { return Err(wrong()) } else { continue }
            };
            let message = Message::read(body, at)?;
            if message.kind == HANDSHAKE {
                if self.select.is_some() { self.answer(&message)? } else { self.finish(&message)? }
                continue;
            }
            // Partiti prima che l'altro vedesse il cambio di chiave: parlano di quella vecchia.
            if message.is_pairing() && self.channel.sealer.lock().unwrap().pending.is_some() {
                continue;
            }
            if self.awaits_activation {
                if message.kind != "server/activate" {
                    return Err(wrong());
                }
                self.awaits_activation = false;
                self.channel.sealer.lock().unwrap().frozen = false;
                self.channel.thaw.notify_all();
            }
            return Ok(message);
        }
    }

    fn finish(&mut self, message: &Message) -> Result<(), Fault> {
        let mut sealer = self.channel.sealer.lock().unwrap();
        let (start, psk) = sealer.pending.take().ok_or_else(wrong)?;
        let Transport { hash, send, receive } = start.finish(&handshake_data(&message.payload)?, &psk.key)?;
        self.half = receive;
        sealer.fresh = Some((send, hash));
        self.channel.thaw.notify_all();
        Ok(())
    }

    fn answer(&mut self, message: &Message) -> Result<(), Fault> {
        let Some(select) = self.select.as_ref().filter(|_| !self.awaits_activation) else { return Err(wrong()) };
        let mut sealer = self.channel.turn()?;
        let mut chosen = None;
        let pick = |offer: &[u8]| {
            let offer: Value = serde_json::from_slice(offer)?;
            chosen = select(offer.text("psk_id")?, offer.text("psk_category")?);
            chosen.map(|p| p.key).ok_or_else(|| wrong().into())
        };
        let first = handshake_data(&message.payload)?;
        let channel = &self.channel;
        let (open, second) = respond(channel.suite, &sealer.hash, &channel.secret, &channel.peer_key, &first, pick)?;
        channel.transmit(&mut sealer, plain(HANDSHAKE, &json!({"data": encode(&second)})))?;
        (sealer.half, sealer.hash, self.half) = (open.send, open.hash, open.receive);
        sealer.psk = chosen.ok_or_else(wrong)?;
        // Finché il server non dice che cosa si fa, non si spedisce niente.
        (sealer.frozen, self.awaits_activation) = (true, true);
        Ok(())
    }

    /// Rimette insieme i messaggi spezzati.
    fn gather(&mut self, text: Vec<u8>) -> Result<Option<Vec<u8>>, Fault> {
        if text.first() != Some(&FRAGMENT) {
            return if self.fragments.is_some() { Err(wrong()) } else { Ok(Some(text)) };
        }
        let flags = *text.get(1).ok_or_else(wrong)?;
        let first = flags & 2 != 0;
        if flags & !3 != 0 || first != self.fragments.is_none() || (first && matches!(text.get(2), None | Some(&FRAGMENT))) {
            return Err(wrong());
        }
        let all = self.fragments.get_or_insert_default();
        // Il tipo vero sta davanti al primo pezzo.
        all.extend(&text[2..]);
        if all.len() > MAX_MESSAGE {
            return Err(wrong());
        }
        Ok(if flags & 1 == 0 { None } else { self.fragments.take() })
    }
}

/// La parte del server con una cassa. `known` dà la chiave di quelle già abbinate.
pub fn as_server(mut socket: Socket, secret: Key, known: impl Fn(&str) -> Option<Psk>) -> Result<(Arc<Channel>, Incoming), Fault> {
    let init = socket.clear()?;
    let output = socket.output.clone();
    let reject = |reason: &str| {
        output.send(TEXT, &written("server/error", &json!({"reason": reason}))).ok();
        wrong()
    };
    let hello = Message::read(&init, 0).ok().filter(|m| m.kind == "client/init").ok_or_else(|| reject("malformed"))?.payload;
    if hello.number("version").map_err(|_| reject("malformed"))? != VERSION {
        return Err(reject("unsupported_version"));
    }
    let suite = hello.text("suite").map_err(|_| reject("malformed"))?;
    let suite = Suite::from_name(suite).ok_or_else(|| reject("unsupported_suite"))?;
    let client: Key = hello.bytes("client_id").map_err(|_| reject("malformed"))?;
    let reply = written("server/init", &json!({"server_id": encode(&curve::public(&secret)), "version": VERSION}));
    let psk = known(&encode(&client)).unwrap_or_else(Psk::sentinel);
    let prologue = [init, reply.clone()].concat();
    let (start, first) = Initiator::start(suite, &prologue, &secret, &client, &offer(&psk))?;
    socket.output.send(TEXT, &reply)?;
    socket.output.send(TEXT, &written(HANDSHAKE, &json!({"data": encode(&first)})))?;
    let answer = Message::read(&socket.clear()?, 0)?;
    if answer.kind != HANDSHAKE {
        return Err(wrong());
    }
    let second = handshake_data(&answer.payload)?;
    let (open, psk) = match start.finish(&second, &psk.key) {
        Ok(open) => (open, psk),
        // Una cassa che ha perso l'abbinamento risponde con la chiave di tutti.
        Err(_) if psk.category != Category::Sentinel => (start.finish(&second, &Psk::sentinel().key)?, Psk::sentinel()),
        Err(e) => return Err(e.into()),
    };
    let channel = Channel::new(&socket, suite, secret, client, open.send, open.hash, psk);
    let incoming = Incoming { socket, channel: channel.clone(), half: open.receive, fragments: None, select: None, awaits_activation: false };
    Ok((channel, incoming))
}

/// La parte del client con un server. `select` dà la chiave da server, nome e tipo.
pub fn as_client(
    mut socket: Socket,
    secret: Key,
    select: impl Fn(&str, &str, &str) -> Option<Psk> + Send + 'static,
) -> Result<(Arc<Channel>, Incoming), Fault> {
    let suite = Suite::ChaCha;
    let init = json!({"client_id": encode(&curve::public(&secret)), "version": VERSION, "suite": suite.name()});
    let init = written("client/init", &init);
    socket.output.send(TEXT, &init)?;
    let reply = socket.clear()?;
    let hello = Message::read(&reply, 0)?;
    if hello.kind != "server/init" || hello.payload.number("version")? != VERSION {
        return Err(wrong());
    }
    let server: Key = hello.payload.bytes("server_id")?;
    let select: Select = {
        let server = encode(&server);
        Box::new(move |id, category| select(&server, id, category))
    };
    let first = Message::read(&socket.clear()?, 0)?;
    if first.kind != HANDSHAKE {
        return Err(wrong());
    }
    let mut psk = Psk::sentinel();
    let pick = |offer: &[u8]| {
        let offer: Value = serde_json::from_slice(offer)?;
        psk = select(offer.text("psk_id")?, offer.text("psk_category")?).unwrap_or(psk);
        Ok(psk.key)
    };
    let prologue = [init, reply].concat();
    let (open, second) = respond(suite, &prologue, &secret, &server, &handshake_data(&first.payload)?, pick)?;
    socket.output.send(TEXT, &written(HANDSHAKE, &json!({"data": encode(&second)})))?;
    let channel = Channel::new(&socket, suite, secret, server, open.send, open.hash, psk);
    let select = Some(select);
    let incoming = Incoming { socket, channel: channel.clone(), half: open.receive, fragments: None, select, awaits_activation: false };
    Ok((channel, incoming))
}

/// `server/activate`: che cosa si fa da qui in poi. Senza `roles` restano quelli di prima.
pub fn activation(activities: &[&str], roles: Option<&[&str]>, pairing: Option<Value>) -> Value {
    let mut out = Map::new();
    out.insert("activities".into(), json!(activities));
    if let Some(roles) = roles {
        out.insert("active_roles".into(), json!(roles));
    }
    if let Some(pairing) = pairing {
        out.insert("pairing".into(), pairing);
    }
    out.into()
}

/// Aspetta fino a `time` che `ready` dia qualcosa, controllando ogni tanto che serva ancora.
pub fn wait_for<S, T>(
    state: &Mutex<S>,
    changed: &Condvar,
    time: Duration,
    mut check: impl FnMut(&S) -> Result<(), Fault>,
    mut ready: impl FnMut(&S) -> Option<T>,
) -> Result<Option<T>, Fault> {
    let start = Instant::now();
    let mut state = state.lock().unwrap();
    loop {
        check(&state)?;
        if let Some(out) = ready(&state) {
            return Ok(Some(out));
        }
        if start.elapsed() > time {
            return Ok(None);
        }
        state = changed.wait_timeout(state, Duration::from_millis(50)).unwrap().0;
    }
}
