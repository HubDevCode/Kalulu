//! Il racconto che va: quale scheda si vede, da quanto, che cosa fa il dito e come si passa alla prossima.
//! Lo stato sta con chi mostra; i fotogrammi si descrivono con [`Frame`] e li disegna il pittore, dove vuole.

use crate::cards::{Answer, Area, Card, Enter, Page, Stage, TALL, page, quiz_places};
use crate::lettering::Lettering;
use crate::motion::{FADE, NORMAL, SLOW, emphasized, mix, part};
use crate::scenes::{COARSE, Painter, Touch, backdrop, spread};
use crate::shapes::parade;
use crate::space::{Color, Face, Picture, Pose, Scene, Skin};
use crate::sounds::{self, Cue, Sound};
use crate::tale::Tale;
use crate::tones::{Tones, tones};
use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;
use std::fmt::Write;
use std::sync::Arc;

/// Quanto dura il passaggio da una scheda all'altra.
const PASSAGE: f32 = 0.75;
/// Dopo tanto il quiz si svela da solo, e dopo la risposta resta per altri tanti secondi.
const QUIZ_OVER: f32 = 12.0;
const QUIZ_AFTER: f32 = 4.0;

/// Come la scheda vecchia lascia il posto alla nuova.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Passage {
    /// Una forma che si apre e si trasforma.
    Reveal,
    /// Lame che si girano.
    Blades,
    /// Vola via verso chi guarda.
    Fly,
    /// Gira sul cardine come una porta.
    Door,
}

/// Una scheda in un istante.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    pub card: Card,
    pub stage: Stage,
    pub t: f32,
    pub touch: Touch,
    pub tones: Tones,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Leaving {
    pub shot: Shot,
    pub passage: Passage,
    pub forward: bool,
    /// Da 0 a 1.
    pub part: f32,
    /// Cambia a ogni passaggio: l'istantanea si fa una volta sola.
    pub id: u32,
}

/// Tutto ciò che serve per disegnare un fotogramma.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub area: Area,
    pub shot: Shot,
    pub leaving: Option<Leaving>,
}

/// Una riga com'è adesso.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub alpha: f32,
    pub dx: f32,
    pub dy: f32,
    pub scale: f32,
}

impl crate::cards::Line {
    pub fn look(&self, t: f32) -> Look {
        let come = SLOW.at(t - self.at);
        let alpha = FADE.at(t - self.at);
        match self.enter {
            Enter::Rise => Look { alpha, dx: 0.0, dy: (1.0 - come) * self.size * 1.2, scale: 1.0 },
            Enter::Grow => Look { alpha, dx: 0.0, dy: (1.0 - come) * self.size * 0.5, scale: mix(0.72, 1.0, NORMAL.at(t - self.at)) },
            Enter::Side => Look { alpha, dx: (1.0 - come) * self.size * 2.6, dy: 0.0, scale: 1.0 },
        }
    }
}

pub struct Show {
    pub tale: Arc<Tale>,
    pub letters: Lettering,
    pub cards: Vec<Card>,
    tints: HashMap<String, Color>,
    area: Area,
    at: usize,
    t: f32,
    held: bool,
    beat: f32,
    tilt: (f32, f32),
    want: (f32, f32),
    spin: f32,
    push: f32,
    answer: Answer,
    leaving: Option<(Shot, Passage, bool, f32)>,
    passages: u32,
    /// Gli effetti di questa scheda, in ordine, e quelli da far sentire subito.
    cues: Vec<Cue>,
    now: Vec<Cue>,
}

impl Show {
    pub fn new(tale: Arc<Tale>, letters: Lettering) -> Self {
        let cards = Card::of(&tale);
        let cues = sounds::cues(cards[0], &tale);
        Self {
            tale,
            letters,
            cards,
            tints: HashMap::new(),
            area: Area { w: 412.0, h: 915.0, top: 70.0, low: 90.0 },
            at: 0,
            t: 0.0,
            held: false,
            beat: 0.0,
            tilt: (0.0, 0.0),
            want: (0.0, 0.0),
            spin: 0.0,
            push: 0.0,
            answer: Answer::default(),
            leaving: None,
            passages: 0,
            cues,
            now: Vec::new(),
        }
    }

