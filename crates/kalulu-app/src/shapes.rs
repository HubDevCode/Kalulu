//! Le forme di Material 3: gli artisti, la copertina del brano in ascolto e l'indicatore di caricamento.
//! Ogni forma è un raggio che cambia con l'angolo, così si passa dall'una all'altra mescolando i raggi.

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    Cookie(f32, f32),
    Clover,
    Bun,
    Puffy,
    Pentagon,
    Pill,
    Oval,
}

use Shape::*;

const SUNNY: Shape = Cookie(8.0, 0.085);
/// Le stesse di Meld, nello stesso ordine.
const ARTISTS: [Shape; 9] =
    [SUNNY, Cookie(4.0, 0.1), Cookie(6.0, 0.075), Cookie(7.0, 0.065), Cookie(9.0, 0.05), Cookie(12.0, 0.035), Clover, Puffy, Bun];
/// Le tappe dell'indicatore di caricamento di Material 3.
const LOADING: [Shape; 7] = [Cookie(10.0, 0.09), Cookie(9.0, 0.05), Pentagon, Pill, SUNNY, Cookie(4.0, 0.1), Oval];
const STEP_MS: f32 = 650.0;
const POINTS: usize = 96;
/// Quanti pixel di copertine ritagliate si tengono: 64 MB.
const KEPT: usize = 16 << 20;

fn radius(shape: Shape, angle: f32) -> f32 {
    let oval = |wide: f32, tall: f32| 1.0 / (angle.cos() / wide).hypot(angle.sin() / tall);
    match shape {
        Cookie(sides, depth) => 1.0 - depth + depth * (sides * angle).cos(),
        Clover => 0.8 + 0.2 * (4.0 * angle).cos().abs().sqrt(),
        Puffy => oval(1.0, 0.86) * (0.95 + 0.05 * (12.0 * angle).cos()),
        // Due panini sovrapposti: un quadrato morbido stretto a metà.
        Bun => {
            let square = (angle.cos().abs().powi(5) + angle.sin().abs().powi(5)).powf(-0.2);
            0.97 * square * (1.0 - 0.14 * (-(angle.sin() / 0.16).powi(2)).exp())
        }
        Pentagon => {
            let part = TAU / 5.0;
            let edge = (part / 2.0).cos() / ((angle + PI / 2.0).rem_euclid(part) - part / 2.0).cos();
            0.35 + 0.65 * edge
        }
        Pill => {
            let turned = angle - PI / 4.0;
            let (c, s) = (turned.cos().abs(), turned.sin().abs());
            // Un rettangolo con le estremità tonde: metà lunghezza 1, metà altezza 0.62.
            let side = 0.62 / s.max(1e-4);
            if side * c <= 0.38 { side } else { 0.38 * c + (0.62f32.powi(2) - (0.38 * s).powi(2)).max(0.0).sqrt() }
        }
        Oval => {
            let turned = angle + PI / 4.0;
            1.0 / turned.cos().hypot(turned.sin() / 0.7)
        }
    }
}

fn seed(id: &str) -> usize {
    id.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b.into())) & 0x7fff_ffff
}

/// La forma di un artista e di quanto è girata.
fn of(id: &str) -> (Shape, f32) {
    let seed = seed(id);
    (ARTISTS[seed % ARTISTS.len()], ((seed / ARTISTS.len()) % 8) as f32 * PI / 4.0)
}

fn path(center: f32, turn: f32, radius: impl Fn(f32) -> f32) -> String {
    use std::fmt::Write;
    let mut path = String::with_capacity(POINTS * 14);
    for i in 0..POINTS {
        let angle = i as f32 / POINTS as f32 * TAU;
        let r = radius(angle);
        let (x, y) = (center + r * (angle + turn).cos(), center + r * (angle + turn).sin());
        let _ = write!(path, "{} {x:.2} {y:.2} ", if i == 0 { 'M' } else { 'L' });
    }
    path + "Z"
}

/// La sagoma di un artista in un quadrato di 100 unità.
pub fn outline(id: &str) -> String {
    let (shape, turn) = of(id);
    path(50.0, turn, |a| 49.0 * radius(shape, a))
}

/// L'indicatore di caricamento dopo `time` millisecondi, in un quadrato di 48 unità.
pub fn loading(time: f32) -> String {
    melting(time, 1.0)
}

