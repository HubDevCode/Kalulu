//! Le stesse pagine sul telefono: le apre la WebView di Android, da `Page.java` e `Site.java`.

use crate::sites::{GOOGLE, SPOTIFY};
use crate::{ANSWER_LIMIT, Made, Seen};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::sync::OnceLock;

const SCRIPT: &str = include_str!("pagina.js");

pub(crate) fn agent() -> String {
    static AGENT: OnceLock<String> = OnceLock::new();
    AGENT.get_or_init(|| kalulu_phone::ask("agent", "")).clone()
}

/// La pagina nascosta: ce n'è una sola alla volta.
pub(crate) struct Page(Receiver<Value>);

impl Page {
    pub(crate) fn open(_: &Path) -> Made<Self> {
        let (sender, answers) = channel();
        kalulu_phone::on("page", move |answer| {
            sender.send(serde_json::from_str(answer).unwrap_or_default()).ok();
        });
        if kalulu_phone::ask("page-open", SCRIPT).is_empty() {
            return Err("Kalulu è chiuso".into());
        }
        Ok(Self(answers))
    }

    pub(crate) fn evaluate(&mut self, script: &str) -> Made<String> {
        kalulu_phone::ask("page-run", script);
        let answer = self.0.recv_timeout(ANSWER_LIMIT).map_err(|_| "la pagina nascosta non risponde")?;
        answer["value"].as_str().map(String::from).ok_or_else(|| "errore nella pagina nascosta".into())
    }

    pub(crate) fn impossible(&mut self) -> bool {
        false
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        kalulu_phone::ask("page-close", "");
    }
}

/// Un sito vero sopra a Kalulu. Buttandolo via si chiude.
pub struct Browser(());

impl Browser {
    /// Apre `google`, `spotify` o un indirizzo https. `seen` viene chiamata da un altro thread.
    pub fn open(site: &str, seen: impl Fn(Seen) + Send + Sync + 'static) -> Option<Self> {
        let order = match site {
            "google" | "spotify" => {
                let (site, title) = if site == "google" { (GOOGLE, "Accedi a YouTube Music") } else { (SPOTIFY, "Accedi a Spotify") };
                json!({ "title": title, "start": site.start.to_str().ok()?, "home": site.home.to_str().ok()?, "proof": site.proof })
            }
            _ if site.starts_with("https://discord.com/") => json!({ "title": "Accedi a Discord", "start": site, "returns": true }),
            _ if site.starts_with("https://") => json!({ "title": "Pagina web", "start": site }),
            _ => return None,
        };
        kalulu_phone::on("site", move |news| {
            let (what, text) = news.split_once(':').unwrap_or((news, ""));
            seen(match what {
                "place" => Seen::Place(text.into()),
                "returned" => Seen::Returned(text.into()),
                "cookie" => Seen::Cookie(text.into()),
                "left" => Seen::Left,
                _ => Seen::Closed,
            });
        });
        (!kalulu_phone::ask("site-open", &order.to_string()).is_empty()).then_some(Self(()))
    }

    // Il resto lo fa la pagina da sola: la si tocca davvero, non se ne vede un'immagine.

    pub fn resize(&self, _: f32, _: f32, _: f32) {}
    pub fn focus(&self) {}
    pub fn moved(&self, _: f32, _: f32, _: bool) {}
    pub fn pressed(&self, _: f32, _: f32) {}
    pub fn released(&self, _: f32, _: f32) {}
    pub fn wheel(&self, _: f32, _: f32, _: f32, _: f32) {}
    pub fn key(&self, _: u32, _: u32, _: bool) {}
    pub fn paste(&self, _: &str) {}
    pub fn back(&self) {}
    pub fn reload(&self) {}
}

impl Drop for Browser {
    fn drop(&mut self) {
        kalulu_phone::ask("site-close", "");
    }
}
