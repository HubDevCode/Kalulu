use crate::http::Request;
use crate::service::{Access, handle};
use crate::*;
use kalulu_youtube::pages::{ArtistRef, Song};
use serde_json::{Map, Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;

struct Fake(Vec<Operation>);

impl Fake {
    fn new() -> Self {
        let operation = |name| Operation {
            name,
            description: "",
            input: json!({ "type": "object" }),
        };
        Self(["echo", "reject", "boom"].map(operation).into())
    }
}

impl Operations for Fake {
    fn list(&self) -> &[Operation] {
        &self.0
    }
    fn call(
        &self,
        name: &str,
        arguments: &Map<String, Value>,
        permits: Permits,
    ) -> Result<Value, Fault> {
        match name {
            "erase" => permits.may_delete().map(|()| json!("done")),
            "listen" => permits.may_hear().map(|()| json!("done")),
            "echo" => Ok(Value::Object(arguments.clone())),
            "reject" => Err(Fault::Rejected(
                "Not allowed.".into(),
                Map::from_iter([("playlist_id".into(), json!("p1"))]),
            )),
            _ => Err(Fault::Internal("secret".into())),
        }
    }
}

struct Scene {
    remote: Remote,
    port: u16,
    token: String,
    _dir: tempfile::TempDir,
}

fn open(mcp: bool) -> Settings {
    Settings {
        enabled: true,
        port: 0,
        network: false,
        mcp,
        ..Default::default()
    }
}

fn start(make: impl FnOnce(PathBuf) -> Remote) -> Scene {
    let dir = tempfile::tempdir().unwrap();
    let remote = make(dir.path().join("programmi.json"));
    let State::Running { port, .. } = remote.set_settings(open(false)) else {
        panic!("non parte")
    };
    let token = remote.add_client("Script").unwrap().1;
    Scene {
        remote,
        port,
        token,
        _dir: dir,
    }
}

fn scene() -> Scene {
    start(|path| Remote::with(Arc::new(Fake::new()), None, path))
}

impl Scene {
    fn post_with(&self, path: &str, body: &str, headers: &[(&str, &str)]) -> (u16, String) {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .into();
        let mut request = agent.post(format!("http://127.0.0.1:{}{path}", self.port));
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let mut reply = request.send(body).unwrap();
        let text = reply.body_mut().read_to_string().unwrap();
        (reply.status().as_u16(), text)
    }

    fn post(&self, path: &str, body: &str) -> (u16, String) {
        self.post_as(path, body, &self.token)
    }

    fn post_as(&self, path: &str, body: &str, token: &str) -> (u16, String) {
        self.post_with(path, body, &[("Authorization", &format!("Bearer {token}"))])
    }

    fn raw(&self, parts: &[&[u8]]) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        for part in parts {
            // Il server può rispondere e smettere di leggere prima della fine.
            if stream.write_all(part).is_err() {
                break;
            }
        }
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    }

    fn call(&self, name: &str, arguments: Value) -> Result<Value, Value> {
        let (status, body) = self.post(&format!("/api/v1/{name}"), &arguments.to_string());
        let body = serde_json::from_str(&body).unwrap();
        if status == 200 { Ok(body) } else { Err(body) }
    }
}

