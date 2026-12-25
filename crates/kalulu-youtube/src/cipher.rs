//! Firme e parametro `n`: si fa girare il player web di YouTube in QuickJS, senza pagina.
//!
//! Le due funzioni si trovano dal punto in cui il player prepara l'indirizzo dell'audio
//! (`new g.X(url,!0);a.set("alr","yes");c&&(c=F(1,2,…`). Se un giorno quel punto cambia
//! si usano i riferimenti pubblicati da Metrolist (registro Faraday), come fa Meld.

use kalulu_lang::{mark, tr};
use regex::Regex;
use rquickjs::{CatchResultExt, Context, Function, Object, Runtime, context::EvalOptions};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

const REGISTRY: &str =
    "https://raw.githubusercontent.com/MetrolistGroup/faraday/master/registry/player_configs.json";
const MAX_PLAYER: u64 = 8 << 20;
/// Dopo questo tempo senza lavoro si libera la memoria del player.
const IDLE: Duration = Duration::from_secs(60);
const LIMIT: Duration = Duration::from_secs(20);

static PLAYER_HASH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/s/player/([a-f0-9]{8})/").unwrap());

#[derive(Debug, Clone, thiserror::Error)]
#[error("decifrazione: {0}")]
pub struct Error(String);

fn fail(e: impl std::fmt::Display) -> Error {
    Error(e.to_string())
}

/// Dove stanno le due funzioni dentro il player.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Landmarks {
    /// Classe degli indirizzi: leggere `n` da lei lo dà già trasformato.
    url_class: String,
    signature: String,
    args: (u32, u32),
}

impl Landmarks {
    fn find(code: &str) -> Option<Self> {
        static SITE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"new g\.([\w$]+)\([\w$]+,!0\);[\w$]+\.set\("alr","yes"\);[^=]{0,40}=([\w$]+)\((\d+),(\d+),"#).unwrap()
        });
        let c = SITE.captures(code)?;
        Some(Self {
            url_class: c[1].into(),
            signature: c[2].into(),
            args: (c[3].parse().ok()?, c[4].parse().ok()?),
        })
    }

    /// Una voce del registro: `{"sig":"Us(24,7494,INPUT)","nClass":"Dz","sts":20809,"aliases":[…]}`.
    fn from_registry(json: &str, hash: &str) -> Option<Self> {
        static SIG: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^([\w$]{1,8})\((\d+),(\d+),INPUT\)$").unwrap());
        static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\w$]{1,8}$").unwrap());
        let root: serde_json::Value = serde_json::from_str(json).ok()?;
        if root["schemaVersion"] != 1 {
            return None;
        }
        let entry = root["players"].as_object()?.iter().find(|(key, entry)| {
            *key == hash
                || entry["aliases"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|alias| alias == hash))
        })?;
        let c = SIG.captures(entry.1["sig"].as_str()?)?;
        let url_class = entry.1["nClass"].as_str().filter(|n| NAME.is_match(n))?;
        Some(Self {
            url_class: url_class.into(),
            signature: c[1].into(),
            args: (c[2].parse().ok()?, c[3].parse().ok()?),
        })
    }
}

/// Un player caricato in QuickJS.
struct Program {
    context: Context,
    _runtime: Runtime,
    timestamp: Option<u32>,
}

/// Quel poco di browser che il player cerca appena parte.
const BROWSER: &str = r#"
var window = globalThis, self = globalThis, _yt_player;
var location = {hostname:"www.youtube.com",host:"www.youtube.com",protocol:"https:",origin:"https://www.youtube.com",
  href:"https://www.youtube.com/watch?v=x",pathname:"/watch",search:"",hash:""};
var navigator = {userAgent:""}, document = {};
function XMLHttpRequest() {}
function setTimeout() {} function clearTimeout() {} function setInterval() {} function clearInterval() {}
"#;

