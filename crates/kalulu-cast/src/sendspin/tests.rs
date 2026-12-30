//! Due strade: con apparecchi finti fatti con le stesse parti di qui, sempre; e con la libreria di riferimento,
//! a mano: `SENDSPIN_PYTHON=…/bin/python cargo test -p kalulu-cast riferimento -- --ignored`.

use super::keys::Psk;
use super::wire::{self, Fields, Socket};
use super::*;
use crate::tests::{Scene, scene};
use crate::{Connection, Device, Protocol};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;

type Heard = Arc<Mutex<Vec<Value>>>;

fn said(heard: &Heard, key: &str) -> Vec<Value> {
    heard.lock().unwrap().iter().filter(|v| v.has(key)).map(|v| v[key].clone()).collect()
}

impl Scene {
    fn join(&self, protocol: Protocol, port: u16) {
        let path = Some(DEFAULT_PATH.into());
        self.caster.connect(&Device { id: "s".into(), name: "Prova".into(), protocol, host: [127, 0, 0, 1].into(), port, description: path });
    }

    fn is_on(&self) -> bool {
        self.caster.state().connection == Connection::On
    }
}

// ---- Una cassa finta ----

/// Come si comporta la cassa finta.
#[derive(Clone, Copy, PartialEq)]
enum Manner {
    /// Suona per chiunque.
    Open,
    /// Vuole un codice.
    Closed,
    /// Al primo suono va con un altro server.
    Leaves,
}

/// Racconta quello che riceve: il tipo dei messaggi, e per il suono l'ora e quanti byte.
fn speaker(manner: Manner) -> (u16, Heard) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (port, heard) = (listener.local_addr().unwrap().port(), Heard::default());
    let all = heard.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            // Quando Kalulu saluta, la lettura fallisce e si aspetta il prossimo.
            serve(stream.unwrap(), manner, &all).ok();
            all.lock().unwrap().push(json!({"gone": true}));
        }
    });
    (port, heard)
}

fn serve(stream: std::net::TcpStream, manner: Manner, heard: &Heard) -> Result<(), Fault> {
    let socket = Socket::answer(stream)?;
    let (channel, mut incoming) = wire::as_client(socket, crate::random::<32>(), |_, id, _| Some(Psk::sentinel()).filter(|p| p.id() == id))?;
    let format = json!({"codec": "pcm", "channels": 2, "sample_rate": 48000, "bit_depth": 16});
    channel.say("client/hello", json!({
        "name": "Cassa finta",
        "supported_roles": ["player@v1", "metadata@v1", "controller@v1"],
        "player@v1_support": {"supported_formats": [format], "buffer_capacity": 1_000_000},
        "supported_pair_methods": if manner == Manner::Closed { json!({"dynamic_pairing_code": {"formats": ["digits"]}}) } else { json!({}) },
        "unpaired_access": {"enabled": manner != Manner::Closed},
    }))?;
    loop {
        let message = incoming.next()?;
        heard.lock().unwrap().push(json!({message.kind.as_str(): message.payload}));
        match message.kind.as_str() {
            "server/activate" => channel.say("client/state", json!({
                "available": true,
                "player": {"volume": 40, "muted": false, "supported_commands": ["volume", "mute"],
                    "output_delay_ms": 0, "required_lead_time_ms": 200, "min_buffer_ms": 200},
            }))?,
            "stream/start" if manner == Manner::Leaves => {
                channel.say("client/goodbye", json!({"reason": "another_server"}))?;
            }
            _ => {}
        }
    }
}

#[test]
fn una_cassa_finta_segue_la_coda() {
    let (port, heard) = speaker(Manner::Open);
    let s = scene("uno due");
    s.join(Protocol::Sendspin, port);
    s.wait("collegata", |s| s.is_on() && s.is_playing());
    assert!((s.player.state().volume - 0.4).abs() < 0.01);
    s.player.seek(58_500);
    s.wait("il brano dopo da solo", |s| s.song() == "due" && s.is_playing());
    let told = |title: &str| said(&heard, "server/state").iter().any(|v| v["metadata"]["title"] == title);
    s.wait("dice i titoli", |_| told("Titolo di uno") && told("Titolo di due"));
    s.caster.disconnect();
    s.wait("saluta", |s| s.is_playing() && !said(&heard, "gone").is_empty());
    assert_eq!(s.caster.state().problem, None);
}

