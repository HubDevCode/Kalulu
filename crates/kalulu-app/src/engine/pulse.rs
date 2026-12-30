//! Un orologio solo per tutto ciò che si muove con la musica: vinile, onda, testo, visualizer, filmati.
//! La finestra si ridisegna intera a ogni cambiamento: se ognuno avesse il suo ritmo i disegni raddoppierebbero.

use super::*;
use std::collections::BTreeMap;
use crate::{Clock, CoverStyle, Look, Lyrics, Show, Sound};

/// Quando c'è qualcosa che si muove in fretta, e quando si vede solo l'onda del brano.
const FAST: Duration = Duration::from_millis(33);
const CALM: Duration = Duration::from_millis(50);
/// Il ritmo di minutaggio e copertine che girano piano.
const SLOW: Duration = Duration::from_millis(200);
/// Lo stesso nell'app minimale: più svelto solo quando c'è un testo da seguire.
const LIGHT: Duration = Duration::from_millis(1000);
const LINES: Duration = Duration::from_millis(250);
const TURNS: f64 = 0.1;
/// Oltre questo tempo, in secondi, si ricomincia: i numeri restano precisi.
const AGAIN: f64 = 36_000.0;

/// Ciò che arriva da altri thread e aspetta il prossimo disegno. Il più nuovo prende il posto del vecchio.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Late {
    Scene,
    Film,
    Artist,
    Canvas,
    Video,
    Tour,
}

type Job = Box<dyn FnOnce(&App)>;

#[derive(Default)]
pub(super) struct Pulse {
    timer: Timer,
    last: Cell<Option<Instant>>,
    told: Cell<Option<Instant>>,
    /// Secondi di musica passati.
    played: Cell<f64>,
    late: RefCell<BTreeMap<Late, Job>>,
}

impl Engine {
    /// Fa una cosa insieme al prossimo disegno, o subito se niente si muove.
    pub(super) fn with_pulse(&self, what: Late, job: impl FnOnce(&App) + 'static) {
        if self.pulse.timer.running() {
            self.pulse.late.borrow_mut().insert(what, Box::new(job));
        } else {
            self.ui(job);
        }
    }

    /// Batte solo mentre suona, e svelto solo se serve.
    pub(super) fn pace_pulse(&self) {
        self.keep_awake();
        let timer = &self.pulse.timer;
        if !self.state.borrow().playing {
            if timer.running() {
                timer.stop();
                self.pulse.last.set(None);
                self.deliver();
            }
            return;
        }
        self.ui(|app| {
            let (nav, player, lyrics) = (app.global::<Nav>(), app.global::<Player>(), app.global::<Lyrics>());
            let fast = nav.get_expanded()
                || (nav.get_cover_seen() && app.global::<Look>().get_cover() == CoverStyle::Vinyl)
                || player.get_canvas_on()
                || app.global::<Show>().get_watched()
                || app.global::<Sound>().get_watched()
                || (lyrics.get_watched() && lyrics.get_synced());
            // A schermo spento basta tenere il conto.
            let asleep = app.global::<Look>().get_asleep();
            let reads = lyrics.get_watched() && lyrics.get_synced();
            let every = if crate::still() { if reads && !asleep { LINES } else { LIGHT } } else if asleep { SLOW } else if fast { FAST } else { CALM };
            if !timer.running() || timer.interval() != every {
                timer.start(TimerMode::Repeated, every, || with(|e| e.beat_once()));
            }
        });
    }

    pub(super) fn beating(&self) -> bool {
        self.pulse.timer.running()
    }

    fn deliver(&self) {
        let jobs = self.pulse.late.take();
        self.ui(|app| jobs.into_values().for_each(|job| job(app)));
    }

    fn beat_once(&self) {
        let (pulse, now) = (&self.pulse, Instant::now());
        let gone = pulse.last.replace(Some(now)).map_or(0.0, |last| (now - last).as_secs_f64().min(0.2));
        let before = pulse.played.get();
        let played = (before + gone) % AGAIN;
        pulse.played.set(played);
        self.deliver();
        let mut seen = true;
        self.ui(|app| {
            seen = app.window().is_visible() && !app.global::<Look>().get_asleep();
            if seen && !crate::still() {
                let clock = app.global::<Clock>();
                clock.set_ms((played * 1000.0) as i32);
                if (played / TURNS) as u32 != (before / TURNS) as u32 {
                    clock.set_slow(((played / TURNS).floor() * TURNS * 1000.0) as i32);
                }
            }
        });
        if seen {
            self.show_frame();
        }
        if pulse.told.get().is_none_or(|t| now - t >= if crate::still() { LIGHT - LINES / 2 } else { SLOW }) {
            pulse.told.set(Some(now));
            self.show_position();
            self.pace_pulse();
        }
    }
}
