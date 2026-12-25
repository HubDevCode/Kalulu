//! Una pagina di Chromium guidata con gli stessi messaggi dei suoi strumenti di sviluppo (CDP): immagini,
//! clic, tasti e cookie. Chi la apre davvero è `webview.rs`; qui non c'è niente di Windows, così si può
//! provare anche con un altro Chromium.

use kalulu_lang::tr;
use crate::Seen;
use crate::messages::{RETURN, SAME_WINDOW, proven};
use base64::Engine as _;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const HIDDEN_PAGE: &str = "https://www.youtube.com/robots.txt";
const SCRIPT: &str = include_str!("pagina.js");
/// Ogni quanto si guarda se si è entrati.
const LOOK: Duration = Duration::from_millis(700);
/// Dopo un cambio di misura l'immagine nuova arriva da sola; altrimenti la si chiede.
const PATIENCE: Duration = Duration::from_millis(600);
/// Dove la pagina lascia un testo copiato. Passarci a guardare, invece di farselo dire da Chromium, evita
/// `Runtime.enable`: i siti se ne accorgono e possono rifiutare l'accesso.
const COPY: &str = "window[Symbol.for('copiato')]";
/// Ogni quanto ci si passa.
const COLLECT: Duration = Duration::from_millis(300);

/// Ciò che succede alla pagina.
pub(crate) enum News {
    /// Una riga di chi ci ha lanciato.
    Line(String),
    Event(String, Value),
    /// La risposta a una richiesta; `None` se è andata male.
    Answer(u32, Option<Value>),
    /// Un indirizzo che la pagina voleva aprire ed è per Kalulu.
    #[cfg(windows)]
    Returned(String),
}

/// La strada per arrivare alla pagina. Le risposte tornano come [`News::Answer`].
pub(crate) trait Wire {
    fn call(&self, id: u32, method: &str, params: Value);
    /// La finestra, per chi ne ha una.
    fn resize(&self, _width: i32, _height: i32) {}
}

/// Una pagina che va avanti finché qualcuno la fa girare.
pub(crate) trait Page {
    fn start(&mut self);
    fn news(&mut self, news: News);
    fn tick(&mut self) {}
}

struct Line<W> {
    wire: W,
    last: u32,
}

impl<W: Wire> Line<W> {
    fn call(&mut self, method: &str, params: Value) -> u32 {
        self.last += 1;
        self.wire.call(self.last, method, params);
        self.last
    }
}

/// La pagina nascosta dei token: uno script per riga, una risposta per riga.
pub(crate) struct Hidden<W> {
    line: Line<W>,
    agent: String,
    answer: Box<dyn FnMut(Value)>,
    /// La richiesta che carica `pagina.js`, e se ha già finito.
    script: Option<u32>,
    loaded: bool,
    waiting: Vec<String>,
}

impl<W: Wire> Hidden<W> {
    pub(crate) fn new(wire: W, agent: &str, answer: impl FnMut(Value) + 'static) -> Self {
        Self { line: Line { wire, last: 0 }, agent: agent.into(), answer: Box::new(answer), script: None, loaded: false, waiting: Vec::new() }
    }

    fn evaluate(&mut self, script: &str) -> u32 {
        self.line.call("Runtime.evaluate", json!({ "expression": script, "returnByValue": true }))
    }
}

/// Il browser che si dice di essere, detto in tutti i modi in cui un sito lo può chiedere.
fn agent_override(agent: &str) -> Value {
    let version = agent.split_once("Chrome/").and_then(|(_, rest)| rest.split('.').next()).unwrap_or("136");
    let brands = |full: &str| json!([{ "brand": "Chromium", "version": full }, { "brand": "Google Chrome", "version": full }, { "brand": "Not.A/Brand", "version": "99" }]);
    json!({
        "userAgent": agent,
        "userAgentMetadata": {
            "brands": brands(version), "fullVersionList": brands(&format!("{version}.0.0.0")),
            "platform": "Windows", "platformVersion": "10.0.0", "architecture": "x86", "bitness": "64", "model": "", "mobile": false
        }
    })
}

