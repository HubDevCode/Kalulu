//! Un assistente che comanda Kalulu dal suo protocollo, con l'app vera e la finestra finta: ogni strumento che non ha
//! bisogno della rete. Va lanciato con `HOME`, le cartelle XDG e `XDG_RUNTIME_DIR` in un posto di prova.

use kalulu_app::{App, Nav, Outside, Page, Player, Prefs};
use kalulu_data::{Data, LocalAudio};
use kalulu_youtube::pages::{ArtistRef, Song};
use palco::{Stage, open};
use serde_json::{Value, json};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;

mod palco;

const SONGS: usize = 6;
const SECONDS: u32 = 40;

fn id(n: usize) -> String {
    format!("local_{n}")
}

/// Un file di silenzio, da ascoltare senza rete.
fn silence(path: &Path) {
    let (rate, size) = (8_000u32, 8_000 * SECONDS * 2);
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend([1u16, 1].iter().flat_map(|n| n.to_le_bytes()));
    wav.extend([rate, rate * 2].iter().flat_map(|n| n.to_le_bytes()));
    wav.extend([2u16, 16].iter().flat_map(|n| n.to_le_bytes()));
    wav.extend(b"data");
    wav.extend(size.to_le_bytes());
    wav.resize(wav.len() + size as usize, 0);
    std::fs::write(path, wav).unwrap();
}

/// Una libreria con qualche brano di questo computer e una playlist.
fn fill() -> String {
    let folder = PathBuf::from(std::env::var_os("XDG_DATA_HOME").expect("XDG_DATA_HOME deve puntare a una cartella di prova")).join("kalulu");
    std::fs::create_dir_all(&folder).unwrap();
    let data = Data::open(&folder.join("kalulu.db")).unwrap();
    let songs: Vec<Song> = (0..SONGS)
        .map(|n| {
            let path = folder.join(format!("brano{n}.wav"));
            silence(&path);
            let artists = vec![ArtistRef { id: None, name: "Mina".into() }];
            let song = Song { id: id(n), title: format!("Brano {n}"), artists, duration: Some(SECONDS), ..Default::default() };
            let audio = LocalAudio { path, mime_type: "audio/wav".into(), bitrate: 128_000, duration_ms: u64::from(SECONDS) * 1000, loudness_db: None };
            data.set_local(&song, &audio).unwrap();
            song
        })
        .collect();
    data.create_playlist("Mia", &songs[..4]).unwrap()
}

/// Chi comanda da fuori. Le risposte arrivano mentre la finestra continua a girare.
struct Outsider<'a> {
    stage: &'a Stage,
    port: u16,
    key: String,
    /// Tutto ciò che ha letto, per controllare che non ci sia niente di privato.
    read: RefCell<String>,
}

impl Outsider<'_> {
    fn post(&self, path: &str, body: Value, key: &str) -> (u16, String) {
        let (tell, answer) = channel();
        let (url, key, text) = (format!("http://127.0.0.1:{}{path}", self.port), format!("Bearer {key}"), body.to_string());
        std::thread::spawn(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
            let reply = agent.post(url).header("Authorization", key).send(text).map(|mut r| (r.status().as_u16(), r.body_mut().read_to_string().unwrap()));
            tell.send(reply).ok();
        });
        let got = RefCell::new(None);
        self.stage.wait(path, 45, || {
            if let Ok(reply) = answer.try_recv() {
                got.replace(Some(reply));
            }
            got.borrow().is_some()
        });
        let (status, body) = got.take().unwrap().unwrap();
        self.read.borrow_mut().push_str(&body);
        (status, body)
    }

    fn ask(&self, tool: &str, arguments: Value) -> Result<Value, String> {
        let (status, body) = self.post(&format!("/api/v1/{tool}"), arguments.clone(), &self.key);
        println!("        {tool} {arguments} -> {}", body.chars().take(260).collect::<String>());
        let body: Value = serde_json::from_str(&body).unwrap_or_default();
        if status == 200 { Ok(body) } else { Err(body["error"].as_str().unwrap_or_default().to_owned()) }
    }

    fn ok(&self, tool: &str, arguments: Value) -> Value {
        self.ask(tool, arguments.clone()).unwrap_or_else(|why| panic!("{tool} {arguments}: {why}"))
    }

    fn no(&self, tool: &str, arguments: Value) -> String {
        self.ask(tool, arguments.clone()).expect_err(&format!("{tool} {arguments} doveva dire di no"))
    }
}

