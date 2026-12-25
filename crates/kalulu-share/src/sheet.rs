//! Il foglio su cui si compone un'immagine: sfondi, scritte, firma, codice e barra del brano, in SVG.

use crate::place::{Piece, Placed, safe, settle};
use crate::{Poster, Style, mix, sign};
use image::RgbImage;
use kalulu_wrapped::{Lettering, Picture};
use kalulu_wrapped::lettering::hex;
use kalulu_wrapped::shapes::{Outline, Shape};
use kalulu_wrapped::space::Color;
use kalulu_wrapped::tones::Tones;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{ImageHrefResolver, ImageKind, Options, Tree};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::fmt::Write;
use std::sync::{Arc, Mutex};

const LEAST: f32 = 26.0;
/// La distanza tra le righe, e quella in più tra un verso e l'altro.
pub(crate) const LINE: f32 = 1.24;
pub(crate) const VERSE: f32 = 0.34;

/// Di che cosa è fatto uno stile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Words,
    /// La copertina, e le parole se si vogliono.
    Both,
    Cover,
}

/// Che cosa si può regolare in uno stile.
#[derive(Debug, Clone, Copy)]
pub struct PageStyle {
    pub name: &'static str,
    pub(crate) draw: fn(&mut Sheet),
    pub family: Family,
    /// Lo sfondo si sceglie; se no fa parte del disegno.
    pub back: bool,
    pub align: bool,
    /// La copertina si può togliere.
    pub cover: bool,
    /// Il riquadro si può ingrandire.
    pub sized: bool,
}

pub use crate::pages::PAGES;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    pub fn middle(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// Toglie dall'alto un pezzo e lo dà.
    pub fn take(&mut self, h: f32) -> Area {
        let top = Area { h, ..*self };
        self.y += h;
        self.h -= h;
        top
    }

    pub fn shrink(&self, by: f32) -> Area {
        Area { x: self.x + by, y: self.y + by, w: self.w - by * 2.0, h: self.h - by * 2.0 }
    }
}

type Png = Arc<Vec<u8>>;

pub(crate) struct Sheet<'a> {
    pub svg: String,
    pub w: f32,
    pub h: f32,
    /// Lo spazio che resta tolti i bordi, la firma e la barra.
    pub a: Area,
    pub c: Tones,
    pub l: &'a Lettering,
    pub p: &'a Poster,
    pub s: &'a Style,
    pub face: Arc<RgbImage>,
    pub pictures: HashMap<String, Png>,
    /// Dove sono finiti i pezzi.
    pub boxes: Vec<Placed>,
    /// Come sono girati e ingranditi i gruppi in cui si sta disegnando.
    outer: Transform,
    /// Il foglio su cui si sta disegnando, e se il pezzo di adesso ne è stato portato fuori.
    paper: Option<Area>,
    loose: bool,
    /// Il riquadro colorato sotto alla prossima scritta: si sposta con lei.
    plate: Option<(Area, f32, Color, f32)>,
    ids: usize,
}

/// Le righe spezzate e la loro grandezza.
pub(crate) struct Rows {
    pub size: f32,
    /// Quanto le si voleva grandi: spostate dove c'è posto, ci arrivano.
    pub wish: f32,
    pub verses: Vec<Vec<String>>,
}

impl Rows {
    pub fn none() -> Self {
        Self { size: 0.0, wish: 0.0, verses: Vec::new() }
    }

    pub fn tall(&self) -> f32 {
        let count: usize = self.verses.iter().map(Vec::len).sum();
        count as f32 * self.size * LINE + self.verses.len().saturating_sub(1) as f32 * self.size * VERSE
    }
}

/// Il carattere più grande con cui le righe stanno nello spazio.
pub(crate) fn fit(l: &Lettering, lines: &[String], (w, h): (f32, f32), wish: f32, least: f32) -> Rows {
    let mut size = wish.max(least);
    loop {
        let rows = Rows { size, wish, verses: lines.iter().map(|t| l.wrap(t, size, w, 99)).collect() };
        // Una parola sola spezzata a metà si legge male.
        let broken = lines.iter().flat_map(|t| t.split_whitespace()).any(|t| t.is_ascii() && l.width(t) * size > w);
        if (rows.tall() <= h && !broken) || size <= least {
            return rows;
        }
        size = (size * 0.96).max(least);
    }
}