    pub fn tint(&mut self, url: String, color: Color) {
        self.tints.insert(url, color);
    }

    pub fn resize(&mut self, area: Area) {
        self.area = area;
    }

    pub fn card(&self) -> Card {
        self.cards[self.at]
    }

    pub fn index(&self) -> usize {
        self.at
    }

    pub fn time(&self) -> f32 {
        self.t
    }

    pub fn tones(&self, card: Card) -> Tones {
        let seed = card.dress(&self.tale).and_then(|c| self.tints.get(c)).copied().unwrap_or_else(|| card.seed(&self.tale));
        tones(seed, card.mood())
    }

    pub fn last(&self) -> bool {
        self.at + 1 == self.cards.len()
    }

    fn seconds(&self) -> f32 {
        match self.answer.picked {
            Some(_) if self.card() == Card::Quiz => self.answer.at + QUIZ_AFTER,
            _ => self.card().seconds(),
        }
    }

    /// Quanto è piena la barretta della scheda.
    pub fn progress(&self) -> f32 {
        (self.t / self.seconds()).clamp(0.0, 1.0)
    }

    /// Va avanti di `dt` secondi. `true` se è cambiata scheda.
    pub fn tick(&mut self, dt: f32, beat: f32) -> bool {
        let dt = dt.clamp(0.0, 0.1);
        self.beat += (beat.clamp(0.0, 1.0) - self.beat) * (dt * 18.0).min(1.0);
        let ease = (dt * 9.0).min(1.0);
        self.tilt.0 += (self.want.0 - self.tilt.0) * ease;
        self.tilt.1 += (self.want.1 - self.tilt.1) * ease;
        if self.want == (0.0, 0.0) {
            // La carta lasciata continua per inerzia e poi torna dritta, mostrando la faccia più vicina.
            self.push *= (-3.0 * dt).exp();
            self.spin += self.push * dt;
            let home = (self.spin / std::f32::consts::PI).round() * std::f32::consts::PI;
            self.spin += (home - self.spin) * (dt * (5.0 - self.push.abs()).max(0.0)).min(1.0);
        }
        if let Some(leaving) = &mut self.leaving {
            leaving.3 += dt / PASSAGE;
            if leaving.3 >= 1.0 {
                self.leaving = None;
            }
        }
        if self.held {
            return false;
        }
        // L'ultima scheda resta: il movimento si spegne piano, poi non c'è più niente da disegnare.
        self.t += dt * if self.last() { 1.0 - part(self.t, self.seconds() - 3.0, self.seconds() + 0.6) } else { 1.0 };
        if self.card() == Card::Quiz && self.answer.picked.is_none() && self.t > QUIZ_OVER {
            self.choose(4);
        }
        !self.last() && self.t >= self.seconds() && self.next()
    }

    /// Non si muove più niente: si può smettere di disegnare.
    pub fn resting(&self) -> bool {
        let still = self.leaving.is_none() && (self.tilt.0 - self.want.0).abs() + (self.tilt.1 - self.want.1).abs() < 0.004 && self.push.abs() < 0.01;
        still && (self.held || self.last() && self.t > self.seconds() - 0.05)
    }

    fn go(&mut self, to: usize, forward: bool) {
        let shot = self.shot();
        let passage = [Passage::Reveal, Passage::Blades, Passage::Fly, Passage::Door][if forward { to } else { to + 1 } % 4];
        self.leaving = Some((shot, passage, forward, 0.0));
        self.passages += 1;
        self.jump(to);
        self.now.push(sounds::passage(passage, forward));
    }

    /// Apre una scheda senza passaggio.
    pub fn jump(&mut self, to: usize) {
        self.at = to.min(self.cards.len() - 1);
        self.t = 0.0;
        self.cues = sounds::cues(self.card(), &self.tale);
        self.answer = Answer::default();
        (self.spin, self.push) = (0.0, 0.0);
    }

    pub fn next(&mut self) -> bool {
        if self.last() {
            return false;
        }
        self.go(self.at + 1, true);
        true
    }

    /// Indietro; dalla prima si ricomincia.
    pub fn back(&mut self) -> bool {
        if self.at == 0 {
            self.jump(0);
            return false;
        }
        self.go(self.at - 1, false);
        true
    }

