//! Il palco del racconto dell'anno: tiene la storia, il suo orologio e chi la disegna in un filo a parte, e
//! mette immagini e scritte nella finestra. Non sa da dove vengono gli ascolti: glieli dà il motore, o la prova.

use crate::{App, Look, Recap, StoryLine};
use kalulu_wrapped::cards::{Card, Page};
use kalulu_wrapped::show::{Frame, Show};
use kalulu_wrapped::sounds::Cue;
use kalulu_wrapped::{Area, Lettering, Painter, Picture, Rabbit, Tale, spoken, still};
use slint::{Color, ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode, VecModel};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

const RABBIT: Rabbit = Rabbit { draw: crate::bunny::draw, intro: crate::bunny::intro };
const EVERY: Duration = Duration::from_millis(16);
/// Il lato lungo della scena, in pixel: si adatta a quanto è svelto il telefono o il computer.
const SIDES: (f32, f32) = (640.0, 1500.0);
const FIRST_SIDE: f32 = 1000.0;
/// Un fotogramma deve stare qui dentro, in millisecondi.
const BUDGET: f32 = 13.0;

/// La forza dei bassi di ciò che suona, e chi fa sentire gli effetti.
#[derive(Clone, Copy)]
pub(crate) struct Ears {
    pub beat: fn() -> f32,
    pub play: fn(Vec<Cue>),
}

/// Disegna l'immagine da condividere: verticale o quadrata, larga quanto si vuole.
pub type Still = Arc<dyn Fn(bool, u32) -> Option<image::RgbaImage> + Send + Sync>;

enum Order {
    Draw(Box<Frame>, u32, u32),
    Hang(String, Box<Picture>),
    Still(Box<(Frame, Page)>, u32, Sender<image::RgbaImage>),
}

/// Chi disegna: un altro filo nell'app, qui stesso nelle prove.
enum Hand {
    Far(Sender<Order>),
    Here(Box<RefCell<Painter>>),
}

struct Story {
    app: slint::Weak<App>,
    show: RefCell<Show>,
    hand: Hand,
    busy: Arc<AtomicBool>,
    timer: Timer,
    last: Cell<Option<Instant>>,
    lines: Rc<VecModel<StoryLine>>,
    /// Quanto è lungo ora il lato lungo, e quanto ci mette un fotogramma, in media.
    side: Cell<f32>,
    took: Cell<f32>,
    ears: Option<Ears>,
}

thread_local!(static STORY: RefCell<Option<Rc<Story>>> = const { RefCell::new(None) });

fn told(job: impl FnOnce(&Rc<Story>)) {
    if let Some(story) = STORY.with_borrow(Clone::clone) {
        job(&story);
    }
}

fn letters(font: &str) -> Lettering {
    Lettering::new(kalulu_share::fonts(), font)
}

fn hands() -> usize {
    std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 4))
}

pub(crate) fn connect(app: &App) {
    let recap = app.global::<Recap>();
    recap.on_room(|w, h, top, low| told(|s| s.resize(Area { w, h, top, low })));
    recap.on_hold(|held| {
        told(|s| {
            s.show.borrow_mut().hold(held);
            s.wake();
        })
    });
    recap.on_tap(|x, y| told(|s| s.act(|show| show.tap(x, y))));
    recap.on_step(|by| told(|s| s.act(|show| if by < 0 { show.back() } else { show.next() })));
    recap.on_pick(|i| {
        told(|s| {
            s.act(|show| {
                show.pick(i.max(0) as usize);
                false
            })
        })
    });
    recap.on_drag(|dx, dy, moved| {
        told(|s| {
            s.show.borrow_mut().drag(dx, dy, moved, 0.016);
            s.wake();
        })
    });
    recap.on_release(|| {
        told(|s| {
            s.show.borrow_mut().release();
            s.wake();
        })
    });
}

