//! Token per gli ascolti che YouTube concede solo ai browser. Li crea la pagina nascosta di
//! `page.rs`, in un processo a parte, che parte quando serve e si chiude dopo un po' che non serve più.

mod challenge;
mod login;
mod page;

use kalulu_youtube::catalog::TokenKind;
use kalulu_youtube::{TokenProvider, Tokens};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";
const REQUEST_KEY: &str = "O43z0dpjhgX20SCx4KAo";
/// Chiave pubblica scritta nelle pagine di YouTube, uguale per tutti.
const API_KEY: &str = "AIzaSyDyT5W0Jh49F30Pqqtyfdf7pDLFKLJoAnw";
const ANSWER_LIMIT: Duration = Duration::from_secs(10);
const SCRIPT_LIMIT: Duration = Duration::from_secs(17);
/// Un token pronto si riusa per questo tempo.
const KEEP: Duration = Duration::from_secs(600);
const IDLE: Duration = Duration::from_secs(120);

type Made<T> = Result<T, String>;

/// Il processo con la pagina.
struct Page {
    child: Child,
    input: ChildStdin,
    answers: Receiver<Value>,
}

impl Drop for Page {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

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
        writeln!(self.input, "{}", json!(script)).map_err(|_| "la pagina nascosta si è chiusa")?;
        let answer = self
            .answers
            .recv_timeout(ANSWER_LIMIT)
            .map_err(|_| "la pagina nascosta non risponde")?;
        answer["value"]
            .as_str()
            .map(String::from)
            .ok_or_else(|| "errore nella pagina nascosta".into())
    }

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
        Err("la sfida ci mette troppo".into())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Login {
    /// La riga dei cookie del sito.
    Cookie(String),
    /// La finestra è stata chiusa.
    Closed,
    /// Su questo computer la finestra non si può aprire.
    Unavailable,
}

const HIDDEN: &str = "--pagina-nascosta";
const ENTER: &str = "--accedi";
/// Il programma sa fare da pagina: si può rilanciare lui stesso, senza cercarne un altro.
static SERVES: AtomicBool = AtomicBool::new(false);

/// Da chiamare per prima cosa in `main`: se questo processo è stato lanciato per una pagina, fa solo quella.
/// GTK e WebKit restano così fuori dal processo della musica: se cadono, quella va avanti.
pub fn serve_if_asked() {
    let mut words = std::env::args().skip(1);
    match (words.next().as_deref(), words.next()) {
        (Some(HIDDEN), Some(agent)) => page::open(&agent),
        (Some(ENTER), Some(site)) => login::open(&site),
        _ => SERVES.store(true, Relaxed),
    }
}

/// Se si può aprire la finestra di accesso.
pub fn can_login() -> bool {
    beside_app().exists()
}

fn beside_app() -> PathBuf {
    if SERVES.load(Relaxed) {
        // Vale anche se intanto il file è stato sostituito da una versione nuova.
        let own = PathBuf::from("/proc/self/exe");
        return if own.exists() { own } else { std::env::current_exe().unwrap_or_default() };
    }
    std::env::current_exe().unwrap_or_default().with_file_name("kalulu-token")
}

/// Apre il sito vero (`google` o `spotify`) e aspetta che si entri. Può durare minuti.
pub fn login(site: &str) -> Login {
    let command = Command::new(beside_app()).args([ENTER, site]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = command else { return Login::Unavailable };
    // Tenerlo aperto dice alla finestra che Kalulu c'è ancora.
    let input = child.stdin.take();
    let mut line = String::new();
    if let Some(output) = child.stdout.take() {
        BufReader::new(output).read_line(&mut line).ok();
    }
    let code = child.wait().ok().and_then(|s| s.code());
    drop(input);
    match serde_json::from_str::<Value>(&line).ok().and_then(|v| v["cookie"].as_str().map(String::from)) {
        Some(cookie) => Login::Cookie(cookie),
        None if code == Some(0) => Login::Closed,
        None => Login::Unavailable,
    }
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
        let mut request = self.agent.get(url).header("User-Agent", AGENT);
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
            challenge::read_page(&page).ok_or("la pagina del video non ha la sfida")?;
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
        if snapshot.is_err()
            && page.child.try_wait().ok().flatten().and_then(|s| s.code()) == Some(3)
        {
            self.broken.store(true, Relaxed);
            return Err("manca WebKitGTK 4.1".into());
        }
        let answer = self
            .agent
            .post("https://www.youtube.com/api/jnn/v1/GenerateIT")
            .header("Content-Type", "application/json+protobuf")
            .header("Accept", "application/json")
            .header("User-Agent", AGENT)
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
        let minter = state.minter.as_mut().ok_or("nessuna pagina")?;
        Ok(Tokens {
            player: minter.player.clone(),
            media: make(&mut minter.page, video_id)?,
        })
    }

    /// Chiude la pagina quando non serve da un po': WebKit tiene parecchia memoria.
    fn close_later(&self) {
        let state = self.state.clone();
        std::thread::spawn(move || {
            std::thread::sleep(IDLE);
            let mut state = state.lock().unwrap();
            if state.used.is_some_and(|used| used.elapsed() >= IDLE) {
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
        if self.broken.load(Relaxed) || !self.program.is_file() {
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
            return Err("si riprova tra poco".into());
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
            .with_file_name("kalulu-token");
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