    pub fn hold(&mut self, held: bool) {
        self.held = held;
    }

    pub fn held(&self) -> bool {
        self.held
    }

    /// Un tocco: sceglie una copertina nel quiz, se no va avanti o indietro. `true` se è cambiata scheda.
    pub fn tap(&mut self, x: f32, y: f32) -> bool {
        if self.card() == Card::Quiz && self.answer.picked.is_none() && self.t > 0.7 {
            let places = quiz_places(&self.shot().stage, self.area.unit());
            let hit = places.iter().position(|(px, py, side)| (x - px).abs() < side * 0.54 && y > py - side * 0.54 && y < py + side * 0.74);
            if let Some(hit) = hit {
                self.pick(hit);
                return false;
            }
        }
        if x < self.area.w * 0.3 { self.back() } else { self.next() }
    }

    /// La risposta al quiz, anche dalla tastiera.
    pub fn pick(&mut self, option: usize) {
        if self.card() == Card::Quiz && self.answer.picked.is_none() && option < 4 {
            self.choose(option);
        }
    }

    fn choose(&mut self, option: usize) {
        self.answer = Answer { picked: Some(option), at: self.t };
        // Il ticchettio smette, arriva la risposta.
        self.cues = sounds::answered(self.answer, self.tale.quiz.as_ref().map_or(0, |q| q.right));
    }

    /// Gli effetti che tocca far sentire adesso: ognuno esce una volta sola.
    pub fn heard(&mut self) -> Vec<Cue> {
        let ready = self.cues.iter().take_while(|c| c.at <= self.t).count();
        let mut all = std::mem::take(&mut self.now);
        // Dopo un salto nel tempo quelli vecchi non servono più.
        all.extend(self.cues.drain(..ready).filter(|c| self.t - c.at < 0.25));
        all
    }

    pub fn asking(&self) -> bool {
        self.card() == Card::Quiz && self.answer.picked.is_none()
    }

    /// Il dito che trascina: `dx` e `dy` da quando è sceso, in punti, e di quanto si è mosso ora.
    pub fn drag(&mut self, dx: f32, dy: f32, moved: f32, dt: f32) {
        let reach = self.area.w.min(self.area.h) * 0.5;
        self.want = ((dx / reach).clamp(-1.0, 1.0), (dy / reach).clamp(-1.0, 1.0));
        if self.card() == Card::Persona {
            let turn = moved / reach * 1.5;
            let side = |spin: f32| (spin / std::f32::consts::PI + 0.5).floor();
            if side(self.spin) != side(self.spin + turn) {
                self.now.push(Cue::new(0.0, Sound::Swish, 0.5, turn.signum() * 0.4));
            }
            self.spin += turn;
            self.push = mix(self.push, (turn / dt.max(0.004)).clamp(-9.0, 9.0), 0.5);
        }
    }

    pub fn release(&mut self) {
        self.want = (0.0, 0.0);
    }

    pub fn page(&self) -> Page {
        self.page_of(self.card(), self.area, self.answer)
    }

    fn page_of(&self, card: Card, area: Area, answer: Answer) -> Page {
        page(card, &self.tale, &self.tones(card), &self.letters, area, answer)
    }

    fn shot(&self) -> Shot {
        let card = self.card();
        let touch = Touch { tilt: self.tilt, spin: self.spin, beat: self.beat, answer: self.answer };
        Shot { card, stage: self.page().stage, t: self.t, touch, tones: self.tones(card) }
    }

    pub fn frame(&self) -> Frame {
        let leaving = self.leaving.map(|(shot, passage, forward, part)| Leaving { shot, passage, forward, part, id: self.passages });
        Frame { area: self.area, shot: self.shot(), leaving }
    }

    /// La scheda nel suo momento migliore, per un'immagine: verticale 9:16 o quadrata.
    pub fn poster(&self, card: Card, square: bool) -> (Frame, Page) {
        let area = if square { Area { w: 560.0, h: 560.0, top: 20.0, low: 50.0 } } else { Area { w: 412.0, h: 732.0, top: 34.0, low: 58.0 } };
        // Chi ha già risposto condivide la risposta giusta; il quiz da mandare resta una domanda.
        let page = self.page_of(card, area, Answer::default());
        let shot = Shot { card, stage: page.stage, t: card.pose(), touch: Touch { beat: 0.0, ..Default::default() }, tones: self.tones(card) };
        (Frame { area, shot, leaving: None }, page)
    }
}

