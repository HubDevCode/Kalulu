//! Fa la parte dell'iPhone sul computer: accende il motore vero in cartelle vuote e guarda che cosa racconta.
//! `cargo run -p kalulu-ios --example finto_iphone` — volume a zero, serve la rete.

use kalulu_ios as _;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::Mutex;
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn kalulu_start(home: *const c_char, cache: *const c_char, dark: bool, answer: extern "C" fn(*const c_char, *const c_char) -> *mut c_char, told: extern "C" fn(*const c_char, *const c_char));
    fn kalulu_set(name: *const c_char, json: *const c_char);
    fn kalulu_call(name: *const c_char, json: *const c_char, context: *mut c_void, reply: Option<extern "C" fn(*mut c_void, *const c_char)>);
    fn strdup(text: *const c_char) -> *mut c_char;
}

static STATE: Mutex<BTreeMap<String, (Value, u32)>> = Mutex::new(BTreeMap::new());
static ASKED: Mutex<BTreeMap<String, u32>> = Mutex::new(BTreeMap::new());

fn text(t: *const c_char) -> String {
    // SAFETY: arriva dal ponte ed è un testo C.
    unsafe { CStr::from_ptr(t) }.to_string_lossy().into_owned()
}

extern "C" fn answer(what: *const c_char, _: *const c_char) -> *mut c_char {
    let what = text(what);
    *ASKED.lock().unwrap().entry(what.clone()).or_default() += 1;
    let say = match what.as_str() {
        "language" => "it-IT",
        "model" => "iPhone finto",
        // Come in `Phone.swift`: a partire dalla cartella dell'app.
        "folders" => r#"{"downloads":"","music":"Documents","received":""}"#,
        "permission" | "listen" | "session" => "ok",
        _ => return std::ptr::null_mut(),
    };
    // SAFETY: `strdup` fa la copia che il ponte poi libera.
    unsafe { strdup(CString::new(say).unwrap().as_ptr()) }
}

extern "C" fn told(name: *const c_char, json: *const c_char) {
    let mut state = STATE.lock().unwrap();
    let one = state.entry(text(name)).or_default();
    *one = (serde_json::from_str(&text(json)).unwrap(), one.1 + 1);
}

fn get(name: &str) -> Value {
    STATE.lock().unwrap().get(name).map(|v| v.0.clone()).unwrap_or_default()
}

fn wait(what: &str, limit: u64, ready: impl Fn() -> bool) {
    let from = Instant::now();
    while !ready() {
        if from.elapsed() > Duration::from_secs(limit) {
            println!("NO   {what}: niente in {limit} s");
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("ok   {what} in {} ms", from.elapsed().as_millis());
}

fn some(name: &str) -> bool {
    get(name).as_array().is_some_and(|a| !a.is_empty())
}

fn call(name: &str, values: Value) {
    let (name, json) = (CString::new(name).unwrap(), CString::new(values.to_string()).unwrap());
    // SAFETY: testi C, senza risposta.
    unsafe { kalulu_call(name.as_ptr(), json.as_ptr(), std::ptr::null_mut(), None) };
}

fn set(name: &str, value: Value) {
    let (name, json) = (CString::new(name).unwrap(), CString::new(value.to_string()).unwrap());
    // SAFETY: testi C.
    unsafe { kalulu_set(name.as_ptr(), json.as_ptr()) };
}

fn main() {
    let home = std::env::temp_dir().join(format!("kalulu-finto-iphone-{}", std::process::id()));
    // Su iPhone le cartelle si danno a partire da quella dell'app, che cambia nome a ogni aggiornamento.
    std::fs::create_dir_all(home.join("Documents")).unwrap();
    std::env::set_current_dir(&home).unwrap();
    let folder = |name: &str| CString::new(name).unwrap();
    // SAFETY: le due funzioni sono di questo programma.
    unsafe { kalulu_start(folder("casa").as_ptr(), folder("cache").as_ptr(), true, answer, told) };
    wait("motore pronto", 20, || get("ready") == true);
    println!("     {} proprietà", STATE.lock().unwrap().len());
    call("Player.set-volume", json!([0.0]));
    wait("home", 25, || some("Catalog.shelves"));
    for shelf in get("Catalog.shelves").as_array().unwrap_or(&Vec::new()) {
        println!("     {} · {} ({})", shelf["key"], shelf["title"], shelf["items"].as_array().map_or(0, Vec::len));
    }
    println!("     menu {}, impostazioni {}, primi passi {}", get("Spots.groups").as_array().map_or(0, Vec::len), get("Prefs.root").as_array().map_or(0, Vec::len), get("Start.steps").as_array().map_or(0, Vec::len));
    call("Catalog.search", json!(["vasco rossi albachiara"]));
    wait("ricerca", 20, || some("Catalog.results"));
    let first = get("Catalog.results").as_array().and_then(|a| a.iter().find(|i| i["kind"] == "song").cloned()).unwrap_or_default();
    println!("     {first}");
    call("Player.start", json!([first]));
    set("Nav.expanded", json!(true));
    wait("brano che suona", 40, || get("Player.playing") == true && get("Player.progress").as_f64().is_some_and(|p| p > 0.0));
    wait("testo", 30, || some("Lyrics.verses"));
    wait("brani dopo", 20, || get("Player.songs").as_array().is_some_and(|a| a.len() > 1));
    call("Nav.open-menu-at", json!([first, 0, 0]));
    call("Nav.act", json!(["download"]));
    wait("brano scaricato", 60, || some("Lists.ready"));
    println!("     {} {}", get("Lists.ready")[0]["art"], get("Lists.space"));
    call("Prefs.show", json!(["appearance"]));
    std::thread::sleep(Duration::from_millis(500));
    println!("     impostazioni «{}»: {} gruppi", get("Prefs.title"), get("Prefs.groups").as_array().map_or(0, Vec::len));
    call("Nav.open-player-menu", json!([0, 0]));
    std::thread::sleep(Duration::from_millis(300));
    println!("     menu del brano: {}", get("Nav.menu-groups"));
    let before: BTreeMap<String, u32> = STATE.lock().unwrap().iter().map(|(k, v)| (k.clone(), v.1)).collect();
    std::thread::sleep(Duration::from_secs(3));
    let busy: Vec<String> = STATE.lock().unwrap().iter().filter_map(|(k, v)| Some((k, v.1 - before.get(k)?))).filter(|b| b.1 > 0).map(|(k, n)| format!("{k} {n}")).collect();
    println!("     in 3 secondi sono cambiate: {}", busy.join(", "));
    call("Player.toggle", json!([]));
    wait("pausa", 5, || get("Player.playing") == false);
    println!("     domande al telefono: {:?}", ASKED.lock().unwrap());
    std::fs::remove_dir_all(home).ok();
    std::process::exit(0);
}
