//! Le stesse pagine con un Chromium vero, senza finestre e con un profilo che sparisce.
//! `CHROMIUM=brave cargo test -p kalulu-token --lib real -- --ignored --nocapture --test-threads 1`

use super::*;
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, channel};

struct Pipe {
    input: Rc<RefCell<ChildStdin>>,
    session: String,
}

impl Wire for Pipe {
    fn call(&self, id: u32, method: &str, params: Value) {
        let message = json!({ "id": id, "method": method, "params": params, "sessionId": self.session });
        write!(self.input.borrow_mut(), "{message}\0").unwrap();
    }
}

struct Browser {
    child: Child,
    input: Rc<RefCell<ChildStdin>>,
    from: Receiver<Value>,
    session: String,
    _profile: tempfile::TempDir,
}

impl Drop for Browser {
    fn drop(&mut self) {
        // Così chiude anche i processi suoi.
        write!(self.input.borrow_mut(), "{}\0", json!({ "id": 0, "method": "Browser.close" })).ok();
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            if self.child.try_wait().ok().flatten().is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

impl Browser {
    fn open() -> Self {
        let program = std::env::var("CHROMIUM").expect("CHROMIUM dice quale browser");
        let profile = tempfile::tempdir().unwrap();
        // Chromium parla sui canali 3 e 4: glieli sistema la shell.
        let mut child = Command::new("sh")
            .args(["-c", r#"exec "$@" 3<&0 4>&1 >/dev/null 2>&1 </dev/null"#, "sh", &program, "--headless=new", "--remote-debugging-pipe", "--no-first-run", "--mute-audio"])
            .arg(format!("--user-data-dir={}", profile.path().display()))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = Rc::new(RefCell::new(child.stdin.take().unwrap()));
        let output = BufReader::new(child.stdout.take().unwrap());
        let (sender, from) = channel();
        std::thread::spawn(move || {
            for message in output.split(0).map_while(Result::ok) {
                sender.send(serde_json::from_slice(&message).unwrap()).ok();
            }
        });
        let mut this = Self { child, input, from, session: String::new(), _profile: profile };
        let target = this.ask("Target.createTarget", json!({ "url": "about:blank" }))["targetId"].clone();
        let session = this.ask("Target.attachToTarget", json!({ "targetId": target, "flatten": true }));
        this.session = session["sessionId"].as_str().unwrap().into();
        this
    }

    fn ask(&self, method: &str, params: Value) -> Value {
        write!(self.input.borrow_mut(), "{}\0", json!({ "id": 9_999_999, "method": method, "params": params })).unwrap();
        loop {
            let mut answer = self.from.recv_timeout(Duration::from_secs(20)).unwrap();
            if answer["id"] == 9_999_999 {
                return answer["result"].take();
            }
        }
    }

    fn wire(&self) -> Pipe {
        Pipe { input: self.input.clone(), session: self.session.clone() }
    }

    /// Fa girare la pagina finché `done` non è contento, o per `seconds`.
    fn turn(&self, page: &mut dyn Page, seconds: f64, mut done: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs_f64(seconds);
        while Instant::now() < end && !done() {
            if let Ok(mut message) = self.from.recv_timeout(Duration::from_millis(30)) {
                match (message["id"].as_u64(), message["method"].as_str().map(String::from)) {
                    (Some(id), _) => page.news(News::Answer(id as u32, message.get_mut("result").map(Value::take))),
                    (_, Some(name)) => page.news(News::Event(name, message["params"].take())),
                    _ => {}
                }
            }
            page.tick();
        }
    }
}

type Seens = Rc<RefCell<Vec<Seen>>>;

fn visit(browser: &Browser, site: &str) -> (Visit<Pipe>, Seens) {
    let seen = Seens::default();
    let mine = seen.clone();
    let goal = Goal { start: site.into(), home: site.into(), proof: &[] };
    let mut page = Visit::new(browser.wire(), goal, move |what| mine.borrow_mut().push(what));
    page.start();
    (page, seen)
}

/// Un sito di questo computer che risponde sempre così.
fn serve(answer: String) -> String {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let site = format!("http://{}/", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in server.incoming() {
            let mut stream = stream.unwrap();
            std::io::Read::read(&mut stream, &mut [0; 4096]).ok();
            stream.write_all(answer.as_bytes()).ok();
        }
    });
    site
}

fn html(body: &str) -> String {
    format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
}

fn order(page: &mut Visit<Pipe>, line: Value) {
    page.news(News::Line(line.to_string()));
}

fn last_picture(seen: &Seens) -> Option<(u32, u32, Vec<u8>)> {
    seen.borrow().iter().rev().find_map(|s| match s {
        Seen::Frame { width, height, pixels } => Some((*width, *height, pixels.clone())),
        _ => None,
    })
}

#[test]
#[ignore = "vuole un Chromium"]
fn the_picture_follows_the_window() {
    let browser = Browser::open();
    let site = serve(html("<body style='margin:0;background:#0a0'><div style='width:50px;height:50px;background:#00f'></div>"));
    let (mut page, seen) = visit(&browser, &site);
    for (width, height, zoom) in [(412, 780, 1.0), (700, 500, 1.0), (824, 1200, 2.0), (515, 975, 1.25)] {
        order(&mut page, json!({ "size": [width, height, zoom] }));
        browser.turn(&mut page, 5.0, || last_picture(&seen).is_some_and(|(w, h, _)| (w, h) == (width, height)));
        browser.turn(&mut page, 0.5, || false);
        let (w, h, pixels) = last_picture(&seen).unwrap();
        assert_eq!((w, h), (width, height), "zoom {zoom}");
        let at = |x: usize, y: usize| pixels[(y * w as usize + x) * 3..][..3].to_vec();
        let blue = (50.0 * zoom) as usize - 6;
        assert!(at(blue, blue)[2] > 200 && at(blue, blue)[1] < 60, "zoom {zoom}: {:?}", at(blue, blue));
        // Ferma, la pagina non si fotografa in continuazione.
        let before = seen.borrow().len();
        browser.turn(&mut page, 1.0, || false);
        assert!(seen.borrow().len() - before <= 2, "zoom {zoom}: {}", seen.borrow().len() - before);
        assert!(at(blue + 12, blue + 12)[1] > 120, "zoom {zoom}: {:?}", at(blue + 12, blue + 12));
    }
    assert!(seen.borrow().contains(&Seen::Place(site)));
}

/// Le stesse mosse della prova con WebKit in `tests/pagina.rs`.
#[test]
#[ignore = "vuole un Chromium"]
fn mouse_and_keys_work() {
    let browser = Browser::open();
    let site = serve(html("<body style='margin:0;height:5000px'><input style='position:absolute;left:100px;top:100px;width:200px'><script>onscroll=()=>{document.title='giù';navigator.clipboard ? navigator.clipboard.writeText('sceso '+scrollY) : 0}</script>"));
    let (mut page, seen) = visit(&browser, &site);
    let copied = || seen.borrow().iter().rev().find_map(|s| if let Seen::Copied(t) = s { Some(t.clone()) } else { None });
    order(&mut page, json!({ "size": [824, 1560, 2.0] }));
    order(&mut page, json!({ "focus": [] }));
    browser.turn(&mut page, 2.0, || false);
    for what in ["down", "up"] {
        order(&mut page, json!({ what: [240, 220] }));
    }
    let press = |page: &mut Visit<Pipe>, value: u32, held: u32| {
        order(page, json!({ "key": [value, held, 1] }));
        order(page, json!({ "key": [value, held, 0] }));
        browser.turn(page, 0.03, || false);
    };
    "provax@è".chars().for_each(|c| press(&mut page, c as u32, 0));
    let (left, home, end, backspace, delete) = (0xff51, 0xff50, 0xff57, 0xff08, 0xffff);
    for value in [backspace, backspace, backspace, home, delete, end, left, backspace] {
        press(&mut page, value, 0);
    }
    order(&mut page, json!({ "paste": "«ì»" }));
    press(&mut page, 'a' as u32, 4);
    press(&mut page, 'c' as u32, 4);
    browser.turn(&mut page, 3.0, || copied().is_some());
    assert_eq!(copied().as_deref(), Some("ro«ì»a"));
    order(&mut page, json!({ "wheel": [100, 600, 0, 1] }));
    browser.turn(&mut page, 3.0, || copied().is_some_and(|t| t.starts_with("sceso")));
    assert!(copied().unwrap().starts_with("sceso"), "{:?}", copied());
}

#[test]
#[ignore = "vuole un Chromium"]
fn the_way_back_reaches_us() {
    const BACK: &str = "kalulu-auth://discord/callback?code=a%2Bb&state=c";
    let browser = Browser::open();
    let site = serve(html(&format!("<script>setTimeout(function() {{ window.location = '{BACK}' }}, 300)</script>")));
    let (mut page, seen) = visit(&browser, &site);
    browser.turn(&mut page, 5.0, || seen.borrow().contains(&Seen::Returned(BACK.into())));
    assert!(seen.borrow().contains(&Seen::Returned(BACK.into())), "{}", seen.borrow().len());
}

/// Nessun account: si guarda solo che le pagine vere si aprano. `PAGINE=cartella` ne salva le immagini.
#[test]
#[ignore = "vuole un Chromium e la rete"]
fn the_real_sites_open() {
    for (site, host) in [(crate::sites::GOOGLE, "https://accounts.google.com/"), (SPOTIFY, "https://accounts.spotify.com/")] {
        let browser = Browser::open();
        let (mut page, seen) = visit(&browser, site.start.to_str().unwrap());
        browser.turn(&mut page, 8.0, || false);
        let (width, height, pixels) = last_picture(&seen).unwrap();
        if let Ok(folder) = std::env::var("PAGINE") {
            let name = host.trim_start_matches("https://").trim_end_matches('/');
            std::fs::write(format!("{folder}/{name}.ppm"), [format!("P6 {width} {height} 255\n").as_bytes(), &pixels].concat()).unwrap();
        }
        let place = seen.borrow().iter().rev().find_map(|s| if let Seen::Place(p) = s { Some(p.clone()) } else { None });
        assert!(place.as_deref().is_some_and(|p| p.starts_with(host)), "{place:?}");
        assert!(pixels.chunks_exact(3).any(|p| p != &pixels[..3]));
    }
}

/// La sfida di YouTube con una pagina di Chromium: gli stessi passi di `PageTokens`, col browser di Windows.
#[test]
#[ignore = "vuole un Chromium e la rete"]
fn the_hidden_page_answers() {
    let browser = Browser::open();
    let (answers, mine) = (Rc::new(RefCell::new(Vec::new())), Rc::new(RefCell::new(0)));
    let heard = answers.clone();
    let agent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36";
    let mut page = Hidden::new(browser.wire(), agent, move |value| heard.borrow_mut().push(value));
    page.start();
    let mut ask = |script: &str| {
        page.news(News::Line(json!(script).to_string()));
        *mine.borrow_mut() += 1;
        browser.turn(&mut page, 15.0, || answers.borrow().len() >= *mine.borrow());
        answers.borrow().last().cloned().unwrap_or_default()
    };
    assert_eq!(ask("typeof runBotGuard + location.host"), json!({ "value": "functionwww.youtube.com" }));
    assert_eq!(ask("new Function('return 1 + 1')()"), json!({ "value": "2" }));
    assert_eq!(ask("navigator.userAgent"), json!({ "value": agent }));
    assert_eq!(ask("navigator.userAgentData.platform + navigator.userAgentData.brands.length"), json!({ "value": "Windows3" }));
    assert_eq!(ask("throw new Error('no')"), json!({ "error": "script fallito" }));
}

/// Fa da pagina nascosta per la prova qui sotto, che lo lancia al posto di `kalulu-token`.
#[test]
#[ignore = "la lancia un'altra prova"]
fn hidden_page_for_the_next() {
    let browser = Browser::open();
    let mut page = Hidden::new(browser.wire(), &std::env::var("AGENTE").unwrap(), |value| println!("\n{value}"));
    let (sender, lines) = channel();
    std::thread::spawn(move || std::io::stdin().lines().map_while(Result::ok).for_each(|line| drop(sender.send(line))));
    page.start();
    loop {
        match lines.try_recv() {
            Ok(line) => page.news(News::Line(line)),
            Err(std::sync::mpsc::TryRecvError::Empty) => browser.turn(&mut page, 0.05, || false),
            Err(_) => return,
        }
    }
}

/// Un token vero fatto con Chromium, dalla sfida alla fine.
#[test]
#[ignore = "vuole un Chromium e la rete"]
fn youtube_accepts_the_page() {
    use crate::PageTokens;
    use kalulu_youtube::{Locale, TokenProvider, YouTube};
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let program = folder.path().join("pagina");
    let test = std::env::current_exe().unwrap();
    let script = format!("#!/bin/sh\nAGENTE=\"$2\" exec '{}' --ignored --exact --nocapture chromium::tests::real::hidden_page_for_the_next\n", test.display());
    std::fs::write(&program, script).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let youtube = YouTube::new(Locale::system(), None);
    youtube.warm();
    let visitor = (0..100).find_map(|_| {
        std::thread::sleep(Duration::from_millis(100));
        youtube.visitor()
    });
    let made = PageTokens::new(program).mint("dQw4w9WgXcQ", &visitor.expect("nessun visitatore")).unwrap();
    println!("{} e {} caratteri", made.player.len(), made.media.len());
    assert!(made.player.len() > 80 && made.media.len() > 80);
}