fn toggle(app: &App, id: &str, on: bool) {
    let prefs = app.global::<Prefs>();
    prefs.invoke_show("s:remote".into());
    prefs.invoke_toggled(id.into(), on);
    prefs.set_open(false);
}

#[test]
#[ignore = "usa la rete e l'audio"]
fn an_assistant_runs_the_whole_app() {
    let list = fill();
    let (app, stage) = open();
    let (nav, player, prefs) = (app.global::<Nav>(), app.global::<Player>(), app.global::<Prefs>());
    player.invoke_set_volume(0.0);
    nav.set_setup(false);
    stage.rest(300);
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    prefs.invoke_show("s:remote".into());
    prefs.invoke_typed("remote-port".into(), port.to_string().into());
    toggle(&app, "remote-on", true);
    toggle(&app, "remote-mcp-on", true);
    let outside = app.global::<Outside>();
    outside.invoke_add("Prova".into());
    let ai = Outsider { stage: &stage, port, key: outside.get_key().to_string(), read: Default::default() };
    assert_eq!(ai.post("/api/v1/player", json!({ "action": "now" }), "sbagliata").0, 401);

    // Le operazioni di prima e gli strumenti nuovi, nello stesso elenco.
    let tools = ai.post("/mcp", json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }), &ai.key).1;
    println!("        elenco: {} byte", tools.len());
    let tools: Value = serde_json::from_str(&tools).unwrap();
    let names: Vec<_> = tools["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_owned()).collect();
    for name in ["search_songs", "now_playing", "player", "queue", "playlists", "library", "explore", "lyrics", "sound", "downloads", "settings", "window", "devices", "together", "recognize"] {
        assert_eq!(names.iter().filter(|n| *n == name).count(), 1, "{name}");
    }

    // Riproduzione e coda.
    assert!(ai.no("player", json!({ "action": "seek", "seconds": 3 })).contains("Nothing"));
    assert!(ai.no("player", json!({ "action": "vola" })).contains("Use one of"));
    let ids: Vec<String> = (0..4).map(id).collect();
    assert_eq!(ai.ok("player", json!({ "action": "play", "ids": ids }))["queued"], 4);
    stage.wait("suona", 20, || player.get_playing() && player.get_song().id == "local_0" && player.get_progress() > 0.0);
    assert!(ai.ok("player", json!({ "action": "seek", "seconds": 20 }))["position"] == 20);
    stage.wait("salto", 10, || player.get_progress() > 0.45);
    ai.ok("player", json!({ "action": "seek", "by": -10 }));
    ai.ok("player", json!({ "action": "pause" }));
    stage.wait("pausa", 5, || !player.get_playing());
    ai.ok("player", json!({ "action": "volume", "value": 30 }));
    ai.ok("player", json!({ "action": "repeat", "mode": "one" }));
    ai.ok("player", json!({ "action": "tempo", "speed": 9, "semitones": -2 }));
    ai.ok("player", json!({ "action": "sleep", "minutes": 30 }));
    ai.ok("player", json!({ "action": "like", "on": true }));
    stage.rest(500);
    let now = ai.ok("player", json!({ "action": "now" }));
    assert_eq!((&now["song"]["id"], &now["song"]["liked"], &now["playing"]), (&json!("local_0"), &json!(true), &json!(false)));
    assert_eq!((now["volume"].as_f64(), &now["repeat"], now["speed"].as_f64(), now["semitones"].as_f64()), (Some(30.0), &json!("one"), Some(2.0), Some(-2.0)));
    assert!(now["sleep"].as_u64().is_some_and(|s| s > 1700));
    ai.ok("player", json!({ "action": "tempo", "speed": 1, "semitones": 0 }));
    ai.ok("player", json!({ "action": "sleep", "minutes": 0 }));
    ai.ok("player", json!({ "action": "repeat", "mode": "off" }));
    ai.ok("player", json!({ "action": "volume", "value": 0 }));
    ai.ok("queue", json!({ "action": "add", "ids": [id(4)], "next": true }));
    ai.ok("queue", json!({ "action": "add", "id": id(5) }));
    stage.wait("sei brani", 5, || slint::Model::row_count(&player.get_songs()) == 6);
    let order = || {
        let queue = ai.ok("queue", json!({ "action": "list", "offset": 0 }));
        queue["items"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap().trim_start_matches("local_").to_owned()).collect::<String>()
    };
    assert_eq!(order(), "041235");
    ai.ok("queue", json!({ "action": "move", "from": 5, "to": 1 }));
    stage.rest(200);
    assert_eq!(order(), "054123");
    ai.ok("queue", json!({ "action": "remove", "at": [2, 5] }));
    stage.rest(200);
    assert_eq!(order(), "0512");
    assert!(ai.no("queue", json!({ "action": "remove", "at": 40 })).contains("4 songs"));
    ai.ok("queue", json!({ "action": "jump", "at": 2 }));
    stage.wait("saltato", 5, || player.get_song().id == "local_1");
    assert_eq!(ai.ok("player", json!({ "action": "next" }))["song"]["id"], "local_2");
    ai.ok("queue", json!({ "action": "jump", "at": 0 }));
    stage.rest(200);
    ai.ok("queue", json!({ "action": "clear" }));
    stage.rest(200);
    assert_eq!(order(), "0");
    assert!(ai.ok("player", json!({ "action": "shuffle", "on": true }))["shuffle"] == true);

    // Playlist.
    ai.ok("playlists", json!({ "action": "rename", "id": list, "name": "Nuova" }));
    ai.ok("playlists", json!({ "action": "move", "id": list, "from": 3, "to": 0 }));
    ai.ok("playlists", json!({ "action": "remove", "id": list, "at": 1 }));
    ai.ok("playlists", json!({ "action": "remove", "id": list, "ids": [id(2)] }));
    let songs = ai.ok("get_playlist", json!({ "playlist_id": list }));
    assert_eq!((&songs["playlist"]["name"], songs["songs"][0]["video_id"].as_str(), songs["songs"].as_array().unwrap().len()), (&json!("Nuova"), Some("local_3"), 2));
    let text = ai.ok("playlists", json!({ "action": "export", "id": list, "format": "m3u" }));
    assert!(text["text"].as_str().unwrap().contains("Mina - Brano 3"));
    let file = ai.ok("playlists", json!({ "action": "export", "id": list, "save": true }))["file"].as_str().unwrap().to_owned();
    assert!(PathBuf::from(std::env::var_os("XDG_DATA_HOME").unwrap()).join("kalulu").join(file).is_file());
    assert!(ai.no("playlists", json!({ "action": "delete", "id": list })).contains("Allow deleting"));
    assert_eq!(ai.ok("player", json!({ "action": "play", "id": list, "shuffle": true }))["queued"], 2);

    // Libreria.
    assert_eq!(ai.ok("library", json!({ "action": "liked" }))["items"][0]["id"], "local_0");
    assert_eq!(ai.ok("library", json!({ "action": "playlists" }))["items"][0]["title"], "Nuova");
    assert_eq!(ai.ok("library", json!({ "action": "search", "query": "brano 2" }))["total"], 1);
    for action in ["downloaded", "top", "history", "albums", "artists", "podcasts", "stats"] {
        ai.ok("library", json!({ "action": action }));
    }
    assert!(ai.no("library", json!({ "action": "clear_history" })).contains("Allow deleting"));
    assert!(ai.no("library", json!({ "action": "forget", "at": 1 })).contains("Allow deleting"));

    // Suono.
    assert_eq!(ai.ok("sound", json!({ "action": "preset", "name": "bass" }))["on"], true);
    let bands = ai.ok("sound", json!({ "action": "band", "at": 0, "gain": 6 }))["bands"].clone();
    assert_eq!(bands[0][1], 6.0);
    ai.ok("sound", json!({ "action": "save_profile", "name": "Mio" }));
    let profile = ai.ok("sound", json!({ "action": "get" }))["profiles"][0]["id"].clone();
    assert!(ai.no("sound", json!({ "action": "delete_profile", "id": profile })).contains("Allow deleting"));
    assert_eq!(ai.ok("sound", json!({ "action": "enable", "on": false })).get("on"), Some(&json!(false)));

    // Impostazioni: tutte quelle aperte si leggono, e nessuna riguarda questa porta.
    let pages = ai.ok("settings", json!({ "action": "list" }));
    let mut seen = 0;
    for page in pages["pages"].as_array().unwrap() {
        let rows = ai.ok("settings", json!({ "action": "list", "page": page["page"] }));
        for row in rows["settings"].as_array().unwrap() {
            assert!(!row["id"].as_str().unwrap().starts_with("remote"), "{row}");
            seen += 1;
        }
    }
    println!("        {seen} impostazioni");
    assert!(seen > 140);
    assert_eq!(ai.ok("settings", json!({ "action": "set", "id": "mode", "value": 1 }))["options"][1], ai.ok("settings", json!({ "action": "get", "id": "mode" }))["value"]);
    assert_eq!(ai.ok("settings", json!({ "action": "set", "id": "autoplay", "value": false }))["value"], false);
    assert_eq!(ai.ok("settings", json!({ "action": "set", "id": "vinyl", "value": false }))["value"], false);
    assert_eq!(ai.ok("settings", json!({ "action": "list", "query": "vinyl" }))["settings"][0]["id"], "vinyl");
    for id in ["remote-on", "remote-delete", "remote-port", "w:clients", "folder", "backup-restore", "spotify-in", "connect-to", "uninstall-app", "together-joins"] {
        assert!(ai.no("settings", json!({ "action": "set", "id": id, "value": true })).contains("No setting"), "{id}");
    }
    assert!(ai.no("settings", json!({ "action": "set", "id": "clear-history" })).contains("Allow deleting"));
    assert!(ai.no("settings", json!({ "action": "set", "id": "audio-cache", "value": 0 })).contains("Allow deleting"));

    // Finestra.
    ai.ok("window", json!({ "action": "page", "name": "library" }));
    assert!(nav.get_page() == Page::Library);
    ai.ok("window", json!({ "action": "page", "name": "lyrics" }));
    assert!(prefs.get_open() && prefs.get_page() == "lyrics");
    ai.ok("window", json!({ "action": "open", "id": list }));
    assert!(!prefs.get_open() && nav.get_page() == Page::Collection && nav.get_item().song.title == "Nuova");
    ai.ok("window", json!({ "action": "back" }));
    assert!(nav.get_page() == Page::Library);
    ai.ok("window", json!({ "action": "player", "on": true }));
    assert!(nav.get_expanded());
    ai.ok("window", json!({ "action": "player", "on": false }));
    ai.ok("window", json!({ "action": "toast", "text": "Ciao\ndal test" }));
    assert_eq!(nav.get_toast(), "Ciao dal test");
    assert!(ai.no("window", json!({ "action": "page", "name": "boh" })).contains("No such page"));

    // Il resto, senza rete.
    ai.ok("downloads", json!({ "action": "list" }));
    assert_eq!(ai.ok("downloads", json!({ "action": "pause", "on": true }))["paused"], true);
    ai.ok("downloads", json!({ "action": "pause", "on": false }));
    assert!(ai.no("downloads", json!({ "action": "remove", "ids": ["x"] })).contains("Allow deleting"));
    ai.ok("devices", json!({ "action": "list" }));
    assert!(ai.no("devices", json!({ "action": "play_on", "id": "boh" })).contains("No device"));
    assert_eq!(ai.ok("together", json!({ "action": "status" }))["connection"], "off");
    ai.no("together", json!({ "action": "create" }));
    assert!(ai.no("together", json!({ "action": "kick", "id": "x" })).contains("Allow deleting"));
    assert!(ai.no("recognize", json!({ "action": "listen" })).contains("Allow the microphone"));
    assert_eq!(ai.ok("recognize", json!({ "action": "status" }))["state"], "idle");
    assert!(ai.no("recognize", json!({ "action": "read_code", "image": "/etc/passwd" })).contains("base64"));
    ai.ok("lyrics", json!({ "action": "shift", "ms": 250 }));

    // Accendendo e spegnendo la rete la porta resta quella, ogni volta.
    for on in [true, false, true, false] {
        toggle(&app, "remote-network", on);
        assert!(outside.get_note().starts_with("http://"), "{}", outside.get_note());
        ai.ok("now_playing", json!({}));
    }
    // Col permesso si cancella.
    toggle(&app, "remote-delete", true);
    ai.ok("sound", json!({ "action": "delete_profile", "id": profile }));
    ai.ok("library", json!({ "action": "clear_history" }));
    ai.ok("playlists", json!({ "action": "delete", "id": list }));
    assert_eq!(ai.ok("library", json!({ "action": "playlists" }))["total"], 0);

    // Niente percorsi, chiavi o nomi del computer nelle risposte.
    let read = ai.read.borrow();
    let home = std::env::var("XDG_DATA_HOME").unwrap();
    assert!(!read.contains(&home) && !read.contains(&ai.key) && !read.contains("/home/"));
    kalulu_app::close();
}

