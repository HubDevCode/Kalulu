//! Le scene: che cosa si vede in ogni scheda, istante per istante. Ogni posizione dipende solo dal tempo,
//! così un fotogramma si può rifare uguale in qualunque momento e a qualunque misura.

use crate::cards::{Answer, Area, Card, RACE_END, SHELF_END, Stage, best_hour, persona_seed, quarter, quiz_places, row_place, row_time, short_month};
use crate::lettering::{Lettering, hex};
use crate::motion::{FADE_SLOW, FAST, GRAND, NORMAL, SLOW, chance, emphasized, hump, mix, part, soft};
use crate::shapes::{Outline, PARADE, Shape, parade};
use crate::space::{Color, EYE, Face, Picture, Point, Pose, Scene, Skin, blend, lit, shade};
use crate::tale::{Kind, MONTHS, Tale, month_day, thousands};
use crate::tones::{Mood, Tones, tones};
use resvg::tiny_skia::{Path, PathBuilder};
use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::fmt::Write;
use std::sync::Arc;

/// Il coniglio lo disegna l'app: i tratti (`false`) o le parti piene.
#[derive(Clone, Copy)]
pub struct Rabbit {
    /// Secondi, quanto cerca, quanto è forte la musica. In un quadrato di 560 unità che parte da 50.
    pub draw: fn(bool, f32, f32, f32) -> String,
    /// Il saluto: secondi e quanto se n'è andato. In un quadrato di 900 che parte da -120, -230.
    pub intro: fn(bool, f32, f32) -> String,
}

/// Il dito, il polso della musica e la risposta al quiz.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Touch {
    /// Da -1 a 1: di quanto si inclina la scena.
    pub tilt: (f32, f32),
    /// Quanto è stata girata la carta, in radianti.
    pub spin: f32,
    pub beat: f32,
    pub answer: Answer,
}

type Label = (Arc<Picture>, (f32, f32));

/// Chi disegna: tiene copertine, etichette e immagini già fatte. Buttato lui, si libera tutto.
pub struct Painter {
    pub tale: Arc<Tale>,
    pub letters: Lettering,
    rabbit: Rabbit,
    covers: HashMap<String, Arc<Picture>>,
    labels: RefCell<HashMap<(String, u32, u32, Color), Label>>,
    made: RefCell<HashMap<(String, Color), Arc<Picture>>>,
    /// La scheda che se ne va, fotografata.
    /// Lo sfondo piccolo dell'ultimo fotogramma.
    pub(crate) small: Vec<u8>,
    pub(crate) snapshot: Option<(u32, Arc<Picture>)>,
}

/// Lo spazio di una scena mentre si compone.
struct Set<'a> {
    scene: Scene,
    stage: Stage,
    area: Area,
    unit: f32,
    t: f32,
    touch: Touch,
    c: &'a Tones,
}

impl Set<'_> {
    /// Il centro della scena, che segue piano il tempo e il dito.
    fn middle(&self, z: f32) -> Pose {
        let (x, y) = self.sway();
        Pose::at(self.stage.x, self.stage.y, z).yaw(x).pitch(y)
    }

    fn sway(&self) -> (f32, f32) {
        ((self.t * 0.8).sin() * 0.07 + self.touch.tilt.0 * 0.45, (self.t * 0.63).cos() * 0.05 - self.touch.tilt.1 * 0.35)
    }
}

/// Un tracciato SVG con soli comandi assoluti, spostato e ingrandito.
fn trace(commands: &str, place: impl Fn(f32, f32) -> (f32, f32)) -> Option<Path> {
    let mut words = commands.split_ascii_whitespace().peekable();
    let mut path = PathBuilder::new();
    let mut now = (0.0f32, 0.0f32);
    let mut what = "";
    while let Some(word) = words.peek() {
        if word.parse::<f32>().is_err() {
            what = words.next().unwrap_or_default();
            if what == "Z" {
                path.close();
            }
            continue;
        }
        let mut n = || words.next().and_then(|w| w.parse::<f32>().ok()).unwrap_or(0.0);
        match what {
            "M" | "L" => {
                now = (n(), n());
                let (x, y) = place(now.0, now.1);
                if what == "M" { path.move_to(x, y) } else { path.line_to(x, y) }
            }
            "Q" => {
                let a = place(n(), n());
                now = (n(), n());
                let b = place(now.0, now.1);
                path.quad_to(a.0, a.1, b.0, b.1);
            }
            "C" => {
                let (a, b) = (place(n(), n()), place(n(), n()));
                now = (n(), n());
                let c = place(now.0, now.1);
                path.cubic_to(a.0, a.1, b.0, b.1, c.0, c.1);
            }
            // Solo mezzi ellissi orizzontali: gli occhi.
            "A" => {
                let (rx, ry) = (n(), n());
                (n(), n(), n());
                let to = (n(), n());
                let way = (to.0 - now.0).signum();
                let (cx, k) = ((now.0 + to.0) / 2.0, 0.552);
                for [a, b, c] in [
                    [(now.0, now.1 + way * k * ry), (cx - way * k * rx, now.1 + way * ry), (cx, now.1 + way * ry)],
                    [(cx + way * k * rx, now.1 + way * ry), (to.0, now.1 + way * k * ry), to],
                ] {
                    let (a, b, c) = (place(a.0, a.1), place(b.0, b.1), place(c.0, c.1));
                    path.cubic_to(a.0, a.1, b.0, b.1, c.0, c.1);
                }
                now = to;
            }
            _ => {
                n();
            }
        }
    }
    path.finish()
}

/// Una sagoma come tracciato SVG, per le immagini.
fn outline_svg(outline: &Outline, x: f32, y: f32, r: f32) -> String {
    let mut path = String::new();
    for i in 0..crate::shapes::RAYS {
        let (px, py) = outline.point(i);
        let _ = write!(path, "{} {:.1} {:.1} ", if i == 0 { 'M' } else { 'L' }, x + px * r, y + py * r);
    }
    path + "Z"
}

impl Painter {
    pub fn new(tale: Arc<Tale>, letters: Lettering, rabbit: Rabbit) -> Self {
        Self { tale, letters, rabbit, covers: HashMap::new(), labels: RefCell::default(), made: RefCell::default(), small: Vec::new(), snapshot: None }
    }

    /// Una copertina arrivata.
    pub fn hang(&mut self, url: String, picture: Picture) {
        self.covers.insert(url, Arc::new(picture));
    }

    /// Un altro pittore con le stesse copertine: per le immagini da condividere, mentre questo continua.
    pub fn again(&self, letters: Lettering) -> Self {
        Self { covers: self.covers.clone(), ..Self::new(self.tale.clone(), letters, self.rabbit) }
    }

    /// Il coniglio piccolo della firma, centrato, come pezzo di SVG.
    pub fn mark(&self, (x, y): (f32, f32), side: f32, ink: Color) -> String {
        let zoom = side / 560.0;
        format!(
            r#"<g transform="translate({x} {y}) scale({zoom}) translate(-330 -330)"><path d="{}" fill="none" stroke="{2}" stroke-width="24" stroke-linecap="round" stroke-linejoin="round"/><path d="{}" fill="{2}"/></g>"#,
            (self.rabbit.draw)(false, 0.0, 0.0, 0.0),
            (self.rabbit.draw)(true, 0.0, 0.0, 0.0),
            hex(ink),
        )
    }

    fn label(&self, text: &str, size: f32, weight: u32, ink: Color, room: f32) -> Label {
        let key = (text.to_owned(), size.round() as u32, weight, ink);
        if let Some(ready) = self.labels.borrow().get(&key) {
            return ready.clone();
        }
        let label = self.letters.label(text, size.round(), weight, ink, room);
        let mut labels = self.labels.borrow_mut();
        // Cambiando finestra le misure cambiano: quelle vecchie non servono più.
        if labels.len() > 160 {
            labels.clear();
        }
        labels.insert(key, label.clone());
        label
    }

    /// Un'immagine disegnata una volta sola.
    fn made(&self, name: &str, color: Color, make: impl FnOnce() -> Picture) -> Arc<Picture> {
        let key = (name.to_owned(), color);
        if let Some(ready) = self.made.borrow().get(&key) {
            return ready.clone();
        }
        let ready = Arc::new(make());
        self.made.borrow_mut().insert(key, ready.clone());
        ready
    }

    /// La copertina, o un foglio colorato con una nota finché non arriva.
    fn art(&self, cover: Option<&String>, c: &Tones) -> Arc<Picture> {
        if let Some(ready) = cover.and_then(|u| self.covers.get(u)) {
            return ready.clone();
        }
        self.made("vuota", c.container, || {
            let shape = outline_svg(&Outline::of(Shape::Cookie9, 0.0), 50.0, 50.0, 38.0);
            let svg = format!(
                r##"<rect width="100" height="100" fill="{}"/><path d="{shape}" fill="{}" fill-opacity="0.35"/><path d="M44 64 V36 L62 32 V58" fill="none" stroke="{1}" stroke-width="4" stroke-linecap="round" stroke-linejoin="round"/><circle cx="39" cy="64" r="5.4" fill="{1}"/><circle cx="57" cy="58" r="5.4" fill="{1}"/>"##,
                hex(c.container),
                hex(c.on_container),
            );
            self.letters.picture(&svg, (100.0, 100.0), 2.4)
        })
    }

    /// La scena di una scheda dopo `t` secondi.
    pub fn compose(&self, card: Card, stage: Stage, area: Area, t: f32, touch: Touch, c: &Tones) -> Scene {
        let mut set = Set { scene: Scene::new((area.w / 2.0, area.h / 2.0)), stage, area, unit: area.unit(), t, touch, c };
        if card != Card::Open {
            self.drift(&mut set, card);
        }
        match card {
            Card::Open => self.open(&mut set),
            Card::Minutes => self.minutes(&mut set),
            Card::First => self.first(&mut set),
            Card::Quiz => self.quiz(&mut set),
            Card::TopSong => self.top_song(&mut set),
            Card::Songs => self.songs(&mut set),
            Card::Race => self.race(&mut set),
            Card::TopArtist => self.top_artist(&mut set),
            Card::Albums => self.albums(&mut set),
            Card::City => self.city(&mut set),
            Card::Streak => self.streak(&mut set),
            Card::Moment => self.moment(&mut set),
            Card::World => self.world(&mut set),
            Card::Back => self.back(&mut set),
            Card::Age => self.age(&mut set),
            Card::Persona => self.persona(&mut set),
            Card::Summary => self.summary(&mut set),
        }
        set.scene
    }

