//! Gli stili dei video, fotogramma per fotogramma. Si muovono nello spazio del racconto dell'anno; il primo
//! fotogramma è già completo, perché è quello che si vede nelle anteprime delle chat.

use kalulu_lang::mark;
use crate::pages::{cassette_svg, gleam, grooves, reel_svg};
use crate::place::{Piece, Placed, safe, settle};
use crate::pulse::{BANDS, FPS, Pulse};
use crate::sheet::{Area, Sheet, clock, soften};
use crate::{Poster, Style, Sung, mix};
use kalulu_player::film::Film as Reader;
use kalulu_wrapped::Lettering;
use kalulu_wrapped::motion::{GRAND, chance, soft};
use kalulu_wrapped::scenes::{COARSE, backdrop, spread};
use kalulu_wrapped::shapes::{Outline, PARADE, Shape, parade};
use kalulu_wrapped::space::{Color, Face, Picture, Pose, Scene, Skin};
use kalulu_wrapped::tones::Tones;
use resvg::tiny_skia::PathBuilder;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::path::PathBuf;
use std::sync::Arc;

/// Metà dei punti delle immagini: le scritte dello spazio sono pensate per queste misure.
const HALF: f32 = 0.5;
/// Quanto è alta una riga delle parole, in volte la loro grandezza.
pub(crate) const ROW: f32 = 1.08;
/// Le scritte stanno davanti a tutto.
pub(crate) const FRONT: f32 = 50_000.0;

/// Di che cosa ha bisogno uno stile oltre alla musica.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    Nothing,
    /// Il Canvas, o la copertina animata.
    Clip,
    /// Il testo coi tempi.
    Words,
}

/// Dove sta la copertina in uno stile, e quindi dove vanno le parole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Set {
    /// Un oggetto sopra alle parole.
    Object,
    /// Occupa la parte alta, da bordo a bordo.
    Top,
    /// Riempie tutto lo sfondo.
    Behind,
    /// Piccola accanto ai nomi: la scena sono le parole.
    Beside,
}

#[derive(Debug, Clone, Copy)]
pub struct FilmStyle {
    pub name: &'static str,
    pub need: Need,
    /// Lo sfondo si sceglie.
    pub back: bool,
    set: Set,
    /// Il titolo fa già parte della scena.
    titled: bool,
    play: fn(&mut Film, &mut Scene, f32),
}

impl FilmStyle {
    /// La scena sono le parole; la copertina è piccola e si può togliere.
    pub fn is_words(&self) -> bool {
        self.set == Set::Beside
    }
}

const fn film(name: &'static str, need: Need, back: bool, play: fn(&mut Film, &mut Scene, f32)) -> FilmStyle {
    FilmStyle { name, need, back, set: if matches!(need, Need::Words) { Set::Beside } else { Set::Object }, titled: false, play }
}

pub(crate) const PHRASE: usize = 13;

pub const FILMS: [FilmStyle; 16] = [
    FilmStyle { set: Set::Behind, ..film("Canvas", Need::Clip, false, canvas) },
    film(mark("Vinyl"), Need::Nothing, true, vinyl),
    film(mark("3D cover"), Need::Nothing, true, card),
    film(mark("Lyrics"), Need::Words, true, nothing),
    film(mark("Words"), Need::Words, false, words),
    film(mark("Shapes"), Need::Nothing, false, shapes),
    FilmStyle { titled: true, ..film("Tunnel", Need::Nothing, false, tunnel) },
    film(mark("Carousel"), Need::Nothing, true, carousel),
    film(mark("Cassette"), Need::Nothing, true, cassette),
    film(mark("Spectrum"), Need::Nothing, true, spectrum),
    film(mark("Frame"), Need::Clip, true, frame),
    film(mark("Envelope"), Need::Nothing, true, sleeve),
    film(mark("Rain"), Need::Nothing, true, rain),
    film(mark("Big phrase"), Need::Words, true, nothing),
    FilmStyle { set: Set::Top, ..film(mark("Split"), Need::Nothing, false, split) },
    FilmStyle { set: Set::Behind, ..film(mark("Full cover"), Need::Nothing, false, full) },
];

/// Come entrano le parole. Il primo è quello pensato per ogni stile.
pub const EFFECTS: [&str; 11] =
    [mark("Automatic"), mark("Scrolling"), "Pop", "Karaoke", mark("Typewriter"), mark("Rising"), mark("Wave"), mark("One at a time"), "Neon", mark("Highlighter"), mark("3D letters")];

fn effect_of(style: &Style) -> usize {
    match (style.effect.min(EFFECTS.len() - 1), style.film) {
        (0, 3) => 1,
        (0, 4) => 2,
        (0, 13) => 5,
        (0, _) => 3,
        (chosen, _) => chosen,
    }
}

fn nothing(_: &mut Film, _: &mut Scene, _: f32) {}

/// Un filmato che fa da scena, già sul disco.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip(pub PathBuf);

/// Il Canvas a ciclo: dà l'immagine giusta per ogni istante.
struct Moving {
    reader: Reader,
    now: Option<Arc<Picture>>,
    next: Option<kalulu_player::film::Picture>,
    /// Quando è cominciato il giro, e l'ultimo istante chiesto.
    base: u64,
    asked: u64,
    last: u64,
}

impl Moving {
    fn open(clip: &Clip, side: u32) -> Option<Self> {
        let reader = Reader::open(clip.0.to_str()?, &[], side).map_err(|e| eprintln!("clip: {e}")).ok()?;
        Some(Self { reader, now: None, next: None, base: 0, asked: 0, last: 0 })
    }

    fn at(&mut self, ms: u64) -> Option<Arc<Picture>> {
        if ms < self.asked {
            // Si ricomincia da capo.
            self.reader.seek(0).ok()?;
            (self.base, self.next) = (ms, None);
        }
        self.asked = ms;
        let mut fresh = None;
        // Al massimo mezzo giro di troppo: un filmato rotto non deve bloccare tutto.
        for _ in 0..240 {
            if self.next.is_none() {
                self.next = self.reader.next().ok().flatten();
                if self.next.is_none() {
                    if self.last == 0 {
                        break;
                    }
                    self.base += self.last + 40;
                    self.last = 0;
                    self.reader.seek(0).ok()?;
                    continue;
                }
            }
            match self.next.take() {
                Some(p) if self.base + p.at_ms <= ms || (self.now.is_none() && fresh.is_none()) => {
                    self.last = p.at_ms;
                    fresh = Some(p);
                }
                other => {
                    self.next = other;
                    break;
                }
            }
        }
        if let Some(p) = fresh {
            let pixels = p.pixels.as_chunks::<3>().0.iter().map(|c| [c[0], c[1], c[2], 255]).collect();
            self.now = Some(Arc::new(Picture::new(p.width, p.height, pixels)));
        }
        self.now.clone()
    }
}

pub(crate) type Label = (Arc<Picture>, (f32, f32));

/// Un verso già spezzato in righe, col posto di ognuna nella colonna.
pub(crate) struct Verse {
    pub sung: Sung,
    pub rows: Vec<String>,
    pub top: f32,
    pub size: f32,
}

