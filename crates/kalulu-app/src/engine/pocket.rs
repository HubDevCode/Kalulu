//! Ciò che sul telefono arriva da fuori: Indietro, link, permessi, comandi della notifica e delle cuffie.

use super::*;
use kalulu_phone::{ask, on};
use serde_json::json;
use std::sync::mpsc::{Receiver, RecvTimeoutError};

/// Che cosa si dice ad Android di ciò che suona.
#[derive(Clone, PartialEq)]
struct Shown {
    song: yt::Song,
    playing: bool,
    waiting: bool,
    duration: u64,
    liked: bool,
}

pub(super) fn connect(app: &App) {
    app.global::<Look>().set_phone(true);
    on("back", |_| on_screen(|e| e.step_back()));
    on("link", |link| called(Some(link.into())));
    on("media", |order| {
        let order = order.to_owned();
        on_screen(move |e| e.obey(&order));
    });
    on("permission", |news| {
        let news = news.to_owned();
        on_screen(move |e| match news.as_str() {
            "microphone:ok" => e.recognize(),
            "microphone:no" => e.toast("Senza il microfono non posso ascoltare"),
            "music:ok" => e.reopen_local(),
            "music:no" => e.toast("Senza permesso non vedo la musica del telefono"),
            _ => {}
        });
    });
}

/// Kalulu si vede o no. Quando non si vede testi, onde e filmati si fermano.
pub fn seen(now: bool) {
    with(|e| {
        e.ui(|app| app.global::<Look>().set_asleep(!now));
        e.pace_pulse();
    });
}

/// Vero se si può già; altrimenti lo si chiede e la risposta arriva a `connect`.
pub(super) fn allowed(permission: &str) -> bool {
    !ask("permission", permission).is_empty()
}

/// Racconta ad Android che cosa suona, finché c'è il player.
pub(super) fn follow(player: sound::Player, data: Data) {
    let events = player.subscribe();
    std::thread::spawn(move || tell(&player, &data, &events));
}

fn tell(player: &sound::Player, data: &Data, events: &Receiver<Event>) {
    let mut last: Option<Shown> = None;
    // A che punto Android crede di essere, e da quando.
    let (mut at, mut since) = (0, Instant::now());
    let mut asked = false;
    loop {
        match events.recv_timeout(Duration::from_secs(1)) {
            // Se ne arrivano tanti insieme basta l'ultimo.
            Ok(_) => while events.try_recv().is_ok() {},
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let state = player.state();
        let Some(song) = state.song.clone() else { continue };
        let position = player.position();
        let now = Shown {
            liked: data.is_liked(&song.id).unwrap_or(false),
            song,
            playing: state.playing,
            waiting: state.playing && matches!(state.status, Status::Loading | Status::Buffering | Status::Reconnecting),
            duration: position.duration_ms.max(state.duration_ms),
        };
        let believed = if last.as_ref().is_some_and(|l| l.playing && !l.waiting) { at + since.elapsed().as_millis() as u64 } else { at };
        if last.as_ref() == Some(&now) && believed.abs_diff(position.ms) < 1500 {
            continue;
        }
        if now.playing && !asked {
            asked = true;
            allowed("notifications");
        }
        let cover = now.song.thumbnail.as_deref().map(|c| crate::covers::sized(c, 720)).unwrap_or_default();
        ask(
            "now",
            &json!({
                "title": now.song.title, "artist": now.song.artist_names(), "album": now.song.album.as_ref().map_or("", |a| &a.name),
                "cover": cover.strip_prefix("file://").unwrap_or(&cover), "duration": now.duration, "position": position.ms,
                "playing": now.playing, "waiting": now.waiting, "liked": now.liked,
            })
            .to_string(),
        );
        (at, since) = (position.ms, Instant::now());
        last = Some(now);
    }
}

impl Engine {
    /// Un comando dalla notifica, dalla schermata di blocco o dalle cuffie: vale sempre per ciò che suona qui.
    fn obey(&self, order: &str) {
        match order {
            "play" => self.player.resume(),
            "pause" => self.player.pause(),
            "next" => self.player.next(),
            "previous" => self.player.previous(),
            "like" => {
                let song = self.state.borrow().song.clone();
                if let Some(song) = song {
                    self.like(&song);
                }
            }
            _ => {
                if let Some(ms) = order.strip_prefix("seek:").and_then(|ms| ms.parse().ok()) {
                    self.player.seek(ms);
                }
            }
        }
    }

    /// Il tasto Indietro chiude ciò che sta più in alto; dalla Home si esce, e la musica continua.
    fn step_back(self: &Rc<Self>) {
        let Some(app) = self.app.upgrade() else { return };
        let (nav, prefs, recap) = (app.global::<Nav>(), app.global::<crate::Prefs>(), app.global::<Recap>());
        if app.global::<Site>().get_open() {
            app.global::<Site>().invoke_leave();
        } else if nav.get_dialog() != Dialog::None {
            nav.set_dialog(Dialog::None);
        } else if app.global::<crate::Show>().get_full() {
            self.set_show(false);
        } else if prefs.get_open() && !prefs.get_asking().is_empty() {
            prefs.set_asking(SharedString::new());
        } else if prefs.get_open() && !prefs.get_opened().is_empty() {
            prefs.set_opened(SharedString::new());
        } else if prefs.get_open() {
            self.prefs_back();
        } else if recap.get_open() {
            recap.set_open(false);
            recap.invoke_turned();
        } else if nav.get_setup() {
            if nav.get_setup_step() > 0 {
                nav.set_setup_step(nav.get_setup_step() - 1);
            } else {
                ask("background", "");
            }
        } else if nav.get_menu() {
            nav.set_menu(false);
        } else if nav.get_expanded() {
            if nav.get_text_tools() {
                nav.set_text_tools(false);
            } else if nav.get_queue() {
                nav.set_queue(false);
            } else if nav.get_lyrics() {
                nav.set_lyrics(false);
            } else {
                nav.set_expanded(false);
            }
        } else if nav.get_drawer() {
            nav.set_drawer(false);
        } else if nav.get_page() != Page::Home {
            nav.invoke_back();
        } else {
            ask("background", "");
        }
    }

    /// Il permesso è arrivato mentre si guardava la musica del telefono: la si legge adesso.
    fn reopen_local(self: &Rc<Self>) {
        self.ui(|app| {
            let nav = app.global::<Nav>();
            let item = nav.get_item();
            if nav.get_page() == Page::Collection && item.song.id == places::LOCAL {
                self.open(&item);
            }
        });
    }
}