    /// Le grandi forme lontane che cambiano piano dietro a ogni scheda: danno la profondità.
    fn drift(&self, set: &mut Set, card: Card) {
        let first = card as u32 * 7;
        set.scene.far = true;
        for i in 0..5 {
            let seed = first + i * 13;
            let z = 500.0 + 260.0 * i as f32;
            let far = (EYE + z) / EYE;
            let x = set.area.w * (0.5 + (chance(seed) - 0.5) * 1.15 * far) + set.touch.tilt.0 * 60.0;
            let y = set.area.h * (0.5 + (chance(seed + 1) - 0.5) * 1.1 * far) + (set.t * 0.3 + i as f32).sin() * 26.0 + set.touch.tilt.1 * 60.0;
            let r = set.area.w.min(set.area.h) * (0.2 + 0.22 * chance(seed + 2)) * far * SLOW.at(set.t - i as f32 * 0.06) * (1.0 + 0.06 * set.touch.beat);
            let outline = parade(set.t + chance(seed + 3) * 9.0, 3.4, seed as usize);
            let color = blend(set.c.top, if i % 2 == 0 { set.c.glow } else { set.c.container }, 0.55);
            set.scene.quad(&Pose::at(x, y, z).roll(set.t * 0.08), r * 2.32, r * 2.32, Face::flat(color).cut(outline).alpha(0.55));
        }
        set.scene.far = false;
    }

    /// Coriandoli: partono dal centro, rallentano nell'aria e cadono girando su sé stessi.
    fn confetti(&self, set: &mut Set, from: Point, start: f32, count: u32) {
        let t = set.t - start;
        if !(0.0..5.0).contains(&t) {
            return;
        }
        let colors = [set.c.primary, set.c.tertiary, set.c.ink, set.c.container, set.c.on_second];
        let push = 1.0 - (-2.6 * t).exp();
        for i in 0..count {
            let r = |k: u32| chance(i * 17 + k + 900);
            let (angle, power) = (r(0) * TAU, 0.35 + 0.65 * r(1));
            let reach = set.area.h.min(set.area.w * 1.6) * 0.62;
            let x = from[0] + angle.cos() * reach * power * push * 0.9;
            let y = from[1] + (angle.sin() * 0.8 - 0.55) * reach * power * push + 90.0 * t * t * (0.6 + 0.5 * r(2));
            let z = from[2] + (r(3) - 0.62) * 800.0 * push;
            let size = (7.0 + 9.0 * r(4)) * set.unit;
            let pose = Pose::at(x, y, z).yaw(t * (2.0 + 5.0 * r(5)) + r(6) * TAU).pitch(t * (1.0 + 5.0 * r(7))).roll(r(8) * TAU);
            let light = lit(pose.direction([0.0, 0.0, -1.0]));
            let face = Face::flat(colors[i as usize % colors.len()]).light(light).alpha(1.0 - part(t, 3.4, 4.8));
            let face = if i % 3 == 0 { face.cut(Outline::of(PARADE[i as usize % PARADE.len()], 0.0)) } else { face.round(size * 0.16) };
            set.scene.quad(&pose, size, size * if i % 3 == 0 { 1.0 } else { 0.6 }, face);
        }
    }

    /// Una copertina spessa con la sua ombra.
    fn plate(&self, set: &mut Set, pose: &Pose, cover: Option<&String>, side: f32, alpha: f32) {
        let round = side * 0.1;
        set.scene.shadow(pose, side, side, round, alpha);
        let face = Face::image(&self.art(cover, set.c)).round(round).alpha(alpha);
        set.scene.slab(pose, (side, side, side * 0.07), face, set.c.deep);
    }

    fn write(&self, set: &mut Set, pose: &Pose, text: &str, size: f32, weight: u32, ink: Color, room: f32, alpha: f32) {
        let (picture, (w, h)) = self.label(text, size, weight, ink, room);
        set.scene.quad(pose, w, h, Face::image(&picture).alpha(alpha));
    }

    /// Il tunnel di forme che si trasformano, l'anno scolpito che arriva da lontano e il coniglio che ci salta sopra.
    fn open(&self, set: &mut Set) {
        let (t, c) = (set.t, set.c);
        let middle = (set.stage.x + set.touch.tilt.0 * 26.0, set.stage.y + set.touch.tilt.1 * 26.0);
        let reach = set.area.w.hypot(set.area.h) * 0.62;
        // Va forte e poi rallenta, come se arrivasse.
        let gone = t * 0.42 + 2.6 * emphasized(part(t, 0.0, 2.6));
        let (whole, inside) = (gone.floor(), gone.fract());
        const RINGS: usize = 13;
        for k in 0..RINGS {
            let far = k as f32 + 1.0 - inside;
            let id = whole as usize + k;
            let r = reach * 1.75 / (far + 0.35);
            let outline = Outline::between(PARADE[id % PARADE.len()], PARADE[(id + 1) % PARADE.len()], 0.5 + 0.5 * (t * 0.9 + id as f32).sin(), t * 0.16 + id as f32 * 0.4);
            let light = (1.0 - far / RINGS as f32).clamp(0.0, 1.0);
            let base = [c.glow, c.container, c.glow2, c.primary][id % 4];
            let color = blend(c.low, blend(base, c.top, 0.25), light * light * 0.9);
            let mut path = PathBuilder::new();
            for i in 0..crate::shapes::RAYS {
                let (x, y) = outline.point(i);
                let at = (middle.0 + x * r, middle.1 + y * r);
                if i == 0 { path.move_to(at.0, at.1) } else { path.line_to(at.0, at.1) }
            }
            path.close();
            if let Some(path) = path.finish() {
                // Quelle vicine si disegnano prima: le altre si vedono nel loro buco.
                set.scene.fill(path, 9_000.0 - k as f32, color, 1.0);
            }
        }
        let year = self.tale.year.to_string();
        let size = (set.stage.rx * 2.0 * 0.94 / self.letters.width(&year)).min(set.stage.ry * 0.95);
        let (sx, sy) = set.sway();
        let (x, y) = (set.stage.x, set.stage.y + size * 0.22);
        set.scene.glow([x, y, 60.0], size * 1.5, c.glow, 0.5 * SLOW.at(t - 0.4) + 0.25 * set.touch.beat);
        let place = |i: usize, dx: f32| {
            let come = GRAND.at(t - 0.25 - i as f32 * 0.13);
            let bump = 0.16 * hump(t, 2.44 + 0.03 * i as f32, 2.8 + 0.03 * i as f32);
            Pose::at(x + dx * (0.3 + 0.7 * come), y + size * bump * 0.4, mix(2600.0, 0.0, come)).yaw(sx * 2.0 - 0.2 + (1.0 - come) * 3.6).pitch(sy * 1.6 + 0.24 + (1.0 - come) * 1.2).shift(0.0, 0.0, 0.0)
        };
        self.letters.carve(&mut set.scene, &year, size, size * 0.32, c.ink, c.tertiary, 1.0, place);
        // Il coniglio saluta e atterra sulle cifre.
        let hello = t - 0.55;
        if hello > 0.0 {
            let side = (size * 1.5).min(set.stage.ry * 1.25).min(set.stage.rx * 1.3);
            let zoom = side / 900.0;
            // I piedi, a 575 unità, stanno sul bordo alto delle cifre.
            let (left, top) = (x - 330.0 * zoom, y - size * 0.4 - 575.0 * zoom);
            let place = |px: f32, py: f32| (left + px * zoom, top + py * zoom);
            for solid in [false, true] {
                if let Some(path) = trace(&(self.rabbit.intro)(solid, hello, 0.0), place) {
                    if solid { set.scene.fill(path, -200.0, c.ink, 1.0) } else { set.scene.line(path, -200.0, 17.0 * zoom, c.ink, 1.0) }
                }
            }
        }
    }