impl Program {
    fn load(code: &str, marks: &Landmarks) -> Result<Self, Error> {
        let runtime = Runtime::new().map_err(fail)?;
        runtime.set_max_stack_size(4 << 20);
        runtime.set_memory_limit(512 << 20);
        let started = std::time::Instant::now();
        runtime.set_interrupt_handler(Some(Box::new(move || started.elapsed() > LIMIT)));
        let context = Context::full(&runtime).map_err(fail)?;
        let end = code
            .rfind("})(_yt_player)")
            .ok_or_else(|| fail(mark("player of unknown shape")))?;
        let Landmarks {
            url_class,
            signature,
            args: (a, b),
        } = marks;
        let source = format!(
            r#"{BROWSER}{}
            ;globalThis.kaluluSig=function(s){{return {signature}({a},{b},s)}};
            globalThis.kaluluN=function(n){{return new g.{url_class}("https://r1.googlevideo.com/videoplayback?n="+n,!0).get("n")}};
            {}"#,
            &code[..end],
            &code[end..]
        );
        let program = Self {
            context,
            _runtime: runtime,
            timestamp: timestamp(code),
        };
        program.context.with(|ctx| {
            // Il player può fermarsi a metà dell'avvio perché manca il browser: conta solo che le funzioni ci siano.
            // In modalità strict `this` sarebbe indefinito, e il player lo usa come finestra.
            let mut options = EvalOptions::default();
            options.strict = false;
            let started = ctx
                .eval_with_options::<(), _>(source, options)
                .catch(&ctx)
                .map_err(|e| e.to_string());
            let global: Object = ctx.globals();
            let ready = ["kaluluSig", "kaluluN"]
                .iter()
                .all(|name| global.get::<_, Function>(*name).is_ok());
            if ready {
                Ok(())
            } else {
                Err(fail(
                    started
                        .err()
                        .unwrap_or_default()
                        .chars()
                        .take(200)
                        .collect::<String>(),
                ))
            }
        })?;
        program._runtime.set_interrupt_handler(None);
        program.check()?;
        Ok(program)
    }

    fn call(&self, name: &str, input: &str) -> Result<String, Error> {
        self.context.with(|ctx| {
            let function: Function = ctx.globals().get(name).map_err(fail)?;
            let output: String = function.call((input,)).catch(&ctx).map_err(fail)?;
            let bad = output.is_empty() || output.len() > 65_536;
            if bad
                || (name == "kaluluN"
                    && (output == input || output.starts_with("enhanced_except_")))
            {
                return Err(fail(mark("the player didn't transform the value")));
            }
            Ok(output)
        })
    }

    /// Scarta un player da cui sono state prese le funzioni sbagliate.
    fn check(&self) -> Result<(), Error> {
        let input: String = ('A'..='Z').chain('a'..='z').chain('0'..='9').collect();
        let output = self.call("kaluluSig", &input)?;
        if output == input || !output.chars().all(|c| input.contains(c)) || output.len() < 40 {
            return Err(fail(mark("signature function not recognized")));
        }
        self.call("kaluluN", "0nHhbPlKDpiSFJhBnM").map(drop)
    }
}

struct Job {
    player: String,
    signatures: Vec<String>,
    ns: Vec<String>,
    reply: mpsc::Sender<Result<Solved, Error>>,
}

#[derive(Debug, Clone, Default)]
pub struct Solved {
    pub signatures: Vec<Option<String>>,
    pub ns: Vec<Option<String>>,
    pub timestamp: Option<u32>,
}

/// La versione del player che YouTube vuole insieme alla richiesta.
fn timestamp(code: &str) -> Option<u32> {
    static STAMP: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?:signatureTimestamp|sts)[=:](\d{5})").unwrap());
    STAMP.captures(code)?[1].parse().ok()
}

/// QuickJS non passa tra thread: vive nel suo e riceve i lavori da qui.
pub struct Cipher {
    agent: ureq::Agent,
    cache: Option<PathBuf>,
    worker: Mutex<Option<mpsc::Sender<Job>>>,
    timestamps: Mutex<HashMap<String, u32>>,
}

impl Cipher {
    pub fn new(agent: ureq::Agent, cache: Option<PathBuf>) -> Self {
        Self {
            agent,
            cache,
            worker: Mutex::new(None),
            timestamps: Mutex::default(),
        }
    }