/// Alza il sipario. `ears` c'è solo se la musica suona qui.
pub(crate) fn open(app: &App, tale: Arc<Tale>, font: &str, ears: Option<Ears>) {
    let busy = Arc::new(AtomicBool::new(false));
    let hand = Hand::Far(painter(Painter::new(tale.clone(), letters(font), RABBIT), busy.clone()));
    begin(app, tale, font, hand, busy, ears);
}

/// Lo stesso, ma disegna subito e nello stesso filo: per le prove, dove nessuno aspetta.
pub(crate) fn rehearse(app: &App, tale: Arc<Tale>) {
    let hand = Hand::Here(Box::new(RefCell::new(Painter::new(tale.clone(), letters(""), RABBIT))));
    begin(app, tale, "", hand, Default::default(), None);
}

fn begin(app: &App, tale: Arc<Tale>, font: &str, hand: Hand, busy: Arc<AtomicBool>, ears: Option<Ears>) {
    let show = Show::new(tale.clone(), letters(font));
    let recap = app.global::<Recap>();
    let lines = Rc::new(VecModel::default());
    recap.set_year(tale.year);
    recap.set_count(show.cards.len() as i32);
    recap.set_lines(ModelRc::from(lines.clone()));
    recap.set_scene(Image::default());
    let story = Story { app: app.as_weak(), show: RefCell::new(show), hand, busy, timer: Timer::default(), last: Cell::new(None), lines, side: Cell::new(FIRST_SIDE), took: Cell::new(0.0), ears };
    let story = Rc::new(story);
    STORY.replace(Some(story.clone()));
    recap.set_open(true);
    story.turned();
    story.wake();
}

/// Una copertina arrivata. Può venire prima o dopo l'apertura: chi manca ha un foglio colorato.
pub(crate) fn hang(url: String, picture: Picture, tint: [u8; 3]) {
    told(|s| {
        s.show.borrow_mut().tint(url.clone(), tint);
        match &s.hand {
            Hand::Far(painter) => drop(painter.send(Order::Hang(url, Box::new(picture)))),
            Hand::Here(painter) => painter.borrow_mut().hang(url, picture),
        }
        s.wake();
    });
}

/// Una copertina alla misura giusta: grande per i protagonisti, piccola per chi fa folla.
pub(crate) fn sized(image: &image::RgbImage, side: u32) -> Picture {
    let edge = image.width().min(image.height());
    let square = image::imageops::crop_imm(image, (image.width() - edge) / 2, (image.height() - edge) / 2, edge, edge).to_image();
    Picture::from_rgb(&if edge > side { image::imageops::resize(&square, side, side, image::imageops::FilterType::Triangle) } else { square })
}

/// Cala il sipario: si liberano copertine, immagini e il filo che disegna.
pub(crate) fn close(app: &App) {
    STORY.replace(None);
    let recap = app.global::<Recap>();
    recap.set_scene(Image::default());
    recap.set_lines(Default::default());
}

pub(crate) fn card() -> Option<Card> {
    STORY.with_borrow(|s| s.as_ref().map(|s| s.show.borrow().card()))
}

/// La scheda di adesso come immagine, scritte comprese, e come si chiama.
pub(crate) fn poster() -> Option<(Still, String)> {
    let story = STORY.with_borrow(Clone::clone)?;
    let show = story.show.borrow();
    let card = show.card();
    let (tall, square) = (show.poster(card, false), show.poster(card, true));
    let title = format!("Kalulu {} {}", show.tale.year, card.name());
    let Hand::Far(painter) = &story.hand else { return None };
    let shots = std::sync::Mutex::new((painter.clone(), tall, square));
    let draw = move |story: bool, width: u32| {
        let (sender, ready) = channel();
        {
            let shots = shots.lock().unwrap();
            let (frame, page) = if story { &shots.1 } else { &shots.2 };
            let page = Page { lines: page.lines.clone(), stage: page.stage };
            shots.0.send(Order::Still(Box::new((*frame, page)), width, sender)).ok()?;
        }
        ready.recv().ok()
    };
    Some((Arc::new(draw), title))
}