/// Cercare e aprire, con YouTube Music vero.
#[test]
#[ignore = "usa la rete e l'audio"]
fn an_assistant_explores() {
    let (app, stage) = open();
    app.global::<Player>().invoke_set_volume(0.0);
    app.global::<Nav>().set_setup(false);
    stage.rest(300);
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let prefs = app.global::<Prefs>();
    prefs.invoke_show("s:remote".into());
    prefs.invoke_typed("remote-port".into(), port.to_string().into());
    toggle(&app, "remote-on", true);
    let outside = app.global::<Outside>();
    outside.invoke_add("Prova".into());
    let ai = Outsider { stage: &stage, port, key: outside.get_key().to_string(), read: Default::default() };
    for kind in ["song", "video", "artist", "playlist", "podcast"] {
        assert!(ai.ok("explore", json!({ "action": "search", "query": "Daft Punk", "kind": kind, "limit": 3 }))["items"].as_array().is_some_and(|a| !a.is_empty()), "{kind}");
    }
    let album = ai.ok("explore", json!({ "action": "search", "query": "Daft Punk Discovery", "kind": "album", "limit": 3 }))["items"][0].clone();
    let songs = ai.ok("explore", json!({ "action": "open", "id": album["id"], "kind": "album" }));
    assert!(songs["items"].as_array().unwrap().len() > 5);
    assert_eq!(ai.ok("library", json!({ "action": "save", "id": album["id"] }))["saved"], true);
    assert_eq!(ai.ok("library", json!({ "action": "albums" }))["total"], 1);
    let genres = ai.ok("explore", json!({ "action": "genres", "limit": 5 }));
    assert!(ai.ok("explore", json!({ "action": "open", "id": genres["items"][0]["id"] }))["sections"].is_array());
    ai.ok("explore", json!({ "action": "home", "limit": 3 }));
    ai.ok("player", json!({ "action": "play", "id": album["id"] }));
    stage.wait("album che suona", 40, || app.global::<Player>().get_playing() && app.global::<Player>().get_progress() > 0.0);
    assert!(ai.ok("explore", json!({ "action": "similar" }))["sections"].is_array());
    ai.ok("lyrics", json!({ "action": "get" }));
    let made = ai.ok("playlists", json!({ "action": "import", "source": "Daft Punk - One More Time\nDaft Punk - Aerodynamic", "name": "Importata" }));
    assert_eq!(made["songs"], 2);
    stage.rest(9000);
    assert_eq!(ai.ok("playlists", json!({ "action": "import_status" }))["imports"][0]["state"], "done");
    kalulu_app::close();
}
