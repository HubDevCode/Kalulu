//! Gli stili delle immagini. Ognuno riempie lo spazio che il foglio gli lascia; con le parole le mette al
//! centro della scena, senza mostra il brano.

use kalulu_lang::{mark, tr};
use crate::place::{Piece, Placed};
use crate::sheet::{Area, Family::{self, *}, PageStyle, Rows, Sheet, bar_svg, clock, fit, png};
use crate::{Poster, Style, fresh, mix, originals, readable, still};
use image::RgbImage;
use kalulu_wrapped::lettering::hex;
use kalulu_wrapped::motion::chance;
use kalulu_wrapped::shapes::{Outline, Shape};
use kalulu_wrapped::space::Color;
use resvg::tiny_skia::Transform;
use std::fmt::Write;

const fn page(name: &'static str, family: Family, draw: fn(&mut Sheet), back: bool, align: bool, cover: bool) -> PageStyle {
    PageStyle { name, draw, family, back, align, cover, sized: back }
}

/// I nuovi si aggiungono in fondo: il posto di quello scelto è salvato.
pub const PAGES: [PageStyle; 36] = [
    page(mark("Card"), Both, card, true, true, true),
    page(mark("Page"), Both, bare, true, true, true),
    page(mark("Cover"), Both, big, true, true, true),
    page(mark("Vinyl"), Both, vinyl, true, true, true),
    page(mark("Note"), Both, note, true, true, true),
    page(mark("Expressive"), Both, expressive, false, false, true),
    page(mark("Poster"), Both, manifesto, false, false, true),
    page("Polaroid", Both, polaroid, true, false, false),
    page(mark("Ticket"), Both, ticket, true, false, true),
    page(mark("Cassette"), Both, cassette, true, true, false),
    PageStyle { sized: true, ..page(mark("3D cover"), Both, nothing, false, true, false) },
    PageStyle { sized: true, ..page(mark("3D vinyl"), Both, nothing, false, true, false) },
    page(mark("Grid"), Both, grid, false, false, false),
    page(mark("Minimal"), Both, minimal, false, true, true),
    PageStyle { sized: true, ..page(mark("3D story"), Both, nothing, false, false, false) },
    page(mark("Magazine"), Both, magazine, false, true, true),
    page(mark("Player"), Both, player, true, false, false),
    page("Neon", Both, neon, false, false, true),
    // Quelli della prima cartolina.
    page(mark("Classic card"), Both, originals::card, true, true, true),
    page(mark("Classic page"), Both, originals::page, true, true, true),
    page(mark("Classic cover"), Both, originals::cover, true, true, false),
    page(mark("Classic vinyl"), Both, originals::vinyl, true, true, false),
    page(mark("Classic note"), Both, originals::note, true, true, true),
    page(mark("Quote"), Words, fresh::quote, true, true, false),
    page(mark("Highlighter"), Words, fresh::marker, false, true, false),
    page(mark("Captions"), Words, fresh::captions, true, true, false),
    page(mark("Typewriter"), Words, fresh::typed, true, false, false),
    page(mark("Echo"), Words, fresh::echo, false, false, false),
    page(mark("Chat"), Both, fresh::chat, true, false, true),
    page(mark("Split"), Both, fresh::split, false, true, true),
    page(mark("Full cover"), Both, fresh::full, false, true, false),
    page(mark("Capsule"), Both, fresh::capsule, true, true, true),
    page(mark("Arch"), Both, fresh::arch, false, false, true),
    page(mark("Stack"), Cover, fresh::stack, true, false, false),
    page("CD", Cover, fresh::cd, true, false, false),
    page(mark("Film strip"), Cover, fresh::strip, false, false, false),
];

pub(crate) const COVER: usize = 20;
pub(crate) const QUOTE: usize = 23;
const MARKER: usize = 24;
const TYPED: usize = 26;
const NEON: usize = 17;

/// Questi li disegna il motore in tre dimensioni.
fn solid(layout: usize) -> Option<still::Object> {
    match layout {
        10 => Some(still::Object::Cover),
        11 => Some(still::Object::Disc),
        14 => Some(still::Object::Tale),
        _ => None,
    }
}

fn nothing(_: &mut Sheet) {}

/// Uno di quelli della prima cartolina, col fondo com'era.
pub(crate) fn is_original(style: &Style) -> bool {
    (18..23).contains(&style.layout)
}

/// La firma la mette lo stile, in fondo al suo foglio.
pub(crate) fn signs_itself(style: &Style) -> bool {
    is_original(style) && style.place == 0
}

pub(crate) fn draw(p: &Poster, style: &Style, width: u32) -> Option<(image::RgbaImage, Vec<Placed>)> {
    let at = style.layout.min(PAGES.len() - 1);
    let page = PAGES[at];
    let mut p = p.clone();
    match page.family {
        // Senza parole la frase è il titolo.
        Words if p.lines.is_empty() => p.lines.extend(Some(std::mem::take(&mut p.title)).filter(|t| !t.is_empty())),
        Cover => p.lines.clear(),
        _ => {}
    }
    let mut style = Style { layout: at, ..style.clone() };
    if !page.cover {
        style.cover = true;
    }
    // Il neon si accende solo al buio.
    if at == NEON {
        (style.mood, style.ink) = (0, String::new());
    }
    // Il quaderno è chiaro: da lì vengono anche i colori della firma.
    if at == MARKER && style.mood != 0 && style.back_color.is_empty() {
        style.back_color = "fdfaf1".into();
    }
    if at == TYPED && style.font.is_empty() {
        style.font = crate::families().iter().find(|f| f.0 == "Typewriter").map(|f| f.1.to_owned()).unwrap_or_default();
    }
    let letters = p.letters(&style);
    if let Some(object) = solid(at) {
        return still::draw(&p, &style, &letters, object, width);
    }
    let mut sh = Sheet::new(&p, &style, &letters);
    if page.back {
        sh.back();
    }
    let over = sh.reserve();
    let ((x, y), zoom) = (sh.a.middle(), if page.back { style.size.clamp(0.6, 1.2) } else { 1.0 });
    sh.within(Transform::from_row(zoom, 0.0, 0.0, zoom, x - x * zoom, y - y * zoom), page.draw);
    sh.put(&over);
    let boxes = std::mem::take(&mut sh.boxes);
    Some((sh.print(width)?, boxes))
}

