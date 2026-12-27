//! Un assistente alla console del DJ, con l'app vera e la finestra finta: brani finti ma a tempo, niente rete.
//! Va lanciato con `HOME`, le cartelle XDG e `XDG_RUNTIME_DIR` in un posto di prova.

use kalulu_app::{App, Nav, Outside, Player, Prefs};
use kalulu_data::{Data, LocalAudio};
use kalulu_youtube::pages::{ArtistRef, Song};
use palco::{Stage, open};
use serde_json::{Value, json};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;

mod palco;

const RATE: u32 = 22_050;
const SECONDS: u32 = 100;

/// Cassa, basso e piatti a `bpm`, con un'introduzione vuota e un ritornello pieno.
fn beat(path: &Path, bpm: f64, note: f64) {
    let n = RATE * SECONDS;
    let mut wav = Vec::with_capacity(44 + n as usize * 2);
    wav.extend(b"RIFF");
    wav.extend((36 + n * 2).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend([1u16, 1].iter().flat_map(|v| v.to_le_bytes()));
    wav.extend([RATE, RATE * 2].iter().flat_map(|v| v.to_le_bytes()));
    wav.extend([2u16, 16].iter().flat_map(|v| v.to_le_bytes()));
    wav.extend(b"data");
    wav.extend((n * 2).to_le_bytes());
    let period = 60.0 / bpm;
    let mut noise = 1u32;
    for i in 0..n {
        let t = f64::from(i) / f64::from(RATE);
        let k = (t / period).floor();
        let since = t - k * period;
        let full = t > 16.0 * period;
        let tau = std::f64::consts::TAU;
        let kick = if full { (tau * 55.0 * since).sin() * (-since * 18.0).exp() * if k as i64 % 4 == 0 { 0.6 } else { 0.45 } } else { 0.0 };
        let half = (t / period * 2.0).fract() * period / 2.0;
        noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let hat = (f64::from(noise >> 16) / 32_768.0 - 1.0) * (-half * 90.0).exp() * 0.12;
        let chord: f64 = [1.0, 1.25, 1.5].iter().map(|r| (tau * note * r * t).sin()).sum::<f64>() * 0.05;
        wav.extend((((kick + hat + chord).clamp(-1.0, 1.0) * 32_000.0) as i16).to_le_bytes());
    }
    std::fs::write(path, wav).unwrap();
}

fn fill() {
    let folder = PathBuf::from(std::env::var_os("XDG_DATA_HOME").expect("XDG_DATA_HOME deve puntare a una cartella di prova")).join("kalulu");
    std::fs::create_dir_all(&folder).unwrap();
    let data = Data::open(&folder.join("kalulu.db")).unwrap();
    for (n, (bpm, note)) in [(120.0, 220.0), (124.0, 330.0), (100.0, 233.0), (122.0, 220.0)].into_iter().enumerate() {
        let path = folder.join(format!("ritmo{n}.wav"));
        beat(&path, bpm, note);
        let artists = vec![ArtistRef { id: None, name: "Prova".into() }];
        let song = Song { id: format!("local_r{n}"), title: format!("Ritmo {bpm}"), artists, duration: Some(SECONDS), ..Default::default() };
        let audio = LocalAudio { path, mime_type: "audio/wav".into(), bitrate: 352_000, duration_ms: u64::from(SECONDS) * 1000, loudness_db: None };
        data.set_local(&song, &audio).unwrap();
    }
}

struct Outsider<'a> {
    stage: &'a Stage,
    port: u16,
    key: String,
}

