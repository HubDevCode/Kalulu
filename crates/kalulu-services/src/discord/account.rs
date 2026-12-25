//! Lo stato mandato a Discord con l'account collegato, senza il programma aperto: come in Meld si parla
//! direttamente col server. Tutto avanza un passo alla volta con [`Account::step`].

use super::login::{self, API, Problem, Tokens, agent};
use super::{APPLICATION, Event, Status, similar};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use tungstenite::client::IntoClientRequest;
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::protocol::{CloseFrame, WebSocketConfig};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error, Message, WebSocket};

const SERVER: &str = "wss://gateway.discord.gg";
/// Con questo passo si resta sotto i cinque aggiornamenti ogni venti secondi.
const PAUSE: Duration = Duration::from_secs(5);
/// Senza niente da mostrare il collegamento resta ancora un po'.
const IDLE: Duration = Duration::from_secs(30);
const CONNECT: Duration = Duration::from_secs(10);
/// Ogni quanto si guarda se il server ha detto qualcosa.
const POLL: Duration = Duration::from_millis(250);
const LONG: Duration = Duration::from_secs(3600);
/// Chiusura che permette di riprendere da dove si era.
const AGAIN: u16 = 4000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct User {
    pub id: String,
    pub username: String,
    pub name: String,
    pub photo: Option<String>,
}

fn user(data: &Value) -> Option<User> {
    let text = |name: &str| data[name].as_str().filter(|t| !t.trim().is_empty()).map(String::from);
    let (id, username) = (text("id")?, text("username")?);
    Some(User {
        name: text("global_name").unwrap_or_else(|| username.clone()),
        photo: text("avatar").map(|a| format!("https://cdn.discordapp.com/avatars/{id}/{a}.png")),
        id,
        username,
    })
}

struct Line {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    /// Ogni quanto farsi sentire, l'ultima volta e l'ultima risposta.
    beat: Option<Duration>,
    beaten: Instant,
    heard: Instant,
    ready: bool,
}

/// Per riprendere un collegamento caduto senza ricominciare.
struct Session {
    id: String,
    server: String,
}

struct Picture {
    asset: Option<String>,
    tries: u32,
    again: Instant,
}

pub(super) struct Account {
    api: String,
    server: String,
    tokens: Option<Tokens>,
    line: Option<Line>,
    session: Option<Session>,
    sequence: u64,
    tries: u32,
    retry_at: Option<Instant>,
    /// Il server non ha voluto le chiavi: prima di riprovare si rinnovano, ma una volta sola.
    rejected: u32,
    /// Fermo finché non si rientra.
    stopped: bool,
    idle: Option<Instant>,
    shown: Option<Value>,
    sent: Option<Instant>,
    pictures: HashMap<String, Picture>,
}

impl Default for Account {
    fn default() -> Self {
        Self::at(API, SERVER)
    }
}

impl Account {
    fn at(api: &str, server: &str) -> Self {
        Self {
            api: api.into(),
            server: server.into(),
            tokens: None,
            line: None,
            session: None,
            sequence: 0,
            tries: 0,
            retry_at: None,
            rejected: 0,
            stopped: false,
            idle: None,
            shown: None,
            sent: None,
            pictures: HashMap::new(),
        }
    }

    pub fn signed_in(&self) -> bool {
        self.tokens.is_some()
    }

    pub fn status(&self) -> Status {
        if self.line.as_ref().is_some_and(|l| l.ready) { Status::Connected } else { Status::Waiting }
    }

    pub fn sign_in(&mut self, tokens: Option<Tokens>) {
        self.close();
        (self.tokens, self.session, self.sequence) = (tokens.filter(|t| !t.access.is_empty()), None, 0);
        self.start_over();
    }

    /// Riprova subito e manda di nuovo ciò che si mostra.
    pub fn start_over(&mut self) {
        (self.tries, self.retry_at, self.rejected, self.stopped, self.shown) = (0, None, 0, false, None);
    }

    /// Toglie lo stato e saluta: così sparisce subito dal profilo.
    pub fn close(&mut self) {
        if let Some(mut line) = self.line.take() {
            if line.ready {
                say(&mut line.socket, &presence(None)).ok();
            }
            goodbye(&mut line.socket, CloseCode::Normal);
        }
        (self.shown, self.session, self.sequence) = (None, None, 0);
    }