fn painter(mut painter: Painter, busy: Arc<AtomicBool>) -> Sender<Order> {
    let (sender, orders) = channel::<Order>();
    std::thread::spawn(move || {
        // Tre fogli a turno: quando torna il primo la finestra ha già finito di guardarlo.
        let mut sheets: [SharedPixelBuffer<Rgba8Pixel>; 3] = std::array::from_fn(|_| SharedPixelBuffer::new(1, 1));
        let mut turn = 0;
        for order in orders {
            match order {
                Order::Hang(url, picture) => painter.hang(url, *picture),
                Order::Still(shot, width, done) => {
                    let picture = still(&mut painter, &shot.0, &shot.1, width);
                    done.send(image::DynamicImage::ImageRgb8(picture).into_rgba8()).ok();
                }
                Order::Draw(frame, w, h) => {
                    let start = Instant::now();
                    turn = (turn + 1) % 3;
                    let sheet = &mut sheets[turn];
                    if (sheet.width(), sheet.height()) != (w, h) {
                        *sheet = SharedPixelBuffer::new(w, h);
                    }
                    painter.render(&frame, sheet.make_mut_bytes(), w as usize, hands());
                    let (sheet, took, busy) = (sheet.clone(), start.elapsed().as_secs_f32() * 1000.0, busy.clone());
                    let shown = slint::invoke_from_event_loop(move || {
                        busy.store(false, Relaxed);
                        told(|s| s.arrived(sheet, took));
                    });
                    if shown.is_err() {
                        break;
                    }
                }
            }
        }
    });
    sender
}

impl Story {
    fn resize(self: &Rc<Self>, area: Area) {
        if area.w >= 1.0 && area.h >= 1.0 {
            self.show.borrow_mut().resize(area);
            self.write();
            self.wake();
        }
    }

    fn act(self: &Rc<Self>, job: impl FnOnce(&mut Show) -> bool) {
        let turned = job(&mut self.show.borrow_mut());
        if turned {
            self.turned();
        }
        self.write();
        self.wake();
    }

    fn wake(self: &Rc<Self>) {
        if !self.timer.running() {
            self.last.set(None);
            let story = Rc::downgrade(self);
            self.timer.start(TimerMode::Repeated, if crate::still() { EVERY * 3 } else { EVERY }, move || {
                if let Some(story) = story.upgrade() {
                    story.step();
                }
            });
        }
    }

    fn step(self: &Rc<Self>) {
        let Some(app) = self.app.upgrade() else { return };
        if app.global::<Look>().get_asleep() {
            // Non lo vede nessuno: riparte quando si torna.
            self.show.borrow_mut().hold(true);
            return self.timer.stop();
        }
        if self.busy.load(Relaxed) {
            return;
        }
        let now = Instant::now();
        let gone = self.last.replace(Some(now)).map_or(0.016, |last| (now - last).as_secs_f32());
        let beat = self.ears.map_or(0.0, |ears| (ears.beat)());
        let turned = self.show.borrow_mut().tick(gone, beat);
        if turned {
            self.turned();
        }
        let cues = self.show.borrow_mut().heard();
        if let Some(ears) = self.ears.filter(|_| !cues.is_empty() && app.global::<Recap>().get_music()) {
            (ears.play)(cues);
        }
        self.write();
        self.order(&app);
        if self.show.borrow().resting() {
            self.timer.stop();
        }
    }