impl Outsider<'_> {
    fn ask(&self, tool: &str, arguments: Value) -> Result<Value, String> {
        let (tell, answer) = channel();
        let (url, key, text) = (format!("http://127.0.0.1:{}/api/v1/{tool}", self.port), format!("Bearer {}", self.key), arguments.to_string());
        std::thread::spawn(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
            let reply = agent.post(url).header("Authorization", key).send(text).map(|mut r| (r.status().as_u16(), r.body_mut().read_to_string().unwrap()));
            tell.send(reply).ok();
        });
        let got = RefCell::new(None);
        self.stage.wait(tool, 60, || {
            if let Ok(reply) = answer.try_recv() {
                got.replace(Some(reply));
            }
            got.borrow().is_some()
        });
        let (status, body) = got.take().unwrap().unwrap();
        println!("        {tool} {} -> {}", arguments.to_string().chars().take(160).collect::<String>(), body.chars().take(420).collect::<String>());
        let body: Value = serde_json::from_str(&body).unwrap_or_default();
        if status == 200 { Ok(body) } else { Err(body["error"].as_str().unwrap_or_default().to_owned()) }
    }

    fn dj(&self, arguments: Value) -> Value {
        self.ask("dj", arguments.clone()).unwrap_or_else(|why| panic!("dj {arguments}: {why}"))
    }

    /// Aspetta che `dj get` dica quello che si vuole.
    fn until(&self, what: &str, done: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..60 {
            let state = self.dj(json!({ "action": "get" }));
            if done(&state) {
                return state;
            }
            self.stage.rest(120);
        }
        panic!("mai arrivato: {what}");
    }
}