    /// Fa quello che c'è da fare e dice fra quanto richiamarlo. `watched` tiene acceso il collegamento
    /// anche senza niente da mostrare.
    pub fn step(&mut self, next: Option<&Value>, watched: bool, tell: &Sender<Event>) -> Duration {
        if next.is_some() || watched {
            self.idle = None;
        } else {
            let since = *self.idle.get_or_insert_with(Instant::now);
            if self.line.is_none() || since.elapsed() >= IDLE {
                self.close();
                return LONG;
            }
        }
        if self.stopped || self.tokens.is_none() {
            return LONG;
        }
        if self.line.is_none() {
            let left = self.retry_at.map_or(Duration::ZERO, |at| at.saturating_duration_since(Instant::now()));
            if left > Duration::ZERO {
                return left;
            }
            if let Err(problem) = self.open(tell) {
                return self.failed(problem, tell);
            }
        }
        match self.listen(tell) {
            Ok(()) => {}
            Err(code) => return self.dropped(code, tell),
        }
        if self.line.as_ref().is_some_and(|l| l.ready) && self.sent.is_none_or(|s| s.elapsed() >= PAUSE) {
            let next = next.map(|activity| self.dress(activity));
            if !similar(self.shown.as_ref(), next.as_ref()) {
                self.sent = Some(Instant::now());
                let line = self.line.as_mut().expect("appena guardata");
                if say(&mut line.socket, &presence(next.as_ref())).is_err() {
                    return self.dropped(AGAIN, tell);
                }
                self.shown = next;
            }
        }
        POLL
    }

    fn wait(&mut self, limited: bool) -> Duration {
        self.tries = (self.tries + 1).min(7);
        let pause = Duration::from_secs(if limited { 60 } else { 1 << (self.tries - 1) });
        self.retry_at = Some(Instant::now() + pause);
        pause
    }

    fn failed(&mut self, problem: Problem, tell: &Sender<Event>) -> Duration {
        tell.send(Event::Failed(problem)).ok();
        if problem == Problem::Network {
            return self.wait(false);
        }
        self.stopped = true;
        LONG
    }

    /// Il collegamento è caduto: si decide come Meld che cosa fare.
    fn dropped(&mut self, code: u16, tell: &Sender<Event>) -> Duration {
        self.line = None;
        self.shown = None;
        if code != AGAIN {
            (self.session, self.sequence) = (None, 0);
        }
        match code {
            4004 if self.rejected > 0 => self.failed(Problem::Expired, tell),
            4004 => {
                self.rejected = 1;
                Duration::ZERO
            }
            4010..=4014 => self.failed(Problem::Refused, tell),
            _ => self.wait(code == 4008),
        }
    }

    fn open(&mut self, tell: &Sender<Event>) -> Result<(), Problem> {
        let now = self.tokens.clone().unwrap_or_default();
        if self.rejected == 1 || now.stale() {
            if now.refresh.is_empty() {
                return Err(Problem::Expired);
            }
            let mut new = login::renew(&self.api, &now.refresh)?;
            if new.refresh.is_empty() {
                new.refresh = now.refresh;
            }
            if self.rejected == 1 {
                self.rejected = 2;
            }
            // Le vecchie da adesso non valgono più: vanno salvate subito.
            tell.send(Event::Tokens(new.clone())).ok();
            self.tokens = Some(new);
        }
        let server = self.session.as_ref().map_or(&self.server, |s| &s.server);
        let socket = connect(&format!("{}/?v=10&encoding=json", server.trim_end_matches('/')));
        let socket = socket.map_err(|_| {
            // Forse è il server della ripresa a non esserci più.
            self.session = None;
            Problem::Network
        })?;
        let now = Instant::now();
        self.line = Some(Line { socket, beat: None, beaten: now, heard: now, ready: false });
        Ok(())
    }

    /// Legge ciò che è arrivato e si fa sentire. L'errore è il codice della chiusura.
    fn listen(&mut self, tell: &Sender<Event>) -> Result<(), u16> {
        let Some(line) = &mut self.line else { return Ok(()) };
        at_once(&line.socket, true);
        let heard = self.drain(tell);
        if let Some(line) = &self.line {
            at_once(&line.socket, false);
        }
        heard
    }

