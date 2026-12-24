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
    app.global::<Nav>().on_buzz(|| {
        ask("buzz", "");
    });
    app.global::<crate::Tilt>().on_watch(|on| {
        ask("tilt", if on { "1" } else { "" });
        if !on {
            with(|e| e.lean(0.0, 0.0));
        }
    });
    on("tilt", |now| {
        let Some((x, y)) = now.split_once(' ').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))) else { return };
        on_screen(move |e| e.lean(x, y));
    });
    // Java ha deciso che è ora: tolta dalle app recenti e niente da suonare, o si vuole così.
    on("quit", |_| {
        slint::invoke_from_event_loop(|| slint::quit_event_loop().unwrap_or(())).ok();
    });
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

// Si guarda anche mentre le impostazioni si stanno scrivendo: se ne tiene una copia.
thread_local!(static AWAKE: Cell<i32> = const { Cell::new(0) });

/// Le scelte che toccano ad Android.
pub(super) fn explain(phone: &accounts::Phone) {
    AWAKE.set(phone.awake);
    let say = json!({ "stop": phone.stop_on_close, "like": phone.like_first, "bluetooth": phone.bluetooth, "mute": phone.pause_on_mute });
    ask("choices", &say.to_string());
    ask("icon", &phone.icon);
}

/// Un dito sullo schermo.
pub fn touched() {
    with(|e| e.ui(|app| app.global::<Nav>().set_touches(app.global::<Nav>().get_touches().wrapping_add(1))));
}

/// Kalulu si vede o no. Quando non si vede testi, onde e filmati si fermano.
pub fn seen(now: bool) {
    with(|e| {
        e.ui(|app| app.global::<Look>().set_asleep(!now));
        e.pace_pulse();
        // Quando non si vede Android può chiudere tutto senza dirlo.
        if !now {
            e.saved.borrow_mut().choices.was_playing = e.state.borrow().playing;
            e.save_session();
            e.save_settings();
        }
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
    /// Avanti e indietro dalla notifica e dalle cuffie: negli episodi spostano, se lo si è scelto.
    fn skip_from_outside(&self, by: i64) {
        let podcast = self.state.borrow().song.as_ref().is_some_and(yt::Song::is_podcast);
        let choices = &self.saved.borrow().choices;
        if podcast && choices.podcast_skip {
            let to = self.player.position().ms as i64 + by * i64::from(choices.seek_seconds) * 1000;
            self.player.seek(to.max(0) as u64);
        } else if by > 0 {
            self.player.next();
        } else {
            self.player.previous();
        }
    }

    /// Lo schermo resta acceso col player aperto, se si è scelto così.
    pub(super) fn keep_awake(&self) {
        thread_local!(static LAST: Cell<bool> = const { Cell::new(false) });
        let mode = AWAKE.get();
        let playing = self.state.borrow().playing;
        self.ui(|app| {
            let nav = app.global::<Nav>();
            let on = nav.get_expanded() && !app.global::<Look>().get_asleep() && playing && (app.global::<Player>().get_video_on() || mode & (if nav.get_lyrics() { 2 } else { 1 }) != 0);
            if LAST.replace(on) != on {
                ask("awake", if on { "1" } else { "" });
            }
        });
    }

    /// Un comando dalla notifica, dalla schermata di blocco o dalle cuffie: vale sempre per ciò che suona qui.
    fn obey(&self, order: &str) {
        match order {
            "play" => self.player.resume(),
            "pause" => self.player.pause(),
            "next" => self.skip_from_outside(1),
            "previous" => self.skip_from_outside(-1),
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

    /// Di quanti gradi è inclinato il telefono.
    fn lean(&self, x: f32, y: f32) {
        self.ui(|app| {
            let tilt = app.global::<crate::Tilt>();
            tilt.set_x(x);
            tilt.set_y(y);
        });
    }

    /// Il tasto Indietro chiude ciò che sta più in alto; dalla Home si esce, e la musica continua.
    fn step_back(self: &Rc<Self>) {
        let Some(app) = self.app.upgrade() else { return };
        let (nav, prefs, recap) = (app.global::<Nav>(), app.global::<crate::Prefs>(), app.global::<Recap>());
        let cinema = app.global::<crate::Cinema>();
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
        } else if cinema.get_open() {
            if cinema.get_aside() == crate::Aside::None {
                cinema.invoke_leave();
            } else {
                cinema.set_aside(crate::Aside::None);
            }
        } else if app.global::<crate::Tilt>().get_open() {
            app.global::<crate::Tilt>().set_open(false);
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