/// La stessa che nasce da un cerchio: `much` va da 0, tondo, a 1.
pub fn melting(time: f32, much: f32) -> String {
    let step = (time / STEP_MS).max(0.0);
    let (now, part) = (step.floor() as usize, step.fract());
    // Arriva un po' oltre e torna, come la molla di Material.
    let (t, over) = ((part * 1.35).min(1.0) - 1.0, 1.2);
    let blend = 1.0 + (over + 1.0) * t.powi(3) + over * t.powi(2);
    let (from, to) = (LOADING[now % LOADING.len()], LOADING[(now + 1) % LOADING.len()]);
    let turn = (now as f32 + blend) * PI / 2.0 + time / 4_666.0 * TAU;
    path(24.0, turn % TAU, |a| 19.0 * (1.0 - much + much * (radius(from, a) * (1.0 - blend) + radius(to, a) * blend)))
}

/// Quanto di un punto sta dentro alla forma, da 0 a 1, coi bordi lisci.
fn inside(shape: Shape, turn: f32, x: f32, y: f32, half: f32) -> f32 {
    let far = x.hypot(y);
    if far < half * 0.6 {
        return 1.0;
    }
    ((half - 0.5) * radius(shape, y.atan2(x) - turn) - far + 0.5).clamp(0.0, 1.0)
}

fn cut(cover: &Image, side: u32, shape: Shape, turn: f32) -> Option<Image> {
    let from = cover.to_rgba8()?;
    let (wide, tall) = (from.width(), from.height());
    let square = wide.min(tall);
    if square == 0 {
        return None;
    }
    let side = side.min(square);
    let (left, top) = ((wide - square) / 2, (tall - square) / 2);
    let pixels = from.as_slice();
    let mut cut = SharedPixelBuffer::<Rgba8Pixel>::new(side, side);
    let half = side as f32 / 2.0;
    for (i, to) in cut.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (i as u32 % side, i as u32 / side);
        let part = inside(shape, turn, x as f32 + 0.5 - half, y as f32 + 0.5 - half, half);
        let (fx, fy) = (left + (x * 2 + 1) * square / (side * 2), top + (y * 2 + 1) * square / (side * 2));
        let p = pixels[(fy * wide + fx) as usize];
        *to = Rgba8Pixel { a: (f32::from(p.a) * part) as u8, ..p };
    }
    Some(Image::from_rgba8(cut))
}

thread_local! {
    static CUT: RefCell<HashMap<(String, u32), Image>> = RefCell::default();
}

/// La copertina di un artista ritagliata nella sua forma, alla misura che ha: rimpicciolirla qui la sgrana.
pub fn artist(cover: Image, id: &str) -> Image {
    shaped(cover, id, u32::MAX)
}

/// La stessa per i ritratti grandi.
pub fn portrait(cover: Image, id: &str) -> Image {
    shaped(cover, id, 420)
}

fn shaped(cover: Image, id: &str, side: u32) -> Image {
    let key = (id.to_owned(), cover.size().width.min(side));
    if let Some(ready) = CUT.with_borrow(|c| c.get(&key).cloned()) {
        return ready;
    }
    let (shape, turn) = of(id);
    let Some(ready) = cut(&cover, side, shape, turn) else { return cover };
    CUT.with_borrow_mut(|c| {
        let pixels = |i: &Image| (i.size().width * i.size().height) as usize;
        if c.values().map(pixels).sum::<usize>() + pixels(&ready) > KEPT {
            c.clear();
        }
        c.insert(key, ready.clone());
    });
    ready
}

thread_local! {
    static FRAMED: RefCell<Vec<(Image, u32, Image)>> = RefCell::default();
}

/// La copertina con gli angoli tondi già tagliati: inclinata si disegna come un'immagine sola, senza ritagli.
/// Attorno resta un filo vuoto, così i bordi storti sono lisci.
pub fn framed(cover: Image, round: f32) -> Image {
    let step = (round.clamp(0.0, 0.5) * 100.0).round() as u32;
    FRAMED.with_borrow_mut(|all| {
        if let Some(one) = all.iter().find(|f| f.0 == cover && f.1 == step) {
            return one.2.clone();
        }
        let Some(from) = cover.to_rgba8() else { return cover };
        let (wide, tall) = (from.width(), from.height());
        let side = wide.min(tall);
        if side < 8 {
            return cover;
        }
        let (left, top) = ((wide - side) / 2, (tall - side) / 2);
        let mut cut = SharedPixelBuffer::<Rgba8Pixel>::new(side, side);
        let half = side as f32 / 2.0;
        let corner = (step as f32 / 100.0 * side as f32).min(half - 1.5);
        let pixels = from.as_slice();
        for (y, line) in cut.make_mut_slice().chunks_exact_mut(side as usize).enumerate() {
            let start = ((top + y as u32) * wide + left) as usize;
            line.copy_from_slice(&pixels[start..start + side as usize]);
            let down = (y as f32 + 0.5 - half).abs() - (half - 1.5 - corner);
            let near = |x: usize| {
                let across = (x as f32 + 0.5 - half).abs() - (half - 1.5 - corner);
                corner - across.max(0.0).hypot(down.max(0.0)) - across.max(down).min(0.0) + 0.5
            };
            let edge = if down > 0.0 { side as usize / 2 } else { 3 };
            for x in (0..edge).chain(side as usize - edge..side as usize) {
                line[x].a = (f32::from(line[x].a) * near(x).clamp(0.0, 1.0)) as u8;
            }
        }
        let ready = Image::from_rgba8(cut);
        // Il raggio cambia mentre si ingrandisce: si tengono solo le ultime.
        if all.len() >= 6 {
            all.remove(0);
        }
        all.push((cover, step, ready.clone()));
        ready
    })
}