/// Un video da disegnare.
pub struct Film {
    pub(crate) c: Tones,
    pub(crate) l: Lettering,
    pub(crate) p: Poster,
    pub(crate) s: Style,
    style: FilmStyle,
    pub(crate) pulse: Pulse,
    clip: Option<Moving>,
    pub(crate) start: f32,
    /// Larghezza e altezza in punti e in pixel.
    pub(crate) points: (f32, f32),
    pixels: (u32, u32),
    /// Lo spazio dell'oggetto, sopra ai nomi.
    pub(crate) room: Area,
    /// Lo spazio di tutto, compresi i nomi.
    whole: Area,
    cover: Arc<Picture>,
    soft: image::RgbImage,
    /// I nomi, la firma e il codice, già disegnati.
    pictures: Vec<(Arc<Picture>, Area)>,
    /// La copertina piccola accanto ai nomi.
    thumb: Option<Area>,
    boxes: Vec<Placed>,
    /// Da dove comincia il velo sotto alle scritte.
    veil_from: f32,
    veil: Arc<Picture>,
    bar: Option<Area>,
    pub(crate) verses: Vec<Verse>,
    /// Il riquadro delle parole, e quanto sono ingrandite.
    pub(crate) said: Area,
    words_room: Area,
    pub(crate) text: f32,
    pub(crate) effect: usize,
    made: HashMap<&'static str, Arc<Picture>>,
    pub(crate) labels: HashMap<(String, u32, u32, Color), Label>,
    small: Vec<u8>,
    /// Le parole ferme delle immagini.
    words: Option<(Arc<Picture>, Area)>,
}

fn half(a: Area) -> Area {
    Area { x: a.x * HALF, y: a.y * HALF, w: a.w * HALF, h: a.h * HALF }
}

/// Divide le parole senza tempi lungo il video, a seconda di quanto sono lunghe.
fn share_out(lines: &[String], start: f32, seconds: f32) -> Vec<Sung> {
    let whole = lines.iter().map(|l| l.chars().count() + 6).sum::<usize>().max(1) as f32;
    let room = (seconds - 1.4).max(1.0).min(lines.len() as f32 * 5.0);
    let mut at = start + 0.4;
    let one = |l: &String| {
        let long = room * (l.chars().count() + 6) as f32 / whole;
        at += long;
        Sung { text: l.clone(), start: at - long, end: at - long * 0.12, words: Vec::new() }
    };
    lines.iter().map(one).collect()
}

impl Film {
    /// `start` è il punto del brano da cui parte; `width` i pixel di larghezza.
    pub fn new(poster: &Poster, style: &Style, lines: Vec<Sung>, clip: Option<&Clip>, pulse: Pulse, start: f32, width: u32) -> Self {
        let which = FILMS[style.film.min(FILMS.len() - 1)];
        let small = which.set == Set::Beside;
        let p = poster.shown(&Style { words: style.words || small, ..style.clone() });
        let letters = p.letters(style);
        let (w, h) = style.points();
        let width = width & !1;
        let height = ((width as f32 * h / w).round() as u32) & !1;
        let scale = width as f32 / w;
        let lines = match lines {
            _ if !style.words && !small => Vec::new(),
            lines if lines.is_empty() => share_out(&p.lines, start, style.seconds),
            lines => lines,
        };
        // La barra si muove, la firma e il codice no: quelli si disegnano una volta sola.
        let quiet = Poster { length: 0.0, ..p.clone() };
        let under = if which.titled && !p.artist.is_empty() { Poster { title: String::new(), ..p.clone() } } else { p.clone() };
        // I pezzi si disegnano dov'è il loro posto naturale, poi si mettono dove si è scelto.
        let still = Style { spots: Default::default(), layout: 0, ..style.clone() };
        let mut sheet = Sheet::new(&quiet, &still, &letters);
        let (c, face, full) = (sheet.c, sheet.face.clone(), sheet.a);
        let sign = sheet.reserve();
        let mut whole = sheet.a;
        let (mut pictures, mut boxes) = (Vec::new(), Vec::new());
        let mut lay = |piece: Piece, b: Area, only: Sheet| {
            let (at, size) = settle(style, piece, b, 1.0);
            boxes.push(Placed { piece, x: at.0 / w, y: at.1 / h, w: b.w * size / w, h: b.h * size / h });
            let part = Area { x: b.x - 14.0, y: b.y - 14.0, w: b.w + 28.0, h: b.h + 28.0 };
            let place = Area { x: at.0 - part.w * size / 2.0, y: at.1 - part.h * size / 2.0, w: part.w * size, h: part.h * size };
            pictures.push((only.picture(part, scale * size), half(place)));
        };
        let on_page = |placed: &Placed| Area { x: (placed.x - placed.w / 2.0) * w, y: (placed.y - placed.h / 2.0) * h, w: placed.w * w, h: placed.h * h };
        for placed in &sheet.boxes {
            let mut only = Sheet::new(&quiet, &still, &letters);
            only.put(&sign);
            only.pictures = sheet.pictures.clone();
            lay(placed.piece, on_page(placed), only);
        }
        let bar = (p.length > 0.0).then(|| {
            whole.h -= 104.0;
            Area { y: whole.y + whole.h + 34.0, h: 70.0, ..whole }
        });
        let mut room = whole;
        let mut veil_from = whole.y + whole.h;
        let rows = if small { 1 } else { 2 };
        let size = if small { 44.0 } else if lines.is_empty() { 70.0 } else { 52.0 };
        let mut only = Sheet::new(&under, &still, &letters);
        // Nei video di parole la copertina è piccola accanto ai nomi.
        let beside = if small && style.cover { 104.0 } else { 0.0 };
        let column = Area { x: whole.x + if beside > 0.0 { beside + 28.0 } else { 0.0 }, w: whole.w - if beside > 0.0 { beside + 28.0 } else { 0.0 }, ..whole };
        let tall = only.names_tall(column.w, size, rows);
        let mut thumb = None;
        if tall > 0.0 || beside > 0.0 {
            let high = tall.max(beside);
            let y = if small { whole.y } else { whole.y + whole.h - tall };
            if beside > 0.0 {
                thumb = Some(Area { x: whole.x, y, w: beside, h: beside });
            }
            if tall > 0.0 {
                let align = if beside > 0.0 { 0 } else { style.align };
                only.names(Area { y: y + (high - tall) / 2.0, h: tall, ..column }, size, rows, (c.ink, c.quiet), align);
                let (svg, b) = (std::mem::take(&mut only.svg), on_page(&only.boxes[0]));
                let mut only = Sheet::new(&under, &still, &letters);
                only.put(&svg);
                lay(Piece::Names, b, only);
                if !small && !style.spots[Piece::Names as usize].moved {
                    veil_from = y;
                }
            }
            if small {
                room.y += high + 40.0;
            }
            room.h -= high + 40.0;
        }
        // Le parole prendono il loro pezzo, l'oggetto ciò che resta.
        let mut say = room;
        let mut object = room;
        if which.set == Set::Top {
            let part = if lines.is_empty() { 0.62 } else if style.format == 1 { 0.44 } else { 0.38 };
            object = Area { x: 0.0, y: 0.0, w, h: h * part };
            let from = object.h + 30.0;
            say = Area { y: from, h: room.y + room.h - from, ..room };
        } else if !lines.is_empty() && !small {
            let part = if which.set == Set::Behind { 0.42 } else if style.format == 1 { 0.5 } else { 0.44 };
            object.h = room.h * part;
            say = Area { y: room.y + object.h + 26.0, h: room.h - object.h - 26.0, ..room };
        }
        if which.set == Set::Object || which.set == Set::Top {
            let side = if which.set == Set::Top { object } else { square_in(object) };
            let (at, size) = settle(style, Piece::Cover, side, 1.0);
            boxes.push(Placed { piece: Piece::Cover, x: at.0 / w, y: at.1 / h, w: side.w * size / w, h: side.h * size / h });
            object = Area { x: at.0 - object.w * size / 2.0, y: at.1 - object.h * size / 2.0, w: object.w * size, h: object.h * size };
        }
        let thumb = thumb.map(|b| {
            let (at, size) = settle(style, Piece::Cover, b, 1.0);
            boxes.push(Placed { piece: Piece::Cover, x: at.0 / w, y: at.1 / h, w: b.w * size / w, h: b.h * size / h });
            half(Area { x: at.0 - b.w * size / 2.0, y: at.1 - b.h * size / 2.0, w: b.w * size, h: b.h * size })
        });
        let bar = bar.map(|b| {
            let (at, size) = settle(style, Piece::Bar, b, 1.0);
            boxes.push(Placed { piece: Piece::Bar, x: at.0 / w, y: at.1 / h, w: b.w * size / w, h: b.h / h });
            half(Area { x: at.0 - b.w * size / 2.0, y: at.1 - b.h / 2.0, w: b.w * size, h: b.h })
        });
        let ramp = (0..64).map(|i| {
            let part = i as f32 / 63.0;
            let alpha = part * part * (3.0 - 2.0 * part) * 0.94;
            [(f32::from(c.low[0]) * alpha) as u8, (f32::from(c.low[1]) * alpha) as u8, (f32::from(c.low[2]) * alpha) as u8, (alpha * 255.0) as u8]
        });
        let veil = Arc::new(Picture::new(1, 64, ramp.collect()));
        let clip = clip.filter(|_| which.need == Need::Clip).and_then(|clip| Moving::open(clip, width.min(1080)));
        drop(sheet);
        drop(only);
        let mut film = Self {
            c,
            l: letters,
            effect: effect_of(style),
            s: style.clone(),
            style: which,
            pulse,
            clip,
            start,
            points: (w * HALF, h * HALF),
            pixels: (width, height),
            room: half(object),
            whole: half(full),
            cover: Arc::new(Picture::from_rgb(&face)),
            soft: soften(&face),
            pictures,
            thumb,
            boxes,
            veil_from: veil_from * HALF,
            veil,
            bar,
            verses: Vec::new(),
            said: half(say),
            words_room: half(say),
            text: 0.0,
            made: HashMap::new(),
            labels: HashMap::new(),
            small: Vec::new(),
            words: None,
            p,
        };
        if !lines.is_empty() {
            film.lay(lines);
        }
        film
    }

