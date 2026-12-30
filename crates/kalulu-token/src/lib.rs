//! Token per gli ascolti che YouTube concede solo ai browser. Li crea la pagina nascosta di
//! `page.rs`, in un processo a parte, che parte quando serve e si chiude dopo un po' che non serve più.

use kalulu_lang::{tr, trf};
mod challenge;
#[cfg(any(windows, all(test, target_os = "linux")))]
mod chromium;
#[cfg(target_os = "linux")]
mod login;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod messages;
#[cfg(target_os = "linux")]
mod page;
#[cfg(any(target_os = "android", target_os = "ios"))]
mod phone;
mod sites;
#[cfg(windows)]
mod webview;

#[cfg(any(target_os = "android", target_os = "ios"))]
pub use phone::Browser;
#[cfg(any(target_os = "android", target_os = "ios"))]
use phone::{Page, agent};

#[cfg(target_os = "linux")]
use page::NO_WEBKIT;
#[cfg(windows)]
use webview::NO_WEBKIT;
use kalulu_youtube::catalog::TokenKind;
use kalulu_youtube::{TokenProvider, Tokens};
use serde_json::{Value, json};
use std::collections::HashMap;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
const AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36";
#[cfg(target_os = "linux")]
const AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";
const REQUEST_KEY: &str = "O43z0dpjhgX20SCx4KAo";
/// Chiave pubblica scritta nelle pagine di YouTube, uguale per tutti.
const API_KEY: &str = "AIzaSyDyT5W0Jh49F30Pqqtyfdf7pDLFKLJoAnw";
const ANSWER_LIMIT: Duration = Duration::from_secs(10);
const SCRIPT_LIMIT: Duration = Duration::from_secs(17);
/// Un token pronto si riusa per questo tempo.
const KEEP: Duration = Duration::from_secs(600);
const IDLE: Duration = Duration::from_secs(120);
static HURRY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Con `true` la pagina si chiude quasi subito: riaprirla costa poco, tenerla aperta parecchia memoria.
pub fn hurry(on: bool) {
    HURRY.store(on, std::sync::atomic::Ordering::Relaxed);
}

fn idle() -> Duration {
    if HURRY.load(std::sync::atomic::Ordering::Relaxed) { IDLE / 6 } else { IDLE }
}

/// Ciò che ci vuole per aprire una pagina, col nome da cercare per installarlo.
#[cfg(windows)]
pub const NEEDED: &str = kalulu_lang::mark("Microsoft's WebView2 Runtime");
#[cfg(not(windows))]
pub const NEEDED: &str = "WebKitGTK 4.1";

type Made<T> = Result<T, String>;

/// Il browser che la pagina dice di essere: dev'essere quello vero, altrimenti YouTube nega gli ascolti.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn agent() -> String {
    AGENT.into()
}