#[test]
#[ignore = "usa la rete e l'audio"]
fn an_assistant_plays_the_dj() {
    fill();
    let (app, stage) = open();
    let app: &App = &app;
    app.global::<Player>().invoke_set_volume(0.0);
    app.global::<Nav>().set_setup(false);
    stage.rest(300);
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let prefs = app.global::<Prefs>();
    prefs.invoke_show("s:remote".into());
    prefs.invoke_typed("remote-port".into(), port.to_string().into());
    prefs.invoke_toggled("remote-on".into(), true);
    prefs.set_open(false);
    let outside = app.global::<Outside>();
    outside.invoke_add("Prova".into());
    let ai = Outsider { stage: &stage, port, key: outside.get_key().to_string() };

    assert!(ai.dj(json!({ "action": "help" }))["help"].as_str().unwrap().contains("MOVES"));
    let rules = ai.dj(json!({ "action": "set", "set": { "mode": "dj", "preset": "club", "pick": "never" } }))["rules"].clone();
    assert_eq!((&rules["mode"], &rules["preset"]), (&json!("dj"), &json!("club")));
    assert!(ai.ask("dj", json!({ "action": "set", "set": { "preset": "tango" } })).unwrap_err().contains("beatmatch"));

    // La serata: si mettono in coda, si analizzano e si ordinano.
    let ids: Vec<String> = (0..4).map(|n| format!("local_r{n}")).collect();
    ai.ask("player", json!({ "action": "play", "ids": ids })).unwrap();
    stage.wait("suona", 20, || app.global::<Player>().get_playing());
    for _ in 0..80 {
        if ai.dj(json!({ "action": "analyze" }))["ready"] == true {
            break;
        }
        stage.rest(400);
    }
    let songs = ai.dj(json!({ "action": "songs" }));
    let bpm: Vec<f64> = songs.as_array().unwrap().iter().map(|s| s["bpm"].as_f64().unwrap()).collect();
    for (got, wanted) in bpm.iter().zip([120.0, 124.0, 100.0, 122.0]) {
        assert!((got - wanted).abs() < 0.5, "{bpm:?}");
    }
    let order = ai.dj(json!({ "action": "arrange", "curve": "rise" }));
    assert_eq!(order["order"].as_array().unwrap().len(), 3);
    assert_eq!(order["order"][0][0], "local_r2", "il più lento doveva venire per primo");

    // Un passaggio scritto a mano, in battute, e il suo voto.
    let next = ai.dj(json!({ "action": "arrange", "curve": "flow" }))["order"][0][0].clone();
    ai.dj(json!({ "action": "edit", "edits": [{ "from": "local_r0", "to": next, "bars": 4, "look": "wave", "exit": 33, "entry": 5 }] }));
    assert!(ai.ask("dj", json!({ "action": "edit", "edits": [{ "bars": 99 }] })).unwrap_err().contains("edits[0]"));
    let mut plan = Value::Null;
    for _ in 0..60 {
        plan = ai.dj(json!({ "action": "next" }));
        if plan["exit"] == 33.0 {
            break;
        }
        stage.rest(250);
    }
    assert_eq!((&plan["exit"], &plan["entry"], &plan["bars"], &plan["edited"]), (&json!(33.0), &json!(5.0), &json!(4), &json!(true)), "{plan}");
    let review = ai.dj(json!({ "action": "review" }));
    assert!(review["score"].as_u64().is_some_and(|s| s <= 100));

    // Mosse preparate, dal vivo, e il pilota automatico.
    ai.dj(json!({ "action": "live", "moves": [{ "do": "loop", "beats": 4, "times": 8 }, { "do": "turn", "knob": "filter", "to": 0.4, "beats": 1 }] }));
    ai.until("il giro", |s| s["doing"] == "loop");
    ai.dj(json!({ "action": "release" }));
    ai.until("tutto a posto", |s| s["doing"].is_null() && s["knobs"].is_null());
    ai.dj(json!({ "action": "cues", "cues": { "local_r0": [{ "when": { "at": 30 }, "do": "roll", "beats": 2, "slice": 0.5 }, { "when": { "at": 31 }, "do": "reset" }] } }));
    ai.until("le mosse in attesa", |s| s["waiting_moves"] == 2);
    ai.dj(json!({ "action": "cues", "cues": { "local_r0": [] } }));
    ai.until("nessuna mossa", |s| s["waiting_moves"].is_null());
    assert!(ai.ask("dj", json!({ "action": "cues", "cues": { "local_r0": [{ "do": "reset" }] } })).unwrap_err().contains("at"));
    assert!(ai.ask("dj", json!({ "action": "live", "moves": [{ "do": "turn", "knob": "voice", "to": 0 }] })).unwrap_err().contains("parts"));
    assert_eq!(ai.dj(json!({ "action": "autopilot", "energy": 0.8 }))["autopilot"], 0.8);

    // Un remix, dallo spartito al file.
    let clip = |song: &str, at: u32, from: u32| json!({ "song": song, "at": at, "beats": 16, "from": from });
    let score = json!({ "name": "Prova: notte", "bpm": 122, "songs": { "a": "local_r0", "b": "local_r1" }, "clips": [clip("a", 0, 16), clip("b", 16, 32), clip("a", 32, 48)] });
    assert!(ai.ask("remix", json!({ "action": "save", "score": { "name": "x", "bpm": 5 } })).unwrap_err().contains("bpm"));
    ai.ask("remix", json!({ "action": "render", "score": score })).unwrap();
    let mut state = Value::Null;
    for _ in 0..80 {
        state = ai.ask("remix", json!({ "action": "status" })).unwrap();
        if state["running"] == false {
            break;
        }
        stage.rest(250);
    }
    let seconds = state["result"]["seconds"].as_f64().unwrap_or_else(|| panic!("{state}"));
    assert!((seconds - 48.0 * 60.0 / 122.0).abs() < 1.5, "{state}");
    ai.ask("remix", json!({ "action": "play", "name": "Prova: notte" })).unwrap();
    stage.wait("il remix suona", 15, || app.global::<Player>().get_song().title == "Prova: notte" && app.global::<Player>().get_progress() > 0.0);
    assert!(ai.ask("remix", json!({ "action": "delete", "name": "Prova: notte" })).unwrap_err().contains("Allow deleting"));
    assert_eq!(ai.ask("remix", json!({ "action": "list" })).unwrap()[0]["rendered"], true);
    kalulu_app::close();
}