    /// Dov'è ogni pezzo.
    pub fn boxes(&self) -> &[Placed] {
        &self.boxes
    }

    /// Un pezzo che ha disegnato qualcun altro.
    pub(crate) fn placed(&mut self, piece: Placed) {
        self.boxes.push(piece);
    }

    /// Lo spazio che lo stile lascia alle parole, prima di stringerlo.
    pub(crate) fn words_room(&self) -> Area {
        self.words_room
    }

    /// Le parole le mette qualcun altro.
    pub(crate) fn forget_words(&mut self) {
        self.verses.clear();
        self.boxes.retain(|b| b.piece != Piece::Words);
    }

    /// Fa da immagine: un'altra scena e le parole già disegnate, nei punti del foglio.
    pub(crate) fn pose(&mut self, play: fn(&mut Film, &mut Scene, f32), words: Option<(Arc<Picture>, Area)>) {
        self.style.play = play;
        self.words = words.map(|(picture, a)| (picture, half(a)));
    }

    pub fn size(&self) -> (u32, u32) {
        self.pixels
    }

    pub(crate) fn strength(&self) -> f32 {
        self.s.strength.clamp(0.0, 1.6)
    }

    /// Spezza i versi alla grandezza scelta, e trova il riquadro in cui stanno tutti.
    fn lay(&mut self, lines: Vec<Sung>) {
        let story = self.points.1 > self.points.0 * 1.3;
        let (big, room, text) = (self.style.set == Set::Beside, self.said, self.s.text);
        let (mut wide, mut high, mut least) = (0.0f32, 0.0f32, f32::MAX);
        let wish;
        if self.effect == 1 {
            wish = if story { 46.0 } else { 38.0 } * if big { 1.0 } else { 0.8 } * text;
            // Nessuna parola deve uscire dai bordi.
            let longest = lines.iter().flat_map(|l| l.text.split_whitespace()).map(|w| self.l.width(w)).fold(0.0, f32::max);
            self.text = wish.min(room.w / longest.max(0.1)).max(14.0);
            let mut top = 0.0;
            for sung in lines {
                let rows = self.l.wrap(&sung.text, self.text, room.w, 9);
                let tall = rows.len() as f32 * self.text * 1.2;
                self.verses.push(Verse { sung, rows, top, size: self.text });
                top += tall + self.text * 0.6;
            }
            (wide, least) = (room.w, self.text);
            high = if big { room.h } else { room.h.min(self.text * 7.0) };
        } else {
            wish = match (big, story) {
                (true, true) => 104.0,
                (true, false) => 78.0,
                (_, true) => 54.0,
                _ => 42.0,
            } * text;
            for sung in lines {
                let longest = sung.text.split_whitespace().map(|w| self.l.width(w)).fold(0.0, f32::max);
                let mut size = wish.min(room.w / longest.max(0.1));
                let mut rows = self.l.wrap(&sung.text, size, room.w, 99);
                while rows.len() as f32 * size * ROW > room.h && size > 12.0 {
                    size *= 0.95;
                    rows = self.l.wrap(&sung.text, size, room.w, 99);
                }
                wide = rows.iter().map(|r| self.l.width(r) * size).fold(wide, f32::max);
                high = high.max(rows.len() as f32 * size * ROW);
                least = least.min(size);
                self.verses.push(Verse { sung, rows, top: 0.0, size });
            }
            self.text = 1.0;
        }
        // Il riquadro stretto, dalla parte in cui si scrive.
        let x = room.x + (room.w - wide) * f32::from(self.s.align.min(2)) / 2.0;
        let b = Area { x: x * 2.0, y: (room.y + (room.h - high) / 2.0) * 2.0, w: wide * 2.0, h: high * 2.0 };
        let moved = self.s.spots[Piece::Words as usize].moved;
        let grow = if moved { (wish / least).min(text).min(safe(&self.s).w / b.w.max(1.0)).max(1.0) } else { 1.0 };
        let (at, _) = settle(&self.s, Piece::Words, b, grow);
        let (w, h) = self.s.points();
        self.boxes.push(Placed { piece: Piece::Words, x: at.0 / w, y: at.1 / h, w: b.w * grow / w, h: b.h * grow / h });
        self.said = half(Area { x: at.0 - b.w * grow / 2.0, y: at.1 - b.h * grow / 2.0, w: b.w * grow, h: b.h * grow });
        self.text *= grow;
        for verse in &mut self.verses {
            verse.size *= grow;
            verse.top *= grow;
        }
        if !moved && !big {
            self.veil_from = self.veil_from.min(self.said.y);
        }
    }

    pub(crate) fn label(&mut self, text: &str, size: f32, weight: u32, ink: Color) -> Label {
        let key = (text.to_owned(), size.round() as u32, weight, ink);
        if let Some(ready) = self.labels.get(&key) {
            return ready.clone();
        }
        let label = self.l.label(text, size.round().max(6.0), weight, ink, 4_000.0);
        if self.labels.len() > 120 {
            self.labels.clear();
        }
        self.labels.insert(key, label.clone());
        label
    }

