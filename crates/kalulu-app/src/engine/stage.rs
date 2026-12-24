//! Il visualizer in tempo reale: ascolta ciò che esce dalle casse e aggiorna i tratti.

use super::*;
use crate::visualizer::{self, FRAME, PALETTES, STYLES, Scene, Stroke};
use crate::{Show, Trace};

/// Nel riquadro bastano trenta scene al secondo, a tutto schermo ne servono sessanta.
const SMALL_FRAME: Duration = Duration::from_millis(33);
const FULL_FRAME: Duration = Duration::from_millis(16);

pub(super) struct Theatre {
    scene: RefCell<Scene>,
    traces: Rc<VecModel<Trace>>,
    room: Cell<(f32, f32)>,
    timer: Timer,
    last: Cell<Option<Instant>>,
    /// Com'era la finestra prima del visualizer.
    was_full: Cell<bool>,
}

impl Default for Theatre {
    fn default() -> Self {
        Self {
            scene: Default::default(),
            traces: Rc::new(VecModel::default()),
            room: Default::default(),
            timer: Default::default(),
            last: Default::default(),
            was_full: Default::default(),
        }
    }
}

pub(super) fn trace(stroke: Stroke) -> Trace {
    let [r, g, b] = stroke.color;
    Trace { path: stroke.path.into(), color: Color::from_argb_f32(stroke.alpha, f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0), width: stroke.width }
}

pub(super) fn connect(app: &App) {
    let show = app.global::<Show>();
    show.set_styles(list(STYLES.map(SharedString::from).to_vec()));
    show.set_palettes(list(PALETTES.map(SharedString::from).to_vec()));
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
        show.set_traces(self.theatre.traces.clone().into());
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
            let every = if show.get_full() { FULL_FRAME } else { SMALL_FRAME };
            if !timer.running() || timer.interval() != every {
                self.theatre.last.set(None);
                timer.start(TimerMode::Repeated, every, || with(|e| e.show_scene()));
            }
        });
    }

    fn show_scene(&self) {
        let now = Instant::now();
        let gone = self.theatre.last.replace(Some(now)).map_or(0.016, |last| (now - last).as_secs_f32().min(0.1));
        let playing = self.state.borrow().playing;
        let sound = if playing { self.player.spectrum().recent(FRAME) } else { Vec::new() };
        self.theatre.scene.borrow_mut().step(&sound, gone);
        self.draw_show();
        if !playing && self.theatre.scene.borrow().bass < 0.002 {
            self.theatre.timer.stop();
        }
    }

    pub(super) fn draw_show(&self) {
        let (w, h) = self.theatre.room.get();
        self.ui(|app| draw(app, &self.theatre.scene.borrow(), &self.theatre.traces, w, h));
    }
}

/// Mette la scena nella finestra, riusando i tratti che ci sono già.
pub(crate) fn draw(app: &App, scene: &Scene, traces: &VecModel<Trace>, w: f32, h: f32) {
    let (show, theme) = (app.global::<Show>(), app.global::<Theme>());
    let rgb = |c: Color| {
        // Sul fondo nero i colori scuri del tema chiaro non si vedrebbero.
        let c = if c.to_hsva().value < 0.7 { c.brighter(0.8) } else { c };
        [c.red(), c.green(), c.blue()]
    };
    let cover = [rgb(theme.get_primary()), rgb(theme.get_tertiary()), [255, 255, 255]];
    let colors = visualizer::palette(show.get_palette().max(0) as usize, cover);
    let look = visualizer::Look { style: show.get_style().max(0) as usize, colors, dust: show.get_dust(), power: show.get_power() };
    let strokes = scene.draw(&look, w, h);
    while traces.row_count() > strokes.len() {
        traces.remove(traces.row_count() - 1);
    }
    for (i, stroke) in strokes.into_iter().enumerate() {
        if i < traces.row_count() { traces.set_row_data(i, trace(stroke)) } else { traces.push(trace(stroke)) }
    }
    show.set_bass(scene.bass);
    // Le montagne coprono col nero ciò che sta dietro: un alone le farebbe sembrare ritagliate.
    let [r, g, b] = if look.style == 5 { visualizer::GROUND } else { colors[0] };
    show.set_glow(Color::from_rgb_u8(r, g, b));
    // Barre, onda e montagne riempiono tutto: lì la copertina coprirebbe la scena.
    let holds = show.get_cover() && matches!(look.style, 0 | 1 | 4);
    show.set_core(if holds { scene.core(w, h) * 1.94 } else { 0.0 });
}