pub(crate) fn png(image: &image::DynamicImage) -> Png {
    let mut data = std::io::Cursor::new(Vec::new());
    // Resta in memoria e si rilegge subito: conta la velocità, non il peso.
    let quick = image::codecs::png::PngEncoder::new_with_quality(&mut data, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::NoFilter);
    image.write_with_encoder(quick).ok();
    Arc::new(data.into_inner())
}

/// Così sfocata bastano pochi punti: li ingrandisce chi disegna.
pub(crate) fn soften(face: &RgbImage) -> RgbImage {
    use image::imageops::{FilterType::Triangle, blur, resize};
    resize(&blur(&resize(face, 48, 48, Triangle), 3.6), 270, 270, Triangle)
}

/// La copertina e quella sfocata. Cambiando stile restano le stesse: si preparano una volta.
fn prepared(face: &Arc<RgbImage>) -> (Png, Png) {
    type Last = Option<(Arc<RgbImage>, (Png, Png))>;
    static LAST: Mutex<Last> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if let Some((of, ready)) = &*last
        && Arc::ptr_eq(of, face)
    {
        return ready.clone();
    }
    let ready = (png(&RgbImage::clone(face).into()), png(&soften(face).into()));
    *last = Some((face.clone(), ready.clone()));
    ready
}

/// La copertina di chi non ce l'ha: un biscotto con una nota.
pub(crate) fn blank(letters: &Lettering, c: &Tones) -> RgbImage {
    let inside = format!(
        r##"<rect width="100" height="100" fill="{}"/><path d="{}" fill="{}" fill-opacity="0.3"/><path d="M44 64 V36 L62 32 V58" fill="none" stroke="{2}" stroke-width="4" stroke-linecap="round" stroke-linejoin="round"/><circle cx="39" cy="64" r="6" fill="{2}"/><circle cx="57" cy="58" r="6" fill="{2}"/>"##,
        hex(c.container),
        Outline::of(Shape::Cookie9, 0.0).svg(50.0, 50.0, 38.0),
        hex(c.on_container)
    );
    let picture = letters.picture(&inside, (100.0, 100.0), 4.8);
    let (w, h) = picture.size();
    let pixels = picture.pixels().iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    RgbImage::from_raw(w as u32, h as u32, pixels).unwrap_or_else(|| RgbImage::new(8, 8))
}

/// I minuti e i secondi.
pub(crate) fn clock(seconds: f32) -> String {
    let s = seconds.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Il codice da inquadrare, in un quadrato largo 1: quali quadretti sono neri.
pub(crate) fn squares(text: &str) -> Option<(usize, Vec<bool>)> {
    let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::L).ok()?;
    Some((code.width(), code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect()))
}