    fn drain(&mut self, tell: &Sender<Event>) -> Result<(), u16> {
        let Some(line) = &mut self.line else { return Ok(()) };
        loop {
            let text = match line.socket.read() {
                Ok(Message::Text(text)) => text,
                Ok(Message::Close(frame)) => {
                    // Il saluto di risposta è già pronto, va solo mandato.
                    line.socket.flush().ok();
                    return Err(frame.map_or(1000, |f| f.code.into()));
                }
                Ok(_) => continue,
                Err(Error::Io(e)) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => break,
                Err(_) => return Err(AGAIN),
            };
            let Ok(frame) = serde_json::from_str::<Value>(&text) else { continue };
            if let Some(n) = frame["s"].as_u64() {
                self.sequence = n;
            }
            let data = &frame["d"];
            match frame["op"].as_u64() {
                Some(10) => {
                    line.beat = Some(Duration::from_millis(data["heartbeat_interval"].as_u64().unwrap_or(41_250)));
                    (line.beaten, line.heard) = (Instant::now(), Instant::now());
                    let token = format!("Bearer {}", self.tokens.as_ref().map_or("", |t| &t.access));
                    let hello = match &self.session {
                        Some(s) => json!({ "op": 6, "d": { "token": token, "session_id": s.id, "seq": self.sequence } }),
                        None => json!({ "op": 2, "d": {
                            "token": token,
                            "intents": 0,
                            "compress": false,
                            "properties": { "os": std::env::consts::OS, "browser": "Kalulu", "device": "Kalulu" },
                        } }),
                    };
                    say(&mut line.socket, &hello).map_err(|_| AGAIN)?;
                }
                Some(11) => line.heard = Instant::now(),
                Some(1) => say(&mut line.socket, &beat(self.sequence)).map_err(|_| AGAIN)?,
                Some(7) => {
                    goodbye(&mut line.socket, CloseCode::from(AGAIN));
                    return Err(AGAIN);
                }
                Some(9) => {
                    if data != true {
                        (self.session, self.sequence) = (None, 0);
                    }
                    goodbye(&mut line.socket, CloseCode::from(AGAIN));
                    return Err(AGAIN);
                }
                Some(0) if frame["t"] == "READY" || frame["t"] == "RESUMED" => {
                    if frame["t"] == "READY" {
                        self.session = data["session_id"].as_str().map(|id| Session {
                            id: id.into(),
                            server: data["resume_gateway_url"].as_str().unwrap_or(&self.server).into(),
                        });
                        // Quello che si mostrava prima di un arresto brusco se ne va.
                        say(&mut line.socket, &presence(None)).map_err(|_| AGAIN)?;
                        let token = self.tokens.as_ref().map_or("", |t| &t.access);
                        if let Some(who) = user(&data["user"]).or_else(|| ask_user(&self.api, token)) {
                            tell.send(Event::User(who)).ok();
                        }
                    }
                    line.ready = true;
                    (self.tries, self.retry_at, self.rejected, self.shown) = (0, None, 0, None);
                }
                _ => {}
            }
        }
        if let Some(every) = line.beat {
            if line.beaten.saturating_duration_since(line.heard) > every + Duration::from_secs(15) {
                return Err(AGAIN);
            }
            if line.beaten.elapsed() >= every.mul_f32(0.9) {
                line.beaten = Instant::now();
                say(&mut line.socket, &beat(self.sequence)).map_err(|_| AGAIN)?;
            }
        } else if line.heard.elapsed() > CONNECT {
            return Err(AGAIN);
        }
        Ok(())
    }

    /// Lo stato come lo vuole il server: immagini tra quelle di Discord e pulsanti divisi in due elenchi.
    fn dress(&mut self, activity: &Value) -> Value {
        let mut out = activity.clone();
        let pictures: Vec<String> = ["large_image", "small_image"].iter().filter_map(|n| activity["assets"][*n].as_str().map(String::from)).collect();
        self.find_pictures(&pictures);
        for name in ["large_image", "small_image"] {
            let Some(url) = activity["assets"][name].as_str() else { continue };
            match self.pictures.get(url).and_then(|p| p.asset.as_ref()).filter(|a| a.len() <= 313) {
                Some(asset) => out["assets"][name] = json!(asset),
                None => drop(out["assets"].as_object_mut().and_then(|a| a.remove(name))),
            }
        }
        if out["assets"].as_object().is_some_and(|a| !a.contains_key("large_image") && !a.contains_key("small_image")) {
            out.as_object_mut().and_then(|o| o.remove("assets"));
        }
        if let Some(object) = out.as_object_mut() {
            object.remove("instance");
        }
        out["application_id"] = json!(APPLICATION);
        if let Some(buttons) = activity["buttons"].as_array() {
            let each = |name: &str| buttons.iter().map(|b| b[name].clone()).collect::<Vec<_>>();
            out["buttons"] = json!(each("label"));
            out["metadata"] = json!({ "button_urls": each("url") });
        }
        out
    }