/// Il foglio della scheda e della nota, alto quanto serve: la copertina piccola coi nomi, e sotto le parole.
fn leaf(sh: &mut Sheet, paper: Option<Color>, round: f32) {
    let a = sh.a;
    let ink = match paper {
        Some(paper) if crate::parse(&sh.s.ink).is_none() => readable(paper),
        _ => sh.c.ink,
    };
    let quiet = match paper {
        Some(paper) if crate::parse(&sh.s.second).is_none() => mix(ink, paper, 0.3),
        _ => sh.c.quiet,
    };
    let pad = if paper.is_some() { 60.0 } else { 6.0 };
    let words = !sh.p.lines.is_empty();
    let named = !(sh.p.title.is_empty() && sh.p.artist.is_empty());
    let inner = a.w - pad * 2.0;
    if !words {
        // Senza parole la scheda è il brano: copertina larga e nomi grandi.
        let names = sh.names_tall(inner, 72.0 * sh.s.text, 3);
        let side = if sh.s.cover { inner.min(a.h - pad * 2.0 - names - 40.0) } else { 0.0 };
        let tall = pad * 2.0 + side + if side > 0.0 && named { 40.0 } else { 0.0 } + names;
        let box_ = Area { x: a.x, y: a.y + (a.h - tall) / 2.0, w: a.w, h: tall };
        let x = [a.x + pad, a.x + (a.w - side) / 2.0, a.x + a.w - pad - side][usize::from(sh.s.align.min(2))];
        let under = Area { x: a.x + pad, y: box_.y + pad + side + if side > 0.0 { 40.0 } else { 0.0 }, w: inner, h: names };
        sheet_of(sh, box_, paper, round, |sh| {
            if side > 0.0 {
                sh.face(Area { x, y: box_.y + pad, w: side, h: side }, if round < 20.0 { 6.0 } else { 36.0 });
            }
            sh.names(under, 72.0 * sh.s.text, 3, (ink, quiet), sh.s.align);
        });
        return;
    }
    let face = if sh.s.cover { 132.0 } else { 0.0 };
    let head = if named || sh.s.cover { 132.0 + 46.0 } else { 0.0 };
    let rows = fit(sh.l, &sh.p.lines, (inner, a.h - pad * 2.0 - head), 84.0 * sh.s.text, 26.0);
    let tall = pad * 2.0 + head + rows.tall();
    let box_ = Area { x: a.x, y: a.y + (a.h - tall) / 2.0, w: a.w, h: tall };
    let mut inside = box_.shrink(pad);
    sheet_of(sh, box_, paper, round, |sh| {
        if head > 0.0 {
            let top = inside.take(head);
            if sh.s.cover {
                sh.face(Area { w: face, h: face, ..top }, if round < 20.0 { 4.0 } else { 26.0 });
            }
            let left = if sh.s.cover { face + 32.0 } else { 0.0 };
            let names = Area { x: top.x + left, y: top.y, w: top.w - left, h: 132.0 };
            let high = sh.names_tall(names.w, 46.0, 1);
            sh.names(Area { y: names.y + (132.0 - high) / 2.0, ..names }, 46.0, 1, (ink, quiet), 0);
        }
        sh.rows(&rows, inside, 800, ink, sh.s.align);
    });
}

/// Un foglio con sopra le sue cose: spostandolo vengono con lui. Senza foglio si sposta ognuna da sé.
pub(crate) fn sheet_of(sh: &mut Sheet, a: Area, paper: Option<Color>, round: f32, draw: impl FnOnce(&mut Sheet)) {
    let Some(paper) = paper else { return draw(sh) };
    sh.piece(Piece::Card, a, |sh| {
        sh.shadow(a, round);
        sh.rect(a, round, paper, 1.0);
        draw(sh);
    });
}

fn card(sh: &mut Sheet) {
    let paper = match sh.s.mood {
        1 => sh.c.container,
        2 => [255, 255, 255],
        _ => mix(sh.c.top, [0; 3], 0.3),
    };
    leaf(sh, Some(paper), 60.0);
}

fn bare(sh: &mut Sheet) {
    leaf(sh, None, 40.0);
}

fn note(sh: &mut Sheet) {
    let (x, y) = sh.a.middle();
    sh.within(Transform::from_rotate_at(-2.0, x, y), |sh| leaf(sh, Some([255, 250, 240]), 8.0));
}

/// Un oggetto quadrato in alto e sotto i nomi e le parole: dà il posto dell'oggetto.
fn object_and_words(sh: &mut Sheet, wide: f32) -> Area {
    let a = sh.a;
    let size = if sh.p.lines.is_empty() { 72.0 } else { 56.0 };
    let names = sh.names_tall(a.w, size, 2);
    let words = !sh.p.lines.is_empty();
    let room = a.h - names - 48.0;
    let side = if !sh.s.cover { 0.0 } else if words { (room * 0.46).min(a.w * 0.62) } else { room.min(a.w * wide) };
    let rows = if words { fit(sh.l, &sh.p.lines, (a.w, room - side - 46.0), if side > 0.0 { 76.0 } else { 96.0 } * sh.s.text, 26.0) } else { Rows::none() };
    let tall = side + 48.0 + names + if words { 46.0 + rows.tall() } else { 0.0 };
    let top = a.y + (a.h - tall) / 2.0;
    let x = if words { [a.x, a.x + (a.w - side) / 2.0, a.x + a.w - side][usize::from(sh.s.align.min(2))] } else { a.x + (a.w - side) / 2.0 };
    let align = if words { sh.s.align } else { 1 };
    let inks = (sh.c.ink, sh.c.quiet);
    let used = sh.names(Area { y: top + side + 48.0, ..a }, size, 2, inks, align);
    if words {
        sh.rows(&rows, Area { y: top + side + 48.0 + used + 46.0, ..a }, 800, inks.0, align);
    }
    Area { x, y: top, w: side, h: side }
}

fn big(sh: &mut Sheet) {
    let at = object_and_words(sh, 0.94);
    if sh.s.cover {
        sh.piece(Piece::Cover, at, |sh| {
            sh.shadow(at, 52.0);
            sh.image("copertina", at, 52.0);
        });
    }
}