/// Il foglietto bianco col codice, come pezzo di SVG.
pub(crate) fn code_svg(text: &str, (x, y): (f32, f32), side: f32) -> String {
    let Some((count, dark)) = squares(text) else { return String::new() };
    let one = side / (count as f32 + 4.0);
    let mut path = String::new();
    for (i, _) in dark.iter().enumerate().filter(|(_, on)| **on) {
        let _ = write!(path, "M{:.2} {:.2}h{one:.2}v{one:.2}h-{one:.2}z", x + ((i % count) as f32 + 2.0) * one, y + ((i / count) as f32 + 2.0) * one);
    }
    format!(r##"<rect x="{x}" y="{y}" width="{side}" height="{side}" rx="{}" fill="#fff"/><path d="{path}" fill="#14121a" shape-rendering="crispEdges"/>"##, side * 0.1)
}

/// Un'onda da `x` a `to`, attorno a `y`.
pub(crate) fn wave(x: f32, to: f32, y: f32, high: f32, long: f32, phase: f32) -> String {
    let mut path = String::new();
    let steps = (((to - x) / 5.0) as usize).max(2);
    for i in 0..=steps {
        let at = x + (to - x) * i as f32 / steps as f32;
        // Alle estremità si spegne, così i capi restano sulla linea.
        let edge = ((at - x).min(to - at) / long).clamp(0.0, 1.0);
        let _ = write!(path, "{}{:.1} {:.1} ", if i == 0 { 'M' } else { 'L' }, at, y + high * edge * ((at - x) / long * TAU + phase).sin());
    }
    path
}

/// La barra del brano: ondulata dov'è già passato, poi la maniglia e ciò che resta.
pub(crate) fn bar_svg(a: Area, y: f32, part: f32, (ink, quiet): (Color, Color), thick: f32) -> String {
    let head = a.x + a.w * part;
    format!(
        r#"<g fill="none" stroke="{ink}" stroke-width="{thick}" stroke-linecap="round"><path d="{done}"/><path d="M{from:.1} {y}H{to:.1}" stroke="{quiet}" stroke-opacity="0.4"/><path d="M{head:.1} {top}V{low}"/></g>"#,
        ink = hex(ink),
        quiet = hex(quiet),
        done = wave(a.x + thick / 2.0, (head - 20.0).max(a.x + 6.0), y, 9.0, 74.0, 0.0),
        from = head + 22.0,
        to = (a.x + a.w - thick / 2.0).max(head + 23.0),
        top = y - 18.0,
        low = y + 18.0,
    )
}

impl<'a> Sheet<'a> {
    pub fn new(p: &'a Poster, s: &'a Style, l: &'a Lettering) -> Self {
        let (w, h) = s.points();
        let c = crate::palette(s, p.tint);
        let face = p.face(l, &c);
        let (cover, soft) = prepared(&face);
        let pictures = HashMap::from([("copertina".into(), cover), ("sfocata".into(), soft)]);
        Self { svg: String::with_capacity(16 << 10), w, h, a: safe(s), c, l, p, s, face, pictures, boxes: Vec::new(), outer: Transform::identity(), paper: None, loose: false, plate: None, ids: 0 }
    }

    /// Disegna dentro a un gruppo girato o ingrandito.
    pub fn within(&mut self, by: Transform, draw: impl FnOnce(&mut Self)) {
        let keep = self.outer;
        self.outer = keep.pre_concat(by);
        let _ = write!(self.svg, r#"<g transform="matrix({} {} {} {} {} {})">"#, by.sx, by.ky, by.kx, by.sy, by.tx, by.ty);
        draw(self);
        self.put("</g>");
        self.outer = keep;
    }

    /// Un pezzo che si può spostare: `b` è il posto che gli dà lo stile.
    pub fn piece(&mut self, piece: Piece, b: Area, draw: impl FnOnce(&mut Self)) {
        self.growing(piece, b, 1.0, draw);
    }

    pub fn growing(&mut self, piece: Piece, b: Area, grow: f32, draw: impl FnOnce(&mut Self)) {
        let map = |t: &Transform, (x, y): (f32, f32)| (t.sx * x + t.kx * y + t.tx, t.ky * x + t.sy * y + t.ty);
        let out = self.outer;
        let zoom = out.sx.hypot(out.ky);
        let (x, y) = map(&out, b.middle());
        let (w, h) = (b.w * zoom, b.h * zoom);
        let (to, size) = settle(self.s, piece, Area { x: x - w / 2.0, y: y - h / 2.0, w, h }, grow);
        self.boxes.push(Placed { piece, x: to.0 / self.w, y: to.1 / self.h, w: w * size / self.w, h: h * size / self.h });
        self.loose = self.paper.is_some_and(|p| (to.0 - p.x - p.w / 2.0).abs() > p.w / 2.0 || (to.1 - p.y - p.h / 2.0).abs() > p.h / 2.0);
        if piece == Piece::Card {
            self.paper = Some(Area { x: to.0 - w * size / 2.0, y: to.1 - h * size / 2.0, w: w * size, h: h * size });
        }
        if to == (x, y) && size == 1.0 {
            draw(self);
        } else {
            let to = out.invert().map_or(to, |back| map(&back, to));
            let (bx, by) = b.middle();
            self.within(Transform::from_row(size, 0.0, 0.0, size, to.0 - bx * size, to.1 - by * size), draw);
        }
        self.loose = false;
        if piece == Piece::Card {
            self.paper = None;
        }
    }

    /// Un riquadro sotto alla prossima scritta.
    pub fn plate(&mut self, a: Area, round: f32, color: Color, alpha: f32) {
        self.plate = Some((a, round, color, alpha));
    }

    fn lay_plate(&mut self, plate: Option<(Area, f32, Color, f32)>) {
        if let Some((a, round, color, alpha)) = plate {
            self.rect(a, round, color, alpha);
        }
    }

    /// Quanto possono crescere le parole spostate, senza passare i bordi.
    pub fn grow(&self, rows: &Rows, wide: f32) -> f32 {
        if self.s.spots[Piece::Words as usize].moved { (rows.wish / rows.size.max(1.0)).min(self.s.text).min(safe(self.s).w / wide.max(1.0)).max(1.0) } else { 1.0 }
    }

    /// Il riquadro stretto attorno a delle righe scritte in `a`.
    pub fn around<'t>(&self, rows: impl Iterator<Item = &'t String>, size: f32, a: Area, h: f32, align: u8) -> Area {
        let w = rows.map(|r| self.l.width(r)).fold(0.0, f32::max) * size;
        Area { x: self.anchor(a, align) - w * f32::from(align.min(2)) / 2.0, y: a.y, w, h }
    }

    pub fn id(&mut self) -> String {
        self.ids += 1;
        format!("i{}", self.ids)
    }

    pub fn put(&mut self, svg: &str) {
        self.svg.push_str(svg);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, text: &str, at: (f32, f32), size: f32, weight: u32, ink: Color, alpha: f32, align: u8) {
        self.l.text(&mut self.svg, text, at, size, weight, ink, alpha, align);
    }

    pub fn rect(&mut self, a: Area, round: f32, fill: Color, alpha: f32) {
        let _ = write!(self.svg, r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="{round:.1}" fill="{}" fill-opacity="{alpha}"/>"#, a.x, a.y, a.w, a.h, hex(fill));
    }

    pub fn circle(&mut self, (x, y): (f32, f32), r: f32, fill: Color, alpha: f32) {
        let _ = write!(self.svg, r#"<circle cx="{x:.1}" cy="{y:.1}" r="{r:.1}" fill="{}" fill-opacity="{alpha}"/>"#, hex(fill));
    }

    pub fn ring(&mut self, (x, y): (f32, f32), r: f32, wide: f32, ink: Color, alpha: f32) {
        let _ = write!(self.svg, r#"<circle cx="{x:.1}" cy="{y:.1}" r="{r:.1}" fill="none" stroke="{}" stroke-width="{wide}" stroke-opacity="{alpha}"/>"#, hex(ink));
    }

    pub fn shape(&mut self, shape: Shape, (x, y): (f32, f32), r: f32, turn: f32, fill: Color, alpha: f32) {
        let _ = write!(self.svg, r#"<path d="{}" fill="{}" fill-opacity="{alpha}"/>"#, Outline::of(shape, turn).svg(x, y, r), hex(fill));
    }

    /// L'ombra sotto a un foglio: pochi rettangoli trasparenti, che costano meno di una sfocatura.
    pub fn shadow(&mut self, a: Area, round: f32) {
        for i in 0..6 {
            let by = i as f32 * 7.0;
            self.rect(Area { x: a.x - by * 0.5, y: a.y + 10.0 - by * 0.2, w: a.w + by, h: a.h + by }, round + by * 0.6, [0; 3], 0.07);
        }
    }

    /// Un'immagine che riempie il riquadro.
    pub fn image(&mut self, name: &str, a: Area, round: f32) {
        let id = self.id();
        let _ = write!(
            self.svg,
            r##"<clipPath id="{id}"><rect x="{0:.1}" y="{1:.1}" width="{2:.1}" height="{3:.1}" rx="{round:.1}"/></clipPath><image x="{0:.1}" y="{1:.1}" width="{2:.1}" height="{3:.1}" clip-path="url(#{id})" preserveAspectRatio="xMidYMid slice" xlink:href="{name}"/>"##,
            a.x, a.y, a.w, a.h
        );
    }

    /// La copertina, che si può spostare.
    pub fn face(&mut self, a: Area, round: f32) {
        self.piece(Piece::Cover, a, |sh| sh.image("copertina", a, round));
    }

    /// La copertina ritagliata in una sagoma.
    pub fn cut(&mut self, name: &str, shape: Shape, (x, y): (f32, f32), r: f32, turn: f32) {
        let id = self.id();
        let _ = write!(
            self.svg,
            r##"<clipPath id="{id}"><path d="{}"/></clipPath><image x="{:.1}" y="{:.1}" width="{side:.1}" height="{side:.1}" clip-path="url(#{id})" preserveAspectRatio="xMidYMid slice" xlink:href="{name}"/>"##,
            Outline::of(shape, turn).svg(x, y, r),
            x - r * 1.05,
            y - r * 1.05,
            side = r * 2.1
        );
    }

    /// Dove si scrive in un riquadro, a seconda di com'è allineato.
    pub fn anchor(&self, a: Area, align: u8) -> f32 {
        [a.x, a.x + a.w / 2.0, a.x + a.w][usize::from(align.min(2))]
    }

    /// Le righe, dall'alto del riquadro. Dice quanto sono alte.
    pub fn rows(&mut self, rows: &Rows, a: Area, weight: u32, ink: Color, align: u8) -> f32 {
        let b = self.around(rows.verses.iter().flatten(), rows.size, a, rows.tall(), align);
        let plate = self.plate.take();
        let b = plate.map_or(b, |p| p.0);
        self.growing(Piece::Words, b, self.grow(rows, b.w), |sh| {
            sh.lay_plate(plate);
            sh.lines(rows, a, weight, if sh.loose { sh.c.ink } else { ink }, align);
        });
        rows.tall()
    }

    fn lines(&mut self, rows: &Rows, a: Area, weight: u32, ink: Color, align: u8) {
        let (x, size) = (self.anchor(a, align), rows.size);
        let mut y = a.y;
        for (i, verse) in rows.verses.iter().enumerate() {
            if i > 0 {
                y += size * VERSE;
            }
            for row in verse {
                self.text(row, (x, y + size * 0.95), size, weight, ink, 1.0, align);
                y += size * LINE;
            }
        }
    }

    /// Le parole più grandi che stanno nel riquadro, in mezzo tra alto e basso.
    pub fn verses(&mut self, a: Area, wish: f32, ink: Color, align: u8) {
        let rows = fit(self.l, &self.p.lines, (a.w, a.h), wish * self.s.text, LEAST);
        let y = a.y + ((a.h - rows.tall()) / 2.0).max(0.0);
        self.rows(&rows, Area { y, ..a }, 800, ink, align);
    }

    /// Titolo e artista: quanto spazio vogliono.
    pub fn names_tall(&self, w: f32, size: f32, rows: usize) -> f32 {
        let title = if self.p.title.is_empty() { 0.0 } else { self.title(w, size, rows).1.len() as f32 * size * 1.14 };
        title + if self.p.artist.is_empty() { 0.0 } else { size * 0.98 }
    }

    fn title(&self, w: f32, size: f32, rows: usize) -> (f32, Vec<String>) {
        (size, self.l.wrap(&self.p.title, size, w, rows))
    }

    /// Il titolo in poche righe e sotto l'artista, dall'alto del riquadro.
    pub fn names(&mut self, a: Area, size: f32, rows: usize, inks: (Color, Color), align: u8) -> f32 {
        let title = if self.p.title.is_empty() { Vec::new() } else { self.title(a.w, size, rows).1 };
        let small = size * 0.68;
        let artist = if self.p.artist.is_empty() { String::new() } else { self.l.cut(&self.p.artist, small, a.w) };
        let plate = self.plate.take();
        let tall = title.len() as f32 * size * 1.14 + if artist.is_empty() { 0.0 } else { size * 0.98 };
        if tall == 0.0 {
            return 0.0;
        }
        let mut b = self.around(title.iter(), size, a, tall, align);
        b.w = b.w.max(self.l.width(&artist) * small);
        b.x = self.anchor(a, align) - b.w * f32::from(align.min(2)) / 2.0;
        self.piece(Piece::Names, plate.map_or(b, |p| p.0), |sh| {
            sh.lay_plate(plate);
            let inks = if sh.loose { (sh.c.ink, sh.c.quiet) } else { inks };
            let x = sh.anchor(a, align);
            let mut y = a.y;
            for row in &title {
                sh.text(row, (x, y + size * 0.92), size, 800, inks.0, 1.0, align);
                y += size * 1.14;
            }
            if !artist.is_empty() {
                sh.text(&artist, (x, y + small * 1.08), small, 500, inks.1, 1.0, align);
            }
        });
        tall
    }

    pub fn fill(&mut self, color: Color) {
        self.rect(Area { x: 0.0, y: 0.0, w: self.w, h: self.h }, 0.0, color, 1.0);
    }

    /// Lo sfondo scelto.
    pub fn back(&mut self) {
        let (w, h, c) = (self.w, self.h, self.c);
        let whole = Area { x: 0.0, y: 0.0, w, h };
        match self.s.back {
            0 => {
                self.image("sfocata", whole, 0.0);
                let was = crate::pages::is_original(self.s) && self.s.mood == 0 && self.s.back_color.is_empty();
                let (veil, alpha) = if was { ([0; 3], 0.42) } else { (c.top, [0.5, 0.42, 0.66][self.s.mood.min(2)]) };
                self.rect(whole, 0.0, veil, alpha);
            }
            2 => {
                let _ = write!(self.svg, r##"<linearGradient id="fondo" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient><rect width="{w}" height="{h}" fill="url(#fondo)"/>"##, hex(c.glow), hex(c.low));
            }
            // Macchie morbide di colore.
            3 => {
                self.fill(c.low);
                for (i, (cx, cy, r, color)) in [(0.1, 0.08, 0.85, c.glow), (0.98, 0.32, 0.72, c.glow2), (0.15, 0.95, 0.8, c.glow2), (0.92, 0.94, 0.62, c.glow)].into_iter().enumerate() {
                    let _ = write!(self.svg, r##"<radialGradient id="a{i}"><stop offset="0" stop-color="{0}"/><stop offset="1" stop-color="{0}" stop-opacity="0"/></radialGradient><circle cx="{1}" cy="{2}" r="{3}" fill="url(#a{i})"/>"##, hex(color), cx * w, cy * h, r * w);
                }
            }
            4 => {
                self.fill(c.top);
                let step = 150.0;
                let mut at = -h;
                while at < w {
                    let _ = write!(self.svg, r#"<path d="M{at} {h} L{} 0 L{} 0 L{} {h} Z" fill="{}" fill-opacity="0.6"/>"#, at + h, at + h + step / 2.0, at + step / 2.0, hex(c.glow));
                    at += step;
                }
            }
            5 => {
                self.fill(c.top);
                self.shape(Shape::Cookie9, (w * 0.92, h * 0.08), w * 0.38, 0.3, c.glow, 1.0);
                self.shape(Shape::Clover4, (w * 0.02, h * 0.36), w * 0.24, 0.2, c.glow2, 1.0);
                self.shape(Shape::SoftBurst, (w * 0.98, h * 0.66), w * 0.22, 0.0, c.glow2, 1.0);
                self.shape(Shape::Flower, (w * 0.1, h * 0.95), w * 0.36, 0.4, c.glow, 1.0);
            }
            6 => {
                self.fill(c.glow);
                for i in 0..5 {
                    let part = (i + 1) as f32 / 5.0;
                    let y = h * (0.16 + 0.17 * i as f32);
                    let mut path = format!("M0 {h} L0 {y} ");
                    for k in 0..=54 {
                        let x = w * k as f32 / 54.0;
                        let _ = write!(path, "L{x:.1} {:.1} ", y + 46.0 * (x / w * TAU * 0.9 + i as f32 * 1.7).sin());
                    }
                    let _ = write!(self.svg, r#"<path d="{path}L{w} {h} Z" fill="{}"/>"#, hex(mix(c.glow, c.low, part)));
                }
            }
            7 => {
                self.fill(c.top);
                let mut path = String::new();
                let step = 54.0;
                for i in 0..((w / step) as usize + 1) * ((h / step) as usize + 1) {
                    let per = (w / step) as usize + 1;
                    let (x, y) = ((i % per) as f32 * step + step / 2.0, (i / per) as f32 * step + step / 2.0);
                    let r = 4.0 + 9.0 * (1.0 - y / h);
                    let _ = write!(path, "M{:.1} {y:.1}a{r:.1} {r:.1} 0 1 0 {:.1} 0a{r:.1} {r:.1} 0 1 0 -{:.1} 0", x - r, r * 2.0, r * 2.0);
                }
                let _ = write!(self.svg, r#"<path d="{path}" fill="{}"/>"#, hex(c.glow));
            }
            _ => self.fill(c.top),
        }
    }

    /// Mette da parte lo spazio della firma, del codice e della barra, e dà il loro disegno, da mettere
    /// sopra a tutto.
    pub fn reserve(&mut self) -> String {
        let (s, a) = (self.s, self.a);
        let over = std::mem::take(&mut self.svg);
        let mark = s.mark.clamp(0.6, 1.8);
        let (icon, logo) = (70.0 * mark, 30.0 * mark);
        let code = if self.p.address.is_empty() { 0.0 } else { 156.0 };
        let signed = match (s.icon, s.logo) {
            (true, _) => icon,
            (_, true) => logo,
            _ => 0.0,
        };
        // Negli stili di sempre la firma sta in fondo al foglio.
        let signed = if crate::pages::signs_itself(s) { 0.0 } else { signed };
        let band = f32::max(signed, code);
        if band > 0.0 {
            let high = s.place >= 3;
            let y = if high { a.y } else { a.y + a.h - band };
            if signed > 0.0 {
                self.sign(Area { y, h: band, ..a }, s.mark, s.place % 3, self.c.ink);
            }
            if code > 0.0 {
                // Dall'altra parte rispetto alla firma.
                let x = if s.place % 3 == 2 { a.x } else { a.x + a.w - code };
                let b = Area { x, y: y + (band - code) / 2.0, w: code, h: code };
                let svg = code_svg(&self.p.address, (b.x, b.y), code);
                self.piece(Piece::Code, b, |sh| sh.put(&svg));
            }
            self.a.h -= band + 38.0;
            if high {
                self.a.y += band + 38.0;
            }
        }
        if self.p.length > 0.0 {
            let row = Area { y: self.a.y + self.a.h - 70.0, h: 70.0, ..self.a };
            self.piece(Piece::Bar, row, |sh| sh.bar(row, sh.c.primary, sh.c.quiet));
            self.a.h -= 104.0;
        }
        std::mem::replace(&mut self.svg, over)
    }

    /// L'icona e la scritta dell'app, nel riquadro.
    pub fn sign(&mut self, a: Area, mark: f32, place: usize, ink: Color) {
        let mark = mark.clamp(0.4, 1.8);
        let (icon, logo) = (if self.s.icon { 70.0 * mark } else { 0.0 }, if self.s.logo { 30.0 * mark } else { 0.0 });
        let gap = if icon > 0.0 && logo > 0.0 { 20.0 * mark } else { 0.0 };
        let wide = icon + gap + logo * sign::LOGO_WIDE;
        if wide <= 0.0 {
            return;
        }
        let from = [a.x, a.x + (a.w - wide) / 2.0, a.x + a.w - wide][place];
        let tall = f32::max(icon, logo);
        self.piece(Piece::Sign, Area { x: from, y: a.y + (a.h - tall) / 2.0, w: wide, h: tall }, |sh| sh.signature((from, a.y + a.h / 2.0), (icon, logo, gap), if sh.loose { sh.c.ink } else { ink }));
    }

    fn signature(&mut self, (mut x, middle): (f32, f32), (icon, logo, gap): (f32, f32, f32), ink: Color) {
        if icon > 0.0 {
            let name = if self.s.icon_name.is_empty() { &self.p.icon } else { &self.s.icon_name };
            self.pictures.insert("icona".into(), sign::icon(name));
            let _ = write!(self.svg, r#"<image x="{x:.1}" y="{:.1}" width="{icon:.1}" height="{icon:.1}" xlink:href="icona"/>"#, middle - icon / 2.0);
            x += icon + gap;
        }
        if logo > 0.0 {
            self.logo((x, middle - logo / 2.0), logo, ink);
        }
    }

    /// La scritta KALULU, alta `h`.
    pub fn logo(&mut self, (x, y): (f32, f32), h: f32, ink: Color) {
        let name = format!("logo{}", hex(ink));
        self.pictures.entry(name.clone()).or_insert_with(|| png(&sign::logo(ink).into()));
        let _ = write!(self.svg, r#"<image x="{x:.1}" y="{y:.1}" width="{:.1}" height="{h:.1}" xlink:href="{name}"/>"#, h * sign::LOGO_WIDE);
    }

    /// La barra ondulata del brano coi suoi minuti.
    pub fn bar(&mut self, a: Area, ink: Color, quiet: Color) {
        let part = (self.p.at / self.p.length.max(1.0)).clamp(0.02, 0.98);
        let y = a.y + 14.0;
        let svg = bar_svg(a, y, part, (ink, quiet), 9.0);
        self.put(&svg);
        self.text(&clock(self.p.at), (a.x, a.y + 66.0), 28.0, 600, quiet, 1.0, 0);
        self.text(&clock(self.p.length), (a.x + a.w, a.y + 66.0), 28.0, 600, quiet, 1.0, 2);
    }

    /// Disegna tutto, largo `width` pixel.
    pub fn print(self, width: u32) -> Option<image::RgbaImage> {
        let whole = Area { x: 0.0, y: 0.0, w: self.w, h: self.h };
        let scale = width as f32 / self.w;
        let pixels = self.map(whole, scale)?;
        // Lo sfondo copre tutto: i colori non hanno trasparenza da togliere.
        image::RgbaImage::from_raw(pixels.width(), pixels.height(), pixels.take())
    }

    /// Un pezzo del foglio come immagine da mettere nello spazio, `scale` pixel per punto.
    pub fn picture(self, part: Area, scale: f32) -> Arc<Picture> {
        Arc::new(match self.map(part, scale) {
            Some(map) => Picture::new(map.width(), map.height(), map.data().chunks_exact(4).map(|p| [p[0], p[1], p[2], p[3]]).collect()),
            None => Picture::new(1, 1, vec![[0; 4]]),
        })
    }

    fn map(self, a: Area, scale: f32) -> Option<Pixmap> {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="{} {} {w} {h}" width="{w}" height="{h}">{}</svg>"#,
            a.x, a.y, self.svg, w = a.w, h = a.h
        );
        let pictures = self.pictures;
        let options = Options {
            fontdb: self.l.fonts(),
            font_family: "Noto Sans".into(),
            font_resolver: kalulu_wrapped::han_first(),
            image_href_resolver: ImageHrefResolver {
                resolve_data: ImageHrefResolver::default_data_resolver(),
                // Mai file o indirizzi: solo le immagini fatte qui.
                resolve_string: Box::new(move |name, _| pictures.get(name).cloned().map(ImageKind::PNG)),
            },
            ..Default::default()
        };
        let tree = Tree::from_str(&svg, &options).map_err(|e| eprintln!("image: {e}")).ok()?;
        let mut pixels = Pixmap::new(((a.w * scale).round() as u32).max(1), ((a.h * scale).round() as u32).max(1))?;
        resvg::render(&tree, Transform::from_scale(scale, scale), &mut pixels.as_mut());
        Some(pixels)
    }
}
