//! Il visualizer in tempo reale: ascolta ciò che esce dalle casse e aggiorna i tratti.

use super::pulse::Late;
use super::*;
use crate::Show;
use crate::visualizer::{self, FRAME, Look, PALETTES, STYLES, Scene};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::sync::mpsc::{Sender, channel};

/// Trenta scene al secondo: di più scalda il computer e non si vede.
const EVERY_SCENE: Duration = Duration::from_millis(33);
/// Il lato più lungo dell'immagine: di più scalda il computer e su forme così morbide non si vede.
const WIDEST: f32 = 800.0;

/// Una scena da disegnare. Senza suono si ridisegna quella di prima.
struct Job {
    sound: Option<(Vec<f32>, f32)>,
    look: Look,
    room: (f32, f32),
    scale: f32,
}

/// Una cassa, un basso e qualche nota: il suono finto dell'anteprima, che non si sente.
fn beat(at: f32) -> Vec<f32> {
    use std::f32::consts::TAU;
    (0..FRAME)
        .map(|i| {
            let t = at + i as f32 / 48_000.0;
            let (kick, off) = (t % 0.5, (t + 0.25) % 0.5);
            let note = [220.0, 277.2, 329.6, 440.0][(t * 4.0) as usize % 4];
            0.7 * (-kick * 9.0).exp() * (TAU * 58.0 * t).sin()
                + 0.25 * (TAU * 110.0 * t).sin() * (0.6 + 0.4 * (t * 1.7).sin())
                + 0.2 * (-(t % 0.25) * 8.0).exp() * ((TAU * note * t).sin() + 0.5 * (TAU * note * 3.0 * t).sin())
                + 0.1 * (-off * 30.0).exp() * (TAU * 6_300.0 * t).sin()
        })
        .collect()
}

pub(super) struct Theatre {
    /// Chi disegna, in un thread suo: la finestra riceve solo l'immagine pronta.
    painter: RefCell<Option<Sender<Job>>>,
    /// Sta ancora disegnando: la scena dopo aspetta.
    busy: Arc<AtomicBool>,
    room: Cell<(f32, f32)>,
    timer: Timer,
    last: Cell<Option<Instant>>,
    bass: Cell<f32>,
    /// Com'era la finestra prima del visualizer.
    was_full: Cell<bool>,
    began: Instant,
}

impl Default for Theatre {
    fn default() -> Self {
        Self {
            painter: Default::default(),
            busy: Default::default(),
            room: Default::default(),
            timer: Default::default(),
            last: Default::default(),
            bass: Default::default(),
            was_full: Default::default(),
            began: Instant::now(),
        }
    }
}

/// Una scena pronta: immagine, bassi e raggio della copertina.
struct Drawn(SharedPixelBuffer<Rgba8Pixel>, f32, f32);

fn paint(scene: &Scene, look: &Look, (w, h): (f32, f32), scale: f32) -> Option<Drawn> {
    let picture = visualizer::render(scene, look, w, h, scale)?;
    Some(Drawn(SharedPixelBuffer::clone_from_slice(picture.data(), picture.width(), picture.height()), scene.bass, scene.core(w, h)))
}

fn painter(busy: Arc<AtomicBool>) -> Sender<Job> {
    let (sender, jobs) = channel::<Job>();
    std::thread::spawn(move || {
        let mut scene = Scene::default();
        for job in jobs {
            if let Some((sound, seconds)) = &job.sound {
                scene.step(sound, *seconds);
            }
            let drawn = paint(&scene, &job.look, job.room, job.scale);
            let busy = busy.clone();
            on_screen(move |e| {
                busy.store(false, Relaxed);
                if let Some(drawn) = drawn {
                    e.theatre.bass.set(drawn.1);
                    e.with_pulse(Late::Scene, |app| show_drawn(app, drawn));
                }
            });
        }
    });
    sender
}

pub(super) fn name_scenes(app: &App) {
    let show = app.global::<Show>();
    show.set_styles(list(STYLES.map(|s| tr(s).into()).to_vec()));
    show.set_palettes(list(PALETTES.map(|s| tr(s).into()).to_vec()));
}

pub(super) fn connect(app: &App) {
    name_scenes(app);
    let show = app.global::<Show>();
    show.on_room(|w, h| {
        with(|e| {
            e.theatre.room.set((w, h));
            e.draw_show();
        })
    });
    show.on_changed_look(|| {
        with(|e| {
            e.ui(|app| {
                let show = app.global::<Show>();
                let c = &mut e.saved.borrow_mut().choices;
                (c.show_style, c.show_palette) = (show.get_style(), show.get_palette());
                (c.show_cover, c.show_dust, c.show_power) = (show.get_cover(), show.get_dust(), show.get_power());
            });
            e.draw_show();
            e.save_settings();
        })
    });
    show.on_set_full(|on| with(|e| e.set_show(on)));
}