/// Il disco nero coi solchi e il riflesso della luce.
pub(crate) fn disc(sh: &mut Sheet, (x, y): (f32, f32), r: f32, label: f32) {
    sh.circle((x, y + r * 0.04), r * 1.015, [0; 3], 0.3);
    grooves(sh, (x, y), r, label);
    gleam(sh, (x, y), r);
    sh.image("copertina", Area { x: x - r * label, y: y - r * label, w: r * label * 2.0, h: r * label * 2.0 }, r * label);
    sh.ring((x, y), r * label, 3.0, [0; 3], 0.4);
    sh.circle((x, y), r * 0.032, [15, 14, 17], 1.0);
}

/// Il disco senza luci: gira.
pub(crate) fn grooves(sh: &mut Sheet, (x, y): (f32, f32), r: f32, label: f32) {
    sh.circle((x, y), r, [15, 14, 17], 1.0);
    for i in 0..16 {
        sh.ring((x, y), r * (label + 0.05 + (0.93 - label) * i as f32 / 16.0), 1.6, [255; 3], if i % 4 == 0 { 0.12 } else { 0.055 });
    }
}

/// Due spicchi di luce, uno di fronte all'altro, sempre più stretti: restano fermi mentre il disco gira.
pub(crate) fn gleam(sh: &mut Sheet, (x, y): (f32, f32), r: f32) {
    for (wide, alpha) in [(0.42f32, 0.05), (0.26, 0.05), (0.12, 0.06)] {
        for turn in [-2.25f32, 0.89] {
            let (a, b) = (turn - wide, turn + wide);
            let _ = write!(sh.svg, r##"<path d="M{x} {y} L{} {} A{r} {r} 0 0 1 {} {} Z" fill="#fff" fill-opacity="{alpha}"/>"##, x + r * a.cos(), y + r * a.sin(), x + r * b.cos(), y + r * b.sin());
        }
    }
}

fn vinyl(sh: &mut Sheet) {
    let at = object_and_words(sh, 0.94);
    if sh.s.cover {
        sh.piece(Piece::Cover, at, |sh| disc(sh, at.middle(), at.w / 2.0, 0.46));
    }
}

/// Material 3 Expressive: forme grandi, colori pieni, etichette tonde.
fn expressive(sh: &mut Sheet) {
    let (a, c) = (sh.a, sh.c);
    let words = !sh.p.lines.is_empty();
    sh.fill(c.top);
    let story = sh.h > sh.w * 1.3;
    let named = !(sh.p.title.is_empty() && sh.p.artist.is_empty());
    let names = if named { sh.names_tall(a.w - 112.0, 74.0, if story { 3 } else { 1 }) + 76.0 } else { 0.0 };
    let room = a.h - names - 30.0;
    let r = if words { (room * 0.2).min(a.w * 0.26) } else { (room / 2.0).min(a.w * 0.5) };
    let r = if words && !sh.s.cover { r * 0.72 } else { r };
    let (x, y) = if words { (a.x + r, a.y + r) } else { (a.x + a.w / 2.0, a.y + room / 2.0) };
    // Le forme attorno: una grande dietro, le altre ai bordi.
    if words {
        sh.shape(Shape::Flower, (sh.w * 0.9, a.y + r * 0.6), r * 1.35, 0.3, c.glow, 1.0);
        sh.shape(Shape::Pill, (a.x + a.w - r * 0.9, a.y + r), r * 0.62, 0.0, c.tertiary, 1.0);
    } else {
        sh.shape(Shape::Clover4, (sh.w * 0.08, a.y + room * 0.1), r * 0.62, 0.35, c.glow2, 1.0);
        sh.shape(Shape::SoftBurst, (sh.w * 0.97, a.y + room * 0.95), r * 0.6, 0.0, c.glow2, 1.0);
        sh.shape(Shape::Cookie12, (x, y), r * 1.02, 0.1, c.glow, 1.0);
    }
    let covered = sh.s.cover;
    sh.piece(Piece::Cover, Area { x: x - r * 0.95, y: y - r * 0.95, w: r * 1.9, h: r * 1.9 }, |sh| {
        sh.shape(Shape::Cookie9, (x, y), r * 0.95, 0.35, c.primary, 1.0);
        if covered {
            sh.cut("copertina", Shape::Cookie9, (x, y), r * 0.86, 0.35);
        }
    // Le etichette appoggiate alla copertina.
    // Senza copertina la nota prende il suo posto.
    let badge = if covered { (r * 0.24).max(46.0) } else { r * 0.62 };
    let at = if covered { (x + r * 0.72, y + r * 0.66) } else { (x, y) };
    sh.shape(Shape::Cookie4, at, badge, 0.2, c.tertiary, 1.0);
    let _ = write!(
        sh.svg,
        r##"<g transform="translate({} {}) scale({})"><path d="M-3.6 7V-6L5.4 -8V5" fill="none" stroke="{ink}" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/><circle cx="-6" cy="7" r="2.9" fill="{ink}"/><circle cx="3" cy="5" r="2.9" fill="{ink}"/></g>"##,
        at.0,
        at.1,
        badge / 17.0,
        ink = hex(c.on_tertiary)
    );
    });
    if named {
        let low = Area { y: a.y + a.h - names, h: names, ..a };
        sh.plate(low, 56.0_f32.min(names / 2.0), c.primary, 1.0);
        sh.names(Area { x: low.x + 56.0, y: low.y + 34.0, w: low.w - 112.0, h: names }, 74.0, if story { 3 } else { 1 }, (c.on_primary, mix(c.on_primary, c.primary, 0.2)), 0);
    }
    if words {
        let top = a.y + r * 2.0 + 46.0;
        sh.verses(Area { y: top, h: a.y + a.h - names - 34.0 - top, ..a }, 92.0, c.ink, 0);
    }
}

/// Solo lettere: ogni riga è larga quanto il foglio.
fn manifesto(sh: &mut Sheet) {
    const TIGHT: f32 = 0.8;
    let c = sh.c;
    sh.fill(c.top);
    let mut a = sh.a;
    let words = !sh.p.lines.is_empty();
    let text = if words || sh.p.title.is_empty() { sh.p.lines.join(" ") } else { sh.p.title.clone() }.to_uppercase();
    if sh.s.cover {
        let high = (a.h * if words { 0.2 } else { 0.34 }).min(a.w * 0.6);
        let strip = Area { y: a.y + a.h - high, h: high, ..a };
        sh.face(strip, 0.0);
        a.h -= high + 34.0;
    }
    let below = if words { format!("{}  {}", sh.p.title, sh.p.artist) } else { sh.p.artist.clone() };
    if !below.trim().is_empty() {
        let size = 40.0;
        let row = Area { y: a.y + a.h - size * 1.3, h: size, ..a };
        let below = sh.l.cut(below.trim(), size, a.w);
        let b = Area { w: sh.l.width(&below) * size, ..row };
        sh.piece(Piece::Names, b, |sh| sh.text(&below, (row.x, row.y + size * 0.95), size, 700, c.quiet, 1.0, 0));
        a.h -= size * 1.3 + 20.0;
    }
    let all: Vec<&str> = text.split_whitespace().collect();
    // Quante lettere per riga riempiono meglio lo spazio.
    let sizes = |per: usize| {
        let mut rows: Vec<String> = Vec::new();
        for word in &all {
            match rows.last_mut() {
                Some(row) if row.chars().count() + word.chars().count() < per => {
                    row.push(' ');
                    row.push_str(word);
                }
                _ => rows.push((*word).into()),
            }
        }
        let rows: Vec<(String, f32)> = rows.into_iter().map(|r| { let size = (a.w / sh.l.width(&r).max(0.4)).min(a.h * 0.6); (r, size) }).collect();
        let tall: f32 = rows.iter().map(|r| r.1 * TIGHT).sum();
        (rows, tall)
    };
    let best = (2..42).map(sizes).min_by(|x, y| {
        let waste = |tall: f32| if tall > a.h { (tall - a.h) * 3.0 } else { a.h - tall };
        waste(x.1).total_cmp(&waste(y.1))
    });
    let Some((rows, tall)) = best else { return };
    let zoom = (a.h / tall.max(1.0)).min(1.0) * sh.s.text.min(1.0);
    let mut y = a.y + (a.h - tall * zoom) / 2.0;
    let b = Area { y, h: tall * zoom, w: a.w * zoom, ..a };
    let grow = if sh.s.spots[Piece::Words as usize].moved { sh.s.text.max(1.0) } else { 1.0 };
    sh.growing(Piece::Words, b, grow, |sh| {
        for (i, (row, size)) in rows.iter().enumerate() {
            let size = size * zoom;
            y += size * TIGHT;
            let ink = if i % 3 == 1 { c.primary } else { c.ink };
            sh.text(row, (a.x - size * 0.02, y - size * 0.04), size, 900, ink, 1.0, 0);
        }
    });
}

/// Una foto istantanea, un po' storta, attaccata col nastro.
fn polaroid(sh: &mut Sheet) {
    let a = sh.a;
    let words = !sh.p.lines.is_empty();
    let pad = 44.0;
    let wide = (a.w * 0.9).min((a.h - 60.0) * 0.74);
    let photo = wide - pad * 2.0;
    let photo_h = if words { photo * 0.72 } else { photo };
    let (ink, quiet) = ([38, 34, 40], [112, 104, 112]);
    let inner = Area { x: 0.0, y: 0.0, w: photo, h: 0.0 };
    let size = if words { 44.0 } else { 58.0 };
    let names = sh.names_tall(inner.w, size, if words { 1 } else { 2 });
    let most = a.h - 60.0 - pad - photo_h - names - 70.0;
    let rows = fit(sh.l, &sh.p.lines, (photo, most.max(60.0)), 58.0 * sh.s.text, 24.0);
    let tall = pad + photo_h + 34.0 + if words { rows.tall() + 24.0 } else { 0.0 } + names + 40.0;
    let paper = Area { x: a.x + (a.w - wide) / 2.0, y: a.y + (a.h - tall) / 2.0, w: wide, h: tall };
    let (x, y) = paper.middle();
    sh.within(Transform::from_rotate_at(-4.0, x, y), |sh| sheet_of(sh, paper, Some([252, 250, 245]), 6.0, |sh| {
    let at = Area { x: paper.x + pad, y: paper.y + pad, w: photo, h: photo_h };
    sh.face(at, 3.0);
    let _ = write!(sh.svg, r##"<linearGradient id="lucido" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#fff" stop-opacity="0.28"/><stop offset="0.45" stop-color="#fff" stop-opacity="0"/></linearGradient><rect x="{}" y="{}" width="{}" height="{}" fill="url(#lucido)"/>"##, at.x, at.y, at.w, at.h);
    let mut y2 = at.y + photo_h + 34.0;
    if words {
        y2 += sh.rows(&rows, Area { x: at.x, y: y2, w: photo, h: 0.0 }, 700, ink, 1) + 24.0;
    }
    sh.names(Area { x: at.x, y: y2, w: photo, h: names }, size, if words { 1 } else { 2 }, (ink, quiet), 1);
    // Il nastro.
    let tape = Area { x: x - 120.0, y: paper.y - 34.0, w: 240.0, h: 72.0 };
    sh.within(Transform::from_rotate_at(3.0, x, paper.y), |sh| sh.rect(tape, 3.0, mix(sh.c.primary, [255; 3], 0.45), 0.82));
    }));
}

/// Un biglietto di concerto: la matrice in alto, il tagliando in basso, i buchi ai lati.
fn ticket(sh: &mut Sheet) {
    let a = sh.a;
    let words = !sh.p.lines.is_empty();
    let wide = a.w * 0.92;
    let pad = 56.0;
    let inner = wide - pad * 2.0;
    let (paper, ink) = (sh.c.primary, sh.c.on_primary);
    let quiet = mix(ink, paper, 0.28);
    let names = sh.names_tall(inner, 64.0, 2);
    let stub = 210.0;
    let room = a.h - pad * 2.0 - names - stub - 60.0;
    let rows = if words { fit(sh.l, &sh.p.lines, (inner, room), 70.0 * sh.s.text, 26.0) } else { Rows::none() };
    let main = if words { rows.tall() } else if sh.s.cover { room.min(inner) } else { 0.0 };
    let top_h = pad + main + 36.0 + names + 30.0;
    let tall = top_h + stub;
    let t = Area { x: a.x + (a.w - wide) / 2.0, y: a.y + (a.h - tall) / 2.0, w: wide, h: tall };
    let (r, bite, cut) = (44.0, 30.0, t.y + top_h);
    let path = {
        let (x0, x1, y0, y1) = (t.x, t.x + t.w, t.y, t.y + t.h);
        format!(
            "M{} {y0}H{}A{r} {r} 0 0 1 {x1} {}V{}A{bite} {bite} 0 0 0 {x1} {}V{}A{r} {r} 0 0 1 {} {y1}H{}A{r} {r} 0 0 1 {x0} {}V{}A{bite} {bite} 0 0 0 {x0} {}V{}A{r} {r} 0 0 1 {} {y0}Z",
            x0 + r, x1 - r, y0 + r, cut - bite, cut + bite, y1 - r, x1 - r, x0 + r, y1 - r, cut + bite, cut - bite, y0 + r, x0 + r
        )
    };
    sh.piece(Piece::Card, t, |sh| {
    let _ = write!(sh.svg, r##"<path d="{path}" fill="#000" fill-opacity="0.24" transform="translate(0 18)"/><path d="{path}" fill="{}"/>"##, hex(paper));
    let left = t.x + pad;
    if words {
        sh.rows(&rows, Area { x: left, y: t.y + pad, w: inner, h: main }, 800, ink, 0);
    } else if main > 0.0 {
        sh.face(Area { x: left, y: t.y + pad, w: inner, h: main }, 24.0);
    }
    sh.names(Area { x: left, y: t.y + pad + main + 36.0, w: inner, h: names }, 64.0, 2, (ink, quiet), 0);
    let _ = write!(sh.svg, r#"<path d="M{} {cut}H{}" stroke="{}" stroke-width="5" stroke-dasharray="4 16" stroke-linecap="round"/>"#, t.x + bite + 18.0, t.x + t.w - bite - 18.0, hex(quiet));
    // Le righe del codice a barre nascono dal titolo: ogni brano ha le sue.
    let seed = sh.p.title.bytes().chain(sh.p.artist.bytes()).fold(7u32, |n, b| n.wrapping_mul(31).wrapping_add(b.into()));
    let bars = Area { x: left, y: cut + 46.0, w: inner * 0.56, h: stub - 46.0 - 52.0 };
    let (mut x, mut i) = (bars.x, 0);
    while x < bars.x + bars.w {
        let (on, off) = (4.0 + (chance(seed ^ i) * 3.0).floor() * 4.0, 4.0 + (chance(seed ^ (i + 999)) * 2.0).floor() * 4.0);
        sh.rect(Area { x, y: bars.y, w: on.min(bars.x + bars.w - x), h: bars.h }, 1.0, ink, 1.0);
        x += on + off;
        i += 1;
    }
    let right = t.x + t.w - pad;
    sh.text("INGRESSO", (right, cut + 74.0), 28.0, 600, quiet, 1.0, 2);
    let what = if sh.p.length > 0.0 { clock(sh.p.length) } else { format!("N. {:04}", seed % 10_000) };
    sh.text(&what, (right, cut + 134.0), 58.0, 900, ink, 1.0, 2);
    });
}

/// Una cassetta con l'etichetta scritta e i due rocchetti.
fn cassette(sh: &mut Sheet) {
    let at = object_and_words(sh, 1.0);
    let wide = at.w.min(sh.a.w);
    let tall = wide * 0.64;
    let t = Area { x: at.x, y: at.y + (at.h - tall) / 2.0, w: wide, h: tall };
    let c = sh.c;
    let svg = cassette_svg(sh, t.w, (c.primary, c.on_primary, c.tertiary));
    sh.piece(Piece::Cover, t, |sh| {
    sh.shadow(t, wide * 0.04);
    let _ = write!(sh.svg, r#"<g transform="translate({} {})">{svg}</g>"#, t.x, t.y);
    for side in [-1.0, 1.0] {
        let hub = (t.x + t.w * (0.5 + side * 0.186), t.y + t.h * 0.53);
        let _ = write!(sh.svg, r#"<g transform="translate({} {}) rotate({})">{}</g>"#, hub.0, hub.1, 20.0 * side, reel_svg(t.w * 0.056));
    }
    });
}

/// Il guscio della cassetta, largo `w` e alto 0,64 volte tanto. I rocchetti si mettono sopra.
pub(crate) fn cassette_svg(sh: &Sheet, w: f32, (label, ink, line): (Color, Color, Color)) -> String {
    let u = w / 100.0;
    let shell = mix(sh.c.deep, [24, 22, 28], 0.72);
    let mut s = String::new();
    let _ = write!(s, r##"<rect width="{w}" height="{}" rx="{}" fill="{}"/><rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="none" stroke="#fff" stroke-opacity="0.12" stroke-width="{}"/>"##, 64.0 * u, 4.0 * u, hex(shell), 1.2 * u, 1.2 * u, 97.6 * u, 61.6 * u, 3.2 * u, 0.4 * u);
    let _ = write!(s, r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{}"/>"#, 6.0 * u, 5.0 * u, 88.0 * u, 42.0 * u, 2.6 * u, hex(label));
    // Tre strisce, come sulle cassette di una volta.
    for (i, color) in [line, mix(line, label, 0.45), mix(line, label, 0.75)].iter().enumerate() {
        let _ = write!(s, r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{}"/>"#, 6.0 * u, (36.0 + i as f32 * 2.9) * u, 88.0 * u, 1.9 * u, hex(*color));
    }
    let name = if sh.p.title.is_empty() { &sh.p.artist } else { &sh.p.title };
    let name = sh.l.cut(name, 6.4 * u, 66.0 * u);
    let _ = write!(s, r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{}"/>"#, 10.0 * u, 9.0 * u, 9.0 * u, 9.0 * u, 2.0 * u, hex(ink));
    sh.l.text(&mut s, "A", (14.5 * u, 16.1 * u), 7.4 * u, 900, label, 1.0, 1);
    sh.l.text(&mut s, &name, (22.5 * u, 15.6 * u), 6.4 * u, 800, ink, 1.0, 0);
    let _ = write!(s, r#"<path d="M{} {}H{}" stroke="{}" stroke-opacity="0.4" stroke-width="{}"/>"#, 22.5 * u, 18.6 * u, 90.0 * u, hex(ink), 0.35 * u);
    // La finestra, col nastro avvolto.
    let _ = write!(s, r##"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{}"/><clipPath id="finestra"><rect x="{}" y="{}" width="{}" height="{}" rx="{}"/></clipPath><g clip-path="url(#finestra)"><circle cx="{}" cy="{y}" r="{}" fill="#3a2a22"/><circle cx="{}" cy="{y}" r="{}" fill="#3a2a22"/></g>"##,
        22.0 * u, 24.5 * u, 56.0 * u, 19.0 * u, 9.5 * u, hex(mix(shell, [0; 3], 0.45)),
        39.0 * u, 27.5 * u, 22.0 * u, 13.0 * u, 1.6 * u,
        31.4 * u, 17.0 * u, 68.6 * u, 10.5 * u, y = 34.0 * u);
    let _ = write!(s, r#"<path d="M{} {}L{} {}H{}L{} {}Z" fill="{}"/>"#, 20.0 * u, 64.0 * u, 23.0 * u, 51.5 * u, 77.0 * u, 80.0 * u, 64.0 * u, hex(mix(shell, [255; 3], 0.07)));
    for x in [29.0, 37.0, 63.0, 71.0] {
        let _ = write!(s, r##"<circle cx="{}" cy="{}" r="{}" fill="#000" fill-opacity="0.5"/>"##, x * u, 58.5 * u, 1.7 * u);
    }
    for (x, y) in [(3.6, 3.6), (96.4, 3.6), (3.6, 60.4), (96.4, 60.4)] {
        let _ = write!(s, r##"<circle cx="{}" cy="{}" r="{}" fill="#fff" fill-opacity="0.22"/>"##, x * u, y * u, 1.1 * u);
    }
    s
}

/// Un rocchetto, centrato nello zero.
pub(crate) fn reel_svg(r: f32) -> String {
    let mut s = format!(r##"<circle r="{r}" fill="#f3efe8"/><circle r="{}" fill="#17151a"/>"##, r * 0.62);
    for i in 0..6 {
        let _ = write!(s, r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#f3efe8" transform="rotate({})"/>"##, -r * 0.1, -r * 0.7, r * 0.2, r * 0.3, i * 60);
    }
    s
}

/// La copertina stampata in due colori, come nei manifesti pop.
pub(crate) fn duotone(face: &RgbImage, dark: Color, light: Color) -> image::RgbImage {
    let small = image::imageops::thumbnail(face, 300, 300);
    image::RgbImage::from_fn(small.width(), small.height(), |x, y| {
        let p = small.get_pixel(x, y).0;
        let gray = (0.3 * f32::from(p[0]) + 0.59 * f32::from(p[1]) + 0.11 * f32::from(p[2])) / 255.0;
        image::Rgb(mix(dark, light, ((gray - 0.5) * 1.35 + 0.5).clamp(0.0, 1.0)))
    })
}

/// Un mosaico di copertine stampate in due colori, forme e scritte.
fn grid(sh: &mut Sheet) {
    let (a, c) = (sh.a, sh.c);
    sh.fill(c.low);
    let words = !sh.p.lines.is_empty();
    let gap = 18.0;
    let named = !(sh.p.title.is_empty() && sh.p.artist.is_empty());
    let one = (a.w - gap * 2.0) / 3.0;
    let mut room = a.h - if named || words { one.min(a.h * 0.42) + gap } else { 0.0 };
    if words {
        // Sul quadrato una fila sola: le parole hanno bisogno di posto.
        room = room.min(if sh.h > sh.w * 1.1 { one * 2.0 + gap } else { one });
    }
    let rows = (((room + gap) / (one + gap)).round() as usize).clamp(1, 4);
    let high = (room - gap * (rows - 1) as f32) / rows as f32;
    let duo = [(c.deep, c.primary), (c.on_tertiary, c.tertiary), (c.low, c.glow2), (c.on_primary, c.primary)];
    for (i, (dark, light)) in duo.into_iter().enumerate() {
        let picture = png(&duotone(&sh.face, dark, light).into());
        sh.pictures.insert(format!("tono{i}"), picture);
    }
    for i in 0..rows * 3 {
        let (col, row) = (i % 3, i / 3);
        let cell = Area { x: a.x + col as f32 * (one + gap), y: a.y + row as f32 * (high + gap), w: one, h: high };
        let round = [28.0, high.min(one) / 2.0, 28.0, 72.0][(i * 5 + row) % 4];
        match (i * 7 + row * 2) % 5 {
            // Ogni tanto una forma al posto della copertina.
            1 if i > 0 => {
                let (ground, over) = if i % 2 == 0 { (c.primary, c.on_primary) } else { (c.tertiary, c.on_tertiary) };
                sh.rect(cell, 28.0, ground, 1.0);
                let shape = [Shape::Flower, Shape::SoftBurst, Shape::Clover4, Shape::Cookie9, Shape::Heart][(i + row) % 5];
                sh.shape(shape, cell.middle(), one.min(high) * 0.36, 0.2, over, 1.0);
            }
            0 if i == 0 => sh.image("copertina", cell, 28.0),
            n => sh.image(&format!("tono{}", (n + col) % 4), cell, round),
        }
    }
    let low = Area { y: a.y + room + gap, h: a.h - room - gap, ..a };
    if low.h < 60.0 {
        return;
    }
    sh.piece(Piece::Card, low, |sh| {
        sh.rect(low, 40.0, c.container, 1.0);
        let inside = low.shrink(44.0);
        let quiet = mix(c.on_container, c.container, 0.25);
        if words {
            let names = sh.names_tall(inside.w, 40.0, 1);
            sh.verses(Area { h: inside.h - names - 24.0, ..inside }, 74.0, c.on_container, 0);
            sh.names(Area { y: inside.y + inside.h - names, ..inside }, 40.0, 1, (c.on_container, quiet), 0);
        } else {
            let size = 76.0_f32.min(inside.h / 3.4);
            let tall = sh.names_tall(inside.w, size, 2);
            sh.names(Area { y: inside.y + (inside.h - tall) / 2.0, ..inside }, size, 2, (c.on_container, quiet), 0);
        }
    });
}

/// Quasi niente: tanto vuoto, una copertina piccola e lettere sottili.
fn minimal(sh: &mut Sheet) {
    let (a, c) = (sh.a, sh.c);
    let ground = if crate::parse(&sh.s.back_color).is_some() { c.top } else if sh.s.mood == 2 { [250, 249, 247] } else { mix(c.low, [8, 8, 9], if sh.s.mood == 1 { 0.0 } else { 0.7 }) };
    sh.fill(ground);
    let words = !sh.p.lines.is_empty();
    let align = sh.s.align;
    let side = if !sh.s.cover { 0.0 } else if words { 190.0 } else { (a.w * 0.56).min(a.h * 0.58) };
    let names = sh.names_tall(a.w, 58.0, 2);
    let place = |w: f32| [a.x, a.x + (a.w - w) / 2.0, a.x + a.w - w][usize::from(align.min(2))];
    let gap = if side > 0.0 { 56.0 } else { 0.0 };
    if words {
        let rows = fit(sh.l, &sh.p.lines, (a.w, a.h - side - gap - names - 70.0), 66.0 * sh.s.text, 26.0);
        let mut y = a.y + (a.h - side - gap - rows.tall() - 70.0 - names) / 2.0;
        if side > 0.0 {
            sh.face(Area { x: place(side), y, w: side, h: side }, 4.0);
            y += side + gap;
        }
        y += sh.rows(&rows, Area { y, ..a }, 400, c.ink, align) + 34.0;
        if !sh.s.spots[Piece::Names as usize].moved {
            sh.rect(Area { x: place(70.0), y, w: 70.0, h: 4.0 }, 2.0, c.primary, 1.0);
        }
        sh.names(Area { y: y + 36.0, ..a }, 38.0, 1, (c.ink, c.quiet), align);
    } else {
        let y = a.y + (a.h - side - gap - names) / 2.0;
        if side > 0.0 {
            sh.face(Area { x: place(side), y, w: side, h: side }, 4.0);
        }
        sh.names(Area { y: y + side + gap, ..a }, 58.0, 2, (c.ink, c.quiet), align);
    }
}

/// La prima pagina di una rivista: la testata è la scritta dell'app.
fn magazine(sh: &mut Sheet) {
    let (a, c) = (sh.a, sh.c);
    let whole = Area { x: 0.0, y: 0.0, w: sh.w, h: sh.h };
    let words = !sh.p.lines.is_empty();
    if sh.s.cover {
        sh.image("copertina", whole, 0.0);
    } else {
        sh.fill(c.top);
        sh.shape(Shape::Flower, (sh.w * 0.85, sh.h * 0.3), sh.w * 0.42, 0.3, c.glow, 1.0);
        sh.shape(Shape::SoftBurst, (sh.w * 0.12, sh.h * 0.42), sh.w * 0.26, 0.0, c.glow2, 1.0);
    }
    let _ = write!(
        sh.svg,
        r##"<linearGradient id="velo" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{0}" stop-opacity="0.85"/><stop offset="0.3" stop-color="{0}" stop-opacity="{3}"/><stop offset="0.46" stop-color="{0}" stop-opacity="{4}"/><stop offset="0.78" stop-color="{0}" stop-opacity="0.92"/><stop offset="1" stop-color="{0}"/></linearGradient><rect width="{1}" height="{2}" fill="url(#velo)"/>"##,
        hex(c.top),
        sh.w,
        sh.h,
        if words { 0.3 } else { 0.12 },
        if words { 0.72 } else { 0.12 }
    );
    let head = a.w / crate::sign::LOGO_WIDE;
    if sh.s.logo {
        sh.logo((a.x, a.y), head, c.ink);
        sh.rect(Area { y: a.y + head + 26.0, h: 5.0, ..a }, 0.0, c.ink, 1.0);
        sh.text(tr("The song to hear right now"), (a.x, a.y + head + 74.0), 32.0, 600, c.ink, 1.0, 0);
    }
    let size = if words { 56.0 } else { 112.0 * sh.s.text.min(1.2) };
    let (size, rows) = sh.l.fit(&sh.p.title, size, 44.0, a.w, if words { 1 } else { 3 });
    let names = if sh.p.title.is_empty() { 0.0 } else { rows.len() as f32 * size * 1.02 } + if sh.p.artist.is_empty() { 0.0 } else { 66.0 };
    let top = a.y + a.h - names;
    let x = sh.anchor(a, sh.s.align);
    let artist = sh.l.cut(&sh.p.artist, 44.0, a.w);
    if names > 0.0 {
        let align = sh.s.align;
        let mut b = sh.around(rows.iter(), size, Area { y: top, ..a }, names, align);
        b.w = b.w.max(sh.l.width(&artist) * 44.0);
        b.x = x - b.w * f32::from(align.min(2)) / 2.0;
        sh.piece(Piece::Names, b, |sh| {
            let mut y = top;
            if !sh.p.title.is_empty() {
                for row in &rows {
                    y += size * 1.02;
                    sh.text(row, (x, y - size * 0.16), size, 900, c.ink, 1.0, align);
                }
            }
            sh.text(&artist, (x, y + 48.0), 44.0, 600, c.primary, 1.0, align);
        });
    }
    if words {
        let from = a.y + a.h * 0.42;
        let rows = fit(sh.l, &sh.p.lines, (a.w, top - from - 36.0), 78.0 * sh.s.text, 26.0);
        sh.rows(&rows, Area { y: top - 36.0 - rows.tall(), ..a }, 800, c.ink, sh.s.align);
    }
}

/// Il player dell'app, fermo su questo momento.
fn player(sh: &mut Sheet) {
    let (a, c) = (sh.a, sh.c);
    let words = !sh.p.lines.is_empty();
    let names = sh.names_tall(a.w - 120.0, 68.0, 1);
    let controls = 330.0;
    let room = a.h - names - controls - 40.0;
    let side = room.min(a.w);
    let tall = side + 40.0 + names + controls;
    let top = a.y + (a.h - tall) / 2.0;
    let art = Area { x: a.x + (a.w - side) / 2.0, y: top, w: side, h: side };
    if words {
        let box_ = Area { x: a.x, w: a.w, ..art };
        sh.plate(box_, 60.0, c.container, 0.9);
        let inside = box_.shrink(48.0);
        let rows = fit(sh.l, &sh.p.lines, (inside.w, inside.h), 80.0 * sh.s.text, 26.0);
        sh.rows(&rows, Area { y: inside.y + (inside.h - rows.tall()) / 2.0, ..inside }, 800, c.on_container, 0);
    } else {
        sh.piece(Piece::Cover, art, |sh| {
            sh.shadow(art, 60.0);
            sh.image("copertina", art, 60.0);
        });
    }
    let mut y = top + side + 40.0;
    sh.names(Area { y, w: a.w - 120.0, ..a }, 68.0, 1, (c.ink, c.quiet), 0);
    let heart = Outline::of(Shape::Heart, 0.0).svg(a.x + a.w - 40.0, y + names / 2.0, 34.0);
    let _ = write!(sh.svg, r#"<path d="{heart}" fill="{}"/>"#, hex(c.primary));
    y += names + 44.0;
    // Se la barra è già accesa sta sotto: qui se ne disegna una senza minuti.
    let part = if sh.p.length > 0.0 { sh.p.at / sh.p.length } else { 0.42 };
    let svg = bar_svg(a, y, part.clamp(0.04, 0.96), (c.primary, c.quiet), 10.0);
    sh.put(&svg);
    y += 132.0;
    let x = a.x + a.w / 2.0;
    sh.rect(Area { x: x - 118.0, y: y - 74.0, w: 236.0, h: 148.0 }, 50.0, c.primary, 1.0);
    for side in [-1.0, 1.0] {
        sh.rect(Area { x: x + side * 226.0 - 90.0, y: y - 74.0, w: 180.0, h: 148.0 }, 74.0, c.container, 1.0);
        let cx = x + side * 226.0;
        let (from, tip, bar, up, low, ink) = (cx - side * 20.0, cx + side * 14.0, cx + side * 26.0, y - 24.0, y + 24.0, hex(c.on_container));
        let _ = write!(sh.svg, r#"<path d="M{from} {up} L{tip} {y} L{from} {low} Z" fill="{ink}" stroke="{ink}" stroke-width="8" stroke-linejoin="round"/><path d="M{bar} {up}V{low}" stroke="{ink}" stroke-width="9" stroke-linecap="round"/>"#);
    }
    for side in [-1.0, 1.0] {
        sh.rect(Area { x: x + side * 20.0 - 10.0, y: y - 32.0, w: 20.0, h: 64.0 }, 6.0, c.on_primary, 1.0);
    }
}

/// Tubi accesi nel buio.
fn neon(sh: &mut Sheet) {
    let (a, c) = (sh.a, sh.c);
    let ground = mix(c.deep, [6, 5, 12], 0.86);
    sh.fill(ground);
    let vivid = |c: Color| mix(c, [255; 3], 0.12);
    let (one, two) = (vivid(c.primary), vivid(c.tertiary));
    let words = !sh.p.lines.is_empty();
    let names = sh.names_tall(a.w, 76.0, 2);
    let room = a.h - names - 60.0;
    let r = if words { room * if sh.s.cover { 0.2 } else { 0.0 } } else { (room * 0.46).min(a.w * 0.42) };
    let (x, y) = (a.x + a.w / 2.0, a.y + if words { r + 10.0 } else { room / 2.0 });
    // La luce sul muro.
    for (i, (cx, cy, color)) in [(x - r, y - r, one), (x + r, y + r, two)].into_iter().enumerate() {
        let _ = write!(sh.svg, r##"<radialGradient id="luce{i}"><stop offset="0" stop-color="{0}" stop-opacity="0.42"/><stop offset="1" stop-color="{0}" stop-opacity="0"/></radialGradient><circle cx="{cx}" cy="{cy}" r="{1}" fill="url(#luce{i})"/>"##, hex(color), r.max(260.0) * 2.4);
    }
    let tube = |sh: &mut Sheet, path: &str, color: Color| {
        for (wide, alpha) in [(46.0, 0.07), (30.0, 0.11), (18.0, 0.22), (9.0, 1.0)] {
            let _ = write!(sh.svg, r#"<path d="{path}" fill="none" stroke="{}" stroke-width="{wide}" stroke-opacity="{alpha}" stroke-linejoin="round"/>"#, hex(color));
        }
        let _ = write!(sh.svg, r##"<path d="{path}" fill="none" stroke="#fff" stroke-width="3.4" stroke-opacity="0.92" stroke-linejoin="round"/>"##);
    };
    if r > 0.0 {
        let covered = sh.s.cover;
        sh.piece(Piece::Cover, Area { x: x - r * 1.16, y: y - r * 1.16, w: r * 2.32, h: r * 2.32 }, |sh| {
            tube(sh, &Outline::of(Shape::Cookie12, 0.1).svg(x, y, r * 1.16), two);
            tube(sh, &Outline::of(Shape::Circle, 0.0).svg(x, y, r * 0.98), one);
            if covered {
                sh.cut("copertina", Shape::Circle, (x, y), r * 0.9, 0.0);
            } else {
                tube(sh, &Outline::of(Shape::Heart, 0.0).svg(x, y, r * 0.5), two);
            }
        });
    }
    let ink = mix(one, [255; 3], 0.72);
    let glow = |sh: &mut Sheet, text: &str, at: (f32, f32), size: f32, color: Color| {
        // Prima l'alone, a strati, poi le lettere quasi bianche.
        for (wide, alpha) in [(0.3, 0.07), (0.18, 0.12), (0.08, 0.3)] {
            let _ = write!(sh.svg, r#"<g stroke="{}" stroke-width="{}" stroke-opacity="{alpha}" stroke-linejoin="round">"#, hex(color), size * wide);
            sh.text(text, at, size, 800, color, alpha, 1);
            sh.put("</g>");
        }
        sh.text(text, at, size, 800, ink, 1.0, 1);
    };
    if words {
        let space = (a.w, room - r * 2.0 - 80.0);
        let rows = fit(sh.l, &sh.p.lines, space, 78.0 * sh.s.text, 26.0);
        let mut at = y + r + 80.0 + ((space.1 - rows.tall()) / 2.0).max(0.0);
        let b = sh.around(rows.verses.iter().flatten(), rows.size, Area { y: at, ..a }, rows.tall(), 1);
        let grow = sh.grow(&rows, b.w);
        sh.growing(Piece::Words, b, grow, |sh| for (i, verse) in rows.verses.iter().enumerate() {
            for row in verse {
                glow(sh, row, (x, at + rows.size * 0.95), rows.size, if i % 2 == 0 { one } else { two });
                at += rows.size * crate::sheet::LINE;
            }
            at += rows.size * crate::sheet::VERSE;
        });
    }
    if names > 0.0 {
        let mut at = a.y + a.h - names;
        let title = sh.l.wrap(&sh.p.title, 76.0, a.w, 2);
        let artist = sh.l.cut(&sh.p.artist, 48.0, a.w);
        let mut b = sh.around(title.iter(), 76.0, Area { y: at, ..a }, names, 1);
        b.w = b.w.max(sh.l.width(&artist) * 48.0);
        b.x = x - b.w / 2.0;
        sh.piece(Piece::Names, b, |sh| {
            for row in &title {
                glow(sh, row, (x, at + 70.0), 76.0, one);
                at += 76.0 * 1.14;
            }
            sh.text(&artist, (x, at + 52.0), 48.0, 600, two, 1.0, 1);
        });
    }
}