#[test]
fn i_mix_arrivano_anche_alla_cassa() {
    let (port, heard) = speaker(Manner::Open);
    let s = scene("uno due");
    let transition = kalulu_player::Settings::default().transition;
    let transition = kalulu_dj::Settings { mode: kalulu_dj::Mode::Crossfade, crossfade: 3.0, ..transition };
    s.player.set_settings(kalulu_player::Settings { autoplay: false, transition, ..Default::default() });
    s.join(Protocol::Sendspin, port);
    s.wait("collegata", |s| s.is_on() && s.is_playing() && s.player.can_mix());
    s.player.seek(54_000);
    s.wait("passaggio pronto", |s| s.player.next_transition().is_some_and(|t| (t.length - 3.0).abs() < 0.01));
    s.wait("si mescolano", |s| s.player.position().mix.is_some());
    s.wait("il brano dopo", |s| s.song() == "due" && s.player.position().mix.is_none());
    // Tutto in un flusso solo: a buttare quello mandato è stato soltanto il salto.
    assert!(said(&heard, "stream/clear").len() <= 1 && said(&heard, "stream/end").is_empty());
}

#[test]
fn in_pausa_la_cassa_non_perde_musica() {
    let (port, heard) = speaker(Manner::Open);
    let s = scene("uno");
    s.join(Protocol::Sendspin, port);
    s.wait("suona", |s| s.is_on() && s.is_playing() && s.player.position().ms > 1500);
    s.player.pause();
    s.wait("si ferma", |_| !said(&heard, "stream/end").is_empty());
    let at = s.player.position().ms;
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(s.player.position().ms, at);
    s.player.resume();
    s.wait("riprende", |s| s.player.position().ms > at);
    // Da dov'era, non da dove era arrivata la musica già mandata.
    assert!(s.player.position().ms < at + 300, "{} dopo {at}", s.player.position().ms);
}

#[test]
fn la_cassa_che_va_con_un_altro() {
    let (port, _) = speaker(Manner::Leaves);
    let s = scene("uno");
    s.join(Protocol::Sendspin, port);
    s.wait("se ne va", |s| s.caster.state().problem == Some(crate::Problem::TakenOver));
    assert_eq!(s.caster.state().connection, Connection::Off);
}

#[test]
fn lasciar_stare_mentre_si_abbina_non_e_un_guaio() {
    let (port, heard) = speaker(Manner::Closed);
    let s = scene("uno");
    s.join(Protocol::Sendspin, port);
    // Non mostra codici: resta quello lungo, e si aspetta chi ascolta.
    s.wait("chiede", |s| s.caster.state().prompt == Some(Prompt::Token { rejected: false }));
    s.caster.disconnect();
    s.wait("finito", |s| s.caster.state().connection == Connection::Off && !said(&heard, "gone").is_empty());
    let state = s.caster.state();
    assert_eq!((state.problem, &state.prompt), (None, &None));
    s.wait("suona qui", Scene::is_playing);
}

#[test]
fn chi_non_parla_sendspin_non_blocca() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || listener.incoming().for_each(|s| s.unwrap().write_all(b"HTTP/1.1 404 No\r\n\r\n").unwrap()));
    let s = scene("uno");
    for protocol in [Protocol::Sendspin, Protocol::SendspinServer] {
        s.caster.clear_problem();
        s.join(protocol, port);
        s.wait("non va", |s| s.caster.state().problem == Some(crate::Problem::ConnectionFailed));
    }
}

// ---- La libreria di riferimento ----

struct Partner {
    process: Child,
    input: ChildStdin,
    heard: Heard,
    port: u16,
}

