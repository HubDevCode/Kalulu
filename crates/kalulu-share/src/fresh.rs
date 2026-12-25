//! Altri stili delle immagini: solo parole, parole e copertina, solo copertina.

use crate::pages::{duotone, gleam, sheet_of};
use crate::place::Piece;
use crate::sheet::{Area, LINE, Rows, Sheet, fit, png, wave};
use crate::{mix, readable};
use kalulu_wrapped::lettering::hex;
use kalulu_wrapped::motion::chance;
use kalulu_wrapped::shapes::Shape;
use kalulu_wrapped::space::Color;
use resvg::tiny_skia::Transform;
use std::fmt::Write;

fn words(sh: &Sheet, (w, h): (f32, f32), wish: f32) -> Rows {
    if sh.p.lines.is_empty() { Rows::none() } else { fit(sh.l, &sh.p.lines, (w, h), wish * sh.s.text, 26.0) }
}

/// Ogni riga già spezzata, con la sua altezza dall'alto del blocco.
fn placed(rows: &Rows, gap: f32) -> (Vec<(usize, String, f32)>, f32) {
    let mut y = 0.0;
    let mut all = Vec::new();
    for (i, verse) in rows.verses.iter().enumerate() {
        if i > 0 {
            y += gap;
        }
        for row in verse {
            all.push((i, row.clone(), y));
            y += rows.size * LINE;
        }
    }
    (all, y)
}