impl Painter {
    /// Disegna un fotogramma: `pixels` sono RGBA, larghi `width`.
    pub fn render(&mut self, frame: &Frame, pixels: &mut [u8], width: usize, hands: usize) {
        let height = pixels.len() / 4 / width.max(1);
        let Some(leaving) = &frame.leaving else {
            self.snapshot = None;
            return self.shoot(&frame.area, &frame.shot, pixels, width, hands);
        };
        if self.snapshot.as_ref().is_none_or(|s| s.0 != leaving.id || s.1.size() != (width as f32, height as f32)) {
            self.shoot(&frame.area, &leaving.shot, pixels, width, hands);
            let copy = pixels.as_chunks::<4>().0.to_vec();
            self.snapshot = Some((leaving.id, Arc::new(Picture::new(width as u32, height as u32, copy))));
        }
        self.shoot(&frame.area, &frame.shot, pixels, width, hands);
        let Some((_, old)) = &self.snapshot else { return };
        let (w, h, p) = (frame.area.w, frame.area.h, leaving.part);
        let way = if leaving.forward { 1.0 } else { -1.0 };
        let mut scene = Scene::new((w / 2.0, h / 2.0));
        let middle = Pose::at(w / 2.0, h / 2.0, 0.0);
        match leaving.passage {
            Passage::Reveal => return reveal(pixels, width, old, leaving, &frame.shot, hands),
            Passage::Blades => {
                let count = if w > h { 9 } else { 5 };
                let wide = w / count as f32;
                for i in 0..count {
                    let order = if leaving.forward { i } else { count - 1 - i } as f32 / count as f32;
                    let turn = emphasized(part(p, order * 0.4, order * 0.4 + 0.6));
                    let u = i as f32 / count as f32;
                    let pose = Pose::at((i as f32 + 0.5) * wide, h / 2.0, wide * 0.6 * turn).yaw(way * turn * FRAC_PI_2);
                    let face = Face { skin: Skin::Image(old.clone(), [u, 0.0, u + 1.0 / count as f32, 1.0]), light: 1.0 - 0.55 * turn, ..Default::default() };
                    if turn < 0.985 {
                        scene.quad(&pose, wide + 1.0, h, face);
                    }
                }
            }
            Passage::Fly => {
                let go = emphasized(p);
                // Avanti va incontro a chi guarda, indietro sprofonda.
                let pose = middle.shift(0.0, 0.0, if leaving.forward { -560.0 * go } else { 2_400.0 * go }).roll(way * -0.22 * go).pitch(way * 0.5 * go);
                scene.quad(&pose, w, h, Face::image(old).round(go * 90.0).alpha(1.0 - part(p, 0.12, 0.62)));
            }
            Passage::Door => {
                let go = emphasized(p);
                let hinge = Pose::at(if leaving.forward { 0.0 } else { w }, h / 2.0, 0.0).yaw(way * 1.75 * go);
                scene.quad(&hinge.shift(way * w / 2.0, 0.0, 0.0), w, h, Face::image(old).round(go * 40.0).light(1.0 - 0.6 * go).alpha(1.0 - part(p, 0.55, 0.85)));
            }
        }
        scene.draw(pixels, width, width as f32 / w, hands);
    }

    fn shoot(&mut self, area: &Area, shot: &Shot, pixels: &mut [u8], width: usize, hands: usize) {
        let height = pixels.len() / 4 / width.max(1);
        let rows = height.div_ceil(hands.max(1)).max(1);
        let scale = width as f32 / area.w;
        let mut scene = self.compose(shot.card, shot.stage, *area, shot.t, shot.touch, &shot.tones);
        let (few, tall) = (width.div_ceil(COARSE) + 1, height.div_ceil(COARSE) + 1);
        self.small.resize(few * tall * 4, 255);
        backdrop(&mut self.small, few, shot.t, shot.touch.beat, &shot.tones);
        scene.draw_far(&mut self.small, few, scale / COARSE as f32);
        let small = &self.small;
        std::thread::scope(|all| {
            for (i, band) in pixels.chunks_mut(rows * width * 4).enumerate() {
                all.spawn(move || spread(small, few, band, width, i * rows));
            }
        });
        scene.draw(pixels, width, scale, hands);
    }
}