    /// Una scritta dritta davanti a tutto; `part` è quanta se ne vede da sinistra.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn write(&mut self, scene: &mut Scene, text: &str, at: (f32, f32), size: f32, weight: u32, ink: Color, align: u8, alpha: f32, part: f32) {
        if text.is_empty() || alpha <= 0.01 || part <= 0.0 {
            return;
        }
        let (picture, (w, h)) = self.label(text, size, weight, ink);
        // Attorno alla scritta c'è un filo vuoto.
        let edge = size * 0.15;
        let left = [at.0 - edge, at.0 - w / 2.0, at.0 - w + edge][usize::from(align.min(2))];
        let seen = if part >= 1.0 { 1.0 } else { ((edge + (w - edge * 2.0) * part) / w).clamp(0.0, 1.0) };
        let face = Face { skin: Skin::Image(picture, [0.0, 0.0, seen, 1.0]), alpha, ..Default::default() };
        let keep = std::mem::replace(&mut scene.bias, FRONT);
        scene.quad(&Pose::at(left + w * seen / 2.0, at.1 + h / 2.0, 0.0), w * seen, h, face);
        scene.bias = keep;
    }

    fn made(&mut self, name: &'static str, make: impl FnOnce(&Self) -> Arc<Picture>) -> Arc<Picture> {
        if let Some(ready) = self.made.get(name) {
            return ready.clone();
        }
        let ready = make(self);
        self.made.insert(name, ready.clone());
        ready
    }

    /// Un disegno fatto coi pezzi delle immagini, in un quadrato di mille punti.
    fn drawn(&self, high: f32, draw: impl FnOnce(&mut Sheet)) -> Arc<Picture> {
        let mut sheet = Sheet::new(&self.p, &self.s, &self.l);
        draw(&mut sheet);
        let scale = (self.pixels.0 as f32 / 1000.0).clamp(0.4, 1.0);
        sheet.picture(Area { x: 0.0, y: 0.0, w: 1000.0, h: high }, scale)
    }

    /// Il centro dell'oggetto e quanto può essere largo.
    pub(crate) fn place(&self) -> (f32, f32, f32) {
        let (x, y) = self.room.middle();
        (x, y, self.room.w.min(self.room.h))
    }

    /// Il fotogramma dopo `t` secondi, in RGBA. `hands` sono i thread che ci lavorano.
    pub fn draw(&mut self, t: f32, pixels: &mut [u8], hands: usize) {
        let (w, h) = self.points;
        let mut scene = Scene::new((w / 2.0, h / 2.0));
        let width = self.pixels.0 as usize;
        let (few, tall) = (width.div_ceil(COARSE) + 1, (self.pixels.1 as usize).div_ceil(COARSE) + 1);
        let mut small = std::mem::take(&mut self.small);
        small.resize(few * tall * 4, 255);
        self.ground(&mut scene, &mut small, few, t);
        (self.style.play)(self, &mut scene, t);
        self.say(&mut scene, t);
        self.finish(&mut scene, t);
        let scale = width as f32 / w;
        scene.draw_far(&mut small, few, scale / COARSE as f32);
        let rows = (self.pixels.1 as usize).div_ceil(hands.max(1)).max(1);
        std::thread::scope(|all| {
            for (i, band) in pixels.chunks_mut(rows * width * 4).enumerate() {
                let small = &small;
                all.spawn(move || spread(small, few, band, width, i * rows));
            }
        });
        scene.draw(pixels, width, scale, hands);
        self.small = small;
    }

    /// Lo sfondo: le parti morbide in piccolo, quelle coi bordi nello spazio, lontane.
    fn ground(&mut self, scene: &mut Scene, small: &mut [u8], few: usize, t: f32) {
        let (c, (w, h)) = (self.c, self.points);
        let kind = if self.style.back { self.s.film_back } else { 2 };
        match kind {
            0 => return backdrop(small, few, t * 1.6, self.pulse.beat(t) * self.strength(), &c),
            1 => {
                let tall = small.len() / 4 / few;
                let veil = [0.42, 0.36, 0.6][self.s.mood.min(2)];
                let zoom = 0.62 + 0.05 * (t * 0.21).sin();
                let (dx, dy) = ((t * 0.17).sin() * 0.12, (t * 0.13).cos() * 0.12);
                let k = few as f32 / tall as f32;
                let side = self.soft.width() as f32;
                for (i, to) in small.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let (x, y) = ((i % few) as f32 / few as f32 - 0.5, (i / few) as f32 / tall as f32 - 0.5);
                    let at = |v: f32| (((v * zoom + 0.5).clamp(0.0, 0.999)) * side) as u32;
                    let p = self.soft.get_pixel(at(x * k.min(1.0) + dx), at(y / k.max(1.0) + dy)).0;
                    let p = mix(p, c.top, veil);
                    *to = [p[0], p[1], p[2], 255];
                }
                return;
            }
            _ => small.as_chunks_mut::<4>().0.fill([c.top[0], c.top[1], c.top[2], 255]),
        }
        if !self.style.back {
            return;
        }
        let keep = std::mem::replace(&mut scene.bias, -FRONT);
        let beat = self.pulse.beat(t) * self.strength();
        match kind {
            3 => {
                for i in 0..6u32 {
                    let slow = t * (0.1 + 0.05 * chance(i)) + chance(i + 40) * TAU;
                    let x = w * (0.5 + 0.52 * (slow + i as f32).cos());
                    let y = h * ((i as f32 + 0.5) / 6.0 + 0.05 * slow.sin());
                    let r = w * (0.15 + 0.14 * chance(i + 9)) * (1.0 + 0.1 * beat);
                    let outline = parade(t + i as f32 * 0.7, 2.6, i as usize * 2);
                    scene.quad(&Pose::at(x, y, 0.0), r * 2.32, r * 2.32, Face::flat(if i % 2 == 0 { c.glow } else { c.glow2 }).cut(outline));
                }
            }
            4 => {
                let (x, y, _) = self.place();
                let far = w.hypot(h);
                for i in 0..14 {
                    let from = (i as f32 + t * 0.32 * self.strength().max(0.2)) / 14.0 * TAU;
                    let point = |a: f32| [x + far * a.cos(), y + far * a.sin(), 0.0];
                    scene.area(&[[x, y, 0.0], point(from), point(from + TAU / 28.0)], 0.0, c.glow, 1.0);
                }
            }
            5 => {
                for i in 0..5 {
                    let base = h * (0.2 + 0.17 * i as f32);
                    let mut points = vec![[0.0, h, 0.0]];
                    points.extend((0..=40).map(|k| {
                        let x = w * k as f32 / 40.0;
                        let high = (16.0 + 14.0 * beat) * (0.6 + 0.2 * i as f32);
                        [x, base + high * (x / w * TAU * 1.1 + i as f32 * 1.6 + t * (0.7 + 0.13 * i as f32)).sin(), 0.0]
                    }));
                    points.push([w, h, 0.0]);
                    scene.area(&points, -(i as f32), mix(c.glow, c.low, i as f32 / 5.0), 1.0);
                }
            }
            _ => {}
        }
        scene.bias = keep;
    }

    /// Il velo sotto ai nomi e alla firma: si leggono qualunque cosa ci passi dietro.
    fn dim(&self, scene: &mut Scene) {
        let (w, h) = self.points;
        if self.style.set == Set::Behind && !self.verses.is_empty() {
            let keep = std::mem::replace(&mut scene.bias, FRONT * 0.5);
            scene.quad(&Pose::at(w / 2.0, h / 2.0, 0.0), w + 4.0, h + 4.0, Face::flat(self.c.low).alpha(0.3));
            scene.bias = keep;
        }
        let from = self.veil_from - h * 0.2;
        let keep = std::mem::replace(&mut scene.bias, FRONT * 0.5);
        scene.quad(&Pose::at(w / 2.0, (from + h) / 2.0, 0.0), w + 4.0, h - from + 4.0, Face::image(&self.veil));
        scene.bias = keep;
    }

    /// Nomi, firma e barra: sempre davanti.
    fn finish(&mut self, scene: &mut Scene, t: f32) {
        let keep = std::mem::replace(&mut scene.bias, FRONT);
        for (picture, a) in self.pictures.iter().chain(&self.words) {
            scene.quad(&Pose::at(a.x + a.w / 2.0, a.y + a.h / 2.0, 0.0), a.w, a.h, Face::image(picture));
        }
        if let Some(a) = self.thumb {
            scene.quad(&Pose::at(a.x + a.w / 2.0, a.y + a.h / 2.0, 0.0), a.w, a.h, Face::image(&self.cover).round(a.w * 0.2));
        }
        scene.bias = keep;
        let Some(a) = self.bar else { return };
        let now = (self.start + t).min(self.p.length);
        let head = a.x + a.w * (now / self.p.length).clamp(0.01, 0.99);
        let y = a.y + 7.0;
        let line = |points: &mut dyn Iterator<Item = (f32, f32)>| {
            let mut path = PathBuilder::new();
            for (i, (x, y)) in points.enumerate() {
                if i == 0 { path.move_to(x, y) } else { path.line_to(x, y) }
            }
            path.finish()
        };
        let end = head - 8.0;
        let steps = (((end - a.x) / 2.5) as usize).max(1);
        let sway = &mut (0..=steps).map(|i| {
            let x = a.x + (end - a.x) * i as f32 / steps as f32;
            let edge = ((x - a.x).min(end - x) / 16.0).clamp(0.0, 1.0);
            (x, y + 4.4 * edge * ((x - a.x) / 37.0 * TAU - t * 3.2).sin())
        });
        if end > a.x + 2.0 && let Some(path) = line(sway) {
            scene.line(path, -FRONT, 4.6, self.c.primary, 1.0);
        }
        if let Some(path) = line(&mut [(head + 10.0, y), (a.x + a.w, y)].into_iter()).filter(|_| head + 12.0 < a.x + a.w) {
            scene.line(path, -FRONT, 4.6, self.c.quiet, 0.4);
        }
        if let Some(path) = line(&mut [(head, y - 8.0), (head, y + 8.0)].into_iter()) {
            scene.line(path, -FRONT, 4.6, self.c.primary, 1.0);
        }
        let quiet = self.c.quiet;
        self.write(scene, &clock(now), (a.x, y + 12.0), 14.0, 600, quiet, 0, 1.0, 1.0);
        self.write(scene, &clock(self.p.length), (a.x + a.w, y + 12.0), 14.0, 600, quiet, 2, 1.0, 1.0);
    }
}