    /// Discord accetta solo immagini che conosce: gli si danno gli indirizzi e lui risponde coi suoi nomi.
    fn find_pictures(&mut self, urls: &[String]) {
        let missing: Vec<&String> = urls
            .iter()
            .filter(|u| self.pictures.get(*u).is_none_or(|p| p.asset.is_none() && p.again <= Instant::now()))
            .collect();
        if missing.is_empty() {
            return;
        }
        let token = self.tokens.as_ref().map_or("", |t| &t.access);
        let answer = agent()
            .post(format!("{}/v9/applications/{APPLICATION}/external-assets", self.api))
            .header("Authorization", &format!("Bearer {token}"))
            .send_json(json!({ "urls": missing }));
        let (mut found, mut status) = (Vec::new(), 0);
        if let Ok(mut answer) = answer {
            status = answer.status().as_u16();
            found = answer.body_mut().read_json::<Vec<Value>>().unwrap_or_default();
        }
        if self.pictures.len() > 128 {
            self.pictures.retain(|url, _| urls.contains(url));
        }
        let missing: Vec<String> = missing.into_iter().cloned().collect();
        for (i, url) in missing.into_iter().enumerate() {
            let one = found.iter().find(|f| f["url"] == url.as_str()).or_else(|| found.get(i).filter(|f| f["url"].is_null()));
            let asset = one.and_then(|f| f["external_asset_path"].as_str()).filter(|p| !p.is_empty()).map(|p| format!("mp:{p}"));
            let tries = self.pictures.get(&url).map_or(0, |p| p.tries) + 1;
            // Un no resta un no per mezz'ora; il resto si riprova sempre più di rado.
            let pause = if (400..500).contains(&status) && status != 429 { 1800 } else { (30 << (tries - 1).min(6)).min(1800) };
            self.pictures.insert(url, Picture { asset, tries, again: Instant::now() + Duration::from_secs(pause) });
        }
    }
}

fn ask_user(api: &str, token: &str) -> Option<User> {
    let mut answer = agent().get(format!("{api}/v10/users/@me")).header("Authorization", &format!("Bearer {token}")).call().ok()?;
    user(&answer.body_mut().read_json().ok()?)
}

fn beat(sequence: u64) -> Value {
    json!({ "op": 1, "d": Some(sequence).filter(|s| *s > 0) })
}

fn presence(activity: Option<&Value>) -> Value {
    let activities: Vec<&Value> = activity.into_iter().collect();
    json!({ "op": 3, "d": { "since": 0, "activities": activities, "status": "online", "afk": false } })
}

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

/// Su Windows, dopo una lettura scaduta, un collegamento può perdere pezzi: lì si legge senza aspettare.
fn at_once(socket: &Socket, on: bool) {
    #[cfg(windows)]
    match socket.get_ref() {
        MaybeTlsStream::Plain(stream) => stream.set_nonblocking(on).unwrap_or_default(),
        MaybeTlsStream::Rustls(stream) => stream.sock.set_nonblocking(on).unwrap_or_default(),
        _ => {}
    }
    #[cfg(unix)]
    let _ = (socket, on);
}

fn say(socket: &mut Socket, frame: &Value) -> Result<(), Error> {
    socket.send(Message::text(frame.to_string()))
}

fn goodbye(socket: &mut Socket, code: CloseCode) {
    socket.close(Some(CloseFrame { code, reason: "".into() })).ok();
    socket.flush().ok();
}