/// Il processo con la pagina.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
struct Page {
    child: Child,
    input: ChildStdin,
    answers: Receiver<Value>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl Drop for Page {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl Page {
    fn open(program: &PathBuf) -> Made<Self> {
        let command = Command::new(program)
            .args([HIDDEN, AGENT])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut child = command.map_err(|e| format!("pagina nascosta: {e}"))?;
        let (input, output) = (
            child.stdin.take().expect("chiesto sopra"),
            child.stdout.take().expect("chiesto sopra"),
        );
        let (sender, answers) = channel();
        std::thread::spawn(move || {
            let lines = BufReader::new(output).lines().map_while(Result::ok);
            lines
                .filter_map(|l| serde_json::from_str(&l).ok())
                .all(|v| sender.send(v).is_ok())
        });
        Ok(Self {
            child,
            input,
            answers,
        })
    }

    fn evaluate(&mut self, script: &str) -> Made<String> {
        writeln!(self.input, "{}", json!(script)).map_err(|_| tr("the hidden page closed"))?;
        let answer = self
            .answers
            .recv_timeout(ANSWER_LIMIT)
            .map_err(|_| tr("the hidden page isn't responding"))?;
        answer["value"]
            .as_str()
            .map(String::from)
            .ok_or_else(|| tr("error in the hidden page").into())
    }

    /// Si è chiusa perché su questo computer non si può.
    fn impossible(&mut self) -> bool {
        self.child.try_wait().ok().flatten().and_then(|s| s.code()) == Some(NO_WEBKIT)
    }
}

impl Page {
    /// Fa partire un lavoro JavaScript e ne aspetta il risultato. `job` è una promessa.
    fn run(&mut self, job: &str) -> Made<String> {
        let start = format!(
            "globalThis.__kalulu = {{ state: 'running' }};
             Promise.resolve().then(function() {{ return {job}; }}).then(function(value) {{
                 globalThis.__kalulu = {{ state: 'ready', value: String(value) }};
             }}).catch(function(error) {{
                 globalThis.__kalulu = {{ state: 'error', value: String(error) }};
             }}); 'started';"
        );
        self.evaluate(&start)?;
        let limit = Instant::now() + SCRIPT_LIMIT;
        while Instant::now() < limit {
            let result: Value =
                serde_json::from_str(&self.evaluate("JSON.stringify(globalThis.__kalulu)")?)
                    .unwrap_or_default();
            let value = result["value"].as_str().unwrap_or_default().to_string();
            match result["state"].as_str() {
                Some("ready") => return Ok(value),
                Some("error") => return Err(value.chars().take(200).collect()),
                _ => std::thread::sleep(Duration::from_millis(25)),
            }
        }
        Err(tr("the challenge is taking too long").into())
    }
}

/// Quello che arriva da una pagina aperta con [`Browser`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// Tre byte per punto, senza spazi tra le righe.
    Frame { width: u32, height: u32, pixels: Vec<u8> },
    /// L'indirizzo dove si è adesso.
    Place(String),
    /// Il sito rimanda a Kalulu con la sua risposta (`kalulu-auth://…`).
    Returned(String),
    /// Ciò che si è copiato nella pagina.
    Copied(String),
    /// Si è entrati: la riga dei cookie del sito. Dopo la pagina si chiude.
    Cookie(String),
    Closed,
    /// L'ha chiusa chi la guardava.
    Left,
    /// Su questo computer non si può: manca [`NEEDED`].
    Unavailable,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
const HIDDEN: &str = "--pagina-nascosta";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const ENTER: &str = "--accedi";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// Il programma sa fare da pagina: si può rilanciare lui stesso, senza cercarne un altro.
static SERVES: AtomicBool = AtomicBool::new(false);

#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// Da chiamare per prima cosa in `main`: se questo processo è stato lanciato per una pagina, fa solo quella.
/// GTK e WebKit, o WebView2, restano così fuori dal processo della musica: se cadono, quella va avanti.
pub fn serve_if_asked() {
    let mut words = std::env::args().skip(1);
    match (words.next().as_deref(), words.next()) {
        #[cfg(windows)]
        (Some(HIDDEN), Some(agent)) => webview::hidden(&agent),
        #[cfg(windows)]
        (Some(ENTER), Some(site)) => webview::visit(&site),
        #[cfg(target_os = "linux")]
        (Some(HIDDEN), Some(agent)) => page::open(&agent),
        #[cfg(target_os = "linux")]
        (Some(ENTER), Some(site)) => login::open(&site),
        _ => SERVES.store(true, Relaxed),
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// Se si può aprire il sito dentro Kalulu.
pub fn can_login() -> bool {
    beside_app().exists()
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn beside_app() -> PathBuf {
    #[cfg(windows)]
    if SERVES.load(Relaxed) {
        return std::env::current_exe().unwrap_or_default();
    }
    #[cfg(target_os = "linux")]
    if SERVES.load(Relaxed) {
        // Vale anche se intanto il file è stato sostituito da una versione nuova.
        let own = PathBuf::from("/proc/self/exe");
        return if own.exists() { own } else { std::env::current_exe().unwrap_or_default() };
    }
    std::env::current_exe().unwrap_or_default().with_file_name(format!("kalulu-token{}", std::env::consts::EXE_SUFFIX))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// Un sito vero in un processo a parte, senza finestra: chi lo apre ne mostra le immagini e gli manda
/// clic e tasti. Buttandolo via si chiude.
pub struct Browser {
    child: Arc<Mutex<Child>>,
    input: Mutex<ChildStdin>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl Browser {
    /// Apre `google`, `spotify` o un indirizzo https. `seen` viene chiamata da un altro thread.
    pub fn open(site: &str, seen: impl Fn(Seen) + Send + 'static) -> Option<Self> {
        Self::open_with(beside_app(), site, seen)
    }

    pub fn open_with(program: PathBuf, site: &str, seen: impl Fn(Seen) + Send + 'static) -> Option<Self> {
        let mut child = Command::new(program).args([ENTER, site]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let (input, output) = (child.stdin.take()?, child.stdout.take()?);
        let child = Arc::new(Mutex::new(child));
        let mine = child.clone();
        std::thread::spawn(move || {
            let mut output = BufReader::new(output);
            let mut entered = false;
            while let Some(what) = next_seen(&mut output) {
                entered |= matches!(what, Seen::Cookie(_));
                seen(what);
            }
            let code = mine.lock().unwrap().wait().ok().and_then(|s| s.code());
            if !entered {
                seen(if code == Some(NO_WEBKIT) { Seen::Unavailable } else { Seen::Closed });
            }
        });
        Some(Self { child, input: Mutex::new(input) })
    }

    fn order(&self, order: Value) {
        // Se non risponde più lo dice già la fine delle immagini.
        writeln!(self.input.lock().unwrap(), "{order}").ok();
    }

    /// Punti veri dello schermo, e quanti ce n'è per ogni punto della pagina.
    pub fn resize(&self, width: f32, height: f32, zoom: f32) {
        self.order(json!({ "size": [width, height, zoom] }));
    }

    pub fn focus(&self) {
        self.order(json!({ "focus": [] }));
    }

    pub fn moved(&self, x: f32, y: f32, held: bool) {
        self.order(json!({ "move": [x, y, i32::from(held)] }));
    }

    pub fn pressed(&self, x: f32, y: f32) {
        self.order(json!({ "down": [x, y] }));
    }

    pub fn released(&self, x: f32, y: f32) {
        self.order(json!({ "up": [x, y] }));
    }

    /// Scatti di rotella, positivi verso il basso e verso destra.
    pub fn wheel(&self, x: f32, y: f32, right: f32, down: f32) {
        self.order(json!({ "wheel": [x, y, right, down] }));
    }

    /// Un tasto col suo codice di X11; `state`: 1 Maiusc, 4 Ctrl, 8 Alt.
    pub fn key(&self, value: u32, state: u32, down: bool) {
        self.order(json!({ "key": [value, state, i32::from(down)] }));
    }

    pub fn paste(&self, text: &str) {
        self.order(json!({ "paste": text }));
    }

    pub fn back(&self) {
        self.order(json!({ "back": [] }));
    }

    pub fn reload(&self) {
        self.order(json!({ "reload": [] }));
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl Drop for Browser {
    fn drop(&mut self) {
        // Se è già finito, chi legge le immagini lo sta raccogliendo.
        if let Ok(mut child) = self.child.try_lock() {
            child.kill().ok();
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn next_seen(from: &mut impl Read) -> Option<Seen> {
    let mut head = [0; 5];
    from.read_exact(&mut head).ok()?;
    let length = u32::from_le_bytes(head[1..].try_into().ok()?) as usize;
    let mut body = vec![0; length];
    from.read_exact(&mut body).ok()?;
    let text = |body: &[u8]| String::from_utf8_lossy(body).into_owned();
    Some(match head[0] {
        messages::FRAME => {
            let number = |at: usize| Some(u32::from_le_bytes(body.get(at..at + 4)?.try_into().ok()?));
            let (width, height) = (number(0)?, number(4)?);
            let pixels = body.split_off(8);
            if pixels.len() != width as usize * height as usize * 3 {
                return None;
            }
            Seen::Frame { width, height, pixels }
        }
        messages::PLACE_AT => Seen::Place(text(&body)),
        messages::RETURNED => Seen::Returned(text(&body)),
        messages::COPIED => Seen::Copied(text(&body)),
        messages::COOKIE => Seen::Cookie(text(&body)),
        _ => return None,
    })
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod browser_tests {
    use super::*;

    #[test]
    fn messages_come_back_whole() {
        let mut sent = vec![messages::PLACE_AT, 3, 0, 0, 0, b'a', b'b', b'c', messages::FRAME, 14, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 1, 2, 3, 4, 5, 6];
        let mut read = sent.as_slice();
        assert_eq!(next_seen(&mut read), Some(Seen::Place("abc".into())));
        assert_eq!(next_seen(&mut read), Some(Seen::Frame { width: 2, height: 1, pixels: vec![1, 2, 3, 4, 5, 6] }));
        assert_eq!(next_seen(&mut read), None);
        // Un'immagine più corta di quanto dice non passa.
        sent[13] = 9;
        assert_eq!(next_seen(&mut &sent[8..]), None);
    }
}

/// Sul telefono la pagina c'è sempre.
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn can_login() -> bool {
    true
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn beside_app() -> PathBuf {
    PathBuf::new()
}

/// Una pagina che ha superato la sfida di YouTube.
struct Minter {
    page: Page,
    visitor: String,
    expires: Instant,
    /// Token del visitatore, uguale per tutti i video.
    player: String,
}

#[derive(Default)]
struct State {
    minter: Option<Minter>,
    ready: HashMap<String, (Tokens, Instant)>,
    ready_for: String,
    /// Dopo un errore si aspetta sempre di più prima di riprovare.
    rest_until: Option<Instant>,
    failures: u32,
    used: Option<Instant>,
}

pub struct PageTokens {
    program: PathBuf,
    agent: ureq::Agent,
    state: Arc<Mutex<State>>,
    broken: AtomicBool,
}

impl PageTokens {
    /// Il programma sta accanto a quello principale.
    pub fn beside_app() -> Arc<Self> {
        Self::new(beside_app())
    }

    pub fn new(program: PathBuf) -> Arc<Self> {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .max_redirects(0)
            .build()
            .into();
        Arc::new(Self {
            program,
            agent,
            state: Arc::default(),
            broken: AtomicBool::new(false),
        })
    }

    fn get(&self, url: &str, visitor: Option<&str>, limit: u64) -> Made<String> {
        let mut request = self.agent.get(url).header("User-Agent", agent());
        if let Some(visitor) = visitor {
            request = request
                .header("Accept", "text/html")
                .header("X-Goog-Visitor-Id", visitor)
                .header("Cookie", "SOCS=CAI");
        }
        let mut response = request.call().map_err(|e| e.to_string())?;
        response
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_string()
            .map_err(|e| e.to_string())
    }

    fn open(&self, video_id: &str, visitor: &str) -> Made<Minter> {
        let page = self.get(
            &format!("https://www.youtube.com/watch?v={video_id}&app=desktop"),
            Some(visitor),
            4 << 20,
        )?;
        let (challenge, event) =
            challenge::read_page(&page).ok_or(tr("the video page has no challenge"))?;
        let interpreter = self.get(&challenge::interpreter_url(&challenge)?, None, 8 << 20)?;
        let challenge = challenge::prepare(&challenge, &interpreter)?;
        let mut page = Page::open(&self.program)?;
        let snapshot = page.run(&format!(
            "(function() {{
                 globalThis.yt = {{ config_: {{ EVENT_ID: {} }} }};
                 return runBotGuard({challenge}).then(function(result) {{
                     globalThis.__signal = result.webPoSignalOutput;
                     return result.botguardResponse;
                 }});
             }})()",
            json!(event)
        ));
        if snapshot.is_err() && page.impossible() {
            self.broken.store(true, Relaxed);
            return Err(trf!("{NEEDED} is missing", NEEDED = tr(NEEDED)));
        }
        let answer = self
            .agent
            .post("https://www.youtube.com/api/jnn/v1/GenerateIT")
            .header("Content-Type", "application/json+protobuf")
            .header("Accept", "application/json")
            .header("User-Agent", agent())
            .header("x-goog-api-key", API_KEY)
            .header("x-user-agent", "grpc-web-javascript/0.1")
            .send(json!([REQUEST_KEY, snapshot?]).to_string())
            .map_err(|e| e.to_string())?
            .body_mut()
            .with_config()
            .limit(1 << 20)
            .read_to_string()
            .map_err(|e| e.to_string())?;
        let (integrity, seconds) = challenge::integrity(&answer)?;
        page.run(&format!(
            "createPoTokenMinter(globalThis.__signal, {integrity})"
        ))?;
        let expires =
            Instant::now() + Duration::from_secs(seconds.saturating_sub(600).clamp(60, 86_400));
        let player = make(&mut page, visitor)?;
        Ok(Minter {
            page,
            visitor: visitor.into(),
            expires,
            player,
        })
    }

    fn mint_with(&self, state: &mut State, video_id: &str, visitor: &str) -> Made<Tokens> {
        let good = |m: &Minter| m.visitor == visitor && Instant::now() < m.expires;
        if !state.minter.as_ref().is_some_and(good) {
            state.minter = None;
            state.minter = Some(self.open(video_id, visitor)?);
        }
        let minter = state.minter.as_mut().ok_or(tr("no page"))?;
        Ok(Tokens {
            player: minter.player.clone(),
            media: make(&mut minter.page, video_id)?,
        })
    }

    /// Chiude la pagina quando non serve da un po': WebKit tiene parecchia memoria.
    fn close_later(&self) {
        let state = self.state.clone();
        std::thread::spawn(move || {
            let idle = idle();
            std::thread::sleep(idle);
            let mut state = state.lock().unwrap();
            if state.used.is_some_and(|used| used.elapsed() >= idle) {
                state.minter = None;
            }
        });
    }
}

fn make(page: &mut Page, identifier: &str) -> Made<String> {
    let bytes = challenge::js_bytes(identifier.as_bytes());
    challenge::token(&page.run(&format!(
        "obtainPoToken({bytes}).then(function(t) {{ return Array.from(t).join(','); }})"
    ))?)
}

impl TokenProvider for PageTokens {
    fn kinds(&self) -> Vec<TokenKind> {
        if self.broken.load(Relaxed) || (cfg!(not(any(target_os = "android", target_os = "ios"))) && !self.program.is_file()) {
            Vec::new()
        } else {
            vec![TokenKind::Page]
        }
    }

    fn mint(&self, video_id: &str, visitor: &str) -> Made<Tokens> {
        let mut state = self.state.lock().unwrap();
        if state.ready_for != visitor {
            state.ready.clear();
            state.ready_for = visitor.into();
        }
        state.ready.retain(|_, (_, made)| made.elapsed() < KEEP);
        if let Some((tokens, _)) = state.ready.get(video_id) {
            return Ok(tokens.clone());
        }
        if state.rest_until.is_some_and(|until| Instant::now() < until) {
            return Err(tr("trying again shortly").into());
        }
        match self.mint_with(&mut state, video_id, visitor) {
            Ok(tokens) => {
                state.failures = 0;
                state.rest_until = None;
                state.used = Some(Instant::now());
                state
                    .ready
                    .insert(video_id.into(), (tokens.clone(), Instant::now()));
                self.close_later();
                Ok(tokens)
            }
            Err(error) => {
                state.minter = None;
                state.rest_until =
                    Some(Instant::now() + Duration::from_secs(30 << state.failures.min(2)));
                state.failures += 1;
                Err(error)
            }
        }
    }

    fn invalidate(&self) {
        let mut state = self.state.lock().unwrap();
        state.ready.clear();
        state.minter = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn senza_programma() {
        let tokens = PageTokens::new("/non/esiste".into());
        assert!(tokens.kinds().is_empty());
    }

    /// `cargo build -p kalulu-token && cargo test -p kalulu-token dal_vivo -- --ignored --nocapture`
    #[test]
    #[ignore = "usa la rete e WebKit, senza finestre"]
    fn dal_vivo() {
        use kalulu_youtube::{Locale, YouTube};
        let youtube = YouTube::new(Locale::system(), None);
        youtube.warm();
        let visitor = (0..100).find_map(|_| {
            std::thread::sleep(Duration::from_millis(100));
            youtube.visitor()
        });
        let visitor = visitor.expect("nessun visitatore");
        let program = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .with_file_name(format!("kalulu-token{}", std::env::consts::EXE_SUFFIX));
        let tokens = PageTokens::new(program);
        assert_eq!(tokens.kinds(), [TokenKind::Page]);
        for id in ["fJ9rUzIMcZQ", "dQw4w9WgXcQ", "fJ9rUzIMcZQ"] {
            let start = Instant::now();
            let made = tokens.mint(id, &visitor).unwrap();
            println!(
                "{id}: {} e {} caratteri in {:?}",
                made.player.len(),
                made.media.len(),
                start.elapsed()
            );
        }
    }
}