/// Le parole tra virgolette grandi, con una riga corta prima dei nomi.
pub(crate) fn quote(sh: &mut Sheet) {
    let (a, c, align) = (sh.a, sh.c, sh.s.align);
    let names = sh.names_tall(a.w, 50.0, 1);
    let r = 92.0;
    let head = r * 2.0 + 44.0;
    let rows = words(sh, (a.w, a.h - head - names - 110.0), 104.0);
    let tall = head + rows.tall() + 110.0 + names;
    let top = a.y + (a.h - tall) / 2.0;
    let x = [a.x + r, a.x + a.w / 2.0, a.x + a.w - r][usize::from(align.min(2))];
    sh.shape(Shape::Cookie9, (x, top + r), r * 1.05, 0.2, c.primary, 1.0);
    // Due virgole piene, disegnate: ogni carattere ha le sue, e alcune sono magre.
    for dx in [-30.0, 30.0] {
        let (x, y) = (x + dx, top + r + 12.0);
        let _ = write!(sh.svg, r#"<path d="M{} {} a23 23 0 1 0 23 -23 c-2 -14 6 -24 18 -30 l-8 -12 c-24 10 -36 32 -33 65 z" fill="{}"/>"#, x - 23.0, y, hex(c.on_primary));
    }
    let y = top + head;
    let used = sh.rows(&rows, Area { y, ..a }, 800, c.ink, align);
    let line = Area { x: [a.x, a.x + a.w / 2.0 - 45.0, a.x + a.w - 90.0][usize::from(align.min(2))], y: y + used + 46.0, w: 90.0, h: 8.0 };
    if names > 0.0 && !sh.s.spots[Piece::Names as usize].moved {
        sh.rect(line, 4.0, c.primary, 1.0);
    }
    sh.names(Area { y: line.y + 40.0, ..a }, 50.0, 1, (c.ink, c.quiet), align);
}

/// Un quaderno a righe, con la frase passata con l'evidenziatore.
pub(crate) fn marker(sh: &mut Sheet) {
    let (a, c, align) = (sh.a, sh.c, sh.s.align);
    let night = sh.s.mood == 0 && sh.s.back_color.is_empty();
    let paper = if night { mix(c.low, [16, 15, 18], 0.6) } else { c.top };
    let ink = crate::parse(&sh.s.ink).unwrap_or(readable(paper));
    sh.fill(paper);
    let names = sh.names_tall(a.w, 50.0, 1);
    let rows = words(sh, (a.w - 30.0, a.h - names - 90.0), 106.0);
    let (all, tall) = placed(&rows, rows.size * 0.42);
    let top = a.y + (a.h - tall - names - 90.0) / 2.0;
    let step = 74.0;
    let mut y = step;
    while y < sh.h {
        sh.rect(Area { x: 0.0, y, w: sh.w, h: 2.0 }, 0.0, c.primary, 0.16);
        y += step;
    }
    let inner = Area { x: a.x + 15.0, w: a.w - 30.0, y: top, h: tall };
    let b = sh.around(rows.verses.iter().flatten(), rows.size, inner, tall, align);
    let grow = sh.grow(&rows, b.w);
    // Sulla carta chiara il giallo di tutti gli evidenziatori.
    let pen = if night { mix(c.primary, paper, 0.42) } else { [255, 226, 92] };
    sh.growing(Piece::Words, b, grow, |sh| {
        let size = rows.size;
        for (n, (_, row, y)) in all.iter().enumerate() {
            let line = sh.around(std::iter::once(row), size, Area { y: top + y, ..inner }, size, align);
            // Il tratto non è mai dritto né lungo giusto.
            let odd = |k: u32| chance(n as u32 * 7 + k);
            let (x0, x1) = (line.x - 16.0 - 14.0 * odd(1), line.x + line.w + 12.0 + 22.0 * odd(2));
            let (y0, y1) = (line.y + size * 0.42, line.y + size * 1.1);
            let _ = write!(sh.svg, r#"<path d="M{x0} {} L{x1} {} L{} {} L{} {} Z" fill="{}"/>"#, y0 + 8.0 * odd(3), y0 + 8.0 * odd(4), x1 - 10.0 * odd(5), y1 + 6.0 * odd(6), x0 + 12.0 * odd(7), y1, hex(pen));
            sh.text(row, (sh.anchor(inner, align), line.y + size * 0.95), size, 800, ink, 1.0, align);
        }
    });
    sh.names(Area { y: top + tall + 90.0, ..inner }, 50.0, 1, (ink, mix(ink, paper, 0.32)), align);
}

/// Ogni riga nel suo riquadro tondo, come le scritte sulle storie.
pub(crate) fn captions(sh: &mut Sheet) {
    let (a, c, align) = (sh.a, sh.c, sh.s.align);
    let names = sh.names_tall(a.w, 50.0, 1);
    let rows = words(sh, (a.w - 84.0, (a.h - names - 70.0) / 1.12), 96.0);
    let (size, gap) = (rows.size, rows.size * 0.5);
    let (all, tall) = placed(&rows, gap);
    let top = a.y + (a.h - tall - names - 70.0) / 2.0;
    let inner = Area { x: a.x + 42.0, w: a.w - 84.0, y: top, h: tall };
    let b = sh.around(rows.verses.iter().flatten(), size, inner, tall, align);
    let grow = sh.grow(&rows, b.w + 84.0);
    sh.growing(Piece::Words, Area { x: b.x - 42.0, w: b.w + 84.0, ..b }, grow, |sh| {
        let place = |sh: &Sheet, row: &String, y: f32| sh.around(std::iter::once(row), size, Area { y: top + y, ..inner }, size * LINE, align);
        // Prima tutti i riquadri, poi le lettere: quelli vicini si toccano.
        for (i, row, y) in &all {
            let line = place(sh, row, *y);
            let ground = if i % 2 == 0 { c.ink } else { c.primary };
            sh.rect(Area { x: line.x - 38.0, y: line.y - size * 0.06, w: line.w + 76.0, h: size * (LINE + 0.12) }, size * 0.32, ground, 1.0);
        }
        for (i, row, y) in &all {
            let line = place(sh, row, *y);
            let ground = if i % 2 == 0 { c.ink } else { c.primary };
            sh.text(row, (sh.anchor(inner, align), line.y + size * 0.96), size, 800, readable(ground), 1.0, align);
        }
    });
    sh.names(Area { y: top + tall + 70.0, ..a }, 50.0, 1, (c.ink, c.quiet), align);
}

/// Un foglio uscito dalla macchina da scrivere.
pub(crate) fn typed(sh: &mut Sheet) {
    let a = sh.a;
    let (paper, ink) = ([250, 246, 234], crate::parse(&sh.s.ink).unwrap_or([44, 40, 44]));
    let pad = 74.0;
    let wide = a.w * 0.96;
    let inner = wide - pad * 2.0;
    let names = sh.names_tall(inner, 38.0, 2);
    let rows = words(sh, (inner, a.h - 40.0 - pad * 2.0 - 90.0 - names - 70.0), 66.0);
    let tall = pad * 2.0 + 90.0 + rows.tall() + 70.0 + names;
    let t = Area { x: a.x + (a.w - wide) / 2.0, y: a.y + (a.h - tall) / 2.0, w: wide, h: tall };
    let (x, y) = t.middle();
    let red = mix(sh.c.primary, [170, 30, 40], 0.6);
    sh.within(Transform::from_rotate_at(1.4, x, y), |sh| sheet_of(sh, t, Some(paper), 4.0, |sh| {
        // Tre buchi e la piega.
        for i in 0..3 {
            sh.circle((t.x + 30.0, t.y + t.h * (0.2 + 0.3 * i as f32)), 11.0, mix(paper, [0; 3], 0.55), 0.55);
        }
        sh.rect(Area { x: t.x, y: t.y + t.h * 0.5, w: t.w, h: 2.0 }, 0.0, [0; 3], 0.07);
        let mut inside = t.shrink(pad);
        let number = sh.p.title.bytes().chain(sh.p.lines.iter().flat_map(|l| l.bytes())).fold(7u32, |n, b| n.wrapping_mul(31).wrapping_add(b.into())) % 1000;
        sh.text(&format!("N. {number:03}"), (inside.x + inside.w, inside.y + 26.0), 30.0, 700, red, 0.9, 2);
        sh.text("* * *", (inside.x, inside.y + 32.0), 34.0, 700, ink, 0.6, 0);
        inside.take(90.0);
        let used = sh.rows(&rows, inside, 700, ink, 0);
        inside.take(used + 30.0);
        if names > 0.0 && !sh.s.spots[Piece::Names as usize].moved {
            sh.rect(Area { x: inside.x, y: inside.y, w: inner * 0.4, h: 3.0 }, 0.0, red, 0.8);
        }
        inside.take(40.0);
        sh.names(inside, 38.0, 2, (ink, mix(ink, paper, 0.35)), 0);
    }));
}

/// La frase piena al centro, che si ripete in filo sopra e sotto.
pub(crate) fn echo(sh: &mut Sheet) {
    let (a, c) = (sh.a, sh.c);
    sh.fill(c.top);
    let names = sh.names_tall(a.w, 50.0, 1);
    let lines: Vec<String> = sh.p.lines.iter().map(|l| l.to_uppercase()).collect();
    let room = a.h - names - 60.0;
    let rows = fit(sh.l, &lines, (a.w, room * 0.62), 118.0 * sh.s.text, 26.0);
    let (all, tall) = placed(&rows, rows.size * 0.2);
    let size = rows.size;
    let (x, top) = (a.x + a.w / 2.0, a.y + (room - tall) / 2.0);
    let b = sh.around(rows.verses.iter().flatten(), size, Area { y: top, ..a }, tall, 1);
    let grow = sh.grow(&rows, b.w);
    sh.growing(Piece::Words, b, grow, |sh| {
        let copies = ((room - tall) / 2.0 / (size * 0.34)).min(7.0) as usize;
        for i in (1..=copies).rev() {
            for way in [-1.0, 1.0] {
                let ink = if way < 0.0 { c.primary } else { c.tertiary };
                let _ = write!(sh.svg, r#"<g stroke="{}" stroke-width="2.6" stroke-opacity="{}">"#, hex(ink), 0.9 - 0.1 * i as f32);
                for (_, row, y) in &all {
                    sh.text(row, (x, top + y + size * 0.95 + way * i as f32 * size * 0.34), size, 900, c.top, 1.0, 1);
                }
                sh.put("</g>");
            }
        }
        let _ = write!(sh.svg, r#"<g stroke="{}" stroke-width="{}" stroke-linejoin="round">"#, hex(c.top), size * 0.2);
        for (_, row, y) in &all {
            sh.text(row, (x, top + y + size * 0.95), size, 900, c.top, 1.0, 1);
        }
        sh.put("</g>");
        for (_, row, y) in &all {
            sh.text(row, (x, top + y + size * 0.95), size, 900, c.ink, 1.0, 1);
        }
    });
    sh.names(Area { y: a.y + a.h - names, ..a }, 50.0, 1, (c.ink, c.quiet), 1);
}

/// I versi come messaggi: a sinistra e a destra, col brano in cima.
pub(crate) fn chat(sh: &mut Sheet) {
    let (a, c) = (sh.a, sh.c);
    let alone = sh.p.lines.is_empty();
    let named = !(sh.p.title.is_empty() && sh.p.artist.is_empty());
    let head = if named || sh.s.cover { 150.0 } else { 0.0 };
    let max = a.w * 0.8;
    let (px, py) = (44.0, 30.0);
    let gap = 26.0;
    let count = sh.p.lines.len() as f32;
    let mut size = 66.0 * sh.s.text;
    // Ogni messaggio va a capo per conto suo.
    let (bubbles, tall) = loop {
        let all: Vec<Vec<String>> = sh.p.lines.iter().map(|l| sh.l.wrap(l, size, max - px * 2.0, 99)).collect();
        let tall = all.iter().map(|b| b.len() as f32 * size * LINE + py * 2.0).sum::<f32>() + gap * (count - 1.0).max(0.0);
        if tall <= a.h - head - 50.0 || size <= 24.0 {
            break (all, tall);
        }
        size *= 0.95;
    };
    let side = if alone { (a.h - head - 80.0).min(a.w * 0.8) } else { 0.0 };
    let top = a.y + (a.h - head - 50.0 - tall - side) / 2.0;
    if head > 0.0 {
        let left = if sh.s.cover { 150.0 } else { 0.0 };
        if sh.s.cover {
            let at = Area { x: a.x, y: top, w: 116.0, h: 116.0 };
            sh.face(at, 58.0);
        }
        let names = Area { x: a.x + left, y: top, w: a.w - left, h: 116.0 };
        let high = sh.names_tall(names.w, 46.0, 1);
        sh.names(Area { y: top + (116.0 - high) / 2.0, ..names }, 46.0, 1, (c.ink, c.quiet), 0);
    }
    if alone {
        let art = Area { x: a.x + a.w - side - 0.0, y: top + head + 50.0, w: side, h: side };
        sh.rect(Area { x: art.x - 16.0, y: art.y - 16.0, w: side + 32.0, h: side + 32.0 }, 66.0, c.primary, 1.0);
        sh.image("copertina", art, 52.0);
        return;
    }
    let start = top + head + 50.0;
    let moved = sh.s.spots[Piece::Words as usize].moved;
    let grow = if moved { sh.s.text.max(1.0).min(1.2) } else { 1.0 };
    sh.growing(Piece::Words, Area { y: start, h: tall, ..a }, grow, |sh| {
        let mut y = start;
        for (i, rows) in bubbles.iter().enumerate() {
            let mine = i % 2 == 1;
            let w = rows.iter().map(|r| sh.l.width(r)).fold(0.0, f32::max) * size + px * 2.0;
            let h = rows.len() as f32 * size * LINE + py * 2.0;
            let x = if mine { a.x + a.w - w } else { a.x };
            let (ground, ink) = if mine { (c.primary, c.on_primary) } else { (c.container, c.on_container) };
            // Tondo ovunque tranne dalla parte di chi parla.
            let r = 46.0_f32.min(h / 2.0);
            let (left, right) = if mine { (r, 12.0) } else { (12.0, r) };
            let _ = write!(
                sh.svg,
                r#"<path d="M{} {y}H{}A{r} {r} 0 0 1 {} {}V{}A{right} {right} 0 0 1 {} {}H{}A{left} {left} 0 0 1 {x} {}V{}A{r} {r} 0 0 1 {} {y}Z" fill="{}"/>"#,
                x + r, x + w - r, x + w, y + r, y + h - right, x + w - right, y + h, x + left, y + h - left, y + r, x + r, hex(ground)
            );
            for (n, row) in rows.iter().enumerate() {
                sh.text(row, (x + px, y + py + size * (0.95 + n as f32 * LINE)), size, 700, ink, 1.0, 0);
            }
            y += h + gap;
        }
    });
}

/// La copertina sopra, a tutta larghezza, e sotto la frase: in mezzo un'onda.
pub(crate) fn split(sh: &mut Sheet) {
    let (a, c, align) = (sh.a, sh.c, sh.s.align);
    sh.fill(c.top);
    let alone = sh.p.lines.is_empty();
    let story = sh.h > sh.w * 1.3;
    let high = if !sh.s.cover { 0.0 } else { sh.h * if alone { 0.62 } else if story { 0.44 } else { 0.4 } };
    if high > 0.0 {
        let whole = Area { x: 0.0, y: 0.0, w: sh.w, h: high };
        sh.piece(Piece::Cover, whole, |sh| {
            sh.image("copertina", Area { h: high - 8.0, ..whole }, 0.0);
            for (up, color) in [(34.0, c.primary), (0.0, c.top)] {
                let edge = wave(-90.0, sh.w + 90.0, high - 34.0 - up, 24.0, 270.0, up * 0.03);
                let _ = write!(sh.svg, r#"<path d="{edge}L{} {} L-90 {} Z" fill="{}"/>"#, sh.w + 90.0, high + 2.0, high + 2.0, hex(color));
            }
        });
    }
    let from = if high > 0.0 { high + 34.0 } else { a.y };
    let size = if alone { 84.0 } else { 50.0 };
    let names = sh.names_tall(a.w, size, if alone { 2 } else { 1 });
    let room = Area { y: from, h: a.y + a.h - from, ..a };
    let rows = words(sh, (a.w, room.h - names - 56.0), if story { 100.0 } else { 78.0 });
    let tall = rows.tall() + names + if alone { 0.0 } else { 56.0 };
    let y = room.y + ((room.h - tall) / 2.0).max(0.0);
    let used = if alone { 0.0 } else { sh.rows(&rows, Area { y, ..a }, 800, c.ink, align) + 56.0 };
    sh.names(Area { y: y + used, ..a }, size, if alone { 2 } else { 1 }, (c.primary, c.quiet), align);
}

/// La copertina riempie tutto, le parole stanno sul suo fondo scurito.
pub(crate) fn full(sh: &mut Sheet) {
    let (a, c, align) = (sh.a, sh.c, sh.s.align);
    let whole = Area { x: 0.0, y: 0.0, w: sh.w, h: sh.h };
    let words_on = !sh.p.lines.is_empty();
    let size = if words_on { 50.0 } else { 84.0 };
    let names = sh.names_tall(a.w, size, 2);
    let rows = words(sh, (a.w, a.h * 0.62 - names), 104.0);
    let tall = names + if words_on { rows.tall() + 48.0 } else { 0.0 };
    let top = a.y + a.h - tall;
    sh.image("copertina", whole, 0.0);
    let from = ((top - 330.0) / sh.h).max(0.0);
    let _ = write!(
        sh.svg,
        r##"<linearGradient id="velo" x1="0" y1="0" x2="0" y2="1"><stop offset="{from}" stop-color="{0}" stop-opacity="0"/><stop offset="{1}" stop-color="{0}" stop-opacity="0.8"/><stop offset="1" stop-color="{0}" stop-opacity="0.97"/></linearGradient><rect width="{2}" height="{3}" fill="url(#velo)"/>"##,
        hex(c.low),
        (top / sh.h).min(0.98),
        sh.w,
        sh.h
    );
    let used = if words_on { sh.rows(&rows, Area { y: top, ..a }, 800, c.ink, align) + 48.0 } else { 0.0 };
    sh.names(Area { y: top + used, ..a }, size, 2, (c.ink, c.quiet), align);
}

/// La frase grande, e sotto una pillola con la copertina e i nomi.
pub(crate) fn capsule(sh: &mut Sheet) {
    let (a, c, align) = (sh.a, sh.c, sh.s.align);
    let alone = sh.p.lines.is_empty();
    let named = !(sh.p.title.is_empty() && sh.p.artist.is_empty());
    let pill = if named || (sh.s.cover && !alone) { 148.0 } else { 0.0 };
    let gap = if pill > 0.0 { 64.0 } else { 0.0 };
    let rows = words(sh, (a.w, a.h - pill - gap), 110.0);
    let side = if alone && sh.s.cover { (a.h - pill - gap).min(a.w * 0.92) } else { 0.0 };
    let top = a.y + (a.h - rows.tall() - side - gap - pill) / 2.0;
    if side > 0.0 {
        let at = Area { x: a.x + (a.w - side) / 2.0, y: top, w: side, h: side };
        sh.piece(Piece::Cover, at, |sh| {
            sh.shadow(at, side * 0.16);
            sh.image("copertina", at, side * 0.16);
        });
    }
    let used = if alone { side } else { sh.rows(&rows, Area { y: top, ..a }, 800, c.ink, align) };
    if pill == 0.0 {
        return;
    }
    let small = !alone && sh.s.cover;
    let left = if small { 142.0 } else { 52.0 };
    let title = sh.l.cut(&sh.p.title, 42.0, a.w - left - 56.0);
    let artist = sh.l.cut(&sh.p.artist, 32.0, a.w - left - 56.0);
    let wide = left + (sh.l.width(&title) * 42.0).max(sh.l.width(&artist) * 32.0) + if named { 56.0 } else { 6.0 };
    let at = if alone { 1 } else { align.min(2) };
    let b = Area { x: [a.x, a.x + (a.w - wide) / 2.0, a.x + a.w - wide][usize::from(at)], y: top + used + gap, w: wide, h: pill };
    sh.piece(Piece::Names, b, |sh| {
        sh.rect(b, pill / 2.0, c.container, 1.0);
        if small {
            sh.image("copertina", Area { x: b.x + 14.0, y: b.y + 14.0, w: 120.0, h: 120.0 }, 60.0);
        }
        let ink = c.on_container;
        let one = title.is_empty() || artist.is_empty();
        sh.text(&title, (b.x + left + 10.0, b.y + if one { 90.0 } else { 68.0 }), 42.0, 800, ink, 1.0, 0);
        sh.text(&artist, (b.x + left + 10.0, b.y + if one { 86.0 } else { 112.0 }), 32.0, 500, mix(ink, c.container, 0.25), 1.0, 0);
    });
}

/// Un arco di due tondi: `x` e `y` sono in alto a sinistra.
fn arch_path(a: Area) -> String {
    let r = a.w / 2.0;
    format!("M{} {}V{}A{r} {r} 0 0 1 {} {}V{}Z", a.x, a.y + a.h, a.y + r, a.x + a.w, a.y + r, a.y + a.h)
}

/// La copertina in una finestra ad arco, con la frase centrata sotto.
pub(crate) fn arch(sh: &mut Sheet) {
    let (a, c) = (sh.a, sh.c);
    sh.fill(c.top);
    let alone = sh.p.lines.is_empty();
    let size = if alone { 76.0 } else { 48.0 };
    let names = sh.names_tall(a.w, size, 2);
    let room = a.h - names - 50.0;
    let high = if !sh.s.cover { 0.0 } else if alone { room.min(a.w * 1.16) } else { (room * 0.48).min(a.w * 0.9) };
    let wide = (high / 1.16).min(a.w * 0.9);
    let rows = words(sh, (a.w, room - high - 60.0), 88.0);
    let tall = high + 50.0 + names + if alone { 0.0 } else { rows.tall() + 60.0 };
    let top = a.y + (a.h - tall) / 2.0;
    let x = a.x + a.w / 2.0;
    if high > 0.0 {
        let at = Area { x: x - wide / 2.0, y: top, w: wide, h: high };
        sh.shape(Shape::SoftBurst, (x + wide * 0.56, top + high * 0.2), wide * 0.2, 0.0, c.tertiary, 1.0);
        sh.piece(Piece::Cover, at, |sh| {
            for (i, color) in [c.glow, c.primary].into_iter().enumerate() {
                let by = 38.0 - 22.0 * i as f32;
                let _ = write!(sh.svg, r#"<path d="{}" fill="{}"/>"#, arch_path(Area { x: at.x - by, y: at.y - by, w: at.w + by * 2.0, h: at.h + by }), hex(color));
            }
            let id = sh.id();
            let _ = write!(sh.svg, r##"<clipPath id="{id}"><path d="{}"/></clipPath><image x="{}" y="{}" width="{high}" height="{high}" clip-path="url(#{id})" preserveAspectRatio="xMidYMid slice" xlink:href="copertina"/>"##, arch_path(at), x - high / 2.0, at.y);
        });
    }
    let mut y = top + high + if high > 0.0 { 60.0 } else { 0.0 };
    if !alone {
        y += sh.rows(&rows, Area { y, ..a }, 800, c.ink, 1) + 50.0;
    }
    sh.names(Area { y, ..a }, size, 2, (c.ink, c.quiet), 1);
}

/// L'oggetto al centro e i nomi sotto: dà il posto dell'oggetto.
fn object(sh: &mut Sheet, wide: f32, ratio: f32) -> Area {
    let a = sh.a;
    let names = sh.names_tall(a.w, 72.0, 2);
    let gap = if names > 0.0 { 78.0 } else { 0.0 };
    let w = (a.w * wide).min((a.h - names - gap) / ratio);
    let top = a.y + (a.h - w * ratio - gap - names) / 2.0;
    let inks = (sh.c.ink, sh.c.quiet);
    sh.names(Area { y: top + w * ratio + gap, ..a }, 72.0, 2, inks, 1);
    Area { x: a.x + (a.w - w) / 2.0, y: top, w, h: w * ratio }
}

fn printed(sh: &mut Sheet, name: &str, dark: Color, light: Color) {
    let picture = png(&duotone(&sh.face, dark, light).into());
    sh.pictures.insert(name.into(), picture);
}

/// Copertine a ventaglio: quelle dietro sono stampate in un colore.
pub(crate) fn stack(sh: &mut Sheet) {
    let c = sh.c;
    let at = object(sh, 1.0, 0.94);
    printed(sh, "uno", c.deep, c.primary);
    printed(sh, "due", c.on_tertiary, c.tertiary);
    sh.piece(Piece::Cover, at, |sh| {
        let side = at.w * 0.72;
        let (x, y) = at.middle();
        let one = Area { x: x - side / 2.0, y: y - side / 2.0, w: side, h: side };
        for (turn, dx, dy, name) in [(-13.0, -0.13, 0.02, "due"), (12.0, 0.13, 0.03, "uno"), (-2.0, 0.0, 0.0, "copertina")] {
            let one = Area { x: one.x + dx * at.w, y: one.y + dy * at.w, ..one };
            let (x, y) = one.middle();
            sh.within(Transform::from_rotate_at(turn, x, y), |sh| {
                sh.shadow(one, 44.0);
                sh.image(name, one, 44.0);
            });
        }
    });
}

/// La custodia trasparente col disco che esce.
pub(crate) fn cd(sh: &mut Sheet) {
    let c = sh.c;
    let at = object(sh, 1.0, 0.76);
    sh.piece(Piece::Cover, at, |sh| {
        let side = at.h;
        let r = side * 0.46;
        let (x, y) = (at.x + at.w - r, at.y + side / 2.0);
        sh.circle((x, y + 14.0), r * 1.01, [0; 3], 0.3);
        sh.circle((x, y), r, [214, 216, 224], 1.0);
        // I colori dell'arcobaleno, a spicchi leggeri uno di fronte all'altro.
        for (i, color) in [[255, 120, 160], [255, 200, 120], [160, 240, 170], [120, 200, 255], [190, 150, 255]].into_iter().enumerate() {
            for half in [0.0, std::f32::consts::PI] {
                let (from, to) = (-1.1 + i as f32 * 0.24 + half, -0.8 + i as f32 * 0.24 + half);
                let _ = write!(sh.svg, r#"<path d="M{x} {y} L{} {} A{r} {r} 0 0 1 {} {} Z" fill="{}" fill-opacity="0.5"/>"#, x + r * from.cos(), y + r * from.sin(), x + r * to.cos(), y + r * to.sin(), hex(color));
            }
        }
        gleam(sh, (x, y), r);
        sh.ring((x, y), r * 0.985, 3.0, [255; 3], 0.8);
        sh.circle((x, y), r * 0.32, mix(c.primary, [255; 3], 0.2), 1.0);
        sh.ring((x, y), r * 0.32, 3.0, [255; 3], 0.7);
        sh.circle((x, y), r * 0.13, mix(c.low, [0; 3], 0.3), 1.0);
        let case = Area { x: at.x, y: at.y, w: side * 1.03, h: side };
        sh.shadow(case, 10.0);
        sh.rect(case, 10.0, mix(c.deep, [22, 22, 26], 0.7), 1.0);
        // Il dorso della custodia, a righe.
        for i in 0..14 {
            sh.rect(Area { x: case.x + 9.0, y: case.y + side * (0.05 + 0.066 * i as f32), w: side * 0.045, h: side * 0.03 }, 3.0, [255; 3], 0.13);
        }
        let front = Area { x: case.x + side * 0.075, y: case.y + 12.0, w: case.w - side * 0.075 - 12.0, h: side - 24.0 };
        sh.image("copertina", front, 4.0);
        let _ = write!(
            sh.svg,
            r##"<linearGradient id="plastica" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#fff" stop-opacity="0.34"/><stop offset="0.3" stop-color="#fff" stop-opacity="0.05"/><stop offset="0.31" stop-color="#fff" stop-opacity="0"/><stop offset="0.72" stop-color="#fff" stop-opacity="0"/><stop offset="0.73" stop-color="#fff" stop-opacity="0.13"/><stop offset="1" stop-color="#fff" stop-opacity="0.02"/></linearGradient><rect x="{}" y="{}" width="{}" height="{}" rx="10" fill="url(#plastica)" stroke="#fff" stroke-opacity="0.35" stroke-width="3"/>"##,
            case.x, case.y, case.w, case.h
        );
    });
}

/// Una pellicola storta coi fotogrammi della copertina.
pub(crate) fn strip(sh: &mut Sheet) {
    let (a, c) = (sh.a, sh.c);
    sh.fill(c.top);
    sh.shape(Shape::Cookie9, (sh.w * 0.9, sh.h * 0.16), sh.w * 0.36, 0.2, c.glow, 1.0);
    sh.shape(Shape::Flower, (sh.w * 0.06, sh.h * 0.8), sh.w * 0.34, 0.3, c.glow2, 1.0);
    printed(sh, "uno", c.deep, c.primary);
    printed(sh, "due", c.on_tertiary, c.tertiary);
    let names = sh.names_tall(a.w - 96.0, 68.0, 2);
    let story = sh.h > sh.w * 1.3;
    let frame = sh.w * if story { 0.56 } else { 0.4 };
    let (film, step) = (frame * 1.34, frame + 30.0);
    let x = sh.w / 2.0;
    let middle = a.y + (a.h - names) / 2.0 - 20.0;
    let b = Area { x: x - film / 2.0, y: middle - step * 1.5, w: film, h: step * 3.0 };
    sh.piece(Piece::Cover, b, |sh| {
        sh.within(Transform::from_rotate_at(-9.0, x, middle), |sh| {
            let count = (sh.h / step) as i32 + 3;
            let long = Area { x: x - film / 2.0, y: middle - step * count as f32 / 2.0, w: film, h: step * count as f32 };
            sh.shadow(long, 4.0);
            sh.rect(long, 4.0, [17, 16, 19], 1.0);
            for i in -count / 2..=count / 2 {
                let y = middle + step * i as f32;
                let name = ["copertina", "uno", "due"][i.rem_euclid(3) as usize];
                sh.image(name, Area { x: x - frame / 2.0, y: y - frame / 2.0, w: frame, h: frame }, 14.0);
                for k in 0..5 {
                    let hole = y - step / 2.0 + step * (k as f32 + 0.5) / 5.0;
                    for side in [-1.0, 1.0] {
                        sh.rect(Area { x: x + side * (frame / 2.0 + film * 0.063) - 13.0, y: hole - 17.0, w: 26.0, h: 34.0 }, 7.0, c.top, 1.0);
                    }
                }
            }
        });
    });
    if names > 0.0 {
        let low = Area { x: a.x, y: a.y + a.h - names - 72.0, w: a.w, h: names + 72.0 };
        sh.plate(low, 48.0, c.container, 1.0);
        sh.names(Area { x: low.x + 48.0, y: low.y + 32.0, w: low.w - 96.0, h: names }, 68.0, 2, (c.on_container, mix(c.on_container, c.container, 0.25)), 0);
    }
}