fn connect(url: &str) -> Result<Socket, Error> {
    // Nel programma ci sono due librerie di cifratura: se nessuno ha già scelto, si sceglie qui.
    rustls::crypto::aws_lc_rs::default_provider().install_default().ok();
    let mut request = url.into_client_request()?;
    request.headers_mut().insert("User-Agent", tungstenite::http::HeaderValue::from_static(login::AGENT));
    let bad = || Error::Io(io::ErrorKind::InvalidInput.into());
    let host = request.uri().host().ok_or_else(bad)?.to_string();
    let port = request.uri().port_u16().unwrap_or(443);
    let mut last = bad();
    for address in (host.as_str(), port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&address, CONNECT) {
            Ok(stream) => {
                stream.set_read_timeout(Some(CONNECT))?;
                stream.set_write_timeout(Some(PAUSE))?;
                let config = WebSocketConfig::default().max_message_size(Some(4 << 20));
                let socket = match tungstenite::client_tls_with_config(request, stream, Some(config), None) {
                    Ok((socket, _)) => socket,
                    Err(tungstenite::HandshakeError::Failure(e)) => return Err(e),
                    Err(_) => return Err(Error::Io(io::ErrorKind::TimedOut.into())),
                };
                let stream = match socket.get_ref() {
                    MaybeTlsStream::Plain(stream) => stream,
                    MaybeTlsStream::Rustls(stream) => &stream.sock,
                    _ => return Err(bad()),
                };
                stream.set_read_timeout(Some(Duration::from_millis(1)))?;
                return Ok(socket);
            }
            Err(e) => last = Error::Io(e),
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc::{Receiver, channel};

    /// Un server web che risponde sempre alla stessa domanda allo stesso modo.
    fn web(answers: &'static [(&'static str, u16, &'static str)]) -> (String, Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let (sender, asked) = channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                stream.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
                let (mut all, mut some) = (Vec::new(), [0; 4096]);
                while let Ok(n @ 1..) = stream.read(&mut some) {
                    all.extend(&some[..n]);
                }
                let text = String::from_utf8_lossy(&all).into_owned();
                let (_, code, body) = answers.iter().find(|(path, ..)| text.contains(path)).unwrap();
                write!(stream, "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                sender.send(text).ok();
            }
        });
        (address, asked)
    }

    type Ws = WebSocket<TcpStream>;

    fn hear(socket: &mut Ws) -> Value {
        loop {
            match socket.read().unwrap() {
                Message::Text(text) => return serde_json::from_str(&text).unwrap(),
                Message::Close(_) => return Value::Null,
                _ => {}
            }
        }
    }

    fn tell(socket: &mut Ws, frame: &Value) {
        socket.send(Message::text(frame.to_string())).unwrap();
    }

    fn tokens(expires: u64) -> Tokens {
        Tokens { access: "chiave".into(), refresh: "rinnovo".into(), expires }
    }

    #[test]
    fn it_shows_the_song_and_picks_up_after_a_drop() {
        let (api, asked) = web(&[("external-assets", 200, r#"[{"url":"https://a/c.jpg","external_asset_path":"external/c"}]"#)]);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = format!("ws://{}", listener.local_addr().unwrap());
        let again = server.clone();
        let fake = std::thread::spawn(move || {
            let mut one = tungstenite::accept(listener.accept().unwrap().0).unwrap();
            tell(&mut one, &json!({ "op": 10, "d": { "heartbeat_interval": 40000 } }));
            let hello = hear(&mut one);
            assert_eq!((&hello["op"], &hello["d"]["token"]), (&json!(2), &json!("Bearer chiave")));
            let user = json!({ "id": "7", "username": "alba", "global_name": "Alba", "avatar": "x" });
            tell(&mut one, &json!({ "op": 0, "t": "READY", "s": 1, "d": { "session_id": "s", "resume_gateway_url": again, "user": user } }));
            assert_eq!(hear(&mut one)["d"]["activities"], json!([]));
            let shown = hear(&mut one);
            // Il server chiede di ricollegarsi: si riprende, senza ricominciare.
            tell(&mut one, &json!({ "op": 7, "d": null }));
            let mut two = tungstenite::accept(listener.accept().unwrap().0).unwrap();
            tell(&mut two, &json!({ "op": 10, "d": { "heartbeat_interval": 40000 } }));
            let resumed = hear(&mut two);
            tell(&mut two, &json!({ "op": 0, "t": "RESUMED", "s": 2, "d": {} }));
            let once_more = hear(&mut two);
            let cleared = hear(&mut two);
            (shown, resumed, once_more, cleared)
        });
        let mut account = Account::at(&api, &server);
        account.sign_in(Some(tokens(0)));
        let (sender, events) = channel();
        let activity = json!({
            "type": 2, "name": "Kalulu", "details": "Brano", "instance": false,
            "assets": { "large_image": "https://a/c.jpg", "large_text": "Disco", "small_image": "https://a/no.jpg" },
            "buttons": [{ "label": "Ascolta", "url": "https://a/b" }],
        });
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            account.step(Some(&activity), false, &sender);
            std::thread::sleep(Duration::from_millis(10));
        }
        account.close();
        let (shown, resumed, once_more, cleared) = fake.join().unwrap();
        let shown = &shown["d"]["activities"][0];
        assert_eq!(shown["assets"], json!({ "large_image": "mp:external/c", "large_text": "Disco" }));
        assert_eq!((&shown["buttons"], &shown["metadata"]["button_urls"]), (&json!(["Ascolta"]), &json!(["https://a/b"])));
        assert!(shown["application_id"] == APPLICATION && shown.get("instance").is_none());
        assert_eq!((&resumed["op"], &resumed["d"]["session_id"], &resumed["d"]["seq"]), (&json!(6), &json!("s"), &json!(1)));
        assert_eq!(once_more["d"]["activities"][0], *shown);
        assert_eq!(cleared["d"]["activities"], json!([]));
        assert!(matches!(events.recv().unwrap(), Event::User(u) if u.name == "Alba" && u.photo.as_deref().unwrap().ends_with("/7/x.png")));
        assert!(asked.recv().unwrap().to_lowercase().contains("authorization: bearer chiave"));
        assert!(asked.try_recv().is_err(), "le immagini si chiedono una volta sola");
    }

    #[test]
    fn old_keys_are_renewed_and_dead_ones_ask_to_enter_again() {
        let (api, asked) = web(&[("refresh_token=rinnovo", 200, r#"{"access_token":"nuova","refresh_token":"altro","expires_in":604800}"#), ("refresh_token=altro", 400, r#"{"error":"invalid_grant"}"#)]);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = format!("ws://{}", listener.local_addr().unwrap());
        let fake = std::thread::spawn(move || {
            let mut one = tungstenite::accept(listener.accept().unwrap().0).unwrap();
            tell(&mut one, &json!({ "op": 10, "d": { "heartbeat_interval": 40000 } }));
            let hello = hear(&mut one);
            one.close(Some(CloseFrame { code: CloseCode::from(4004), reason: "".into() })).unwrap();
            hear(&mut one);
            hello["d"]["token"].clone()
        });
        let mut account = Account::at(&api, &server);
        account.sign_in(Some(tokens(login::seconds() + 60)));
        let (sender, events) = channel();
        let start = Instant::now();
        while !account.stopped && start.elapsed() < Duration::from_secs(10) {
            account.step(None, true, &sender);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(fake.join().unwrap(), "Bearer nuova");
        assert!(matches!(events.recv().unwrap(), Event::Tokens(t) if t.access == "nuova" && t.refresh == "altro" && !t.stale()));
        assert!(matches!(events.recv().unwrap(), Event::Failed(Problem::Expired)));
        assert!(asked.recv().unwrap().contains(&format!("client_id={APPLICATION}")));
        // Fermo finché non si rientra.
        assert_eq!(account.step(None, true, &sender), LONG);
    }

    #[test]
    fn with_nothing_to_show_there_is_no_line() {
        let mut account = Account::at("http://127.0.0.1:1", "ws://127.0.0.1:1");
        let (sender, events) = channel();
        account.sign_in(Some(tokens(0)));
        assert_eq!(account.step(None, false, &sender), LONG);
        assert!(events.try_recv().is_err());
        // Con qualcosa da mostrare e niente rete si riprova sempre più tardi.
        assert_eq!(account.step(Some(&json!({})), false, &sender), Duration::from_secs(1));
        assert!(matches!(events.try_recv(), Ok(Event::Failed(Problem::Network))));
        account.retry_at = None;
        assert_eq!(account.step(Some(&json!({})), false, &sender), Duration::from_secs(2));
    }
}