impl Partner {
    fn start(role: &str, how: &str) -> Self {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let python = std::env::var("SENDSPIN_PYTHON").expect("serve SENDSPIN_PYTHON");
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/src/prove/sendspin.py");
        let mut process = Command::new(python)
            .args([script, role, how, &port.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let heard = Heard::default();
        let (lines, all) = (BufReader::new(process.stdout.take().unwrap()).lines(), heard.clone());
        std::thread::spawn(move || {
            for line in lines.map_while(Result::ok) {
                if !line.contains("\"data\"") && !line.contains("\"heard\"") {
                    eprintln!("  {line}");
                }
                all.lock().unwrap().extend(serde_json::from_str::<Value>(&line));
            }
        });
        Self { input: process.stdin.take().unwrap(), process, heard, port }
    }

    fn has(&self, key: &str) -> bool {
        !said(&self.heard, key).is_empty()
    }

    fn write(&mut self, text: &str) {
        writeln!(self.input, "{text}").unwrap();
    }
}

impl Drop for Partner {
    fn drop(&mut self) {
        self.process.kill().ok();
        self.process.wait().ok();
    }
}

fn plays_there(s: &Scene, there: &mut Partner) {
    s.wait("suona là", |s| s.is_playing() && said(&there.heard, "data").len() > 100);
    let chunks = said(&there.heard, "data");
    // I pezzi arrivano in anticipo, uno dietro l'altro.
    let (at, ahead) = (said(&there.heard, "at"), said(&there.heard, "ahead"));
    assert!(at.windows(2).all(|w| (w[1].as_i64().unwrap() - w[0].as_i64().unwrap() - 20_000).abs() <= 1), "{at:?}");
    assert!(ahead.iter().all(|a| a.as_i64().unwrap() > 100_000), "{ahead:?}");
    // E sono davvero il brano.
    let mut file = decoded(&said(&there.heard, "header")[0]);
    chunks.iter().for_each(|c| file.extend(decoded(c)));
    let mut decoder = kalulu_player::decoder::Decoder::stereo(Box::new(io::Cursor::new(file)), 48_000).unwrap();
    let mut frames = vec![];
    while decoder.next(&mut frames).unwrap() {}
    assert_eq!(frames.len(), chunks.len() * 960);
    assert!(frames.iter().any(|f| f[0] > 0.1) && frames.iter().any(|f| f[1] < -0.1));
    assert!(said(&there.heard, "title").contains(&json!("Titolo di uno")));

    s.player.set_volume(0.25);
    s.wait("volume", |_| said(&there.heard, "volume").contains(&json!(25)));
    s.player.pause();
    s.wait("pausa", |_| there.has("end"));
    there.write("play");
    s.wait("riprende dalla cassa", |s| s.is_playing());
    there.write("pause");
    s.wait("si ferma dalla cassa", |s| !s.player.state().playing);
    s.player.resume();
    s.player.next();
    s.wait("il brano dopo", |s| s.song() == "due" && s.is_playing() && said(&there.heard, "title").contains(&json!("Titolo di due")));
    s.caster.disconnect();
    s.wait("saluta", |s| s.caster.state().connection == Connection::Off && there.has("gone"));
    s.wait("riprende qui", |s| s.is_playing());
}

fn decoded(text: &Value) -> Vec<u8> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.decode(text.as_str().unwrap()).unwrap()
}

#[test]
#[ignore = "serve la libreria di riferimento"]
fn riferimento_cassa_aperta() {
    let mut there = Partner::start("speaker", "open");
    let s = scene("uno due");
    s.wait("pronta", |_| there.has("ready"));
    s.join(Protocol::Sendspin, there.port);
    s.wait("collegata", Scene::is_on);
    plays_there(&s, &mut there);
}

#[test]
#[ignore = "serve la libreria di riferimento"]
fn riferimento_cassa_col_codice() {
    let mut there = Partner::start("speaker", "code");
    let s = scene("uno due");
    s.wait("pronta", |_| there.has("ready"));
    s.join(Protocol::Sendspin, there.port);
    let asks = |s: &Scene, again: bool| matches!(s.caster.state().prompt, Some(Prompt::Code { digits: 6, printed: false, rejected }) if rejected == again);
    s.wait("chiede il codice", |s| asks(s, false) && there.has("code"));
    let code = said(&there.heard, "code")[0].as_str().unwrap().to_owned();
    s.caster.answer(if code == "000000" { "111111" } else { "000000" });
    s.wait("codice sbagliato", |s| asks(s, true));
    s.caster.answer(&format!("{} {}", &code[..3], &code[3..]));
    s.wait("collegata", Scene::is_on);
    assert_eq!(s.caster.state().prompt, None);
    plays_there(&s, &mut there);
    // La seconda volta non chiede più niente.
    s.join(Protocol::Sendspin, there.port);
    s.wait("si ricorda", |s| s.is_on() && s.is_playing());
    assert!(said(&there.heard, "connected").len() == 2);
}

#[test]
#[ignore = "serve la libreria di riferimento"]
fn riferimento_cassa_col_codice_lungo() {
    let mut there = Partner::start("speaker", "token");
    let s = scene("uno due");
    s.wait("pronta", |_| there.has("ready"));
    s.join(Protocol::Sendspin, there.port);
    s.wait("chiede", |s| s.caster.state().prompt == Some(Prompt::Token { rejected: false }));
    s.caster.answer("SP:0AAAA");
    s.wait("non va bene", |s| s.caster.state().prompt == Some(Prompt::Token { rejected: true }));
    s.caster.answer(said(&there.heard, "token")[0].as_str().unwrap());
    s.wait("collegata", Scene::is_on);
    plays_there(&s, &mut there);
}

fn enters(how: &str) {
    let mut there = Partner::start("server", how);
    let s = scene("uno due");
    s.wait("pronto", |_| there.has("ready"));
    s.join(Protocol::SendspinServer, there.port);
    let shown = |s: &Scene| match s.caster.state().prompt.clone() {
        Some(Prompt::ShowToken(token)) if how == "token" => Some(token),
        Some(Prompt::ShowCode(code)) => Some(code),
        _ => None,
    };
    s.wait("mostra il codice", |s| shown(s).is_some());
    if how == "code" {
        there.write("000000");
        std::thread::sleep(Duration::from_millis(500));
    }
    there.write(&shown(&s).unwrap());
    s.wait("abbinati", Scene::is_on);
    assert_eq!(s.caster.state().prompt, None);
    let loud = |from: usize| said(&there.heard, "loud").iter().skip(from).any(|l| l.as_i64().unwrap() > 3000);
    s.wait("si sente", |s| s.is_playing() && loud(0));
    // In tempo reale, col nostro orologio portato su quello del server.
    let late = said(&there.heard, "late");
    assert!(late.iter().all(|l| l.as_i64().unwrap().abs() < 100_000), "{late:?}");
    let before = s.player.position().ms;
    std::thread::sleep(Duration::from_secs(1));
    let gone = s.player.position().ms - before;
    assert!((800..1200).contains(&gone), "{gone}");

    s.player.pause();
    std::thread::sleep(Duration::from_millis(1200));
    let quiet = said(&there.heard, "loud").len();
    std::thread::sleep(Duration::from_millis(1200));
    assert!(said(&there.heard, "loud").len() > quiet && !loud(quiet));
    s.player.resume();
    s.wait("riprende", |_| loud(quiet));
    s.player.next();
    s.wait("il brano dopo", |s| s.song() == "due" && s.is_playing());
    s.caster.disconnect();
    s.wait("riprende qui", |s| s.caster.state().connection == Connection::Off && s.is_playing());
}

#[test]
#[ignore = "serve la libreria di riferimento"]
fn riferimento_server_col_codice_lungo() {
    enters("token");
}

#[test]
#[ignore = "serve la libreria di riferimento"]
fn riferimento_server_col_codice() {
    enters("code");
}