/// Un biscotto a nove punte torna uguale ogni 40 gradi: bastano questi disegni, un grado l'uno.
const TURN: usize = 40;

/// Una copertina con i suoi ritagli già fatti.
struct Spin {
    cover: Image,
    ready: Vec<Option<Image>>,
}

thread_local! {
    static SPINS: RefCell<Vec<Spin>> = RefCell::default();
}

/// La copertina del brano in ascolto: la forma gira, l'immagine resta dritta. Ogni posizione si ritaglia una
/// volta sola: rifarla a ogni passo si vedeva come piccoli scatti in tutta l'app.
pub fn spinning(cover: Image, degrees: f32) -> Image {
    let step = degrees.rem_euclid(TURN as f32) as usize % TURN;
    SPINS.with_borrow_mut(|spins| {
        let at = spins.iter().position(|s| s.cover == cover).unwrap_or_else(|| {
            // Quella di prima serve ancora mentre una scivola via e l'altra entra.
            if spins.len() >= 3 {
                spins.remove(0);
            }
            spins.push(Spin { cover: cover.clone(), ready: vec![None; TURN] });
            spins.len() - 1
        });
        let one = &mut spins[at].ready[step];
        if one.is_none() {
            *one = cut(&cover, 132, Cookie(9.0, 0.05), (step as f32).to_radians());
        }
        one.clone().unwrap_or(cover)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_stays_in_its_square() {
        for shape in ARTISTS.into_iter().chain(LOADING) {
            for i in 0..720 {
                let r = radius(shape, i as f32 / 720.0 * TAU);
                assert!((0.55..=1.2).contains(&r), "{shape:?} {i} {r}");
            }
        }
    }

    #[test]
    fn a_cut_cover_is_clear_at_the_corners_and_full_in_the_middle() {
        let mut full = SharedPixelBuffer::<Rgba8Pixel>::new(60, 40);
        full.make_mut_slice().fill(Rgba8Pixel { r: 9, g: 9, b: 9, a: 255 });
        let ready = cut(&Image::from_rgba8(full), 40, Cookie(9.0, 0.05), 0.0).unwrap().to_rgba8().unwrap();
        let alpha = |x: usize, y: usize| ready.as_slice()[y * 40 + x].a;
        assert_eq!((ready.width(), alpha(0, 0), alpha(39, 39), alpha(20, 20)), (40, 0, 0, 255));
        assert_eq!(artist(Image::default(), "a").size().width, 0);
        // Resta della misura che ha: prima scendeva a 168 e si ingrandiva.
        assert_eq!(artist(Image::from_rgba8(SharedPixelBuffer::new(480, 480)), "a").size().width, 480);
    }

    #[test]
    fn a_spinning_cover_is_cut_once_for_each_step() {
        let mut full = SharedPixelBuffer::<Rgba8Pixel>::new(60, 60);
        full.make_mut_slice().fill(Rgba8Pixel { r: 9, g: 9, b: 9, a: 255 });
        let cover = Image::from_rgba8(full);
        let first = spinning(cover.clone(), 3.2);
        // Lo stesso punto del giro, e quello dopo quaranta gradi.
        assert_eq!(first, spinning(cover.clone(), 3.9));
        assert_eq!(first, spinning(cover.clone(), 43.5));
        assert_ne!(first, spinning(cover.clone(), 20.0));
        SPINS.with_borrow(|s| assert_eq!((s.len(), s[0].ready.iter().flatten().count()), (1, 2)));
    }

    #[test]
    fn the_loader_moves_and_the_same_artist_keeps_its_shape() {
        assert_ne!(loading(0.0), loading(300.0));
        assert_eq!(outline("UC1"), outline("UC1"));
    }
}