    pub fn timestamp(&self, player: &str) -> Result<u32, Error> {
        if let Some(known) = self.timestamps.lock().unwrap().get(player) {
            return Ok(*known);
        }
        let found = self
            .solve(player, vec![], vec![])?
            .timestamp
            .ok_or_else(|| fail(mark("player version not found")))?;
        self.timestamps.lock().unwrap().insert(player.into(), found);
        Ok(found)
    }

    /// Prepara il player in anticipo, senza aspettare.
    pub fn warm(&self, player: &str) {
        let (reply, _) = mpsc::channel();
        self.send(Job {
            player: player.into(),
            signatures: vec![],
            ns: vec![],
            reply,
        });
    }

    pub fn solve(
        &self,
        player: &str,
        signatures: Vec<String>,
        ns: Vec<String>,
    ) -> Result<Solved, Error> {
        let (reply, result) = mpsc::channel();
        self.send(Job {
            player: player.into(),
            signatures,
            ns,
            reply,
        });
        result
            .recv_timeout(Duration::from_secs(45))
            .map_err(|_| fail(mark("the player isn't responding")))?
    }

    fn send(&self, mut job: Job) {
        let mut worker = self.worker.lock().unwrap();
        if let Some(sender) = &*worker {
            match sender.send(job) {
                Ok(()) => return,
                Err(mpsc::SendError(back)) => job = back,
            }
        }
        let (sender, jobs) = mpsc::channel();
        let scripts = Scripts {
            agent: self.agent.clone(),
            cache: self.cache.clone(),
        };
        // QuickJS usa molta pila sul codice del player.
        let thread = std::thread::Builder::new()
            .name("kalulu-player-js".into())
            .stack_size(16 << 20);
        if thread.spawn(move || work(&scripts, &jobs)).is_ok() {
            sender.send(job).ok();
            *worker = Some(sender);
        }
    }
}

fn work(scripts: &Scripts, jobs: &mpsc::Receiver<Job>) {
    let mut programs: HashMap<String, Result<Program, Error>> = HashMap::new();
    loop {
        let job = match jobs.recv_timeout(IDLE) {
            Ok(job) => job,
            Err(RecvTimeoutError::Timeout) => {
                programs.clear();
                match jobs.recv() {
                    Ok(job) => job,
                    Err(_) => return,
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if !programs.contains_key(&job.player) {
            programs.clear();
            programs.insert(job.player.clone(), scripts.program(&job.player));
        }
        let outcome = match &programs[&job.player] {
            Ok(program) => {
                let run = |name: &str, inputs: &[String]| {
                    inputs.iter().map(|i| program.call(name, i).ok()).collect()
                };
                Ok(Solved {
                    signatures: run("kaluluSig", &job.signatures),
                    ns: run("kaluluN", &job.ns),
                    timestamp: program.timestamp,
                })
            }
            Err(e) => Err(e.clone()),
        };
        if outcome.is_err() {
            programs.clear();
        }
        job.reply.send(outcome).ok();
    }
}

struct Scripts {
    agent: ureq::Agent,
    cache: Option<PathBuf>,
}

impl Scripts {
    fn program(&self, player: &str) -> Result<Program, Error> {
        let hash = player_hash(player).ok_or_else(|| fail(mark("invalid player address")))?;
        // La versione "ias" è quella di riferimento: le altre cambiano da una pagina all'altra.
        let url =
            format!("https://www.youtube.com/s/player/{hash}/player_ias.vflset/en_GB/base.js");
        let code = self.script(hash, &url)?;
        let found = Landmarks::find(&code).ok_or_else(|| fail(mark("player functions not found")));
        found
            .and_then(|marks| Program::load(&code, &marks))
            .or_else(|why| {
                let registry = self.download(REGISTRY, 4 << 20)?;
                let marks = Landmarks::from_registry(&registry, hash).ok_or(why)?;
                Program::load(&code, &marks)
            })
    }

    fn script(&self, hash: &str, url: &str) -> Result<String, Error> {
        let file = self
            .cache
            .as_ref()
            .map(|dir| dir.join(format!("player-{hash}.js")));
        if let Some(code) = file
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .filter(|c| c.len() > 100_000)
        {
            return Ok(code);
        }
        let code = self.download(url, MAX_PLAYER)?;
        if let (Some(dir), Some(file)) = (&self.cache, file) {
            // La cache è solo un aiuto: se il disco non va si continua senza.
            std::fs::create_dir_all(dir).ok();
            for old in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if old.file_name().to_string_lossy().starts_with("player-") {
                    std::fs::remove_file(old.path()).ok();
                }
            }
            let part = file.with_extension("part");
            if std::fs::write(&part, &code).is_ok() {
                std::fs::rename(part, file).ok();
            }
        }
        Ok(code)
    }

    fn download(&self, url: &str, limit: u64) -> Result<String, Error> {
        let mut last = fail(tr("player download"));
        for attempt in 0..3 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(250 << attempt));
            }
            let reply = self
                .agent
                .get(url)
                .header("Referer", "https://www.youtube.com/")
                .call();
            match reply.and_then(|mut r| r.body_mut().with_config().limit(limit).read_to_string()) {
                Ok(text) => return Ok(text),
                Err(e) => last = fail(e),
            }
        }
        Err(last)
    }
}

