//! I cinque stili della prima cartolina, con le loro misure: il foglio al centro, la copertina piccola coi nomi
//! o grande in alto, e la firma in fondo.

use crate::pages::{disc, sheet_of};
use crate::place::Piece;
use crate::sheet::{Area, Rows, Sheet, fit};
use crate::{mix, readable};
use kalulu_wrapped::space::Color;
use resvg::tiny_skia::Transform;

const FOOT: f32 = 74.0;

/// I colori delle parole e dei nomi su questo fondo.
fn inks(sh: &Sheet, under: Color) -> (Color, Color) {
    let ink = crate::parse(&sh.s.ink).unwrap_or(readable(under));
    (ink, crate::parse(&sh.s.second).unwrap_or(mix(ink, under, 0.28)))
}

/// La firma in fondo al foglio, se non la si è voluta altrove.
fn foot(sh: &mut Sheet, a: Area, place: usize, ink: Color) {
    if crate::pages::signs_itself(sh.s) {
        sh.sign(Area { h: FOOT, ..a }, sh.s.mark * 0.8, place, ink);
    }
}

fn foot_tall(sh: &Sheet) -> f32 {
    if crate::pages::signs_itself(sh.s) && (sh.s.logo || sh.s.icon) { FOOT } else { 0.0 }
}

/// Lo spazio di allora: largo l'86% e lontano dai bordi alti e bassi delle storie.
fn room(sh: &Sheet) -> Area {
    let (w, h) = (sh.w, sh.h);
    let edge = if sh.s.format == 1 { 230.0 } else { 70.0 };
    let top = sh.a.y.max(edge);
    Area { x: w * 0.07, y: top, w: w * 0.86, h: (sh.a.y + sh.a.h).min(h - edge) - top }
}

fn leaf(sh: &mut Sheet, paper: Option<Color>, round: f32) {
    let a = room(sh);
    let (ink, second) = inks(sh, paper.unwrap_or(sh.c.top));
    let align = sh.s.align;
    let pad = if paper.is_some() { 64.0 } else { 20.0 };
    let (covered, named) = (sh.s.cover, !(sh.p.title.is_empty() && sh.p.artist.is_empty()));
    let words = !sh.p.lines.is_empty();
    let head = if covered { 176.0 } else { 0.0 };
    // Senza copertina titolo e artista vanno in fondo.
    let tail = if covered || !named || !words { 0.0 } else { 120.0 };
    let sign = foot_tall(sh);
    let inner = a.w - pad * 2.0;
    let lines = if words { sh.p.lines.clone() } else { vec![sh.p.title.clone()] };
    let rows = fit(sh.l, &lines, (inner, a.h - pad * 2.0 - head - tail - sign), if words { 81.0 } else { 104.0 } * sh.s.text, 26.0);
    let tall = pad * 2.0 + head + rows.tall() + tail + sign;
    let box_ = Area { y: a.y + (a.h - tall) / 2.0, h: tall, ..a };
    sheet_of(sh, box_, paper, round, |sh| {
        let mut inside = box_.shrink(pad);
        if covered {
            let top = inside.take(head);
            sh.face(Area { w: 132.0, h: 132.0, ..top }, 24.0);
            let names = Area { x: top.x + 164.0, y: top.y + 18.0, w: top.w - 164.0, h: 132.0 };
            sh.names(names, 42.0, 1, (ink, second), 0);
        }
        let used = sh.rows(&rows, inside, 800, ink, align);
        inside.take(used);
        if tail > 0.0 {
            sh.names(Area { y: inside.y + 24.0, ..inside }, 38.0, 1, (ink, second), align);
            inside.take(tail);
        }
        foot(sh, Area { y: inside.y + 14.0, ..inside }, 0, second);
    });
}

pub(crate) fn card(sh: &mut Sheet) {
    let paper = if sh.s.mood == 2 { [255; 3] } else { mix(sh.c.top, [12, 12, 14], 0.55) };
    leaf(sh, Some(paper), 56.0);
}

pub(crate) fn page(sh: &mut Sheet) {
    leaf(sh, None, 0.0);
}

pub(crate) fn note(sh: &mut Sheet) {
    let lean = Transform::from_rotate_at(-2.0, sh.w / 2.0, sh.h / 2.0);
    sh.within(lean, |sh| leaf(sh, Some([255, 250, 240]), 10.0));
}

/// La copertina grande in alto, i nomi al centro e sotto le parole.
fn tall(sh: &mut Sheet, object: fn(&mut Sheet, Area)) {
    let a = room(sh);
    let (ink, second) = inks(sh, if sh.s.back == 0 && sh.s.mood != 2 { [30; 3] } else { sh.c.top });
    let words = !sh.p.lines.is_empty();
    let part = if words { 0.4 } else { 0.68 };
    let side = (a.h * part).min(a.w * if words && sh.s.format != 1 { 0.5 } else { 0.92 });
    let sign = foot_tall(sh);
    let names = if sh.p.title.is_empty() && sh.p.artist.is_empty() { 20.0 } else { 130.0 };
    let rows = if words { fit(sh.l, &sh.p.lines, (a.w, a.h - side - names - sign - 60.0), 69.0 * sh.s.text, 26.0) } else { Rows::none() };
    let whole = side + names + sign + if words { rows.tall() + 60.0 } else { 0.0 };
    let mut y = a.y + (a.h - whole) / 2.0;
    let at = Area { x: a.x + (a.w - side) / 2.0, y, w: side, h: side };
    sh.piece(Piece::Cover, at, |sh| object(sh, at));
    y += side;
    sh.names(Area { y: y + 26.0, ..a }, 50.0, 1, (ink, second), 1);
    y += names;
    if words {
        y += 60.0 + sh.rows(&rows, Area { y: y + 60.0, ..a }, 800, ink, sh.s.align);
    }
    foot(sh, Area { y: y + 14.0, ..a }, 1, second);
}

pub(crate) fn cover(sh: &mut Sheet) {
    tall(sh, |sh, at| {
        sh.rect(Area { y: at.y + 18.0, ..at }, 48.0, [0; 3], 0.3);
        sh.image("copertina", at, 48.0);
    });
}

pub(crate) fn vinyl(sh: &mut Sheet) {
    tall(sh, |sh, at| disc(sh, at.middle(), at.w / 2.0, 0.48));
}
