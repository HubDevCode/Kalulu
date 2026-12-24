//! La pagina di accesso vera, senza finestre e senza account.

use kalulu_token::{Browser, Seen};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

/// Apre, scrive nel campo se `text` c'è, e dice dove si è e l'ultima immagine.
fn visit(site: &str, text: &str, seconds: u64) -> (String, u32, u32, Vec<u8>) {
    let (sender, seen) = channel();
    let page = Browser::open_with(env!("CARGO_BIN_EXE_kalulu-token").into(), site, move |what| drop(sender.send(what))).unwrap();
    page.resize(412.0, 780.0, 1.0);
    page.focus();
    let (start, mut place, mut last, mut typed) = (Instant::now(), String::new(), None, false);
    while start.elapsed() < Duration::from_secs(seconds) {
        if start.elapsed() > Duration::from_secs(10) && !typed {
            typed = true;
            for c in text.chars() {
                page.key(c as u32, 0, true);
                page.key(c as u32, 0, false);
            }
        }
        match seen.recv_timeout(Duration::from_millis(200)) {
            Ok(Seen::Frame { width, height, pixels }) => last = Some((width, height, pixels)),
            Ok(Seen::Place(now)) => place = now,
            Ok(other) => panic!("{site}: {other:?}"),
            Err(_) => {}
        }
    }
    let (width, height, pixels) = last.expect("nessuna immagine");
    if let Ok(folder) = std::env::var("PAGINE") {
        let name: String = site.trim_start_matches("https://").replace('/', "-").chars().take(60).collect();
        std::fs::write(format!("{folder}/{name}.ppm"), [format!("P6 {width} {height} 255\n").as_bytes(), &pixels].concat()).unwrap();
    }
    (place, width, height, pixels)
}

fn check(site: &str, host: &str) {
    let (place, width, height, pixels) = visit(site, "prova", 16);
    println!("{site}: {width}x{height}");
    assert!(place.starts_with(host), "{place}");
    assert_eq!((width, height), (412, 780));
    // Una pagina disegnata non è tutta di un colore.
    assert!(pixels.chunks_exact(3).any(|p| p != &pixels[..3]));
}

#[test]
#[ignore = "usa la rete e WebKit"]
fn google() {
    check("google", "https://accounts.google.com/");
}

#[test]
#[ignore = "usa la rete e WebKit"]
fn spotify() {
    check("spotify", "https://accounts.spotify.com/");
}

#[test]
#[ignore = "usa la rete e WebKit"]
fn any_page() {
    check("https://www.last.fm/join", "https://www.last.fm/");
}

/// `PAGINA=https://… PAGINE=cartella` ne salva l'immagine, per guardarla.
#[test]
#[ignore = "vuole un indirizzo"]
fn look_at() {
    if let Ok(site) = std::env::var("PAGINA") {
        println!("{site} → {}", visit(&site, "", std::env::var("SECONDI").ok().and_then(|s| s.parse().ok()).unwrap_or(45)).0);
    }
}

/// La finestra cambia misura appena aperta: l'immagine deve seguirla anche se la pagina sta ferma.
#[test]
#[ignore = "usa la rete e WebKit"]
fn the_picture_follows_the_window() {
    let (sender, seen) = channel();
    let page = Browser::open_with(env!("CARGO_BIN_EXE_kalulu-token").into(), "https://sonosphere.fm/join", move |what| drop(sender.send(what))).unwrap();
    page.focus();
    let mut last = (0, 0);
    let mut drain = |ms| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            if let Ok(Seen::Frame { width, height, pixels }) = seen.recv_timeout(Duration::from_millis(20)) {
                last = (width, height);
                if let Ok(folder) = std::env::var("PAGINE") {
                    std::fs::write(format!("{folder}/misura.ppm"), [format!("P6 {width} {height} 255\n").as_bytes(), &pixels].concat()).unwrap();
                }
            }
        }
        last
    };
    page.resize(560.0, 780.0, 1.0);
    println!("{:?}", drain(60));
    page.resize(412.0, 796.0, 1.0);
    println!("{:?}", drain(7000));
    assert_eq!(drain(10), (412, 796));
    page.resize(700.0, 500.0, 1.0);
    assert_eq!(drain(1500), (700, 500));
    page.resize(412.0, 796.0, 1.0);
    assert_eq!(drain(1500), (412, 796));
}

/// Cancella, frecce, Canc e scorciatoie: quello che resta nel campo si legge copiandolo.
#[test]
#[ignore = "usa la rete e WebKit"]
fn editing_keys_work() {
    let (left, home, backspace, delete) = (0xff51, 0xff50, 0xff08, 0xffff);
    let (sender, seen) = channel();
    let page = Browser::open_with(env!("CARGO_BIN_EXE_kalulu-token").into(), "google", move |what| drop(sender.send(what))).unwrap();
    page.resize(412.0, 780.0, 1.0);
    page.focus();
    std::thread::sleep(Duration::from_secs(9));
    let press = |value: u32, state: u32| {
        page.key(value, state, true);
        page.key(value, state, false);
        std::thread::sleep(Duration::from_millis(30));
    };
    "provax@è".chars().for_each(|c| press(c as u32, 0));
    // provax@è → provax → prova → rova → rov|a → roa
    [backspace, backspace, backspace, home, delete].into_iter().for_each(|k| press(k, 0));
    press(0xff57, 0);
    [left, backspace].into_iter().for_each(|k| press(k, 0));
    press('a' as u32, 4);
    press('c' as u32, 4);
    let copied = std::iter::from_fn(|| seen.recv_timeout(Duration::from_secs(3)).ok()).find_map(|what| match what {
        Seen::Copied(text) => Some(text),
        _ => None,
    });
    assert_eq!(copied.as_deref(), Some("roa"));
}

/// Un sito che rimanda a `kalulu-auth://`, come fa Discord dopo il consenso: dal server e dalla pagina.
#[test]
#[ignore = "vuole WebKit"]
fn the_way_back_reaches_us() {
    use std::io::{Read, Write};
    const BACK: &str = "kalulu-auth://discord/callback?code=a%2Bb&state=c";
    let body = format!("<script>setTimeout(function() {{ window.location = '{BACK}' }}, 300)</script>");
    let page = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    let moved = format!("HTTP/1.1 302 Found\r\nLocation: {BACK}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    for answer in [page, moved] {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let site = format!("http://{}/", server.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in server.incoming() {
                let mut stream = stream.unwrap();
                stream.read(&mut [0; 4096]).ok();
                stream.write_all(answer.as_bytes()).ok();
            }
        });
        let (sender, seen) = channel();
        let _page = Browser::open_with(env!("CARGO_BIN_EXE_kalulu-token").into(), &site, move |what| drop(sender.send(what))).unwrap();
        let end = Instant::now() + Duration::from_secs(8);
        let returned = std::iter::from_fn(|| seen.recv_timeout(end.saturating_duration_since(Instant::now())).ok()).find_map(|what| match what {
            Seen::Returned(address) => Some(address),
            _ => None,
        });
        assert_eq!(returned.as_deref(), Some(BACK));
    }
}
