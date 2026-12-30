//! Ciò che sul telefono arriva da fuori: Indietro, link, permessi, comandi della notifica e delle cuffie.

use kalulu_lang::tr;
use super::*;
use kalulu_phone::{ask, on};
use serde_json::json;
use std::sync::Mutex;
use std::sync::atomic::AtomicI64;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};

/// A chi vanno i comandi che arrivano da fuori: devono valere anche se la finestra non c'è o è ferma.
static ORDERS: Mutex<Option<Sender<String>>> = Mutex::new(None);
/// In quanti passi va il volume dell'altro dispositivo, coi tasti del telefono. Lo sa anche `Playing.java`.
const VOLUME_STEPS: u64 = 25;
/// Ogni quanto si guarda l'altro dispositivo mentre suona lui: non avvisa quando cambia.
const GLANCE: Duration = Duration::from_millis(500);
/// Di quanti millisecondi spostano avanti e indietro negli episodi; zero se cambiano episodio.
static LEAP: AtomicI64 = AtomicI64::new(0);
/// Quanto si aspetta prima di dire che non c'è più niente: una coda vuota può essere solo un cambio di coda.
const EMPTY: Duration = Duration::from_millis(1500);
/// Da quanto l'audio deve essere fermo per fermare anche l'orologio di Android.
const STUCK: Duration = Duration::from_secs(3);

/// Che cosa si dice ad Android di ciò che suona.
#[derive(Clone, PartialEq)]
struct Shown {
    song: yt::Song,
    playing: bool,
    waiting: bool,
    duration: u64,
    liked: bool,
    /// Suona l'altro dispositivo, a questo volume.
    remote: Option<u64>,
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
        if forward(order) {
            return;
        }
        let order = order.to_owned();
        on_screen(move |e| match order.as_str() {
            "like" => {
                // Con la finestra ferma lo stato dell'app può essere indietro.
                let there = e.deck.remote().and_then(|p| p.queue.current().map(|t| t.song()));
                let song = there.or_else(|| e.state.borrow().song.clone());
                if let Some(song) = song {
                    e.like(&song);
                }
            }
            // Il player non era ancora pronto.
            order => {
                forward(order);
            }
        });
    });
    on("permission", |news| {
        let news = news.to_owned();
        on_screen(move |e| match news.as_str() {
            "microphone:ok" => e.recognize(),
            "microphone:no" => e.toast(tr("I can't listen without the microphone")),
            "camera:ok" => e.scan(),
            "camera:no" => e.scan_failed(tr("Without the camera you can still choose an image with the code")),
            "music:ok" => e.reopen_local(),
            "music:no" => e.toast(tr("I can't see the music on your phone without permission")),
            _ => {}
        });
    });
}

// Si guarda anche mentre le impostazioni si stanno scrivendo: se ne tiene una copia.
thread_local!(static AWAKE: Cell<i32> = const { Cell::new(0) });

/// Le scelte che toccano ad Android.
pub(super) fn explain(phone: &accounts::Phone) {
    AWAKE.set(phone.awake);
    let say = json!({ "channel": tr("Now playing"), "stop": phone.stop_on_close, "like": phone.like_first, "bluetooth": phone.bluetooth, "mute": phone.pause_on_mute });
    ask("choices", &say.to_string());
    ask("icon", &phone.icon);
}

/// Lo schermo va svelto solo se c'è qualcosa che si muove: a sessanta consuma meno.
pub(super) fn calm(on: bool) {
    std::thread::spawn(move || ask("calm", if on { "1" } else { "" }));
}

/// Un dito sullo schermo.
#[cfg(target_os = "android")]
pub fn touched() {
    with(|e| e.ui(|app| app.global::<Nav>().set_touches(app.global::<Nav>().get_touches().wrapping_add(1))));
}