#[test]
fn serve_una_chiave_e_si_puo_togliere() {
    let s = scene();
    assert_eq!(s.post_with("/api/v1/echo", "{}", &[]).0, 401);
    assert_eq!(s.post_as("/api/v1/echo", "{}", "sbagliata").0, 401);
    let ok = s.post("/api/v1/echo", r#"{"a":1}"#);
    assert_eq!(ok, (200, r#"{"a":1}"#.into()));
    let (_, other) = s.remote.add_client("More").unwrap();
    let first = s.remote.clients()[0].id.clone();
    s.remote.revoke_client(&first).unwrap();
    assert_eq!(s.post("/api/v1/echo", "{}").0, 401);
    assert_eq!(s.post_as("/api/v1/echo", "{}", &other).0, 200);
}

#[test]
fn le_pagine_web_restano_fuori() {
    let s = scene();
    let bearer = format!("Bearer {}", s.token);
    let headers = [
        ("Authorization", bearer.as_str()),
        ("Origin", "https://example.com"),
    ];
    assert_eq!(s.post_with("/api/v1/echo", "{}", &headers).0, 403);
}

#[test]
fn gli_altri_dispositivi_vogliono_rete_e_chiave() {
    let dir = tempfile::tempdir().unwrap();
    let clients = Clients::new(dir.path().join("programmi.json"));
    let token = clients.add("Script").unwrap().1;
    let ask = |network, token: Option<&str>| {
        let bearer = token.map(|t| ("authorization".to_string(), format!("Bearer {t}")));
        let mut request = Request {
            method: "POST".into(),
            path: "/api/v1/echo".into(),
            from_here: false,
            headers: bearer.into_iter().collect(),
            body: Box::new(|| Ok("{}".into())),
        };
        let access = Access {
            network,
            ..Default::default()
        };
        handle(&Fake::new(), &clients, access, &mut request).status
    };
    assert_eq!(ask(false, Some(&token)), 403);
    assert_eq!(ask(true, None), 401);
    assert_eq!(ask(true, Some(&token)), 200);
}

#[test]
fn richieste_troppo_grandi() {
    let s = scene();
    let big = " ".repeat(http::MAX_BODY + 1);
    assert_eq!(s.post("/api/v1/echo", &big).0, 413);
    let head = format!(
        "POST /api/v1/echo HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {}\r\nTransfer-Encoding: chunked\r\n\r\n",
        s.token
    );
    let chunk = format!("{:x}\r\n{}\r\n", 1024 * 1024, " ".repeat(1024 * 1024));
    let chunk = chunk.as_bytes();
    let reply = s.raw(&[
        head.as_bytes(),
        chunk,
        chunk,
        chunk,
        chunk,
        chunk,
        b"0\r\n\r\n",
    ]);
    assert!(reply.starts_with("HTTP/1.1 413"), "{reply}");
    let reply = s.raw(&[head.as_bytes(), b"3\r\n{\"a\r\n4\r\n\":2}\r\n0\r\n\r\n"]);
    assert!(
        reply.starts_with("HTTP/1.1 200") && reply.ends_with(r#"{"a":2}"#),
        "{reply}"
    );
    let reply = s.raw(&[b"ciao\r\n\r\n"]);
    assert!(reply.starts_with("HTTP/1.1 400"), "{reply}");
    // Chi chiede il permesso prima di mandare lo riceve solo se è autorizzato.
    let expect = "POST /api/v1/echo HTTP/1.1\r\nExpect: 100-continue\r\nContent-Length: 2\r\n";
    let good = format!("{expect}Authorization: Bearer {}\r\n\r\n{{}}", s.token);
    assert!(s.raw(&[good.as_bytes()]).starts_with("HTTP/1.1 100"));
    let bad = format!("{expect}\r\n{{}}");
    assert!(s.raw(&[bad.as_bytes()]).starts_with("HTTP/1.1 401"));
}

#[test]
fn gli_errori_nascondono_i_guasti() {
    let s = scene();
    let rejected = r#"{"error":"Not allowed.","playlist_id":"p1"}"#;
    assert_eq!(s.post("/api/v1/reject", ""), (400, rejected.into()));
    let failed = s.post("/api/v1/boom", "{}");
    assert!(failed.0 == 500 && !failed.1.contains("secret"));
    assert_eq!(s.post("/api/v1/missing", "{}").0, 404);
    assert_eq!(s.post("/api/v1/echo", "[]").0, 400);
    assert_eq!(s.post("/altro", "{}").0, 404);
    assert_eq!(s.post("/api/v1/operations", "{}").0, 405);
    let get = format!(
        "GET /api/v1/operations?x=1 HTTP/1.1\r\nAuthorization: Bearer {}\r\n\r\n",
        s.token
    );
    let list = s.raw(&[get.as_bytes()]);
    assert!(
        list.starts_with("HTTP/1.1 200") && list.contains(r#""name":"echo""#),
        "{list}"
    );
}

#[test]
fn mcp_si_accende_a_parte() {
    let s = scene();
    assert_eq!(s.post("/mcp", "{}").0, 404);
    let port = Settings {
        port: 0,
        ..open(true)
    };
    assert_eq!(
        s.remote.set_settings(port),
        State::Running {
            port: s.port,
            network: false
        }
    );
    assert_eq!(s.post_with("/mcp", "{}", &[]).0, 401);
    let invalid = [
        "{}",
        r#"{"method":"ping"}"#,
        r#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#,
        r#"{"jsonrpc":"2.0","id":1}"#,
    ];
    for body in invalid {
        assert!(s.post("/mcp", body).1.contains("-32600"), "{body}");
    }
    assert!(s.post("/mcp", "{").1.contains("-32700"));
    let silent = [
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":1,"result":{}}"#,
    ];
    for body in silent {
        assert_eq!(s.post("/mcp", body), (202, String::new()));
    }
    let ask = |method: &str, params: Value| -> Value {
        let body = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params });
        let reply: Value = serde_json::from_str(&s.post("/mcp", &body.to_string()).1).unwrap();
        assert_eq!(reply["id"], 7);
        reply
    };
    let version = |v: &str| {
        let reply = ask("initialize", json!({ "protocolVersion": v }));
        reply["result"]["protocolVersion"].clone()
    };
    assert_eq!(version("2024-11-05"), "2024-11-05");
    assert_eq!(version("1999-01-01"), "2025-06-18");
    assert_eq!(ask("ping", json!({}))["result"], json!({}));
    assert_eq!(ask("altro", json!({}))["error"]["code"], -32601);
    assert_eq!(
        ask("tools/list", json!({}))["result"]["tools"][0]["name"],
        "echo"
    );
    let echo = ask(
        "tools/call",
        json!({ "name": "echo", "arguments": { "a": 1 } }),
    );
    assert_eq!(echo["result"]["content"][0]["text"], r#"{"a":1}"#);
    assert_eq!(echo["result"]["isError"], false);
    let boom = ask("tools/call", json!({ "name": "boom" }));
    assert!(boom["result"]["isError"] == true && !boom.to_string().contains("secret"));
    let reject = ask("tools/call", json!({ "name": "reject" }));
    assert!(reject.to_string().contains("Not allowed."));
    assert_eq!(
        ask("tools/call", json!({ "name": "no" }))["error"]["code"],
        -32602
    );
    let bearer = format!("Bearer {}", s.token);
    let with = |version| {
        let headers = [
            ("Authorization", bearer.as_str()),
            ("MCP-Protocol-Version", version),
        ];
        let body = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        s.post_with("/mcp", body, &headers).0
    };
    assert_eq!((with("boh"), with("2025-06-18")), (400, 200));
}

#[test]
fn si_spegne_e_dice_se_la_porta_e_occupata() {
    let s = scene();
    let busy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let on_busy = Settings {
        port: busy.local_addr().unwrap().port(),
        ..open(false)
    };
    assert!(matches!(s.remote.set_settings(on_busy), State::Failed(_)));
    assert_eq!(s.remote.set_settings(Settings::default()), State::Stopped);
    // Il thread che ascolta ci mette un attimo a chiudere la porta.
    for _ in 0..100 {
        if TcpStream::connect(("127.0.0.1", s.port)).is_err() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("risponde ancora");
}

/// Passare dalla sola macchina alla rete rimette in ascolto la stessa porta.
#[test]
fn la_porta_si_ritrova_subito() {
    let s = scene();
    for turn in 0..12 {
        let network = turn % 2 == 0;
        let to = Settings {
            port: s.port,
            network,
            ..open(false)
        };
        let port = s.port;
        assert_eq!(s.remote.set_settings(to), State::Running { port, network }, "{turn}");
        assert_eq!(s.post("/api/v1/echo", "{}").0, 200);
    }
}

#[test]
fn un_elenco_solo_da_due_gruppi() {
    let named = |names: &[&'static str]| -> Arc<dyn Operations> {
        let operation = |name: &&'static str| Operation {
            name,
            description: "",
            input: json!({ "type": "object" }),
        };
        Arc::new(Fake(names.iter().map(operation).collect()))
    };
    let joined = Joined::new(vec![named(&["echo"]), named(&["echo", "erase", "listen"])]);
    let names: Vec<_> = joined.list().iter().map(|o| o.name).collect();
    assert_eq!(names, ["echo", "erase", "listen"]);
    let s = start(|path| Remote::with(Arc::new(joined), None, path));
    assert!(s.call("echo", json!({})).is_ok());
    let refused = |name| s.call(name, json!({})).unwrap_err()["error"].to_string();
    assert!(refused("erase").contains("Allow deleting"));
    assert!(refused("listen").contains("Allow the microphone"));
    // Un permesso acceso vale subito, senza riaprire la porta.
    let open = Settings {
        delete: true,
        ..open(false)
    };
    s.remote.set_settings(open);
    assert!(s.call("erase", json!({})).is_ok() && s.call("listen", json!({})).is_err());
}

#[test]
fn i_permessi_partono_spenti() {
    let old: Settings = serde_json::from_str(r#"{"enabled":true,"port":9000,"mcp":true}"#).unwrap();
    assert!(old.enabled && old.mcp && !old.delete && !old.microphone);
}

/// Conosce i brani di Mina, con il titolo come codice.
struct Catalog;

fn song(title: &str) -> Song {
    Song {
        id: title.to_lowercase(),
        title: title.into(),
        artists: vec![ArtistRef {
            id: None,
            name: "Mina".into(),
        }],
        duration: Some(200),
        ..Default::default()
    }
}

impl Finder for Catalog {
    fn search(&self, query: &str) -> Result<Vec<Song>, String> {
        match query {
            "giù" => Err("senza rete".into()),
            "Mina" => Ok(["Uno", "Due", "Tre"].map(song).into()),
            _ => Ok(query.strip_suffix(" Mina").map(song).into_iter().collect()),
        }
    }
    fn song(&self, id: &str) -> Result<Option<Song>, String> {
        Ok((id == "abcdefghijk").then(|| song("Abcdefghijk")))
    }
    fn playlist(&self, _: &str) -> Result<(String, Option<String>, Vec<Song>), String> {
        Ok((
            "Remota".into(),
            None,
            ["Uno", "Due", "Tre"].map(song).into(),
        ))
    }
}

#[derive(Default)]
struct Queue {
    choice: u64,
    now: Now,
    shuffle: bool,
    /// Un altro sceglie un brano proprio mentre arriva la richiesta.
    interrupted: bool,
}

#[derive(Clone, Default)]
struct Player(Arc<Mutex<Queue>>);

impl Deck for Player {
    fn choice(&self) -> u64 {
        self.0.lock().unwrap().choice
    }
    fn play(
        &self,
        songs: Vec<Song>,
        shuffle: bool,
        title: Option<String>,
        expected: Vec<u64>,
    ) -> Option<u64> {
        let mut q = self.0.lock().unwrap();
        if std::mem::take(&mut q.interrupted) {
            q.choice += 1;
        }
        if !expected.contains(&q.choice) {
            return None;
        }
        q.choice += 1;
        q.shuffle = shuffle;
        q.now = Now {
            song: songs.first().cloned(),
            playing: true,
            position_ms: 61_500,
            duration_ms: 200_000,
            queue_length: songs.len(),
            queue_index: Some(0),
            title,
        };
        Some(q.choice)
    }
    fn act(&self, action: Action) {
        let mut q = self.0.lock().unwrap();
        q.now.playing = match action {
            Action::Pause => false,
            Action::Resume => true,
            Action::Toggle => !q.now.playing,
            _ => q.now.playing,
        };
    }
    fn now(&self) -> Now {
        self.0.lock().unwrap().now.clone()
    }
}

fn kalulu() -> (Scene, Data, Player) {
    let (data, deck) = (Data::in_memory().unwrap(), Player::default());
    let locale = kalulu_youtube::Locale {
        language: "it".into(),
        country: "IT".into(),
    };
    let youtube = YouTube::new(locale, None);
    let parts = Parts {
        youtube: youtube.clone(),
        data: data.clone(),
        files: LocalFiles::new(data.clone(), "/non/esiste".into()),
        playlists: Playlists::new(youtube.clone(), data.clone()),
        votes: Votes::new(youtube, data.clone(), |_, _| {}),
        deck: Box::new(deck.clone()),
    };
    let scene = start(|path| Remote::with_finder(parts, Box::new(Catalog), path));
    (scene, data, deck)
}

#[test]
fn ricerca() {
    let (s, data, _) = kalulu();
    let found = s
        .call("search_songs", json!({ "query": "Mina", "limit": 2 }))
        .unwrap();
    let first =
        json!({ "video_id": "uno", "title": "Uno", "artists": "Mina", "duration_seconds": 200 });
    assert_eq!(found[0], first);
    assert_eq!(found.as_array().unwrap().len(), 2);
    kalulu_home::filter::block_song(&data, &song("Uno")).unwrap();
    let found = s.call("search_songs", json!({ "query": "Mina" })).unwrap();
    assert_eq!(found[0]["video_id"], "due");
    let missing = s.call("search_songs", json!({ "query": " " })).unwrap_err();
    assert_eq!(missing["error"], "Missing required argument: query");
    assert!(s.call("search_songs", json!({ "query": "giù" })).is_err());
}

#[test]
fn playlist_da_fuori() {
    let (s, data, _) = kalulu();
    let made = s
        .call(
            "create_playlist",
            json!({
                "name": "Mia",
                "tracks": [{ "title": "Uno", "artist": "Mina" }, { "video_id": "abcdefghijk" }],
                "text": "Mina - Due\nNessuno - Niente",
            }),
        )
        .unwrap();
    assert_eq!(made["added_songs"], 3);
    assert_eq!(
        made["unmatched_tracks"],
        json!([{ "title": "Niente", "artist": "Nessuno" }])
    );
    let id = made["playlist"]["playlist_id"].clone();
    let more = json!({ "playlist_id": id, "text": "Mina - Due\nMina - Tre" });
    // "Due" c'era già.
    assert_eq!(s.call("add_to_playlist", more).unwrap()["added_songs"], 1);
    let list = s.call("list_playlists", json!({})).unwrap();
    assert_eq!(
        (&list[0]["name"], &list[0]["song_count"]),
        (&json!("Mia"), &json!(4))
    );
    let songs = s
        .call("get_playlist", json!({ "playlist_id": id }))
        .unwrap();
    let ids: Vec<_> = songs["songs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["video_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["uno", "abcdefghijk", "due", "tre"]);

    let refused = |name, arguments| {
        let error = s.call(name, arguments).unwrap_err()["error"].clone();
        error.as_str().unwrap().to_string()
    };
    assert!(refused("get_playlist", json!({ "playlist_id": "no" })).starts_with("No playlist"));
    assert!(refused("create_playlist", json!({ "name": "x" })).starts_with("No tracks"));
    let nothing = json!({ "name": "x", "text": "Nessuno - Niente" });
    assert!(refused("create_playlist", nothing).starts_with("None of the tracks"));
    let bad = json!({ "name": "x", "tracks": [{ "artist": "Mina" }] });
    assert!(refused("create_playlist", bad).starts_with("Each track"));
    let synced = json!({ "name": "x", "text": "Mina - Uno", "sync_to_youtube": true });
    assert!(refused("create_playlist", synced).starts_with("Sign in"));
    let read_only = kalulu_data::Playlist {
        id: "vista".into(),
        name: "View".into(),
        remote_id: Some("PLremota".into()),
        ..Default::default()
    };
    data.put_playlist(&read_only, None).unwrap();
    let add = json!({ "playlist_id": "vista", "text": "Mina - Uno" });
    assert!(refused("add_to_playlist", add).ends_with("not editable."));
    // Mai aperta: i brani arrivano da YouTube.
    let remote = s
        .call("get_playlist", json!({ "playlist_id": "vista" }))
        .unwrap();
    assert_eq!(remote["playlist"]["song_count"], 3);
}

#[test]
fn riproduzione() {
    let (s, data, deck) = kalulu();
    let idle = s.call("now_playing", json!({})).unwrap();
    let empty =
        json!({ "is_playing": false, "position_seconds": 0, "queue_length": 0, "queue_index": -1 });
    assert_eq!(idle, empty);
    data.create_playlist("Mia", &["Uno", "Due"].map(song))
        .unwrap();
    let id = data.playlists(true).unwrap()[0].id.clone();
    let play = json!({ "playlist_id": id, "shuffle": true });
    assert_eq!(s.call("play", play.clone()).unwrap()["queued_songs"], 2);
    assert!(deck.0.lock().unwrap().shuffle);
    let now = s
        .call("playback_control", json!({ "action": "toggle" }))
        .unwrap();
    let expected = json!({
        "song": { "video_id": "uno", "title": "Uno", "artists": "Mina", "duration_seconds": 200 },
        "is_playing": false, "position_seconds": 61, "duration_seconds": 200,
        "queue_length": 2, "queue_index": 0, "queue_title": "Mia",
    });
    assert_eq!(now, expected);
    assert!(
        s.call("playback_control", json!({ "action": "boh" }))
            .is_err()
    );
    let ids = json!({ "video_ids": ["abcdefghijk", "due", "manca"] });
    assert_eq!(s.call("play", ids.clone()).unwrap()["queued_songs"], 2);
    assert!(s.call("play", json!({})).is_err());
    assert!(s.call("play", json!({ "video_ids": ["manca"] })).is_err());
    deck.0.lock().unwrap().interrupted = true;
    let late = s.call("play", ids).unwrap_err();
    assert!(
        late["error"]
            .as_str()
            .unwrap()
            .starts_with("Playback was changed")
    );
    assert!(s.call("play", play).is_ok());
}