impl<W: Wire> Page for Hidden<W> {
    fn start(&mut self) {
        self.line.call("Page.enable", json!({}));
        let agent = agent_override(&self.agent);
        self.line.call("Emulation.setUserAgentOverride", agent);
        self.line.call("Page.navigate", json!({ "url": HIDDEN_PAGE }));
    }

    fn news(&mut self, news: News) {
        match news {
            News::Line(line) => match serde_json::from_str::<String>(&line) {
                Ok(script) if self.loaded => drop(self.evaluate(&script)),
                Ok(script) => self.waiting.push(script),
                Err(_) => (self.answer)(json!({ "error": tr("invalid line") })),
            },
            News::Event(name, _) if name == "Page.loadEventFired" && self.script.is_none() => self.script = Some(self.evaluate(SCRIPT)),
            News::Answer(id, _) if Some(id) == self.script => {
                self.loaded = true;
                for script in std::mem::take(&mut self.waiting) {
                    self.evaluate(&script);
                }
            }
            News::Answer(_, answer) if self.loaded => {
                let result = answer.filter(|a| a["exceptionDetails"].is_null()).map(|mut a| a["result"]["value"].take());
                (self.answer)(match result {
                    Some(Value::String(text)) => json!({ "value": text }),
                    Some(value) => json!({ "value": value.to_string() }),
                    None => json!({ "error": "script fallito" }),
                });
            }
            _ => {}
        }
    }
}

/// Dove si va e che cosa prova di essere entrati.
pub(crate) struct Goal {
    pub(crate) start: String,
    pub(crate) home: String,
    pub(crate) proof: &'static [&'static str],
}

/// Che cosa si era chiesto.
enum Asked {
    Cookies,
    Copied,
    Picture,
}

/// Il sito dove si entra.
pub(crate) struct Visit<W> {
    line: Line<W>,
    goal: Goal,
    seen: Box<dyn FnMut(Seen)>,
    asked: HashMap<u32, Asked>,
    frame: Option<String>,
    place: String,
    looked: Instant,
    collected: Instant,
    /// Punti veri dello schermo, e quanti ce n'è per ogni punto della pagina.
    size: (u32, u32),
    zoom: f64,
    /// Da quando si aspetta un'immagine della misura giusta.
    late: Option<Instant>,
    /// Si sta aspettando una fotografia, e intanto la pagina è cambiata ancora.
    shooting: bool,
    again: bool,
    /// L'ultima immagine arrivata da sola, com'era.
    drawn: String,
}

impl<W: Wire> Visit<W> {
    pub(crate) fn new(wire: W, goal: Goal, seen: impl FnMut(Seen) + 'static) -> Self {
        Self {
            line: Line { wire, last: 0 },
            goal,
            seen: Box::new(seen),
            asked: HashMap::new(),
            frame: None,
            place: String::new(),
            looked: Instant::now(),
            collected: Instant::now(),
            size: (480, 720),
            zoom: 1.0,
            late: None,
            shooting: false,
            again: false,
            drawn: String::new(),
        }
    }

    fn arrived(&mut self, address: &str) {
        if self.place != address {
            self.place = address.into();
            (self.seen)(Seen::Place(address.into()));
        }
    }

    fn resize(&mut self, width: f64, height: f64, zoom: f64) {
        let side = |n: f64| (n as u32).clamp(100, 4000);
        self.size = (side(width), side(height));
        self.zoom = zoom.clamp(0.5, 4.0);
        let (width, height) = self.size;
        self.line.wire.resize(width as i32, height as i32);
        let page = |n: u32| (f64::from(n) / self.zoom).round() as u32;
        let shape = json!({ "width": page(width), "height": page(height), "deviceScaleFactor": self.zoom, "mobile": false });
        self.line.call("Emulation.setDeviceMetricsOverride", shape);
        self.line.call("Page.stopScreencast", json!({}));
        self.line.call("Page.startScreencast", json!({ "format": "jpeg", "quality": 92, "maxWidth": width, "maxHeight": height }));
        self.late = Some(Instant::now());
    }