/// Il quadrato più grande al centro di un riquadro.
fn square_in(a: Area) -> Area {
    let ((x, y), side) = (a.middle(), a.w.min(a.h));
    Area { x: x - side / 2.0, y: y - side / 2.0, w: side, h: side }
}

/// Un'immagine che riempie un riquadro senza deformarsi: quale pezzo se ne vede.
fn crop(picture: &Picture, w: f32, h: f32, zoom: f32) -> [f32; 4] {
    let (pw, ph) = picture.size();
    let scale = (w / pw).max(h / ph) * zoom;
    let (u, v) = (w / (pw * scale) / 2.0, h / (ph * scale) / 2.0);
    [0.5 - u, 0.5 - v, 0.5 + u, 0.5 + v]
}

fn canvas(f: &mut Film, scene: &mut Scene, t: f32) {
    let (w, h) = f.points;
    let beat = f.pulse.beat(t) * f.strength();
    let now = f.clip.as_mut().and_then(|c| c.at((t * 1000.0) as u64)).unwrap_or_else(|| f.cover.clone());
    let part = crop(&now, w, h, 1.0 + 0.025 * beat);
    let middle = Pose::at(w / 2.0, h / 2.0, 0.0);
    scene.quad(&middle, w, h, Face { skin: Skin::Image(now, part), ..Default::default() });
    f.dim(scene);
}