    /// Chiede il fotogramma di adesso.
    fn order(&self, app: &App) {
        let frame = self.show.borrow().frame();
        let area = frame.area;
        let most = app.window().scale_factor() * area.w.max(area.h);
        let scale = self.side.get().min(most) / area.w.max(area.h);
        let (w, h) = (((area.w * scale) as u32).max(8), ((area.h * scale) as u32).max(8));
        match &self.hand {
            Hand::Far(painter) => self.busy.store(painter.send(Order::Draw(Box::new(frame), w, h)).is_ok(), Relaxed),
            Hand::Here(painter) => {
                let mut sheet = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
                painter.borrow_mut().render(&frame, sheet.make_mut_bytes(), w as usize, 4);
                app.global::<Recap>().set_scene(Image::from_rgba8_premultiplied(sheet));
            }
        }
    }

    fn arrived(&self, sheet: SharedPixelBuffer<Rgba8Pixel>, took: f32) {
        // La misura segue la velocità, piano: un fotogramma lento da solo non cambia niente.
        let took = self.took.get() * 0.92 + took * 0.08;
        self.took.set(took);
        let side = self.side.get();
        if took > BUDGET {
            self.side.set((side * 0.9).max(SIDES.0));
            self.took.set(BUDGET * 0.7);
        } else if took > 1.0 && took < BUDGET * 0.35 && self.show.borrow().time() > 2.0 && side < SIDES.1 {
            self.side.set((side * 1.15).min(SIDES.1));
            self.took.set(BUDGET * 0.6);
        }
        if let Some(app) = self.app.upgrade() {
            app.global::<Recap>().set_scene(Image::from_rgba8_premultiplied(sheet));
        }
    }

    /// Si è cambiata scheda: barrette, colori dei comandi, e la musica che la segue.
    fn turned(&self) {
        let Some(app) = self.app.upgrade() else { return };
        self.write();
        let recap = app.global::<Recap>();
        {
            let show = self.show.borrow();
            let card = show.card();
            let tones = show.tones(card);
            let color = |c: [u8; 3]| Color::from_rgb_u8(c[0], c[1], c[2]);
            recap.set_at(show.index() as i32);
            recap.set_ink(color(tones.ink));
            recap.set_paper(color(tones.primary));
            recap.set_on_paper(color(tones.on_primary));
            recap.set_twirl(card == Card::Persona);
            recap.set_spoken(spoken(&show.page(), card, &show.tale).into());
        }
        recap.invoke_turned();
    }

    /// Le scritte come sono in questo istante. Quelle ferme non si toccano.
    fn write(&self) {
        let Some(app) = self.app.upgrade() else { return };
        let show = self.show.borrow();
        let recap = app.global::<Recap>();
        recap.set_progress(show.progress());
        recap.set_asking(show.asking());
        let t = show.time();
        let rows = show.page().lines.into_iter().map(|line| {
            let look = line.look(t);
            StoryLine {
                text: line.text.into(),
                x: line.x + look.dx,
                y: line.y + look.dy,
                w: line.w,
                size: line.size,
                weight: line.weight as i32,
                ink: Color::from_argb_f32(look.alpha.clamp(0.0, 1.0), f32::from(line.ink[0]) / 255.0, f32::from(line.ink[1]) / 255.0, f32::from(line.ink[2]) / 255.0),
                align: i32::from(line.align),
                // Oltre non si vede, ma ridisegnerebbe tutto.
                scale: if (look.scale - 1.0).abs() < 0.002 { 1.0 } else { look.scale },
            }
        });
        let rows: Vec<StoryLine> = rows.collect();
        if rows.len() != self.lines.row_count() {
            return self.lines.set_vec(rows);
        }
        for (i, row) in rows.into_iter().enumerate() {
            if self.lines.row_data(i).as_ref() != Some(&row) {
                self.lines.set_row_data(i, row);
            }
        }
    }
}

/// Va dritto a una scheda e a un istante, e disegna: per le prove.
pub fn pose_story(app: &App, card: usize, seconds: f32) {
    told(|s| {
        s.timer.stop();
        s.show.borrow_mut().jump(card);
        while s.show.borrow().time() < seconds && !s.show.borrow_mut().tick(0.02, 0.0) {}
        s.turned();
        s.order(app);
    });
}