/// La nuova scheda si apre dentro a una forma che cresce e si trasforma, con un bordo colorato. Tornando
/// indietro è la vecchia che si chiude.
fn reveal(pixels: &mut [u8], width: usize, old: &Arc<Picture>, leaving: &Leaving, shot: &Shot, hands: usize) {
    let height = pixels.len() / 4 / width.max(1);
    let (cx, cy) = (width as f32 / 2.0, height as f32 / 2.0);
    let outline = parade(leaving.part, 0.4, 3);
    let whole = cx.hypot(cy) / outline.smallest();
    let grown = emphasized(leaving.part);
    let radius = if leaving.forward { whole * grown } else { whole * (1.0 - grown) };
    let ring = radius * if leaving.forward { 0.16 * (1.0 - grown) } else { 0.1 * grown };
    let color = if leaving.forward { shot.tones.primary } else { leaving.shot.tones.primary };
    let rows = height.div_ceil(hands.max(1)).max(1);
    let (least, most) = ((radius * outline.smallest() * 0.99).powi(2), ((radius + ring) * 1.2).powi(2));
    let old = old.pixels();
    let paint = |band: &mut [u8], first: usize| {
        for (i, to) in band.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = ((i % width) as f32 - cx, (first + i / width) as f32 - cy);
            let far = x * x + y * y;
            // Dentro c'è la nuova, o la vecchia se si torna indietro.
            let (inside, edge) = if far < least {
                (1.0, 0.0)
            } else if far > most {
                (0.0, 0.0)
            } else {
                let far = far.sqrt();
                let bound = outline.toward(x, y);
                let inside = (bound * radius - far + 0.5).clamp(0.0, 1.0);
                (inside, (bound * (radius + ring) - far + 0.5).clamp(0.0, 1.0) - inside)
            };
            let keep = if leaving.forward { 1.0 - inside } else { inside };
            if keep == 0.0 && edge <= 0.0 {
                continue;
            }
            let from = old[first * width + i];
            for k in 0..3 {
                let value = mix(f32::from(to[k]), f32::from(from[k]), keep);
                to[k] = mix(value, f32::from(color[k]), edge.max(0.0)) as u8;
            }
        }
    };
    std::thread::scope(|all| {
        for (i, band) in pixels.chunks_mut(rows * width * 4).enumerate() {
            let paint = &paint;
            all.spawn(move || paint(band, i * rows));
        }
    });
}

/// Un'immagine intera, scritte comprese: larga `width` pixel, con la firma in fondo.
pub fn still(painter: &mut Painter, frame: &Frame, page: &Page, width: u32) -> image::RgbImage {
    let area = frame.area;
    let scale = width as f32 / area.w;
    let height = (area.h * scale).round() as u32;
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    painter.render(frame, &mut pixels, width as usize, 8);
    let c = &frame.shot.tones;
    let mut svg = String::new();
    for line in page.lines.iter().filter(|l| !l.hint) {
        let x = line.x + line.w * f32::from(line.align) / 2.0;
        // La linea di base sta a 0,78 dall'alto della riga, come nell'app.
        painter.letters.text(&mut svg, &line.text, (x, line.y + line.size * TALL * 0.79), line.size, line.weight, line.ink, 1.0, line.align);
    }
    let foot = area.h - 22.0;
    let _ = write!(svg, "{}", painter.mark((area.w / 2.0 - 58.0, foot - 5.0), 30.0, c.ink));
    painter.letters.text(&mut svg, &format!("Kalulu {}", painter.tale.year), (area.w / 2.0 - 36.0, foot), 14.0, 800, c.ink, 1.0, 0);
    if let Some(sheet) = painter.letters.sheet(&svg, (area.w, area.h), scale) {
        for (to, from) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(sheet.data().as_chunks::<4>().0) {
            let under = 255 - u32::from(from[3]);
            for k in 0..3 {
                to[k] = (u32::from(from[k]) + u32::from(to[k]) * under / 255).min(255) as u8;
            }
        }
    }
    image::RgbImage::from_raw(width, height, pixels.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect()).unwrap_or_default()
}