/// Il disco che gira, visto un po' dall'alto, col braccio.
fn vinyl(f: &mut Film, scene: &mut Scene, t: f32) {
    let (x, y, wide) = f.place();
    let k = f.strength();
    let beat = f.pulse.beat(t) * k;
    let r = wide * 0.5 * (1.0 + 0.012 * beat);
    let base = Pose::at(x, y, 0.0).pitch(-0.42 * k.min(1.2) + 0.05 * k * (t * 0.7).sin()).yaw(0.13 * k * (t * 0.5).sin());
    record(f, scene, &base, r, t);
    let arm = f.made("braccio", |f| {
        let (light, dark) = (mix(f.c.quiet, [235; 3], 0.6), mix(f.c.deep, [60, 58, 64], 0.6));
        f.drawn(1000.0, |sh| {
            use kalulu_wrapped::lettering::hex;
            sh.circle((840.0, 130.0), 84.0, dark, 1.0);
            sh.circle((840.0, 130.0), 52.0, light, 1.0);
            sh.put(&format!(r#"<path d="M840 130 L800 560 L690 742" fill="none" stroke="{}" stroke-width="26" stroke-linecap="round" stroke-linejoin="round"/><path d="M700 726 L640 824" stroke="{}" stroke-width="58" stroke-linecap="round"/>"#, hex(light), hex(dark)));
        })
    });
    // Il braccio segue il solco: entra piano e trema coi bassi.
    let turn = 0.02 + 0.004 * t + 0.006 * beat;
    let pivot = base.shift(r * 0.92, -r * 0.86, -r * 0.1).roll(turn);
    let side = r * 1.24;
    scene.quad(&pivot.shift(-side * 0.34 + 5.0, side * 0.37 + 9.0, r * 0.085), side, side, Face { alpha: 0.3, light: 0.0, ..Face::image(&arm) });
    scene.quad(&pivot.shift(-side * 0.34, side * 0.37, 0.0), side, side, Face::image(&arm));
}

/// Un disco nella posa data: spessore, solchi che girano, etichetta e luce che resta ferma.
fn record(f: &mut Film, scene: &mut Scene, base: &Pose, r: f32, t: f32) {
    let body = f.made("disco", |f| {
        f.drawn(1000.0, |sh| {
            grooves(sh, (500.0, 500.0), 498.0, 0.44);
            sh.image("copertina", Area { x: 280.0, y: 280.0, w: 440.0, h: 440.0 }, 220.0);
            sh.ring((500.0, 500.0), 220.0, 4.0, [0; 3], 0.4);
            sh.circle((500.0, 500.0), 15.0, [15, 14, 17], 1.0);
        })
    });
    let light = f.made("luce", |f| f.drawn(1000.0, |sh| gleam(sh, (500.0, 500.0), 494.0)));
    let round = |face: Face| face.round(r);
    scene.shadow(base, r * 2.0, r * 2.0, r, 1.1);
    for i in 0..3 {
        scene.quad(&base.shift(0.0, 0.0, 7.0 - 2.0 * i as f32), r * 2.0, r * 2.0, round(Face::flat([34, 32, 38])));
    }
    // Trentatré giri al minuto.
    scene.quad(&base.shift(0.0, 0.0, 0.0).roll(t * 33.3 / 60.0 * TAU), r * 2.0, r * 2.0, round(Face::image(&body)));
    scene.quad(&base.shift(0.0, 0.0, -0.5), r * 2.0, r * 2.0, Face::image(&light));
}

/// La copertina spessa che oscilla, con la striscia di luce che la attraversa e il riflesso sotto.
pub(crate) fn card(f: &mut Film, scene: &mut Scene, t: f32) {
    let (x, y, wide) = f.place();
    let k = f.strength();
    let beat = f.pulse.beat(t) * k;
    let side = wide * 0.8 * (1.0 + 0.02 * beat);
    // Parte già girata: così anche fermo sembra un oggetto.
    let (yaw, pitch) = (0.46 * k * (t * 1.15 + 0.9).sin(), 0.2 * k * (t * 0.83 + 0.6).cos());
    let y = y - side * 0.03 + 5.0 * k * (t * 1.4).sin();
    let pose = Pose::at(x, y, 0.0).yaw(yaw).pitch(pitch).roll(0.02 * k * (t * 0.6).sin());
    scene.glow([x, y, 260.0], side * 0.95, f.c.glow2, 0.55 + 0.3 * beat);
    scene.shadow(&pose, side, side, 20.0, 1.2);
    // Il riflesso sul pavimento, capovolto.
    let under = Pose::at(x, y + side * 1.06, 20.0).yaw(yaw).pitch(-pitch);
    let mirror = Face { skin: Skin::Image(f.cover.clone(), [0.0, 1.0, 1.0, 0.0]), round: 20.0, alpha: 0.2, melt: 1.0, ..Default::default() };
    scene.quad(&under, side, side, mirror);
    let foil = Some((0.5 + yaw * 1.25 - pitch * 0.5, (0.34 + 0.14 * beat).min(0.6)));
    let side_color = mix(f.c.deep, [255; 3], 0.12);
    scene.slab(&pose, (side, side, side * 0.055), Face { foil, light: 1.1, ..Face::image(&f.cover).round(18.0) }, side_color);
}

/// Il fondo delle parole enormi: ogni verso cambia colore e forma.
fn words(f: &mut Film, scene: &mut Scene, t: f32) {
    let now = f.start + t;
    let (c, (w, h), a) = (f.c, f.points, f.whole);
    let beat = f.pulse.beat(t) * f.strength();
    if f.verses.is_empty() {
        return;
    }
    let at = f.verses.iter().rposition(|v| v.sung.start <= now + 0.05).unwrap_or(0);
    let grounds = [c.top, c.glow, c.glow2, c.low];
    let since = if at > 0 { now + 0.05 - f.verses[at].sung.start } else { 9.0 };
    let far = w.hypot(h);
    let middle = Pose::at(w / 2.0, h / 2.0, 0.0);
    scene.quad(&middle.shift(0.0, 0.0, 0.0), w * 1.1, h * 1.1, Face::flat(grounds[(at + 3) % 4]));
    let open = GRAND.at(since * 1.6).clamp(0.0, 1.2);
    let shape = Outline::of(PARADE[at % PARADE.len()], t * 0.2);
    scene.quad(&middle, far * 1.6 * open, far * 1.6 * open, Face::flat(grounds[at % 4]).cut(shape));
    // Una forma che respira dietro alle parole.
    let r = a.w * (0.42 + 0.05 * beat);
    let behind = parade(t, 1.9, at);
    let tone = mix(grounds[at % 4], grounds[(at + 1) % 4], 0.6);
    scene.quad(&Pose::at(a.x + a.w * (0.3 + 0.4 * chance(at as u32)), a.y + a.h * 0.5, 0.0).roll(t * 0.15), r * 2.32, r * 2.32, Face::flat(tone).cut(behind));
}

/// La copertina da bordo a bordo che si avvicina piano, chiusa in basso da due onde che si muovono.
fn split(f: &mut Film, scene: &mut Scene, t: f32) {
    let a = f.room;
    let k = f.strength();
    let beat = f.pulse.beat(t) * k;
    let zoom = 1.06 + 0.05 * k * (t * 0.35).sin() + 0.02 * beat;
    let (x, y) = a.middle();
    let part = crop(&f.cover, a.w, a.h, zoom);
    scene.bias = -200.0;
    scene.quad(&Pose::at(x, y, 0.0), a.w, a.h, Face { skin: Skin::Image(f.cover.clone(), part), ..Default::default() });
    for (i, (up, color)) in [(16.0, f.c.primary), (0.0, f.c.top)].into_iter().enumerate() {
        let edge = a.y + a.h - 16.0 - up;
        // La seconda onda copre del tutto il fondo della prima.
        let end = a.y + a.h + 2.5 * i as f32 - 1.0;
        let mut points = vec![[a.x, end, 0.0]];
        points.extend((0..=40).map(|n| {
            let part = n as f32 / 40.0;
            [a.x + a.w * part, edge + (11.0 + 5.0 * beat) * (part * TAU * 2.0 + t * (1.0 + 0.4 * i as f32) * k.max(0.2) + up).sin(), 0.0]
        }));
        points.push([a.x + a.w, end, 0.0]);
        scene.bias = -100.0 + i as f32;
        scene.area(&points, 0.0, color, 1.0);
    }
    scene.bias = 0.0;
}

/// La copertina che riempie tutto e si sposta piano.
fn full(f: &mut Film, scene: &mut Scene, t: f32) {
    let (w, h) = f.points;
    let k = f.strength();
    let beat = f.pulse.beat(t) * k;
    let mut part = crop(&f.cover, w, h, 1.12 + 0.06 * k * (t * 0.3).sin() + 0.02 * beat);
    let slide = part[0].min(1.0 - part[2]) * 0.8 * k.min(1.0) * (t * 0.22).sin();
    (part[0], part[2]) = (part[0] + slide, part[2] + slide);
    scene.quad(&Pose::at(w / 2.0, h / 2.0, 0.0), w, h, Face { skin: Skin::Image(f.cover.clone(), part), ..Default::default() });
    f.dim(scene);
}

/// Forme di Material 3 che si trasformano a ritmo attorno alla copertina.
fn shapes(f: &mut Film, scene: &mut Scene, t: f32) {
    let (x, y, wide) = f.place();
    let (c, k) = (f.c, f.strength());
    let beat = f.pulse.beat(t) * k;
    let (w, _) = f.points;
    let flat = |scene: &mut Scene, at: (f32, f32), depth: f32, r: f32, turn: f32, outline: Outline, color: Color, alpha: f32| {
        scene.bias = -depth;
        scene.quad(&Pose::at(at.0, at.1, 0.0).roll(turn), r * 2.32, r * 2.32, Face::flat(color).cut(outline).alpha(alpha));
        scene.bias = 0.0;
    };
    // Anelli che si allargano uno dopo l'altro.
    for i in 0..4 {
        let part = ((t * 0.28 * k.max(0.3) + i as f32 / 4.0) % 1.0).max(0.001);
        let r = wide * (0.42 + 0.75 * part);
        let color = if i % 2 == 0 { c.glow } else { c.glow2 };
        flat(scene, (x, y), 900.0 + r, r, t * 0.1, parade(t + 0.8 * i as f32, 1.8, i * 3), color, (1.0 - part).powf(0.6));
    }
    // Le piccole girano attorno.
    for i in 0..5u32 {
        let turn = t * 0.34 * k.max(0.3) + i as f32 * TAU / 5.0;
        let at = (x + (w * 0.44) * turn.cos(), y + (wide * 0.62).min(f.room.h * 0.42) * turn.sin());
        let r = wide * (0.06 + 0.04 * chance(i)) * (1.0 + 0.35 * beat);
        let color = [c.tertiary, c.primary, c.container][i as usize % 3];
        flat(scene, at, if turn.sin() > 0.0 { -200.0 } else { 700.0 }, r, turn * 1.4, Outline::of(PARADE[(i as usize * 3 + 1) % PARADE.len()], 0.0), color, 1.0);
    }
    let r = wide * 0.45 * (1.0 + 0.07 * beat);
    flat(scene, (x, y), 500.0, r, -t * 0.22, parade(t, 1.8, 1), c.primary, 1.0);
    let outline = parade(t + 0.9, 1.8, 1);
    // La copertina resta dritta mentre la sua sagoma gira.
    scene.quad(&Pose::at(x, y, 0.0), r * 0.88 * 2.32, r * 0.88 * 2.32, Face::image(&f.cover).cut(outline));
}

/// Un corridoio di forme che viene incontro, col titolo scolpito in mezzo.
pub(crate) fn tunnel(f: &mut Film, scene: &mut Scene, t: f32) {
    let (c, k) = (f.c, f.strength());
    let (x, y, wide) = f.place();
    let beat = f.pulse.beat(t) * k;
    let far = f.points.0.hypot(f.points.1);
    let colors = [c.glow, c.top, c.glow2, c.low];
    let speed = t * 0.55 * k.max(0.25);
    let count = 11;
    for i in 0..count {
        // Dal più grande al più piccolo: ognuno copre il centro del precedente.
        let order = i as f32 - speed.fract();
        let r = far * 0.72 * (0.74f32).powf(order);
        let n = i + speed as usize;
        let shape = [Shape::Cookie9, Shape::SoftBurst, Shape::Flower, Shape::Cookie6][n / 2 % 4];
        let outline = Outline::of(shape, 0.24 * order + t * 0.12);
        scene.bias = -(8_000.0 - 100.0 * i as f32);
        let sway = 14.0 * order * k;
        let at = Pose::at(x + (t * 0.6).sin() * sway * 0.4, y + (t * 0.47).cos() * sway * 0.4, 0.0);
        scene.quad(&at, r * 2.32, r * 2.32, Face::flat(colors[n % 4]).cut(outline));
    }
    scene.bias = 0.0;
    // La copertina gira piano, sopra al titolo scolpito.
    let text = if f.p.title.is_empty() { f.p.artist.clone() } else { f.p.title.clone() }.to_uppercase();
    let (size, rows) = f.l.fit(&text, wide * 0.3, 20.0, f.room.w * 0.92, 2);
    let rows = if text.is_empty() { Vec::new() } else { rows };
    let block = rows.len() as f32 * size * 0.98;
    let side = (f.room.h - block - 40.0).min(wide * 0.62).max(60.0) * (1.0 + 0.04 * beat);
    let top = y - (side + 30.0 + block) / 2.0;
    let pose = Pose::at(x, top + side / 2.0, 0.0).yaw(0.5 * k * (t * 1.1 + 0.8).sin()).pitch(0.16 * k * (t * 0.8).cos());
    scene.shadow(&pose, side, side, 20.0, 1.0);
    scene.slab(&pose, (side, side, side * 0.07), Face::image(&f.cover).round(side * 0.07), c.deep);
    for (i, row) in rows.iter().enumerate() {
        let at = top + side + 30.0 + (i as f32 + 0.5) * size * 0.98;
        f.l.carve(scene, row, size, size * 0.24, c.primary, mix(c.primary, c.deep, 0.66), 1.0, |n, dx| {
            let wave = (t * 2.2 - n as f32 * 0.45 - i as f32).sin();
            Pose::at(x + dx, at - 3.0 * k * wave - 5.0 * beat, 0.0).yaw(0.2 * k * (t * 0.9).sin()).pitch(0.12 * k * wave)
        });
    }
}

/// Copertine in cerchio che girano come una giostra.
fn carousel(f: &mut Film, scene: &mut Scene, t: f32) {
    const CARDS: usize = 9;
    let (x, y, wide) = f.place();
    let (c, k) = (f.c, f.strength());
    let beat = f.pulse.beat(t) * k;
    let side = wide * 0.46;
    let ring = side * 1.42;
    // Una copertina vera ogni tre, le altre stampate in un colore.
    for (name, dark, light) in [("uno", c.deep, c.primary), ("due", c.on_tertiary, c.tertiary)] {
        f.made(name, |f| {
            let from = f.cover.pixels();
            let (w, h) = f.cover.size();
            let inked = from.iter().map(|p| {
                let gray = (0.3 * f32::from(p[0]) + 0.59 * f32::from(p[1]) + 0.11 * f32::from(p[2])) / 255.0;
                let m = mix(dark, light, ((gray - 0.5) * 1.3 + 0.5).clamp(0.0, 1.0));
                [m[0], m[1], m[2], 255]
            });
            Arc::new(Picture::new(w as u32, h as u32, inked.collect()))
        });
    }
    let hub = Pose::at(x, y, ring * 0.8).pitch(-0.2 - 0.05 * k * (t * 0.6).sin());
    for i in 0..CARDS {
        let turn = i as f32 / CARDS as f32 * TAU + t * 0.42 * k.max(0.15) + PI;
        let lift = 9.0 * k * (t * 1.7 + i as f32 * 1.3).sin() - 9.0 * beat * (i % 2) as f32;
        let pose = hub.yaw(turn).shift(0.0, lift, ring).yaw(PI);
        let face = match i % 3 {
            0 => Face::image(&f.cover),
            1 => Face::image(&f.made["uno"]),
            _ => Face::image(&f.made["due"]),
        };
        // Chi sta dietro è più in ombra.
        let light = 1.0 - 0.45 * soft(pose.depth(), ring * 0.2, ring * 1.8);
        scene.slab(&pose, (side, side, 9.0), face.round(16.0).light(light * 1.08), mix(c.deep, c.primary, 0.25));
    }
    scene.quad(&Pose::at(x, y + side * 0.86, ring * 0.8).pitch(1.35), ring * 2.6, ring * 2.6, Face { round: ring * 1.3, blur: 40.0, alpha: 0.4, ..Face::flat([0; 3]) });
}

fn cassette(f: &mut Film, scene: &mut Scene, t: f32) {
    let (x, y, _) = f.place();
    let k = f.strength();
    let beat = f.pulse.beat(t) * k;
    let wide = f.room.w.min(f.room.h * 1.4) * 0.98;
    let shell = f.made("cassetta", |f| {
        f.drawn(640.0, |sh| {
            let svg = cassette_svg(sh, 1000.0, (f.c.primary, f.c.on_primary, f.c.tertiary));
            sh.put(&svg);
        })
    });
    let hub = f.made("rocchetto", |f| {
        f.drawn(1000.0, |sh| sh.put(&format!(r#"<g transform="translate(500 500)">{}</g>"#, reel_svg(490.0))))
    });
    let pose = Pose::at(x, y + 5.0 * k * (t * 1.3).sin(), 0.0).yaw(0.34 * k * (t * 0.9 + 0.7).sin()).pitch(0.2 * k * (t * 0.7).cos()).roll(-0.05 + 0.03 * k * (t * 0.8).sin()).scale(1.0 + 0.012 * beat);
    let high = wide * 0.64;
    scene.glow([x, y, 260.0], wide * 0.7, f.c.glow2, 0.5 + 0.3 * beat);
    scene.shadow(&pose, wide, high, 16.0, 1.2);
    // Il guscio ha gli angoli tondi: lo spessore sono gli stessi angoli ripetuti dietro.
    let dark = mix(f.c.deep, [14, 13, 17], 0.8);
    for i in 0..9 {
        scene.quad(&pose.shift(0.0, 0.0, 27.0 - 3.0 * i as f32), wide, high, Face::flat(dark).round(wide * 0.04).light(0.8 + 0.05 * i as f32));
    }
    scene.bias = 30.0;
    scene.quad(&pose, wide, high, Face { foil: Some((0.5 + 0.5 * (t * 0.9 + 0.7).sin(), 0.16)), ..Face::image(&shell).round(wide * 0.04) });
    // Anche quando il guscio si gira i rocchetti restano davanti.
    scene.bias = 200.0;
    for side in [-1.0, 1.0] {
        let r = wide * 0.056;
        // Quello pieno gira più piano.
        let turn = t * if side < 0.0 { 1.5 } else { 2.3 } * k.max(0.4);
        scene.quad(&pose.shift(side * wide * 0.186, high * 0.0315, -1.0).roll(-turn), r * 2.0, r * 2.0, Face::image(&hub));
    }
    scene.bias = 0.0;
}

/// La copertina tonda con le frequenze attorno.
fn spectrum(f: &mut Film, scene: &mut Scene, t: f32) {
    const BARS: usize = 72;
    let (x, y, wide) = f.place();
    let (c, k) = (f.c, f.strength());
    let beat = f.pulse.beat(t) * k;
    let r = wide * 0.27 * (1.0 + 0.05 * beat);
    let bands = f.pulse.bands(t);
    scene.glow([x, y, 300.0], wide * 0.62, c.primary, 0.3 + 0.5 * beat);
    let round = Outline::of(Shape::Circle, 0.0);
    for i in 0..BARS {
        // Le due metà sono uguali: i bassi in basso.
        let half = (i as f32 + 0.5) / BARS as f32 * 2.0;
        let along = if half < 1.0 { half } else { 2.0 - half };
        let place = along * (BANDS - 1) as f32;
        let (n, part) = (place as usize, place.fract());
        let level = bands[n] + (bands[(n + 1).min(BANDS - 1)] - bands[n]) * part;
        let long = 5.0 + wide * 0.17 * level.powf(1.5) * k.clamp(0.3, 1.4);
        let turn = (i as f32 + 0.5) / BARS as f32 * TAU + PI / 2.0 + 0.05 * t;
        let pose = Pose::at(x, y, 0.0).roll(turn).shift(r * 1.12 + long / 2.0, 0.0, 0.0);
        let color = mix(c.primary, c.tertiary, along);
        let thick = r * TAU / BARS as f32 * 0.66;
        scene.quad(&pose, long, thick, Face::flat(color).round(thick / 2.0));
    }
    scene.quad(&Pose::at(x, y, 0.0), r * 1.03 * 2.32, r * 1.03 * 2.32, Face::flat(c.primary).cut(round));
    scene.quad(&Pose::at(x, y, 0.0).roll(t * 0.35 * k.min(1.0)), r * 0.98 * 2.32, r * 0.98 * 2.32, Face::image(&f.cover).cut(round));
}

/// Il Canvas dentro a una cartolina che si inclina.
fn frame(f: &mut Film, scene: &mut Scene, t: f32) {
    let k = f.strength();
    let beat = f.pulse.beat(t) * k;
    let now = f.clip.as_mut().and_then(|c| c.at((t * 1000.0) as u64)).unwrap_or_else(|| f.cover.clone());
    let (pw, ph) = now.size();
    let (x, y) = f.room.middle();
    let high = (f.room.h * 0.9).min(f.room.w * 0.88 * ph / pw);
    let wide = high * pw / ph;
    let pose = Pose::at(x, y, 0.0).yaw(0.24 * k * (t * 0.9 + 0.6).sin()).pitch(0.1 * k * (t * 0.7).cos()).scale(1.0 + 0.012 * beat);
    scene.shadow(&pose, wide, high, 26.0, 1.3);
    let foil = Some((0.5 + 0.8 * (t * 0.9 + 0.6).sin() * k, 0.14));
    scene.slab(&pose, (wide, high, 12.0), Face { foil, light: 1.1, ..Face::image(&now).round(26.0) }, mix(f.c.primary, f.c.deep, 0.4));
}

/// Il disco esce dalla busta e ci rientra, girando.
pub(crate) fn sleeve(f: &mut Film, scene: &mut Scene, t: f32) {
    let (x, y, _) = f.place();
    let k = f.strength();
    let beat = f.pulse.beat(t) * k;
    let side = (f.room.w * 0.69).min(f.room.h * 0.9);
    let out = side * (0.4 + 0.05 * (t * 0.7).sin() * k.min(1.0));
    let pose = Pose::at(x - side * 0.2, y + 4.0 * k * (t * 1.2).sin(), 0.0).yaw(-0.3 * k.min(1.2) + 0.1 * k * (t * 0.8).sin()).pitch(0.1 * k * (t * 0.6).cos());
    scene.glow([x, y, 300.0], side * 0.9, f.c.glow2, 0.5 + 0.3 * beat);
    // Il disco sta sempre dietro alla busta, anche quando la posa lo porta avanti.
    scene.bias = -60.0;
    record(f, scene, &pose.shift(out, 0.0, 14.0), side * 0.475, t);
    scene.bias = 60.0;
    scene.shadow(&pose, side, side, 6.0, 0.9);
    let foil = Some((0.55 + 0.6 * (t * 0.8).sin() * k, 0.18 + 0.1 * beat));
    scene.slab(&pose, (side, side, side * 0.03), Face { foil, light: 1.1, ..Face::image(&f.cover).round(6.0) }, mix(f.c.deep, [255; 3], 0.2));
    scene.bias = 0.0;
}

/// Copertine che cadono piano a diverse distanze, e una grande al centro.
fn rain(f: &mut Film, scene: &mut Scene, t: f32) {
    let (x, y, wide) = f.place();
    let (w, h) = f.points;
    let k = f.strength();
    let beat = f.pulse.beat(t) * k;
    for i in 0..18u32 {
        let z = 120.0 + 900.0 * chance(i * 5);
        let speed = (0.05 + 0.05 * chance(i * 5 + 1)) * k.max(0.25);
        let fall = (chance(i * 5 + 2) + t * speed).fract();
        // Più lontano si vede più largo: si sparge di conseguenza.
        let reach = 1.0 + z / 900.0;
        let at = Pose::at(w / 2.0 + (chance(i * 5 + 3) - 0.5) * w * 1.15 * reach, h / 2.0 + (fall * 1.4 - 0.7) * h * reach, z);
        let spin = t * (0.5 + chance(i * 5 + 4)) * k + i as f32;
        let pose = at.yaw(1.1 * spin.sin()).pitch(0.5 * (spin * 0.7).sin()).roll(0.4 * (chance(i + 70) - 0.5));
        let light = 1.05 - 0.5 * (z / 1020.0);
        let side = 92.0;
        if i % 3 == 2 {
            let color = [f.c.primary, f.c.tertiary, f.c.second][i as usize / 3 % 3];
            let outline = Outline::of(PARADE[i as usize % PARADE.len()], 0.0);
            scene.medal(&pose, side * 0.42, 14.0, &outline, Face::flat(color).light(light), Face::flat(color).light(light), mix(color, f.c.deep, 0.5));
        } else {
            scene.slab(&pose, (side, side, 7.0), Face::image(&f.cover).round(12.0).light(light), f.c.deep);
        }
    }
    f.dim(scene);
    let side = wide * 0.66 * (1.0 + 0.03 * beat);
    scene.bias = FRONT * 0.6;
    let pose = Pose::at(x, y, -40.0).yaw(0.3 * k * (t + 0.8).sin()).pitch(0.12 * k * (t * 0.7).cos());
    scene.shadow(&pose, side, side, 20.0, 1.4);
    scene.slab(&pose, (side, side, side * 0.06), Face { foil: Some((0.5 + 0.5 * (t + 0.8).sin(), 0.2)), light: 1.1, ..Face::image(&f.cover).round(18.0) }, f.c.deep);
    scene.bias = 0.0;
}

/// Quante immagini fa un video lungo così.
pub(crate) fn frames(seconds: f32) -> u32 {
    (seconds * FPS as f32).round() as u32
}