pub fn player_hash(player: &str) -> Option<&str> {
    Some(PLAYER_HASH.captures(player)?.get(1)?.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un player finto con la stessa forma di quello vero.
    const PLAYER: &str = r#"var _yt_player={};(function(g){var window=this;
        var F=function(a,b,c){return (a^b)===3?c.split("").reverse().slice(3).join(""):c};
        g.U=class{constructor(a){this.a=a}get(k){return "x"+this.a.split(k+"=")[1]}set(){}};
        g.make=function(a,b,c){a=new g.U(a,!0);a.set("alr","yes");c&&(c=F(1,2,decodeURIComponent(c)),a.set(b,c));return a};
        window.manca.davvero();})(_yt_player);"#;

    #[test]
    fn trova_ed_esegue_le_funzioni() {
        let marks = Landmarks::find(PLAYER).unwrap();
        assert_eq!(
            marks,
            Landmarks {
                url_class: "U".into(),
                signature: "F".into(),
                args: (1, 2)
            }
        );
        let code = PLAYER.replace("window.manca.davvero();", "");
        let program = Program::load(&code, &marks).unwrap();
        assert_eq!(program.call("kaluluSig", "abcdef").unwrap(), "cba");
        assert_eq!(program.call("kaluluN", "abc").unwrap(), "xabc");
    }

    #[test]
    fn rifiuta_le_funzioni_sbagliate() {
        let marks = Landmarks {
            url_class: "U".into(),
            signature: "F".into(),
            args: (5, 5),
        };
        assert!(Program::load(&PLAYER.replace("window.manca.davvero();", ""), &marks).is_err());
    }

    #[test]
    fn registro_con_alias() {
        let json = r#"{"schemaVersion":1,"players":{"b5cfe977":{"sig":"Us(24,7494,INPUT)","nClass":"D$","sts":20809,"aliases":["62d99657"]}}}"#;
        let expected = Landmarks {
            url_class: "D$".into(),
            signature: "Us".into(),
            args: (24, 7494),
        };
        assert_eq!(Landmarks::from_registry(json, "62d99657"), Some(expected));
        assert_eq!(Landmarks::from_registry(json, "00000000"), None);
        assert_eq!(
            Landmarks::from_registry(&json.replace("Us(24", "alert('x');Us(24"), "b5cfe977"),
            None
        );
    }

    /// Con un player vero già scaricato: `KALULU_PLAYER_JS=base.js cargo test -- --ignored player_vero`.
    #[test]
    #[ignore = "vuole un player scaricato"]
    fn player_vero() {
        let code = std::fs::read_to_string(std::env::var("KALULU_PLAYER_JS").unwrap()).unwrap();
        let start = std::time::Instant::now();
        let program = Program::load(&code, &Landmarks::find(&code).unwrap()).unwrap();
        println!("caricato in {:?}", start.elapsed());
        println!(
            "n = {}",
            program.call("kaluluN", "0nHhbPlKDpiSFJhBnM").unwrap()
        );
    }
}