/// Kalulu si vede o no. Quando non si vede testi, onde e filmati si fermano.
pub fn seen(now: bool) {
    with(|e| {
        e.ui(|app| app.global::<Look>().set_asleep(!now));
        e.pace_pulse();
        e.scan_seen(now);
        // Gli annunci degli altri dispositivi in rete.
        std::thread::spawn(move || kalulu_phone::ask("listen", if now { "on" } else { "off" }));
        if now && e.deck.connect.state().enabled {
            e.deck.connect.search_again();
        }
        if now {
            e.resume_update();
            e.covers.borrow_mut().revive();
        }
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

/// Racconta ad Android che cosa si ascolta, qui o sull'altro dispositivo, e ne esegue i comandi.
pub(super) fn follow(deck: devices::Deck, player: &sound::Player, data: Data) {
    let events = player.subscribe();
    let (orders, all) = channel::<String>();
    ORDERS.lock().unwrap_or_else(|e| e.into_inner()).replace(orders);
    // Un comando all'altro dispositivo aspetta una risposta: Java non deve aspettarla.
    let (hand, here) = (deck.clone(), player.clone());
    std::thread::spawn(move || all.into_iter().for_each(|order| obey(&hand, &here, &order)));
    let player = player.clone();
    std::thread::spawn(move || tell(&deck, &player, &data, &events));
}

/// Passa un comando a chi suona. Falso se tocca al resto dell'app, o se il player non è ancora pronto.
fn forward(order: &str) -> bool {
    let known = matches!(order, "play" | "pause" | "next" | "previous") || order.starts_with("seek:") || order.starts_with("volume:");
    known && ORDERS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|orders| orders.send(order.into()).is_ok())
}

/// Un comando dalla notifica, dalla schermata di blocco o dalle cuffie: vale per ciò che si ascolta, qui o altrove.
fn obey(deck: &devices::Deck, player: &sound::Player, order: &str) {
    let remote = deck.remote();
    let song = match &remote {
        Some(playback) => playback.queue.current().map(|t| t.song()),
        None => player.state().song.clone(),
    };
    // Negli episodi avanti e indietro spostano, se lo si è scelto.
    let leap = Some(LEAP.load(Relaxed)).filter(|ms| *ms > 0 && song.as_ref().is_some_and(yt::Song::is_podcast));
    let seek = |ms: u64| if remote.is_some() { deck.seek(ms) } else { player.seek(ms) };
    let shift = |by: i64| seek((deck.position().ms as i64 + by).max(0) as u64);
    let number = |prefix: &str| order.strip_prefix(prefix).and_then(|n| n.parse::<u64>().ok());
    match (order, leap) {
        ("next", Some(ms)) => shift(ms),
        ("previous", Some(ms)) => shift(-ms),
        ("play", _) if remote.is_some() => deck.resume(),
        ("pause", _) if remote.is_some() => deck.pause(),
        ("next", None) if remote.is_some() => deck.next(),
        ("previous", None) if remote.is_some() => deck.previous(),
        ("play", _) => player.resume(),
        ("pause", _) => player.pause(),
        ("next", None) => player.next(),
        ("previous", None) => player.previous(),
        _ => match (number("seek:"), number("volume:")) {
            (Some(ms), _) => seek(ms),
            // Quello del telefono lo regola Android.
            (_, Some(step)) if remote.is_some() => deck.set_volume(step.min(VOLUME_STEPS) as f32 / VOLUME_STEPS as f32),
            _ => {}
        },
    }
}

/// Quanto spostano avanti e indietro negli episodi.
pub(super) fn leap(choices: &accounts::Choices) {
    LEAP.store(if choices.podcast_skip { i64::from(choices.seek_seconds) * 1000 } else { 0 }, Relaxed);
}

fn tell(deck: &devices::Deck, player: &sound::Player, data: &Data, events: &Receiver<Event>) {
    let (mut ears, mut remote) = (devices::Heard::default(), false);
    let mut last: Option<Shown> = None;
    // A che punto Android crede di essere, e da quando.
    let (mut at, mut since) = (0, Instant::now());
    let mut asked = false;
    let mut empty: Option<Instant> = None;
    // L'ultima volta che l'audio è andato avanti, e dov'era.
    let (mut heard, mut moved) = (0, Instant::now());
    loop {
        match events.recv_timeout(if remote { GLANCE } else { Duration::from_secs(1) }) {
            // Se ne arrivano tanti insieme basta l'ultimo.
            Ok(_) => while events.try_recv().is_ok() {},
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let state;
        (state, remote) = ears.now(deck.remote(), player.state());
        let Some(song) = state.song.clone() else {
            // Non c'è più niente da suonare: senza dirlo Android mostrerebbe per sempre l'ultimo brano che va avanti.
            if last.is_some() && empty.get_or_insert_with(Instant::now).elapsed() >= EMPTY {
                ask("now", "{}");
                (last, at) = (None, 0);
            }
            continue;
        };
        empty = None;
        let position = deck.position();
        if position.ms != heard || !state.playing {
            (heard, moved) = (position.ms, Instant::now());
        }
        let playing = state.playing && !matches!(state.status, Status::Stopped | Status::Failed(_));
        let now = Shown {
            liked: data.is_liked(&song.id).unwrap_or(false),
            song,
            playing,
            waiting: playing && (moved.elapsed() >= STUCK || matches!(state.status, Status::Loading | Status::Buffering | Status::Reconnecting)),
            duration: position.duration_ms.max(state.duration_ms),
            remote: remote.then(|| (state.volume.clamp(0.0, 1.0) * VOLUME_STEPS as f32).round() as u64),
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
                "id": now.song.id, "title": now.song.title, "artist": now.song.artist_names(), "album": now.song.album.as_ref().map_or("", |a| &a.name),
                "cover": cover.strip_prefix("file://").unwrap_or(&cover), "duration": now.duration, "position": position.ms,
                "playing": now.playing, "waiting": now.waiting, "liked": now.liked,
                "remote": now.remote.is_some(), "volume": now.remote,
            })
            .to_string(),
        );
        (at, since) = (position.ms, Instant::now());
        last = Some(now);
    }
}

impl Engine {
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

    /// Di quanti gradi è inclinato il telefono.
    fn lean(&self, x: f32, y: f32) {
        self.ui(|app| {
            let tilt = app.global::<crate::Tilt>();
            tilt.set_x(x);
            tilt.set_y(y);
        });
    }

    /// Dalla Home si esce, e la musica continua.
    fn step_back(self: &Rc<Self>) {
        if !self.close_top() {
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