    /// Il contachilometri: ogni cifra è un tamburo che gira e si ferma al suo posto.
    fn minutes(&self, set: &mut Set) {
        let (t, c) = (set.t, set.c);
        let number = thousands(if self.tale.minutes > 0 { self.tale.minutes } else { self.tale.plays.into() });
        let dots = number.matches('.').count() as f32;
        let digits = number.len() as f32 - dots;
        const DOT: f32 = 0.3;
        let wide = (set.stage.rx * 2.0 / (digits + dots * DOT)).min(set.stage.ry * 0.72);
        let tall = wide * 1.24;
        let radius = tall / 2.0 / (PI / 10.0).tan();
        let base = Pose::at(set.stage.x, set.stage.y, 0.0).yaw(set.sway().0 * 1.3).pitch(set.sway().1 * 1.2);
        let mut x = -(digits + dots * DOT) * wide / 2.0;
        let mut place = 0;
        for (n, digit) in number.chars().enumerate() {
            let come = SLOW.at(t - 0.15 - n as f32 * 0.05);
            let Some(value) = digit.to_digit(10) else {
                let dot = base.shift(x + DOT * wide / 2.0, tall * 0.3, -6.0);
                set.scene.quad(&dot, wide * 0.17 * come, wide * 0.17 * come, Face::flat(c.ink).round(wide));
                x += DOT * wide;
                continue;
            };
            let turn = value as f32 - (1.0 - GRAND.at(t - 0.35 - place as f32 * 0.16)) * (12.0 + 5.0 * place as f32);
            let axis = base.shift(x + wide / 2.0, (1.0 - come) * 160.0, radius);
            // I fianchi del tamburo.
            for side in [-1.0f32, 1.0] {
                let cap = axis.shift(side * wide * 0.47, 0.0, 0.0).yaw(side * FRAC_PI_2);
                set.scene.quad(&cap, radius * 1.98, radius * 1.98, Face::flat(c.deep).round(radius).light(lit(cap.direction([0.0, 0.0, -1.0]))));
            }
            for face in 0..10u32 {
                let away = (turn - face as f32 + 5.0).rem_euclid(10.0) - 5.0;
                let angle = away * TAU / 10.0;
                if angle.cos() < 0.05 {
                    continue;
                }
                let picture = self.made(&format!("cifra{face}"), c.primary, || {
                    let mut svg = format!(r#"<rect width="100" height="124" fill="{}"/><rect y="0" width="100" height="1.6" fill="{1}" fill-opacity="0.35"/><rect y="122.4" width="100" height="1.6" fill="{1}" fill-opacity="0.35"/>"#, hex(c.primary), hex(c.on_primary));
                    self.letters.text(&mut svg, &face.to_string(), (50.0, 96.0), 98.0, 900, c.on_primary, 1.0, 1);
                    self.letters.picture(&svg, (100.0, 124.0), 2.4)
                });
                let pose = axis.pitch(angle).shift(0.0, 0.0, -radius);
                let light = 0.32 + 0.72 * angle.cos().powf(1.4);
                set.scene.quad(&pose, wide * 0.94, tall * 1.005, Face::image(&picture).light(light).alpha(FADE_SLOW.at(t - 0.1)));
            }
            x += wide;
            place += 1;
        }
        // La barra ondulata di Material 3 che si riempie mentre si conta.
        let (left, right) = (set.stage.x - set.stage.rx * 0.92, set.stage.x + set.stage.rx * 0.92);
        let y = set.stage.y + (tall * 1.5 + 34.0 * set.unit).min(set.stage.ry * 0.96);
        let full = emphasized(part(t, 0.5, 2.9));
        let head = mix(left, right, full);
        let swell = 5.0 * set.unit * (1.0 - part(t, 2.7, 3.6)) * (1.0 + set.touch.beat);
        let mut wave = PathBuilder::new();
        wave.move_to(left, y);
        let mut x = left;
        while x < head {
            x = (x + 4.0).min(head);
            wave.line_to(x, y + swell * ((x - left) / (34.0 * set.unit) * TAU - t * 5.0).sin() * part(x, left, left + 20.0));
        }
        if let Some(wave) = wave.finish() {
            set.scene.line(wave, -10.0, 7.0 * set.unit, c.tertiary, FADE_SLOW.at(t - 0.4));
        }
        let mut rest = PathBuilder::new();
        rest.move_to(head + 12.0 * set.unit, y);
        rest.line_to(right, y);
        if let Some(rest) = rest.finish().filter(|_| head + 14.0 * set.unit < right) {
            set.scene.line(rest, -10.0, 7.0 * set.unit, c.container, FADE_SLOW.at(t - 0.4));
        }
    }

    /// Il calendario che torna all'indietro foglio per foglio, fino al giorno del primo ascolto.
    fn first(&self, set: &mut Set) {
        let (t, c) = (set.t, set.c);
        let Some((song, day)) = &self.tale.first else { return };
        let (month, number) = month_day(self.tale.year, *day);
        let r = set.stage.r();
        let away = SLOW.at(t - 1.75);
        let (w, h) = (r * 1.12, r * 1.3);
        let spot = set.middle(mix(0.0, 160.0, away)).shift(-r * 0.46 * away, -r * 0.18 * away, 0.0).yaw(0.35 * away).roll(-0.09 * away);
        let come = SLOW.at(t - 0.05);
        let spot = spot.shift(0.0, (1.0 - come) * 300.0, 0.0);
        let sheet = |month: usize, day: Option<u16>| {
            self.made(&format!("foglio{month}-{day:?}"), c.primary, || {
                let mut svg = format!(r#"<rect width="112" height="130" fill="{}"/><rect width="112" height="34" fill="{}"/>"#, hex(c.second), hex(c.primary));
                for x in [28.0, 84.0] {
                    let _ = write!(svg, r##"<circle cx="{x}" cy="6" r="3.4" fill="#000" fill-opacity="0.35"/>"##);
                }
                self.letters.text(&mut svg, &MONTHS[month].to_uppercase(), (56.0, 25.5), 13.0, 800, c.on_primary, 1.0, 1);
                match day {
                    Some(day) => self.letters.text(&mut svg, &day.to_string(), (56.0, 104.0), 70.0, 900, c.on_second, 1.0, 1),
                    None => {
                        for i in 0..28 {
                            let _ = write!(svg, r#"<circle cx="{}" cy="{}" r="3.4" fill="{}" fill-opacity="0.4"/>"#, 14 + i % 7 * 14, 52 + i / 7 * 18, hex(c.on_second));
                        }
                    }
                }
                self.letters.picture(&svg, (112.0, 130.0), 3.0)
            })
        };
        set.scene.shadow(&spot, w, h, 14.0, 1.0);
        set.scene.slab(&spot, (w, h, 18.0), Face::image(&sheet(month, Some(number))).round(r * 0.06), c.deep);
        // Da dicembre al mese giusto: ogni foglio gira sul bordo in alto.
        let pages: Vec<usize> = (month..12).rev().collect();
        let each = 1.1 / pages.len() as f32;
        for (i, page) in pages.iter().enumerate() {
            let turn = emphasized(part(t, 0.45 + i as f32 * each, 0.45 + i as f32 * each + 0.5));
            if turn >= 0.995 {
                continue;
            }
            let hinge = spot.shift(0.0, -h / 2.0, -11.0 - (pages.len() - i) as f32 * 1.2).pitch(turn * 2.9);
            let pose = hinge.shift(0.0, h / 2.0, 0.0);
            let light = lit(pose.direction([0.0, 0.0, -1.0])).max(0.55);
            set.scene.bias = 40.0 + (pages.len() - i) as f32 + pose.depth();
            set.scene.quad(&pose, w, h, Face::image(&sheet(*page, None)).round(r * 0.06).light(light).alpha(1.0 - part(turn, 0.5, 0.82)));
            set.scene.bias = 0.0;
        }
        // La copertina esce da dietro e viene avanti.
        let front = GRAND.at(t - 1.8);
        if front > 0.0 {
            let side = r * 1.18;
            let pose = set.middle(mix(700.0, -70.0, front)).shift(r * 0.26 * front, r * 0.26 * front, 0.0).yaw(-0.28 + (1.0 - front) * 3.0).roll(0.05);
            self.plate(set, &pose, song.cover.as_ref(), side, part(t, 1.8, 2.0));
        }
    }

    /// Quattro copertine da toccare; poi le sbagliate cadono e quella giusta viene avanti.
    fn quiz(&self, set: &mut Set) {
        let (t, c) = (set.t, set.c);
        let Some(quiz) = &self.tale.quiz else { return };
        let places = quiz_places(&set.stage, set.unit);
        let answer = set.touch.answer;
        let after = answer.picked.map(|_| t - answer.at);
        let (sx, sy) = set.sway();
        if after.is_some_and(|a| a > 0.2) && answer.picked == Some(quiz.right) {
            self.confetti(set, [set.stage.x, set.stage.y, 0.0], answer.at + 0.2, 80);
        }
        for (i, (x, y, side)) in places.into_iter().enumerate() {
            let song = &self.tale.songs[quiz.options[i]];
            let come = SLOW.at(t - 0.55 - i as f32 * 0.09);
            let mut pose = Pose::at(x, y + (1.0 - come) * 500.0, 0.0);
            let mut alpha = 1.0;
            let mut side = side;
            let mut turn = (1.0 - come) * -2.2;
            let mut title = 1.0;
            if let Some(after) = after {
                title = 1.0 - part(after, 0.0, 0.2);
                if i == quiz.right {
                    let go = SLOW.at(after - 0.15);
                    pose = Pose::at(mix(x, set.stage.x, go), mix(y, set.stage.y, go), mix(0.0, -60.0, go));
                    side *= mix(1.0, 1.5, go);
                    turn += TAU * GRAND.at(after - 0.15);
                    set.scene.glow([set.stage.x, set.stage.y, 40.0], side * 1.3, c.glow, 0.7 * go);
                } else {
                    // Cade indietro girando.
                    let fall = (after - 0.05 * i as f32).max(0.0);
                    pose = Pose::at(x + (x - set.stage.x) * fall * 0.7, y + 900.0 * fall * fall, 320.0 * fall).roll((x - set.stage.x).signum() * fall * 1.6);
                    alpha = 1.0 - part(fall, 0.7, 1.1);
                }
                if answer.picked == Some(i) {
                    pose = pose.scale(1.0 - 0.12 * hump(after, 0.0, 0.25));
                }
            }
            if alpha <= 0.0 {
                continue;
            }
            let float = (t * 1.3 + i as f32 * 1.7).sin();
            let pose = pose.yaw(sx * 1.6 + turn + float * 0.09).pitch(sy * 1.6 + (t * 1.1 + i as f32).cos() * 0.07);
            self.plate(set, &pose, song.cover.as_ref(), side, alpha);
            if title > 0.0 {
                let under = Pose::at(x, y + side / 2.0 + 20.0 * set.unit + (1.0 - come) * 500.0, -4.0);
                self.write(set, &under, &song.name, 15.0 * set.unit, 700, c.ink, side, title);
            }
        }
    }

    fn vinyl(&self, c: &Tones) -> Arc<Picture> {
        self.made("vinile", c.deep, || {
            let mut svg = String::from(r##"<rect width="200" height="200" fill="#0e0d10"/>"##);
            for i in 0..22 {
                let _ = write!(svg, r##"<circle cx="100" cy="100" r="{}" fill="none" stroke="#fff" stroke-opacity="{}" stroke-width="0.7"/>"##, 42.0 + i as f32 * 2.6, if i % 5 == 0 { 0.2 } else { 0.09 });
            }
            // La luce sui solchi: due spicchi opposti.
            for (a, b) in [(-2.5f32, -2.0f32), (0.64, 1.14)] {
                let at = |angle: f32| (100.0 + angle.cos() * 98.0, 100.0 + angle.sin() * 98.0);
                let ((x1, y1), (x2, y2)) = (at(a), at(b));
                let _ = write!(svg, r##"<path d="M100 100 L{x1} {y1} A98 98 0 0 1 {x2} {y2} Z" fill="#fff" fill-opacity="0.09"/>"##);
            }
            self.letters.picture(&svg, (200.0, 200.0), 2.6)
        })
    }

    /// Il disco visto di fronte: i riflessi restano fermi e gira solo l'etichetta.
    fn disc(&self, set: &mut Set, pose: &Pose, radius: f32, cover: Option<&String>, turn: f32) {
        let light = lit(pose.direction([0.0, 0.0, -1.0]));
        let round = Outline::of(Shape::Circle, 0.0);
        set.scene.medal(pose, radius, 5.0, &round, Face::image(&self.vinyl(set.c)), Face::flat([14, 13, 16]), [30, 28, 34]);
        let keep = set.scene.bias;
        set.scene.bias = keep + 0.5;
        let label = pose.shift(0.0, 0.0, -3.0).roll(turn);
        set.scene.quad(&label, radius * 0.76, radius * 0.76, Face::image(&self.art(cover, set.c)).round(radius).light(light));
        set.scene.bias = keep + 0.8;
        set.scene.quad(&label, radius * 0.07, radius * 0.07, Face::flat([14, 13, 16]).round(radius));
        set.scene.bias = keep;
    }

    /// Prima una forma misteriosa che cambia, poi la custodia si gira ed esce il vinile.
    fn top_song(&self, set: &mut Set) {
        let (t, c) = (set.t, set.c);
        let song = &self.tale.songs[0];
        let r = set.stage.r();
        const SHOW: f32 = 1.35;
        if t < SHOW + 0.3 {
            let leave = part(t, SHOW - 0.05, SHOW + 0.3);
            let size = r * 0.62 * SLOW.at(t - 0.1) * (1.0 + leave * 1.6);
            let pose = set.middle(0.0).yaw(t * 3.2);
            let face = |set: &Set| Face::flat(set.c.primary).alpha(1.0 - leave);
            let outline = parade(t, 0.34, 0);
            let (front, back) = (face(set), face(set));
            set.scene.medal(&pose, size, r * 0.2, &outline, front, back, c.container);
            // Sulla faccia che si vede.
            let ahead = pose.direction([0.0, 0.0, -1.0])[2] < 0.0;
            let mark = if ahead { pose.shift(0.0, 0.0, -r * 0.12) } else { pose.shift(0.0, 0.0, r * 0.12).yaw(PI) };
            set.scene.bias = r;
            self.write(set, &mark, "?", r * 0.62, 900, c.on_primary, r, (1.0 - leave) * part(t, 0.15, 0.3));
            set.scene.bias = 0.0;
        }
        let come = GRAND.at(t - SHOW);
        if come <= 0.0 {
            return;
        }
        set.scene.glow([set.stage.x, set.stage.y, 200.0], r * 1.7, c.glow, 0.75 * come + 0.3 * set.touch.beat);
        let side = (r * 1.36).min(set.stage.rx * 1.25);
        let out = GRAND.at(t - SHOW - 0.75);
        let base = set.middle(mix(900.0, 0.0, come)).yaw((1.0 - come) * 5.2 + 0.2).shift(-side * 0.2 * out, 0.0, 0.0);
        let disc = base.shift(side * 0.46 * out, 0.0, side * 0.05);
        // Il disco resta dietro alla custodia finché le due facce guardano avanti.
        set.scene.bias = -30.0;
        self.disc(set, &disc, side * 0.47, song.cover.as_ref(), t * 1.9);
        set.scene.bias = 0.0;
        self.plate(set, &base, song.cover.as_ref(), side, part(t, SHOW, SHOW + 0.15));
        self.confetti(set, [set.stage.x, set.stage.y, 0.0], SHOW + 0.1, 90);
    }

    /// Cinque copertine che si girano una alla volta, dalla quinta alla prima.
    fn songs(&self, set: &mut Set) {
        let count = self.tale.songs.len().min(5);
        for (i, song) in self.tale.songs[..count].iter().enumerate() {
            let (x, y, side) = row_place(&set.stage, i, count);
            let t = set.t - row_time(i, count);
            if t <= 0.0 {
                continue;
            }
            let (sx, sy) = set.sway();
            let flip = GRAND.at(t);
            let float = (set.t * 1.2 + i as f32 * 0.9).sin() * 0.1;
            let pose = Pose::at(x, y - 40.0 * hump(t, 0.0, 0.5), mix(-420.0, 0.0, NORMAL.at(t))).yaw((1.0 - flip) * -3.4 + sx * 2.2 + float).pitch(sy * 1.5);
            if i == 0 {
                set.scene.glow([x, y, 30.0], side * 1.25, set.c.tertiary, 0.35 * SLOW.at(t));
            }
            self.plate(set, &pose, song.cover.as_ref(), side, part(t, 0.0, 0.12));
        }
        if self.tale.songs[0].plays > 1 {
            let (x, y, _) = row_place(&set.stage, 0, count);
            self.confetti(set, [x, y, -40.0], row_time(0, count) + 0.2, 44);
        }
    }

    /// La corsa: barre spesse che crescono mese dopo mese e si sorpassano.
    fn race(&self, set: &mut Set) {
        let (t, c) = (set.t, set.c);
        let runners = &self.tale.race;
        let (from, to) = self.tale.months;
        let at = from as f32 + soft(t, 0.9, RACE_END - 0.2) * (to - from) as f32;
        // Quanto aveva ognuno in quel momento, contando il mese in corso a poco a poco.
        let value = |sums: &[f32; 12]| {
            let month = (at.floor() as usize).min(11);
            let start = if from == 0 { 0.0 } else { sums[from - 1] };
            let first = mix(start, sums[from], part(t, 0.3, 0.9));
            if at <= from as f32 { first } else { mix(sums[month], sums[(month + 1).min(to)], at.fract()) }
        };
        let now: Vec<f32> = runners.iter().map(|r| value(&r.sums)).collect();
        let best = now.iter().copied().fold(1e-3, f32::max);
        let final_best = runners.iter().map(|r| r.sums[to]).fold(1e-3, f32::max);
        let count = runners.len() as f32;
        let lane = (set.stage.ry * 2.0 / (count + 0.9)).min(92.0 * set.unit);
        let left = -set.stage.rx * 0.94;
        let track = set.stage.rx * 1.88 - lane * 0.62;
        let base = Pose::at(set.stage.x, set.stage.y, 60.0).yaw(0.16 + set.sway().0).pitch(0.14 + set.sway().1);
        let top = -lane * (count + 0.9) / 2.0;
        for (i, runner) in runners.iter().enumerate() {
            // Il posto si calcola da quanto gli altri sono avanti: così i sorpassi scivolano.
            let place: f32 = now.iter().enumerate().filter(|(j, _)| *j != i).map(|(j, v)| {
                let ahead = (v - now[i]) / (best * 0.012) + if j < i { 0.2 } else { -0.2 };
                1.0 / (1.0 + (-ahead * 3.0).exp())
            }).sum();
            let come = SLOW.at(t - 0.15 - i as f32 * 0.07);
            // Tutti insieme crescono con l'anno, non solo tra loro.
            let long = (now[i] / best * mix(0.35, 1.0, best / final_best) * track).max(lane * 0.2) * come;
            let y = top + lane * (place + 0.62);
            let tall = lane * 0.36;
            let win = i == 0 && t > RACE_END;
            let color = if win { c.tertiary } else { blend(c.primary, c.container, place / count * 0.9) };
            let bar = base.shift(left + long / 2.0, y, 0.0);
            set.scene.slab(&bar, (long, tall, tall * 1.1), Face::flat(color).round(tall * 0.42), shade(color, 0.6));
            let head = base.shift(left + long + lane * 0.16, y, -tall * 0.75).yaw((1.0 - come) * 4.0 + if win { TAU * GRAND.at(t - RACE_END) } else { 0.0 });
            let shape = [Shape::Sunny, Shape::Cookie9, Shape::Clover4, Shape::Cookie7, Shape::Flower][i % 5];
            let picture = Face::image(&self.art(runner.cover.as_ref(), c));
            let grow = 1.0 + if win { 0.22 * FAST.at(t - RACE_END) } else { 0.0 };
            set.scene.medal(&head, lane * 0.32 * grow * come, lane * 0.1, &Outline::of(shape, long * 0.012), picture.clone(), picture, c.deep);
            let size = lane * 0.24;
            let (label, (w, h)) = self.label(&runner.name, size, 800, c.ink, track * 0.86);
            set.scene.bias = 80.0;
            set.scene.quad(&base.shift(left + w / 2.0 - size * 0.1, y - tall * 0.5 - h * 0.56, -tall * 0.5), w, h, Face::image(&label).alpha(come));
            set.scene.bias = 0.0;
        }
        let month = at.round() as usize;
        if t < RACE_END + 0.6 {
            let turn = (at - at.round()) * 1.9;
            let pose = base.shift(set.stage.rx * 0.62, -top + lane * 0.1, -30.0).pitch(turn);
            self.write(set, &pose, MONTHS[month.min(11)], 34.0 * set.unit, 900, c.quiet, 300.0 * set.unit, part(t, 0.3, 0.6) * (1.0 - part(t, RACE_END, RACE_END + 0.5)));
        } else {
            self.confetti(set, [set.stage.x, set.stage.y - set.stage.ry * 0.5, 0.0], RACE_END + 0.6, 60);
        }
    }

    /// Il ritratto in una medaglia che cambia forma, coi suoi brani che le girano attorno.
    fn top_artist(&self, set: &mut Set) {
        let (t, c) = (set.t, set.c);
        let artist = &self.tale.artists[0];
        let r = set.stage.r();
        let come = GRAND.at(t - 0.1);
        let size = r * 0.68 * (1.0 + 0.04 * set.touch.beat);
        set.scene.glow([set.stage.x, set.stage.y, 260.0], r * 1.6, c.glow, 0.8 * come);
        let pose = set.middle(mix(1400.0, 0.0, come)).yaw((1.0 - come) * 9.0 + (t * 0.7).sin() * 0.3).roll((1.0 - come) * 0.6);
        let face = Face::image(&self.art(artist.cover.as_ref(), c));
        set.scene.medal(&pose, size, r * 0.17, &parade(t, 1.7, 4), face.clone(), face, c.container);
        // L'anello inclinato: davanti passa sopra, dietro sotto.
        let own: Vec<_> = self.tale.songs.iter().filter(|s| s.by.split(", ").any(|n| n == artist.name) && s.cover.is_some()).take(5).collect();
        let ring = own.len().max(1) * 3;
        for i in 0..ring {
            let angle = i as f32 / ring as f32 * TAU + t * 0.55;
            let out = SLOW.at(t - 0.7 - i as f32 * 0.03) * set.stage.rx.min(r * 1.2) * 0.94;
            let spot = [set.stage.x + angle.cos() * out, set.stage.y + angle.sin() * out * 0.3 + angle.cos() * out * 0.2, angle.sin() * -out];
            let pose = Pose::at(spot[0], spot[1], spot[2]).yaw(angle.cos() * -0.5 + set.sway().0);
            if i % 3 == 0 && !own.is_empty() {
                self.plate(set, &pose, own[i / 3].cover.as_ref(), r * 0.3, 1.0);
            } else {
                let color = if i % 2 == 0 { c.tertiary } else { c.primary };
                let outline = parade(t + i as f32, 1.3, i);
                let small = r * 0.055;
                set.scene.medal(&pose.yaw(t * 1.4 + i as f32), small, small * 0.7, &outline, Face::flat(color), Face::flat(color), blend(color, c.glow, 0.65));
            }
        }
    }

    /// Lo scaffale: i dischi scorrono davanti uno per uno, fino al primo, e si specchiano sul piano.
    fn albums(&self, set: &mut Set) {
        let (t, c) = (set.t, set.c);
        let all = &self.tale.albums;
        let count = all.len();
        let side = (set.stage.ry * 1.2).min(set.stage.rx * 1.14);
        let step = (SHELF_END - 1.5) / (count - 1) as f32;
        let focus = (count - 1) as f32 - (0..count - 1).map(|k| SLOW.at(t - 1.1 - k as f32 * step)).sum::<f32>();
        let win = GRAND.at(t - SHELF_END + 0.1);
        let floor = set.stage.y + side * 0.5 - side * 0.12;
        for (i, album) in all.iter().enumerate() {
            let away = i as f32 - focus;
            let (near, sign) = (away.abs().min(1.0), away.signum());
            let come = SLOW.at(t - 0.1 - i as f32 * 0.06);
            let x = set.stage.x + sign * (near * side * 0.72 + (away.abs() - near).max(0.0) * side * 0.3) + set.touch.tilt.0 * 40.0;
            let hop = -side * 0.1 * if i == 0 { win } else { 0.0 };
            let pose = Pose::at(x, floor - side / 2.0 + (1.0 - come) * -500.0 + hop, near * side * 0.7 - 20.0 * (1.0 - near)).yaw(-sign * near * 1.08 + set.sway().0 + if i == 0 { win * TAU } else { 0.0 });
            let alpha = come.clamp(0.0, 1.0) * (1.0 - part(away.abs(), 3.2, 4.2));
            if alpha <= 0.0 {
                continue;
            }
            // Il riflesso: la stessa copertina capovolta che svanisce.
            let down = pose.shift(0.0, side * 1.02 - hop * 2.0, 0.0);
            let picture = self.art(album.cover.as_ref(), c);
            set.scene.bias = -1.0;
            set.scene.quad(&down, side, side, Face { skin: Skin::Image(picture, [0.0, 1.0, 1.0, 0.0]), round: side * 0.1, alpha: 0.4 * alpha, melt: 2.2, ..Default::default() });
            set.scene.bias = 0.0;
            self.plate(set, &pose, album.cover.as_ref(), side, alpha);
            if near < 0.98 {
                let rank = pose.shift(-side * 0.5, -side * 0.5, -side * 0.12);
                let small = side * 0.15 * (1.0 - near);
                set.scene.bias = 40.0;
                let outline = parade(t, 1.2, i);
                set.scene.quad(&rank, small * 2.32, small * 2.32, Face::flat(c.tertiary).cut(outline));
                set.scene.bias = 41.0;
                self.write(set, &rank, &(i + 1).to_string(), side * 0.15, 900, c.on_tertiary, 100.0, (1.0 - near * 1.2).max(0.0));
                set.scene.bias = 0.0;
            }
        }
        if t > SHELF_END {
            self.confetti(set, [set.stage.x, set.stage.y - side * 0.2, -60.0], SHELF_END, 60);
        }
    }

    /// La città dell'anno: una strada per mese, un palazzo per giorno, alto quanto si è ascoltato.
    fn city(&self, set: &mut Set) {
        let (t, c) = (set.t, set.c);
        let Some((record, most)) = self.tale.record else { return };
        let (from, to) = self.tale.months;
        let streets = (to - from + 1).max(4) as f32;
        // La pianta è larga 31 giorni; le strade si allargano per riempire un quadrato.
        let cell = (set.stage.rx * 2.0 / 37.0).min(set.stage.ry * 2.0 / 29.0);
        let deep = (cell * 27.0 / streets).min(cell * 4.6);
        let come = GRAND.at(t - 0.05);
        let turn = (1.0 - come) * -1.3 + 0.36 + (t * 0.17).sin() * 0.1 + set.touch.tilt.0 * 0.7;
        let base = Pose::at(set.stage.x, set.stage.y + set.stage.ry * 0.2, cell * 9.0).pitch(0.98 - set.touch.tilt.1 * 0.2).roll(turn);
        let light = |pose: &Pose, n: Point| lit(pose.direction(n));
        let (roof, front, side_r, side_l) = (light(&base, [0.0, 0.0, -1.0]), light(&base, [0.0, 1.0, 0.0]), light(&base, [1.0, 0.0, 0.0]), light(&base, [-1.0, 0.0, 0.0]));
        let ground = base.shift(0.0, 0.0, 1.0);
        let plan = (cell * 33.0, deep * (streets + 0.4));
        set.scene.bias = -2_000.0;
        set.scene.quad(&ground, plan.0, plan.1, Face::flat(blend(c.low, c.container, 0.5)).round(cell * 1.6).alpha(0.9 * come.clamp(0.0, 1.0)));
        set.scene.bias = 0.0;
        let high = cell * 11.0;
        let mut best_top = [0.0; 3];
        for (day, plays) in self.tale.days.iter().enumerate() {
            let day = day as u16;
            let (month, n) = month_day(self.tale.year, day);
            if month < from || month > to {
                continue;
            }
            let x = (f32::from(n) - 16.0) * cell;
            let y = ((month - from) as f32 - (to - from) as f32 / 2.0) * deep;
            let (hw, hd) = (cell * 0.4, (deep * 0.38).min(cell * 1.25));
            let grow = SLOW.at(t - 0.35 - (month - from) as f32 * 0.075 - f32::from(n) * 0.012);
            let tall = if *plays == 0 { 0.0 } else { high * (f32::from(*plays) / f32::from(most)).powf(0.8).max(0.05) * grow.max(0.0) };
            let is_best = day == record;
            let color = if is_best { c.tertiary } else { blend(c.container, c.primary, (f32::from(*plays) / f32::from(most) * 1.3).min(1.0)) };
            let at = |dx: f32, dy: f32, z: f32| base.point([x + dx * hw, y + dy * hd, -z]);
            if *plays == 0 {
                set.scene.bias = -1_500.0;
                set.scene.patch([at(-1.0, -1.0, 0.0), at(1.0, -1.0, 0.0), at(1.0, 1.0, 0.0), at(-1.0, 1.0, 0.0)], c.container, 0.62, 0.55 * grow.clamp(0.0, 1.0));
                set.scene.bias = 0.0;
                continue;
            }
            // Ogni palazzo si ordina per dove poggia: i suoi lati restano insieme.
            let foot = base.point([x, y, 0.0])[2];
            let mut wall = |a: Point, b: Point, cc: Point, d: Point, light: f32, step: f32| {
                let depth = (a[2] + b[2] + cc[2] + d[2]) / 4.0;
                set.scene.bias = depth - foot + step;
                set.scene.patch([a, b, cc, d], color, light, 1.0);
            };
            wall(at(-1.0, 1.0, 0.0), at(1.0, 1.0, 0.0), at(1.0, 1.0, tall), at(-1.0, 1.0, tall), front, 0.02);
            if turn > 0.0 {
                wall(at(-1.0, -1.0, 0.0), at(-1.0, 1.0, 0.0), at(-1.0, 1.0, tall), at(-1.0, -1.0, tall), side_l, 0.01);
            } else {
                wall(at(1.0, -1.0, 0.0), at(1.0, 1.0, 0.0), at(1.0, 1.0, tall), at(1.0, -1.0, tall), side_r, 0.01);
            }
            wall(at(-1.0, -1.0, tall), at(1.0, -1.0, tall), at(1.0, 1.0, tall), at(-1.0, 1.0, tall), roof * 1.12, 0.03);
            set.scene.bias = 0.0;
            if is_best {
                best_top = at(0.0, 0.0, tall);
            }
        }
        // I nomi dei mesi all'inizio di ogni strada.
        for month in from..=to {
            let y = ((month - from) as f32 - (to - from) as f32 / 2.0) * deep;
            let pose = base.shift(-cell * 18.2, y, 0.0);
            self.write(set, &pose, short_month(month), (deep * 0.8).min(cell * 1.9), 800, c.quiet, 90.0, part(t, 0.4, 0.8));
        }
        // La bandierina sul giorno record, sempre rivolta a chi guarda.
        let flag = SLOW.at(t - 1.6);
        set.scene.glow(best_top, cell * 5.0, c.tertiary, 0.8 * flag * (0.8 + 0.2 * (t * 3.0).sin() + 0.4 * set.touch.beat));
        let size = 22.0 * set.unit;
        let text = format!("{most} ascolti");
        let (label, (w, h)) = self.label(&text, size, 900, c.on_tertiary, 300.0);
        let pose = Pose::at(best_top[0], best_top[1] - size * 1.3 - (1.0 - flag) * 60.0, best_top[2]).scale(flag.max(0.01));
        set.scene.bias = 3_000.0;
        set.scene.quad(&pose, w + size, h, Face::flat(c.tertiary).round(h).alpha(part(t, 1.6, 1.75)));
        set.scene.bias = 3_001.0;
        set.scene.quad(&pose, w, h, Face::image(&label).alpha(part(t, 1.6, 1.75)));
        set.scene.bias = 0.0;
    }

    /// Un nastro che si avvolge attorno al numero dei giorni.
    fn streak(&self, set: &mut Set) {
        let (t, c) = (set.t, set.c);
        let Some((a, b)) = self.tale.streak else { return };
        let number = (b - a + 1).to_string();
        let r = set.stage.r();
        let size = (r * 1.25).min(set.stage.rx * 1.45 / self.letters.width(&number));
        let sway = set.sway();
        let (x, y) = (set.stage.x, set.stage.y);
        set.scene.glow([x, y, 300.0], r * 1.5, c.glow, 0.7);
        let place = |i: usize, dx: f32| {
            let come = GRAND.at(t - 0.2 - i as f32 * 0.12);
            Pose::at(x + dx, y - (1.0 - come) * 500.0, 0.0).yaw(sway.0 * 2.0 + (1.0 - come) * 3.0).pitch(sway.1 * 1.4 + 0.08)
        };
        self.letters.carve(&mut set.scene, &number, size, size * 0.24, c.ink, c.primary, 1.0, place);
        const PIECES: usize = 132;
        const LOOPS: f32 = 2.4;
        let grown = emphasized(part(t, 0.5, 3.0));
        let radius = (size * self.letters.width(&number) * 0.62 + r * 0.16).min(set.stage.rx * 0.98);
        let wide = r * 0.17;
        let at = |s: f32| {
            let angle = s * LOOPS * TAU + t * 0.5;
            // Il nastro respira e si torce un po'.
            let ripple = (angle * 1.7 + t * 1.8).sin();
            let y = y + mix(-0.72, 0.72, s) * r + ripple * r * 0.05;
            let far = radius * (1.0 + 0.05 * ripple);
            let lean = 0.32 * (angle + 0.6).sin();
            let middle = [x + angle.cos() * far, y, angle.sin() * far];
            let half = [lean * wide * angle.cos() * 0.5, wide * 0.5, lean * wide * angle.sin() * 0.5];
            let out = [angle.cos(), -lean * 0.6, angle.sin()];
            ([middle[0] - half[0], middle[1] - half[1], middle[2] - half[2]], [middle[0] + half[0], middle[1] + half[1], middle[2] + half[2]], out)
        };
        let last = (PIECES as f32 * grown) as usize;
        for i in 0..last {
            let (s, e) = (i as f32 / PIECES as f32, (i as f32 + 1.06) / PIECES as f32);
            let ((a, b, out), (d, cc, _)) = (at(s), at(e));
            // Dietro si vede il rovescio.
            let back = out[2] > 0.0;
            let light = lit(if back { out.map(|v| -v) } else { out });
            // Una tacca per giorno, come su un metro: solo se si possono distinguere.
            let color = if back { c.container } else { c.tertiary };
            set.scene.patch([a, d, cc, b], color, light * if back { 0.8 } else { 1.05 }, 1.0);
        }
    }

    /// Le ventiquattro ore in cerchio, alte quanto si è ascoltato, col sole o la luna sopra.
    fn moment(&self, set: &mut Set) {
        let (t, c) = (set.t, set.c);
        let hours = &self.tale.hours;
        let best = best_hour(&self.tale);
        let most = hours[best].max(1) as f32;
        let radius = (set.stage.rx * 0.8).min(set.stage.ry * 0.86);
        let come = GRAND.at(t - 0.1);
        // Gira finché l'ora migliore non arriva davanti.
        let turn = -(best as f32) / 24.0 * TAU + (1.0 - come) * -4.0 + (t * 0.35).sin() * 0.14 + set.touch.tilt.0 * 0.8;
        let base = Pose::at(set.stage.x, set.stage.y + set.stage.ry * 0.34, radius * 0.75).pitch(1.02 - set.touch.tilt.1 * 0.2);
        let ring = Outline::of(Shape::Circle, 0.0);
        set.scene.bias = -900.0;
        set.scene.medal(&base.shift(0.0, 0.0, 9.0), radius * 1.24 * come.max(0.01), 16.0, &ring, Face::flat(blend(c.low, c.container, 0.75)), Face::flat(c.deep), c.deep);
        set.scene.bias = -800.0;
        set.scene.quad(&base, radius * 1.24, radius * 1.24, Face::flat(c.top).round(radius).alpha(0.8 * come.clamp(0.0, 1.0)));
        set.scene.bias = 0.0;
        let width = radius * TAU / 24.0 * 0.62;
        for (h, plays) in hours.iter().enumerate() {
            let angle = turn + h as f32 / 24.0 * TAU;
            let grow = SLOW.at(t - 0.5 - h as f32 * 0.035);
            let tall = (*plays as f32 / most).powf(0.8) * radius * 0.86 * grow.max(0.0) * (1.0 + if h == best { 0.07 * set.touch.beat } else { 0.0 });
            let spot = base.roll(-angle).shift(0.0, radius * 0.94, 0.0);
            let color = if h == best { c.tertiary } else { blend(c.container, c.primary, 0.25 + 0.75 * *plays as f32 / most) };
            let foot = spot.depth();
            let (hw, hd) = (width / 2.0, width / 2.0);
            let at = |x: f32, y: f32, z: f32| spot.point([x * hw, y * hd, -z]);
            let tall = tall.max(2.0);
            for (n, [a, b, cc, d]) in [
                ([0.0, 1.0, 0.0], [at(-1.0, 1.0, 0.0), at(1.0, 1.0, 0.0), at(1.0, 1.0, tall), at(-1.0, 1.0, tall)]),
                ([1.0, 0.0, 0.0], [at(1.0, 1.0, 0.0), at(1.0, -1.0, 0.0), at(1.0, -1.0, tall), at(1.0, 1.0, tall)]),
                ([-1.0, 0.0, 0.0], [at(-1.0, -1.0, 0.0), at(-1.0, 1.0, 0.0), at(-1.0, 1.0, tall), at(-1.0, -1.0, tall)]),
                ([0.0, -1.0, 0.0], [at(1.0, -1.0, 0.0), at(-1.0, -1.0, 0.0), at(-1.0, -1.0, tall), at(1.0, -1.0, tall)]),
                ([0.0, 0.0, -1.0], [at(-1.0, -1.0, tall), at(1.0, -1.0, tall), at(1.0, 1.0, tall), at(-1.0, 1.0, tall)]),
            ] {
                let normal = spot.direction(n);
                let look = [set.scene.look.0 - a[0], set.scene.look.1 - a[1], -EYE - a[2]];
                if normal[0] * look[0] + normal[1] * look[1] + normal[2] * look[2] <= 0.0 {
                    continue;
                }
                let depth = (a[2] + b[2] + cc[2] + d[2]) / 4.0;
                set.scene.bias = depth - foot + if n[2] != 0.0 { 0.02 } else { 0.01 };
                set.scene.patch([a, b, cc, d], color, lit(normal) * if n[2] != 0.0 { 1.1 } else { 1.0 }, 1.0);
            }
            set.scene.bias = 0.0;
            if h % 3 == 0 || h == best {
                // Il numero dell'ora, disteso sul bordo e dritto per chi guarda.
                let out = radius * 1.12;
                let pose = base.shift(angle.sin() * out, angle.cos() * out, -1.0);
                set.scene.bias = 30.0;
                self.write(set, &pose, &h.to_string(), if h == best { 22.0 } else { 15.0 } * set.unit, 900, if h == best { c.tertiary } else { c.quiet }, 90.0, part(t, 0.8, 1.2));
                set.scene.bias = 0.0;
            }
        }
        // Il cielo: di giorno il sole, di notte la luna, che sale dietro al quadrante.
        let rise = GRAND.at(t - 0.9);
        let size = radius * 0.3;
        let day = matches!(quarter(&self.tale), 1 | 2);
        let spot = Pose::at(set.stage.x + radius * 0.5 * (t * 0.2).cos() * if day { 1.0 } else { -1.0 }, mix(set.stage.y + radius * 0.5, set.stage.y - set.stage.ry * 0.7, rise), radius * 1.4).yaw((t * 0.5).sin() * 0.5);
        let glow = if day { [255, 196, 90] } else { [170, 190, 255] };
        set.scene.glow([spot.point([0.0; 3])[0], spot.point([0.0; 3])[1], radius * 1.5], size * 3.4, glow, 0.6 * rise.clamp(0.0, 1.0));
        if day {
            set.scene.medal(&spot, size, size * 0.4, &Outline::of(Shape::SoftBurst, t * 0.4), Face::flat([255, 206, 92]), Face::flat([255, 206, 92]), [214, 130, 40]);
        } else {
            let moon = self.made("luna", [0; 3], || {
                let svg = r##"<rect width="100" height="100" fill="#dfe4f7"/><circle cx="34" cy="36" r="10" fill="#bcc5e6"/><circle cx="64" cy="58" r="14" fill="#c4cceb"/><circle cx="60" cy="28" r="5" fill="#bcc5e6"/><circle cx="36" cy="68" r="6" fill="#c4cceb"/>"##;
                self.letters.picture(svg, (100.0, 100.0), 2.0)
            });
            set.scene.medal(&spot, size, size * 0.4, &Outline::of(Shape::Circle, 0.0), Face::image(&moon), Face::image(&moon), [140, 150, 190]);
            for i in 0..26 {
                let at = [set.area.w * chance(i * 3 + 50), set.area.h * chance(i * 3 + 51) * 0.62, 600.0];
                let twinkle = 0.5 + 0.5 * (t * (1.0 + chance(i) * 2.0) + i as f32).sin();
                set.scene.glow(at, (5.0 + 5.0 * chance(i * 3 + 52)) * set.unit, [255, 255, 255], twinkle * rise.clamp(0.0, 1.0));
            }
        }
    }

    /// Un pianeta di copertine che gira.
    fn world(&self, set: &mut Set) {
        let (t, c) = (set.t, set.c);
        let own: Vec<&String> = match &self.tale.fresh {
            Some(new) if new.covers.len() >= 3 => new.covers.iter().collect(),
            _ => self.tale.artists.iter().filter_map(|a| a.cover.as_ref()).collect(),
        };
        let count = own.len().clamp(26, 40);
        let radius = set.stage.r() * 0.8;
        let come = GRAND.at(t - 0.15);
        set.scene.glow([set.stage.x, set.stage.y, radius], radius * 1.7, c.glow, 0.75 * come.clamp(0.0, 1.0) + 0.25 * set.touch.beat);
        let side = (radius * 3.0 / (count as f32).sqrt()).min(radius * 0.72);
        let base = Pose::at(set.stage.x, set.stage.y, radius * 0.9).pitch(-0.3 + set.sway().1 * 2.0).yaw(-t * 0.42 - (1.0 - come) * 5.0 - set.touch.tilt.0 * 1.6);
        for i in 0..count {
            // Punti sparsi in modo uguale su una sfera, a spirale.
            let lat = (1.0 - (i as f32 + 0.5) / count as f32 * 2.0).asin();
            let lon = i as f32 * 2.399_963;
            let burst = 1.0 + (1.0 - SLOW.at(t - 0.2 - i as f32 * 0.02)) * 3.0;
            let pose = base.yaw(lon).pitch(lat).shift(0.0, 0.0, -radius * burst);
            let normal = pose.direction([0.0, 0.0, -1.0]);
            let front = normal[2] < 0.12;
            let alpha = part(t, 0.15 + i as f32 * 0.02, 0.35 + i as f32 * 0.02);
            if front {
                let face = Face::image(&self.art(own.get(i % own.len().max(1)).copied(), c)).round(side * 0.18).alpha(alpha).light(lit(normal).max(0.5));
                set.scene.quad(&pose, side, side, face);
            } else {
                set.scene.quad(&pose, side, side, Face::flat(blend(c.container, c.low, 0.4)).round(side * 0.18).alpha(alpha * 0.8));
            }
        }
        // Le lune: forme piccole che passano davanti e dietro.
        for i in 0..7 {
            let angle = t * (0.5 + 0.07 * i as f32) + i as f32 * 0.9;
            let out = radius * (1.22 + 0.05 * i as f32);
            let small = radius * (0.035 + 0.02 * chance(i));
            let pose = Pose::at(set.stage.x + angle.cos() * out, set.stage.y + angle.sin() * out * 0.26 - angle.cos() * out * 0.25, radius * 0.9 + angle.sin() * out).yaw(t + i as f32);
            let color = [c.tertiary, c.primary, c.ink][i as usize % 3];
            set.scene.medal(&pose, small * come.max(0.01), small * 0.6, &Outline::of(PARADE[i as usize * 5 % PARADE.len()], t), Face::flat(color), Face::flat(color), blend(color, c.glow, 0.65));
        }
    }

    /// Va lontanissimo, fa il giro e torna, lasciando la scia.
    fn back(&self, set: &mut Set) {
        let (t, c) = (set.t, set.c);
        let Some(back) = &self.tale.back else { return };
        let r = set.stage.r();
        let route = |p: f32| {
            let angle = p * TAU;
            let far = (1.0 - angle.cos()) / 2.0;
            Pose::at(set.stage.x + angle.sin() * set.stage.rx * 1.5 * (1.0 + far), set.stage.y - far * set.stage.ry * 1.2, far * 2600.0)
        };
        let gone = emphasized(part(t, 0.0, 0.2)) * 0.02 + 0.98 * soft(t, 0.35, 1.95);
        let side = r * 1.22;
        // La scia: copie sempre più piccole e trasparenti della strada appena fatta.
        for i in (1..16).rev() {
            let p = gone - i as f32 * 0.024;
            if p > 0.0 && gone < 0.999 {
                let color = blend(c.tertiary, c.primary, i as f32 / 16.0);
                let small = side * (0.62 - i as f32 * 0.03);
                set.scene.quad(&route(p).roll(p * 9.0), small, small, Face::flat(color).cut(parade(t, 0.5, i)).alpha(0.5 * (1.0 - i as f32 / 16.0)));
            }
        }
        // All'arrivo un'onda di forme si allarga.
        for i in 0..3 {
            let p = part(t, 1.9 + i as f32 * 0.14, 3.0 + i as f32 * 0.14);
            if p > 0.0 && p < 1.0 {
                let size = side * (0.7 + 1.9 * emphasized(p));
                let outline = parade(t, 0.8, i);
                set.scene.quad(&Pose::at(set.stage.x, set.stage.y, 60.0 + i as f32), size, size, Face::flat(c.glow).cut(outline).alpha(0.6 * (1.0 - p)));
            }
        }
        let land = 0.16 * hump(t, 1.92, 2.25);
        let sway = set.sway();
        let pose = route(gone).yaw(gone * TAU * 2.0 + sway.0 * 1.6).pitch(sway.1).scale(1.0 + land);
        self.plate(set, &pose, back.artist.cover.as_ref(), side, 1.0);
        self.confetti(set, [set.stage.x, set.stage.y, 0.0], 1.95, 40);
    }

    /// La macchina del tempo: gli anni ci vengono incontro fino a quello giusto, poi l'età.
    fn age(&self, set: &mut Set) {
        let (t, c) = (set.t, set.c);
        let Some(age) = self.tale.age else { return };
        let (x, y, r) = (set.stage.x, set.stage.y, set.stage.r());
        let gap = (self.tale.year - age.average).max(0);
        let steps = gap.clamp(1, 11);
        let gone = emphasized(part(t, 0.2, 2.5)) * steps as f32;
        // Cerchi come i solchi di un disco, visti da dentro.
        for i in 0..9 {
            let z = (i as f32 * 420.0 - gone * 700.0).rem_euclid(3_780.0) - 500.0;
            let (cx, cy, near) = set.scene.see([x, y, z]);
            let outline = Outline::between(Shape::Cookie12, Shape::Circle, 0.4, t * 0.2 + i as f32);
            let mut path = PathBuilder::new();
            for k in 0..crate::shapes::RAYS {
                let (px, py) = outline.point(k);
                let at = (cx + px * r * 1.35 * near, cy + py * r * 1.35 * near);
                if k == 0 { path.move_to(at.0, at.1) } else { path.line_to(at.0, at.1) }
            }
            path.close();
            if let Some(path) = path.finish() {
                set.scene.line(path, z + 10.0, 6.0 * near * set.unit, c.container, (part(z, 3_300.0, 1_800.0) * part(z, -480.0, -200.0)).clamp(0.0, 1.0) * 0.8);
            }
        }
        for i in 0..=steps {
            let z = (i as f32 - gone) * 640.0;
            let last = i == steps;
            let year = self.tale.year - gap * i / steps;
            let mut alpha = part(z, 3_400.0, 1_600.0) * part(z, -520.0, -180.0);
            if last {
                alpha *= mix(1.0, 0.0, part(t, 2.2, 2.6));
            }
            if alpha > 0.0 && z > -520.0 {
                let side = if i % 2 == 0 { -1.0 } else { 1.0 } * if last { 0.0 } else { 0.42 };
                self.write(set, &Pose::at(x + side * r, y + side * r * 0.3, z), &year.to_string(), r * 0.56, 900, c.ink, r * 3.0, alpha);
            }
        }
        let number = age.age.to_string();
        let size = (r * 1.6).min(set.stage.rx * 1.7 / self.letters.width(&number));
        let sway = set.sway();
        if t > 2.2 {
            let place = |i: usize, dx: f32| {
                let come = GRAND.at(t - 2.2 - i as f32 * 0.12);
                Pose::at(x + dx, y, mix(1_800.0, 0.0, come)).yaw(sway.0 * 2.2 + (1.0 - come) * 4.0).pitch(sway.1 * 1.5 + 0.1)
            };
            self.letters.carve(&mut set.scene, &number, size, size * 0.24, c.primary, c.deep, part(t, 2.2, 2.35), place);
            self.confetti(set, [x, y, 60.0], 2.6, 50);
        }
    }

    /// La carta: davanti il coniglio, dietro i numeri. Si gira col dito e la luce la attraversa.
    fn persona(&self, set: &mut Set) {
        let (t, c) = (set.t, set.c);
        let Some(persona) = &self.tale.persona else { return };
        let (front, back) = self.card_faces(persona.kind);
        let tall = (set.stage.ry * 1.96).min(set.stage.rx * 1.72 * 1.45);
        let wide = tall / 1.45;
        let come = GRAND.at(t - 0.1);
        set.scene.glow([set.stage.x, set.stage.y, 260.0], tall * 0.85, c.glow, 0.85 * come.clamp(0.0, 1.0));
        let flip = PI * (1.0 - GRAND.at(t - 0.85)) + (1.0 - come) * 5.0;
        let turn = flip + set.touch.spin + set.sway().0 * 1.6;
        let pose = Pose::at(set.stage.x, set.stage.y, mix(1_600.0, 0.0, come)).yaw(turn).pitch(set.sway().1 * 1.4).roll((1.0 - come) * 0.7);
        set.scene.shadow(&Pose::at(set.stage.x, set.stage.y, 60.0).yaw(turn), wide, tall, 20.0, come.clamp(0.0, 1.0));
        let normal = pose.direction([0.0, 0.0, -1.0]);
        let look = [set.scene.look.0 - set.stage.x, set.scene.look.1 - set.stage.y, -EYE - pose.depth()];
        let facing = normal[0] * look[0] + normal[1] * look[1] + normal[2] * look[2] > 0.0;
        let round = wide * 0.075;
        // Lo spessore: il foglio di sotto, appena più indietro.
        for step in [5.0, 3.0, 1.0f32] {
            let under = pose.shift(0.0, 0.0, if facing { step } else { -step });
            set.scene.bias = -step;
            set.scene.quad(&under, wide, tall, Face::flat(shade(persona_seed(persona.kind), 0.45)).round(round));
        }
        set.scene.bias = 1.0;
        let side = if facing { pose } else { pose.yaw(PI) };
        let shine = 0.62 + (turn.sin() * 1.1) + (t * 0.5).sin() * 0.12;
        let face = Face { foil: Some((shine, 0.75)), light: lit(side.direction([0.0, 0.0, -1.0])).max(0.5), ..Face::image(if facing { &front } else { &back }).round(round) };
        set.scene.quad(&side, wide, tall, face);
        set.scene.bias = 0.0;
        self.confetti(set, [set.stage.x, set.stage.y, 40.0], 1.25, 60);
    }

    /// Le due facce della carta, disegnate una volta.
    fn card_faces(&self, kind: Kind) -> (Arc<Picture>, Arc<Picture>) {
        let seed = persona_seed(kind);
        let (c, d) = (tones(seed, Mood::Bold), tones(seed, Mood::Day));
        let persona = self.tale.persona.as_ref();
        let frame = |svg: &mut String| {
            let _ = write!(
                svg,
                r##"<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient></defs><rect width="300" height="435" fill="{}"/><rect x="9" y="9" width="282" height="417" rx="16" fill="url(#g)"/>"##,
                hex(c.top),
                hex(c.low),
                hex(d.low),
            );
        };
        let front = self.made(&format!("carta{kind:?}"), seed, || {
            let mut svg = String::new();
            frame(&mut svg);
            let shape = match kind {
                Kind::Moon => Shape::Circle,
                Kind::Dawn => Shape::SoftBurst,
                Kind::Explorer => Shape::Clover4,
                Kind::Heart => Shape::Heart,
                Kind::Loop => Shape::Cookie4,
                Kind::Marathon => Shape::Gem,
                Kind::Weekend => Shape::Flower,
                Kind::Records => Shape::Cookie12,
            };
            let _ = write!(svg, r#"<path d="{}" fill="{}" fill-opacity="0.35"/>"#, outline_svg(&Outline::of(shape, 0.0), 150.0, 182.0, 142.0), hex(c.glow));
            let _ = write!(svg, r#"<path d="{}" fill="{}"/>"#, outline_svg(&Outline::of(shape, 0.0), 150.0, 182.0, 122.0), hex(d.top));
            // Il coniglio, e ciò che lo distingue.
            let ink = hex(d.ink);
            let place = "translate(150 184) scale(0.36) translate(-330 -322)";
            let (search, loud) = match kind {
                Kind::Explorer => (0.45, 0.0),
                Kind::Marathon | Kind::Weekend => (0.0, 0.7),
                _ => (0.0, 0.15),
            };
            let _ = write!(
                svg,
                r#"<g transform="{place}"><path d="{}" fill="none" stroke="{ink}" stroke-width="17" stroke-linecap="round" stroke-linejoin="round"/><path d="{}" fill="{ink}"/></g>"#,
                (self.rabbit.draw)(false, 0.9, search, loud),
                (self.rabbit.draw)(true, 0.9, search, loud),
            );
            svg += &charm(kind, &hex(d.primary), &hex(d.tertiary), &hex(d.top), &hex(c.primary));
            self.letters.text(&mut svg, &self.tale.year.to_string(), (24.0, 36.0), 15.0, 900, c.primary, 1.0, 0);
            self.letters.text(&mut svg, "KALULU", (276.0, 36.0), 13.0, 900, c.primary, 1.0, 2);
            let (size, rows) = self.letters.fit(kind.name(), 30.0, 18.0, 250.0, 1);
            self.letters.text(&mut svg, &rows[0], (150.0, 352.0), size, 900, c.ink, 1.0, 1);
            for (i, row) in self.letters.wrap(kind.motto(), 14.0, 244.0, 2).iter().enumerate() {
                self.letters.text(&mut svg, row, (150.0, 378.0 + i as f32 * 19.0), 14.0, 500, c.quiet, 1.0, 1);
            }
            self.letters.picture(&svg, (300.0, 435.0), 2.3)
        });
        let back = self.made(&format!("retro{kind:?}"), seed, || {
            let mut svg = String::new();
            frame(&mut svg);
            for i in 0..24 {
                let outline = Outline::of(PARADE[i % PARADE.len()], 0.0);
                let (x, y) = (37.0 + (i % 4) as f32 * 75.0, 42.0 + (i / 4) as f32 * 70.0);
                let _ = write!(svg, r#"<path d="{}" fill="{}" fill-opacity="0.13"/>"#, outline_svg(&outline, x, y, 25.0), hex(c.glow2));
            }
            self.letters.text(&mut svg, "I tuoi numeri", (28.0, 58.0), 25.0, 900, c.ink, 1.0, 0);
            for (i, (name, value)) in persona.map(|p| p.traits).unwrap_or_default().into_iter().enumerate() {
                let y = 96.0 + i as f32 * 62.0;
                self.letters.text(&mut svg, name, (28.0, y), 16.0, 700, c.ink, 1.0, 0);
                self.letters.text(&mut svg, &format!("{}%", (value * 100.0).round()), (272.0, y), 16.0, 900, c.primary, 1.0, 2);
                let _ = write!(svg, r#"<rect x="28" y="{0}" width="244" height="12" rx="6" fill="{1}"/><rect x="28" y="{0}" width="{2}" height="12" rx="6" fill="{3}"/>"#, y + 10.0, hex(c.container), (244.0 * value).max(12.0), hex(c.primary));
            }
            self.letters.text(&mut svg, "KALULU", (150.0, 410.0), 13.0, 900, c.primary, 1.0, 1);
            self.letters.picture(&svg, (300.0, 435.0), 2.3)
        });
        (front, back)
    }

    /// Il cubo dei preferiti, che si monta faccia per faccia.
    fn summary(&self, set: &mut Set) {
        let (t, c) = (set.t, set.c);
        let r = set.stage.r();
        let half = r * 0.56;
        let tale = &self.tale;
        let firsts = [tale.songs.first(), tale.artists.first(), tale.albums.first(), tale.songs.get(1), tale.artists.get(1), tale.albums.get(1)];
        let faces: Vec<Option<&String>> = firsts.iter().map(|n| n.or(tale.songs.first()).and_then(|n| n.cover.as_ref())).collect();
        set.scene.glow([set.stage.x, set.stage.y, 300.0], r * 1.8, c.glow, 0.7 + 0.3 * set.touch.beat);
        let come = GRAND.at(t - 0.1);
        let base = Pose::at(set.stage.x, set.stage.y, half * 0.6).pitch(-0.42 + set.sway().1).yaw(0.62 + t * 0.32 + (1.0 - come) * 5.0 + set.touch.tilt.0 * 2.0);
        for (i, cover) in faces.into_iter().enumerate() {
            let fly = SLOW.at(t - 0.15 - i as f32 * 0.09);
            let side = match i {
                4 => base.pitch(FRAC_PI_2),
                5 => base.pitch(-FRAC_PI_2),
                i => base.yaw(i as f32 * FRAC_PI_2),
            };
            let pose = side.shift(0.0, 0.0, -half * (1.0 + (1.0 - fly) * 5.0));
            let normal = pose.direction([0.0, 0.0, -1.0]);
            let on = pose.point([0.0; 3]);
            let look = [set.scene.look.0 - on[0], set.scene.look.1 - on[1], -EYE - on[2]];
            let facing = normal[0] * look[0] + normal[1] * look[1] + normal[2] * look[2] > 0.0;
            let alpha = part(t, 0.1 + i as f32 * 0.09, 0.3 + i as f32 * 0.09);
            let size = half * 1.94;
            let face = if facing { Face::image(&self.art(cover, c)).light(lit(normal)) } else { Face::flat(shade(c.container, 0.6)) };
            set.scene.quad(&pose, size, size, face.round(half * 0.16).alpha(alpha));
        }
        for i in 0..9u32 {
            let angle = t * 0.45 + i as f32 * TAU / 9.0;
            let out = set.stage.rx.min(r * 1.75) * 0.92;
            let small = r * (0.05 + 0.03 * chance(i + 40));
            let pose = Pose::at(set.stage.x + angle.cos() * out, set.stage.y + (angle * 2.0 + i as f32).sin() * r * 0.4, half + angle.sin() * out).yaw(t + i as f32).pitch(t * 0.7);
            let color = [c.primary, c.tertiary, c.ink][i as usize % 3];
            set.scene.medal(&pose, small * come.max(0.01), small * 0.7, &parade(t + i as f32, 1.5, i as usize), Face::flat(color), Face::flat(color), blend(color, c.glow, 0.65));
        }
        self.confetti(set, [set.stage.x, set.stage.y, 0.0], 0.9, 70);
    }
}

/// Il segno che distingue ogni coniglio: un bollino disegnato sulla carta, con qualche dettaglio attorno.
fn charm(kind: Kind, strong: &str, other: &str, paper: &str, light: &str) -> String {
    let star = |x: f32, y: f32, r: f32| {
        let mut path = String::new();
        for i in 0..8 {
            let far = if i % 2 == 0 { r } else { r * 0.36 };
            let (s, c) = (i as f32 * PI / 4.0).sin_cos();
            let _ = write!(path, "{} {:.1} {:.1} ", if i == 0 { 'M' } else { 'L' }, x + c * far, y + s * far);
        }
        format!(r#"<path d="{path}Z" fill="{light}"/>"#)
    };
    let heart = |x: f32, y: f32, r: f32, color: &str| format!(r#"<path d="{}" fill="{color}"/>"#, outline_svg(&Outline::of(Shape::Heart, 0.0), x, y, r));
    // Tutto attorno a zero, in un cerchio di 36.
    let sign = match kind {
        Kind::Moon => format!(r#"<path d="M4 -24 A24 24 0 1 0 24 6 A20 20 0 0 1 4 -24 Z" fill="{strong}"/>"#),
        Kind::Dawn => {
            let rays: String = (0..7)
                .map(|i| {
                    let (s, c) = (PI + i as f32 * PI / 6.0).sin_cos();
                    format!("M{:.1} {:.1} L{:.1} {:.1} ", c * 19.0, 8.0 + s * 19.0, c * 27.0, 8.0 + s * 27.0)
                })
                .collect();
            format!(r#"<path d="M-14 8 A14 14 0 0 1 14 8 Z" fill="{strong}"/><path d="{rays}" stroke="{strong}" stroke-width="4.5" stroke-linecap="round"/><path d="M-22 17 H22" stroke="{other}" stroke-width="4.5" stroke-linecap="round"/>"#)
        }
        Kind::Explorer => format!(r#"<circle r="26" fill="none" stroke="{strong}" stroke-width="5"/><path d="M12 -14 L5 5 L-12 14 L-5 -5 Z" fill="{other}"/><circle r="3" fill="{paper}"/>"#),
        Kind::Heart => heart(0.0, 1.0, 26.0, strong),
        Kind::Loop => format!(
            r#"<path d="M-20 -5 A20 20 0 0 1 14 -14" fill="none" stroke="{strong}" stroke-width="6" stroke-linecap="round"/><path d="M20 5 A20 20 0 0 1 -14 14" fill="none" stroke="{other}" stroke-width="6" stroke-linecap="round"/><path d="M23 -25 L23 -5 L4 -9 Z" fill="{strong}"/><path d="M-23 25 L-23 5 L-4 9 Z" fill="{other}"/>"#
        ),
        Kind::Marathon => format!(r#"<path d="M-12 -28 L-3 -4 L3 -4 L12 -28 Z" fill="{other}"/><circle cy="9" r="19" fill="{strong}"/><path d="M-5 5 L2 0 V19" fill="none" stroke="{paper}" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/>"#),
        Kind::Weekend => format!(r#"<circle r="25" fill="{strong}"/><path d="M-24 -8 H24 M-24 8 H24 M-9 -23 Q-16 0 -9 23 M9 -23 Q16 0 9 23" stroke="{paper}" stroke-width="2.6" fill="none"/>"#),
        Kind::Records => format!(r#"<circle r="27" fill="{other}"/><circle r="21" fill="none" stroke="{paper}" stroke-opacity="0.5" stroke-width="1.6"/><circle r="16" fill="none" stroke="{paper}" stroke-opacity="0.5" stroke-width="1.6"/><circle r="10" fill="{strong}"/><circle r="2.6" fill="{paper}"/>"#),
    };
    let around = match kind {
        Kind::Heart => format!("{}{}", heart(44.0, 84.0, 13.0, light), heart(260.0, 92.0, 9.0, light)),
        _ => format!("{}{}{}", star(44.0, 84.0, 12.0), star(262.0, 98.0, 8.0), star(38.0, 292.0, 7.0)),
    };
    format!(r#"{around}<g transform="translate(238 278) rotate(-8)"><circle r="42" fill="{light}"/><circle r="37" fill="{paper}"/>{sign}</g>"#)
}

/// Ogni quanti pixel si calcola lo sfondo.
pub const COARSE: usize = 4;

/// Lo sfondo piccolo: una sfumatura con due luci che si spostano piano.
pub fn backdrop(pixels: &mut [u8], width: usize, t: f32, beat: f32, c: &Tones) {
    let height = pixels.len() / 4 / width.max(1);
    let lights = [
        ((0.2 + 0.18 * (t * 0.23).sin(), 0.16 + 0.1 * (t * 0.31).cos()), 0.62 + 0.05 * beat, c.glow, 0.72),
        ((0.86 + 0.14 * (t * 0.19).cos(), 0.7 + 0.14 * (t * 0.27).sin()), 0.6 + 0.05 * beat, c.glow2, 0.62),
    ];
    let tall = height as f32 / width.max(1) as f32;
    let (kx, ky) = (tall.recip().max(1.0), tall.max(1.0));
    let ends: [(f32, f32); 3] = std::array::from_fn(|i| (f32::from(c.top[i]), f32::from(c.low[i])));
    for (r, row) in pixels.chunks_exact_mut(width * 4).enumerate() {
        let y = r as f32 / height as f32;
        let base = y * y * (3.0 - 2.0 * y);
        let ground = ends.map(|(a, b)| mix(a, b, base));
        for (q, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = q as f32 / width as f32;
            let mut color = ground;
            for ((lx, ly), reach, light, power) in &lights {
                let (dx, dy) = ((x - lx) * kx, (y - ly) * ky);
                let near = (1.0 - (dx * dx + dy * dy) / (reach * reach * tall.max(tall.recip()))).max(0.0);
                let near = near * near * power;
                for (v, to) in color.iter_mut().zip(light) {
                    *v += (f32::from(*to) - *v) * near;
                }
            }
            *pixel = [(color[0] + 0.5) as u8, (color[1] + 0.5) as u8, (color[2] + 0.5) as u8, 255];
        }
    }
}

/// Stende lo sfondo piccolo su una striscia che comincia alla riga `first`, con un filo di grana: senza, le
/// sfumature scure si vedrebbero a strisce.
pub fn spread(small: &[u8], few: usize, pixels: &mut [u8], width: usize, first: usize) {
    const GRAIN: [i32; 16] = [8, 136, 40, 168, 200, 72, 232, 104, 56, 184, 24, 152, 248, 120, 216, 88];
    let small = small.as_chunks::<4>().0;
    let tall = small.len() / few;
    let mut line = vec![[0i32; 3]; few];
    let half = COARSE as i32;
    // In ottavi di punto piccolo, dal centro dei pixel.
    let place = |i: usize, most: usize| {
        let at = (2 * i as i32 + 1 - half).max(0);
        let whole = (at / (2 * half)) as usize;
        (whole.min(most - 1), (whole + 1).min(most - 1), at % (2 * half))
    };
    let columns: Vec<(usize, usize, i32)> = (0..width).map(|x| place(x, few)).collect();
    for (i, row) in pixels.chunks_exact_mut(width * 4).enumerate() {
        let (a, b, part) = place(first + i, tall);
        for ((to, a), b) in line.iter_mut().zip(&small[a * few..(a + 1) * few]).zip(&small[b * few..(b + 1) * few]) {
            for k in 0..3 {
                to[k] = i32::from(a[k]) * (2 * half - part) + i32::from(b[k]) * part;
            }
        }
        let grain = &GRAIN[(first + i) % 4 * 4..][..4];
        for (n, (to, (a, b, part))) in row.as_chunks_mut::<4>().0.iter_mut().zip(&columns).enumerate() {
            let (a, b, g) = (&line[*a], &line[*b], grain[n % 4]);
            // 8 per 8 sessantaquattresimi: portati a 256 per sommarci la grana.
            *to = std::array::from_fn(|k| if k == 3 { 255 } else { (((a[k] * (2 * half - part) + b[k] * part) * 4 + g) >> 8).min(255) as u8 });
        }
    }
}