impl Engine {
    /// Il visualizer prende tutto lo schermo e poi rimette la finestra com'era.
    pub(super) fn set_show(&self, on: bool) {
        if on && self.minimal() {
            return self.tell_minimal();
        }
        self.ui(|app| {
            let show = app.global::<Show>();
            if show.get_full() == on {
                return;
            }
            if on {
                self.theatre.was_full.set(app.window().is_fullscreen());
            }
            show.set_full(on);
            self.set_full(on || self.theatre.was_full.get());
        });
    }

    pub(super) fn fill_show(&self, app: &App) {
        let saved = self.saved.borrow();
        let (c, show) = (&saved.choices, app.global::<Show>());
        show.set_style(c.show_style.clamp(0, STYLES.len() as i32 - 1));
        show.set_palette(c.show_palette.clamp(0, PALETTES.len() as i32 - 1));
        show.set_cover(c.show_cover);
        show.set_dust(c.show_dust);
        show.set_power(c.show_power.clamp(0.5, 1.5));
    }

    /// Accende le scene solo mentre si guardano. In pausa finiscono di spegnersi e poi si fermano.
    pub(super) fn pace_show(&self) {
        self.ui(|app| {
            let show = app.global::<Show>();
            let timer = &self.theatre.timer;
            if !show.get_watched() {
                timer.stop();
                return;
            }
            if !timer.running() {
                self.theatre.last.set(None);
                timer.start(TimerMode::Repeated, EVERY_SCENE, || with(|e| e.show_scene()));
            }
        });
    }

    fn show_scene(&self) {
        // Se il computer non ci sta dietro si salta una scena, senza rallentare la finestra.
        if self.theatre.busy.load(Relaxed) {
            return;
        }
        let now = Instant::now();
        let gone = self.theatre.last.replace(Some(now)).map_or(0.016, |last| (now - last).as_secs_f32().min(0.1));
        // Nella configurazione iniziale non suona ancora niente: la scena balla su un ritmo inventato.
        let sample = self.app.upgrade().is_some_and(|app| app.global::<Nav>().get_setup());
        let playing = self.state.borrow().playing || sample;
        let sound = if self.state.borrow().playing { self.player.spectrum().recent(FRAME) } else if sample { beat(self.theatre.began.elapsed().as_secs_f32()) } else { Vec::new() };
        self.order_scene(Some((sound, gone)));
        if !playing && self.theatre.bass.get() < 0.002 {
            self.theatre.timer.stop();
        }
    }

    pub(super) fn draw_show(&self) {
        self.order_scene(None);
    }

    fn order_scene(&self, sound: Option<(Vec<f32>, f32)>) {
        let room = self.theatre.room.get();
        self.ui(|app| {
            let scale = app.window().scale_factor().min(WIDEST / room.0.max(room.1).max(1.0)).min(1.0);
            let mut painter = self.theatre.painter.borrow_mut();
            let painter = painter.get_or_insert_with(|| painter_of(&self.theatre));
            self.theatre.busy.store(painter.send(Job { sound, look: look(app), room, scale }).is_ok(), Relaxed);
        });
    }
}

fn painter_of(theatre: &Theatre) -> Sender<Job> {
    painter(theatre.busy.clone())
}

/// Stile e colori scelti adesso.
fn look(app: &App) -> Look {
    let (show, theme) = (app.global::<Show>(), app.global::<Theme>());
    let rgb = |c: Color| {
        // Sul fondo nero i colori scuri del tema chiaro non si vedrebbero.
        let c = if c.to_hsva().value < 0.7 { c.brighter(0.8) } else { c };
        [c.red(), c.green(), c.blue()]
    };
    let cover = [rgb(theme.get_primary()), rgb(theme.get_tertiary()), [255, 255, 255]];
    let colors = visualizer::palette(show.get_palette().max(0) as usize, cover);
    Look { style: show.get_style().max(0) as usize, colors, dust: show.get_dust(), power: show.get_power() }
}

fn show_drawn(app: &App, Drawn(pixels, _, core): Drawn) {
    let show = app.global::<Show>();
    show.set_scene(Image::from_rgba8_premultiplied(pixels));
    // Barre, onda e montagne riempiono tutto: lì la copertina coprirebbe la scena.
    let holds = show.get_cover() && matches!(show.get_style(), 0 | 1 | 4);
    show.set_core(if holds { core * 1.94 } else { 0.0 });
}

/// Una scena subito, per le schermate.
pub(crate) fn draw(app: &App, scene: &Scene, w: f32, h: f32) {
    if let Some(drawn) = paint(scene, &look(app), (w, h), 1.0) {
        show_drawn(app, drawn);
    }
}