    /// Chiede una fotografia della pagina, una alla volta.
    fn shoot(&mut self) {
        self.again = std::mem::replace(&mut self.shooting, true);
        if !self.again {
            let id = self.line.call("Page.captureScreenshot", json!({ "format": "jpeg", "quality": 92 }));
            self.asked.insert(id, Asked::Picture);
        }
    }

    /// La pagina è cambiata. Se è ingrandita l'immagine che arriva è in punti suoi, non dello schermo:
    /// vale solo come avviso.
    fn changed(&mut self, data: &Value) {
        // Anche fotografarla la ridisegna, uguale: non è un cambiamento.
        let data = data.as_str().unwrap_or_default();
        if self.drawn == data && self.late.is_none() {
            return;
        }
        self.drawn = data.into();
        if self.zoom == 1.0 { self.picture(data) } else { self.shoot() }
    }

    fn picture(&mut self, data: &str) {
        let bytes = base64::engine::general_purpose::STANDARD.decode(data).unwrap_or_default();
        let Ok(picture) = image::load_from_memory(&bytes) else { return };
        let picture = picture.into_rgb8();
        let (width, height) = picture.dimensions();
        // Un punto in più o in meno viene dagli arrotondamenti.
        let near = |a: u32, b: u32| a.abs_diff(b) <= 2;
        if near(width, self.size.0) && near(height, self.size.1) {
            self.late = None;
        }
        (self.seen)(Seen::Frame { width, height, pixels: picture.into_raw() });
    }

    fn mouse(&mut self, kind: &str, x: f64, y: f64, held: bool) {
        let button = if kind == "mouseMoved" && !held { "none" } else { "left" };
        self.line.call(
            "Input.dispatchMouseEvent",
            json!({ "type": kind, "x": x / self.zoom, "y": y / self.zoom, "button": button, "buttons": i32::from(held), "clickCount": i32::from(kind != "mouseMoved") }),
        );
    }

    fn order(&mut self, line: &str) {
        let Ok(order) = serde_json::from_str::<Value>(line) else { return };
        let Some((name, value)) = order.as_object().and_then(|o| o.iter().next()) else { return };
        let n = |i: usize| value[i].as_f64().unwrap_or_default();
        match name.as_str() {
            "size" => self.resize(n(0), n(1), n(2)),
            "focus" => drop(self.line.call("Emulation.setFocusEmulationEnabled", json!({ "enabled": true }))),
            "move" => self.mouse("mouseMoved", n(0), n(1), n(2) > 0.0),
            "down" => self.mouse("mousePressed", n(0), n(1), true),
            "up" => self.mouse("mouseReleased", n(0), n(1), false),
            "wheel" => {
                // Gli scatti arrivano contati come fa WebKit, che li fa più lunghi se la pagina è alta.
                let step = f64::from(self.size.1).powf(2.0 / 3.0) / self.zoom;
                let place = (n(0) / self.zoom, n(1) / self.zoom);
                self.line.call("Input.dispatchMouseEvent", json!({ "type": "mouseWheel", "x": place.0, "y": place.1, "deltaX": n(2) * step, "deltaY": n(3) * step }));
            }
            "key" => {
                if let Some(key) = key(n(0) as u32, n(1) as u32, n(2) > 0.0) {
                    self.line.call("Input.dispatchKeyEvent", key);
                }
            }
            "paste" => drop(self.line.call("Input.insertText", json!({ "text": value.as_str().unwrap_or_default() }))),
            "back" => drop(self.line.call("Runtime.evaluate", json!({ "expression": "history.back()" }))),
            "reload" => drop(self.line.call("Page.reload", json!({}))),
            _ => {}
        }
    }

    fn event(&mut self, name: &str, value: &Value) {
        match name {
            "Page.screencastFrame" => {
                self.line.call("Page.screencastFrameAck", json!({ "sessionId": value["sessionId"] }));
                self.changed(&value["data"]);
            }
            "Page.frameNavigated" if value["frame"]["parentId"].is_null() => {
                self.frame = value["frame"]["id"].as_str().map(String::from);
                self.arrived(value["frame"]["url"].as_str().unwrap_or_default());
            }
            "Page.navigatedWithinDocument" if value["frameId"].as_str() == self.frame.as_deref() => {
                self.arrived(value["url"].as_str().unwrap_or_default());
            }
            "Page.frameRequestedNavigation" => {
                let address = value["url"].as_str().unwrap_or_default();
                if address.starts_with(RETURN) {
                    (self.seen)(Seen::Returned(address.into()));
                }
            }
            _ => {}
        }
    }
}

impl<W: Wire> Page for Visit<W> {
    fn start(&mut self) {
        for domain in ["Page.enable", "Network.enable"] {
            self.line.call(domain, json!({}));
        }
        let script = SAME_WINDOW.replace("window.webkit.messageHandlers.kalulu.postMessage(String(text))", &format!("{COPY} = String(text)"));
        self.line.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": script }));
        self.line.call("Emulation.setFocusEmulationEnabled", json!({ "enabled": true }));
        let (width, height) = self.size;
        self.resize(f64::from(width), f64::from(height), self.zoom);
        self.line.call("Page.navigate", json!({ "url": self.goal.start }));
    }

    fn news(&mut self, news: News) {
        match news {
            News::Line(line) => self.order(&line),
            News::Event(name, value) => self.event(&name, &value),
            #[cfg(windows)]
            News::Returned(address) => (self.seen)(Seen::Returned(address)),
            News::Answer(id, answer) => match (self.asked.remove(&id), answer) {
                (Some(Asked::Picture), answer) => {
                    self.shooting = false;
                    if let Some(answer) = answer {
                        self.picture(answer["data"].as_str().unwrap_or_default());
                    }
                    if self.again {
                        self.shoot();
                    }
                }
                (Some(Asked::Copied), Some(answer)) => {
                    if let Some(text) = answer["result"]["value"].as_str() {
                        (self.seen)(Seen::Copied(text.into()));
                    }
                }
                (Some(Asked::Cookies), Some(answer)) => {
                    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
                    let found: Vec<_> = answer["cookies"].as_array().into_iter().flatten().map(|c| (text(&c["name"]), text(&c["value"]))).collect();
                    if let Some(cookie) = proven(&found, self.goal.proof) {
                        (self.seen)(Seen::Cookie(cookie));
                    }
                }
                _ => {}
            },
        }
    }

    fn tick(&mut self) {
        if !self.goal.proof.is_empty() && self.looked.elapsed() >= LOOK && self.place.starts_with(&self.goal.home) {
            self.looked = Instant::now();
            let id = self.line.call("Network.getCookies", json!({ "urls": [self.goal.home] }));
            self.asked.insert(id, Asked::Cookies);
        }
        if self.collected.elapsed() >= COLLECT {
            self.collected = Instant::now();
            let script = format!("(function() {{ var text = {COPY}; delete {COPY}; return text; }})()");
            let id = self.line.call("Runtime.evaluate", json!({ "expression": script, "returnByValue": true }));
            self.asked.insert(id, Asked::Copied);
        }
        if self.late.is_some_and(|since| since.elapsed() >= PATIENCE) {
            self.late = Some(Instant::now());
            self.shoot();
        }
    }
}

/// Un tasto col suo codice di X11 come lo vuole Chromium; `held`: 1 Maiusc, 4 Ctrl, 8 Alt.
fn key(value: u32, held: u32, down: bool) -> Option<Value> {
    let (mut shift, mut ctrl, mut alt) = (held & 1 != 0, held & 4 != 0, held & 8 != 0);
    let special = match value {
        0xff08 => Some(("Backspace", 8)),
        0xff09 => Some(("Tab", 9)),
        0xfe20 => {
            shift = true;
            Some(("Tab", 9))
        }
        0xff0d => Some(("Enter", 13)),
        0xff50 => Some(("Home", 36)),
        0xff51 => Some(("ArrowLeft", 37)),
        0xff52 => Some(("ArrowUp", 38)),
        0xff53 => Some(("ArrowRight", 39)),
        0xff54 => Some(("ArrowDown", 40)),
        0xff55 => Some(("PageUp", 33)),
        0xff56 => Some(("PageDown", 34)),
        0xff57 => Some(("End", 35)),
        0xffff => Some(("Delete", 46)),
        _ => None,
    };
    let (name, code, text) = match special {
        Some((name, code)) => (name.to_string(), code, if code == 13 { "\r".into() } else { String::new() }),
        None => {
            let c = char::from_u32(if value >= 0x0100_0000 { value - 0x0100_0000 } else { value }).filter(|c| !c.is_control())?;
            // Su Windows AltGr arriva come Ctrl e Alt insieme: è un carattere, non una scorciatoia.
            if ctrl && alt {
                (ctrl, alt) = (false, false);
            }
            let code = if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() as u32 } else { 0 };
            (c.to_string(), code, if ctrl || alt { String::new() } else { c.to_string() })
        }
    };
    let kind = match (down, text.is_empty()) {
        (false, _) => "keyUp",
        (true, true) => "rawKeyDown",
        (true, false) => "keyDown",
    };
    let mut event = json!({
        "type": kind, "key": name, "windowsVirtualKeyCode": code,
        "modifiers": u32::from(alt) + 2 * u32::from(ctrl) + 8 * u32::from(shift)
    });
    if kind == "keyDown" {
        event["text"] = text.into();
    }
    Some(event)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sites::SPOTIFY;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default, Clone)]
    struct Notes(Rc<RefCell<Vec<(u32, String, Value)>>>);

    impl Wire for Notes {
        fn call(&self, id: u32, method: &str, params: Value) {
            self.0.borrow_mut().push((id, method.into(), params));
        }
    }

    #[test]
    fn keys_become_those_of_chromium() {
        let a = key('a' as u32, 0, true).unwrap();
        assert_eq!((&a["type"], &a["text"], &a["windowsVirtualKeyCode"], &a["modifiers"]), (&json!("keyDown"), &json!("a"), &json!(65), &json!(0)));
        let copy = key('c' as u32, 4, true).unwrap();
        assert_eq!((&copy["type"], &copy["text"], &copy["modifiers"]), (&json!("rawKeyDown"), &Value::Null, &json!(2)));
        // AltGr + ò
        let at = key('@' as u32, 12, true).unwrap();
        assert_eq!((&at["text"], &at["modifiers"]), (&json!("@"), &json!(0)));
        assert_eq!(key(0x0100_20ac, 0, true).unwrap()["text"], "€");
        assert_eq!(key(0xff0d, 0, true).unwrap()["text"], "\r");
        assert_eq!(key(0xfe20, 0, true).unwrap()["modifiers"], 8);
        assert_eq!(key(0xff08, 0, false).unwrap()["type"], "keyUp");
        assert_eq!(key(0x1b, 0, true), None);
    }

    #[test]
    fn the_cookie_is_read_only_at_home() {
        let (notes, seen) = (Notes::default(), Rc::new(RefCell::new(Vec::new())));
        let heard = seen.clone();
        let goal = Goal { start: "https://accounts.spotify.com/".into(), home: "https://open.spotify.com/".into(), proof: SPOTIFY.proof };
        let mut page = Visit::new(notes.clone(), goal, move |what| heard.borrow_mut().push(what));
        let asked = || notes.0.borrow().iter().rev().find(|(_, method, _)| method == "Network.getCookies").map(|(id, ..)| *id);
        page.looked -= LOOK;
        page.news(News::Event("Page.frameNavigated".into(), json!({ "frame": { "id": "1", "url": "https://accounts.spotify.com/" } })));
        page.tick();
        assert_eq!(asked(), None);
        page.news(News::Event("Page.frameNavigated".into(), json!({ "frame": { "id": "2", "parentId": "1", "url": "https://open.spotify.com/" } })));
        page.tick();
        assert_eq!(asked(), None);
        page.news(News::Event("Page.frameNavigated".into(), json!({ "frame": { "id": "1", "url": "https://open.spotify.com/" } })));
        page.tick();
        page.news(News::Answer(asked().unwrap(), Some(json!({ "cookies": [{ "name": "sp_t", "value": "1" }, { "name": "sp_dc", "value": "abc" }] }))));
        assert_eq!(seen.borrow().last(), Some(&Seen::Cookie("sp_t=1; sp_dc=abc".into())));
    }

    #[cfg(target_os = "linux")]
    mod real;
}
