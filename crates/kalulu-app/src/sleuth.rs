//! Il coniglio investigatore: gli cade in testa il cappello, guarda di qua e di là con la lente e, non
//! trovando niente, abbassa le orecchie e fa no con la testa finché non si chiude la pagina.

use crate::bunny::{ARC, AXIS, BAND, CUP, EAR, FACE, Move, NOSE, PAD, SHOULDER, hump, limb, part, put, turn};
use std::f32::consts::{PI, TAU};
use std::fmt::Write;

/// Quando smette di cercare.
const GIVES_UP: f32 = 5.0;

const DOME: &str = "M 226 262 C 226 176 280 134 330 134 C 380 134 434 176 434 262 Q 330 226 226 262 Z";
const BRIM: &str = "M 206 268 Q 330 206 454 268 Q 462 288 440 290 Q 330 250 220 290 Q 198 288 206 268 Z";
const FLAP: &str = "M 242 216 Q 270 176 316 150";
const BOW: &str = "M 330 136 Q 292 96 282 120 Q 280 144 330 136";
const SEAM: &str = "M 330 160 L 330 222";
const SMILE: &str = "M 300 452 Q 314 462 330 454 Q 346 446 360 454";
const FROWN: &str = "M 292 472 Q 330 436 368 472";
const LIP: &str = "M 330 432 L 330 446";
const ASK: &str = "M -26 -30 C -26 -66 28 -66 28 -30 C 28 -6 0 -8 0 18";

/// Come sta in un istante.
#[derive(Clone, Copy)]
struct Pose {
    /// Dove è girata la testa, da -1 a 1.
    aim: f32,
    lift: f32,
    tall: f32,
    tilt: f32,
    ears: f32,
    sad: f32,
    /// Quanto manca al cappello per arrivare in testa.
    hat: f32,
    lens: (f32, f32),
    /// Quanto è grande la lente: spunta quando il cappello è a posto, e deluso la mette via.
    glass: f32,
    blink: f32,
}

fn pose(t: f32) -> Pose {
    let seeking = part(t, 0.7, 1.2) - part(t, GIVES_UP - 0.4, GIVES_UP + 0.1);
    let sad = part(t, GIVES_UP + 0.1, GIVES_UP + 0.9);
    // Ai lati si ferma un attimo a guardare.
    let side = ((t - 1.0).max(0.0) * TAU / 2.6).sin();
    let look = side * (3.0 - side * side) / 2.0 * seeking;
    let no = ((t - GIVES_UP - 0.9).max(0.0) * TAU / 2.5).sin() * sad;
    let sigh = (t * TAU / 5.0).sin() * sad;
    let land = hump(t, 0.4, 0.62);
    let raised = part(t, 0.55, 1.0) * (1.0 - sad);
    let up = (AXIS + 108.0 * look, 372.0 + 8.0 * (t * 3.1).sin());
    let low = (478.0, 530.0);
    Pose {
        aim: look + 0.85 * no,
        lift: 12.0 * sad + 5.0 * sigh - 5.0 * (t * 4.8).sin().abs() * seeking,
        tall: 1.0 - 0.09 * land - 0.03 * sad + 0.012 * sigh,
        tilt: 0.05 * look + 0.035 * no,
        ears: 0.12 * land + 0.05 * (t * 4.8).sin() * seeking - sad * (1.5 + 0.05 * sigh),
        sad,
        hat: 1.0 - (t / 0.42).clamp(0.0, 1.0).powi(2),
        lens: (low.0 + (up.0 - low.0) * raised, low.1 + (up.1 - low.1) * raised),
        glass: part(t, 0.5, 0.85) * (1.0 - part(t, GIVES_UP, GIVES_UP + 0.45)),
        blink: hump(t % 2.6, 0.9, 1.06),
    }
}

fn oval(out: &mut String, (x, y): (f32, f32), w: f32, h: f32) {
    let _ = write!(out, "M {:.1} {y:.1} A {w:.1} {h:.1} 0 1 0 {:.1} {y:.1} A {w:.1} {h:.1} 0 1 0 {:.1} {y:.1} Z ", x - w, x + w, x - w);
}

/// Gli strati, dal fondo: 0 tratti del coniglio, 1 le sue parti piene, 2 ciò che cappello e lente coprono,
/// da riempire col colore del fondo, 3 i loro tratti, 4 le loro parti piene. Il disegno sta nel quadrato di
/// 1140 unità che parte da -240, -360.
pub fn draw(layer: i32, time: f32) -> String {
    let p = pose(time);
    let body = |x: f32, y: f32| turn((AXIS + (x - AXIS) * (2.0 - p.tall), 575.0 + (y - 575.0) * p.tall + p.lift), (AXIS, 575.0), p.tilt, 1.0);
    // Girandosi il muso va da una parte e la nuca, poco, dall'altra: sembra una testa vera.
    let muzzle = 27.0 * p.aim;
    let face = |x: f32, y: f32| body(x + muzzle, y + 6.0 * p.sad);
    let nape = |x: f32, y: f32| body(x - 7.0 * p.aim, y);
    let left: Move = &|x, y| nape(x, y);
    let right: Move = &|x, y| nape(2.0 * AXIS - x, y);
    let ear = |x: f32, y: f32| {
        let bend = ((290.0 - y) / 200.0).clamp(0.0, 1.0);
        turn((x, y), (262.0, 285.0), p.ears * bend.powf(0.7), 1.0)
    };
    let hat = |x: f32, y: f32| {
        let (x, y) = turn((x, y), (AXIS, 262.0), 0.5 * p.hat, 1.0);
        let (x, y) = nape(x + 14.0 * p.aim, y);
        (x, y - 330.0 * p.hat)
    };
    let hats: [Move; 2] = [&|x, y| hat(x, y), &|x, y| hat(2.0 * AXIS - x, y)];
    // La lente, il manico e la zampa che lo tiene.
    let lean = 1.0 - 0.22 * p.aim * (1.0 - p.sad) + 0.15 * p.sad;
    let (dx, dy) = (lean.cos(), lean.sin());
    let along = |far: f32| (p.lens.0 + dx * far * p.glass, p.lens.1 + dy * far * p.glass);
    let paw = along(146.0);
    let arm = |out: &mut String| {
        let from = (440.0f32, 566.0f32);
        // Il gomito sta sempre in basso, anche quando la lente passa dall'altra parte.
        let elbow = ((from.0 + paw.0) / 2.0 + 34.0 * p.glass, from.1.max(paw.1) + 26.0 * p.glass);
        limb(out, from, elbow, paw, (28.0 * p.glass, 32.0 * p.glass));
    };
    let mut out = String::new();
    match layer {
        0 => {
            put(&mut out, EAR, &|x, y| { let (x, y) = ear(x, y); nape(x, y) });
            put(&mut out, EAR, &|x, y| { let (x, y) = ear(x, y); nape(2.0 * AXIS - x, y) });
            for shape in [BAND, ARC] {
                put(&mut out, shape, left);
            }
            for shape in [CUP, FACE] {
                put(&mut out, shape, left);
                put(&mut out, shape, right);
            }
            put(&mut out, SHOULDER, &|x, y| (x, y));
            put(&mut out, SHOULDER, &|x, y| (2.0 * AXIS - x, y));
            put(&mut out, LIP, &face);
            // La bocca passa dal dubbio alla delusione senza scatti.
            let mouths = [SMILE, FROWN].map(|m| m.split_ascii_whitespace().filter_map(|w| w.parse::<f32>().ok()).collect::<Vec<_>>());
            let point = |i: usize| {
                let one = |all: &[f32]| if all.len() == 6 { [all[0], all[1], (all[0] + all[2]) / 2.0, (all[1] + all[3]) / 2.0, (all[0] + 2.0 * all[2] + all[4]) / 4.0, (all[1] + 2.0 * all[3] + all[5]) / 4.0, (all[2] + all[4]) / 2.0, (all[3] + all[5]) / 2.0, all[4], all[5]] } else { std::array::from_fn(|k| all[k]) };
                let (a, b) = (one(&mouths[0]), one(&mouths[1]));
                face(a[i * 2] + (b[i * 2] - a[i * 2]) * p.sad, a[i * 2 + 1] + (b[i * 2 + 1] - a[i * 2 + 1]) * p.sad)
            };
            let m: [(f32, f32); 5] = std::array::from_fn(point);
            let _ = write!(out, "M {:.1} {:.1} Q {:.1} {:.1} {:.1} {:.1} Q {:.1} {:.1} {:.1} {:.1} ", m[0].0, m[0].1, m[1].0, m[1].1, m[2].0, m[2].1, m[3].0, m[3].1, m[4].0, m[4].1);
            // Le sopracciglia: alzate per la domanda, poi giù ai lati.
            for side in [-1.0f32, 1.0] {
                let up = 10.0 * (0.5 + 0.5 * side * p.aim) * (1.0 - p.sad);
                let (a, b) = (face(AXIS + side * 74.0, 342.0 - up + 14.0 * p.sad), face(AXIS + side * 34.0, 338.0 - up - 8.0 * p.sad));
                let _ = write!(out, "M {:.1} {:.1} L {:.1} {:.1} ", a.0, a.1, b.0, b.1);
            }
        }
        1 => {
            put(&mut out, PAD, left);
            put(&mut out, PAD, right);
            put(&mut out, NOSE, &face);
            for x in [279.0, 381.0] {
                let eye = face(x + 7.0 * p.aim, 382.0 + 7.0 * p.sad);
                oval(&mut out, eye, 10.0, (15.0 - 4.0 * p.sad) * (1.0 - 0.9 * p.blink));
            }
        }
        // Prima di cadere il cappello non c'è.
        2 | 3 if time <= 0.0 => {}
        2 => {
            put(&mut out, DOME, hats[0]);
            put(&mut out, BRIM, hats[0]);
            oval(&mut out, p.lens, 66.0 * p.glass, 66.0 * p.glass);
if p.glass > 0.05 {
                arm(&mut out);
            }
        }
        3 => {
            for shape in [DOME, BRIM, SEAM] {
                put(&mut out, shape, hats[0]);
            }
            for hat in hats {
                put(&mut out, FLAP, hat);
                put(&mut out, BOW, hat);
            }
            if p.glass < 0.05 {
                return out;
            }
            oval(&mut out, p.lens, 66.0 * p.glass, 66.0 * p.glass);
            let (a, b) = (along(74.0), along(116.0));
            let _ = write!(out, "M {:.1} {:.1} L {:.1} {:.1} ", a.0, a.1, b.0, b.1);
            arm(&mut out);
            // Il riflesso sul vetro.
            let shine = |a: f32| (p.lens.0 + 42.0 * p.glass * a.cos(), p.lens.1 + 42.0 * p.glass * a.sin());
            let (a, b, r) = (shine(PI * 1.08), shine(PI * 1.38), 42.0 * p.glass);
            let _ = write!(out, "M {:.1} {:.1} A {r:.1} {r:.1} 0 0 1 {:.1} {:.1} ", a.0, a.1, b.0, b.1);
            // Di lato si chiede dove sia.
            for side in [-1.0f32, 1.0] {
                let size = part(p.aim * side, 0.55, 0.95) * (1.0 - p.sad);
                if size > 0.05 {
                    put(&mut out, ASK, &|x, y| (AXIS + side * 232.0 + x * size, 168.0 + y * size));
                }
            }
        }
        _ => {
            // Dietro alla lente un occhio diventa enorme.
            let near = part(372.0 + 90.0 - p.lens.1, 0.0, 60.0) * p.glass;
            if near > 0.05 {
                oval(&mut out, (p.lens.0 + 10.0 * p.aim, p.lens.1 + 6.0), 19.0 * near, 28.0 * near * (1.0 - 0.9 * p.blink));
            }
            for side in [-1.0f32, 1.0] {
                let size = part(p.aim * side, 0.55, 0.95) * (1.0 - p.sad);
                if size > 0.05 {
                    oval(&mut out, (AXIS + side * 232.0, 168.0 + 50.0 * size), 11.0 * size, 11.0 * size);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_in_its_square_and_never_jerks() {
        let mut before: Option<Pose> = None;
        for i in 0..1800 {
            let time = i as f32 / 60.0;
            for layer in 0..5 {
                let path = draw(layer, time);
                let words: Vec<&str> = path.split_ascii_whitespace().collect();
                let points = words.windows(3).filter(|w| w[0] == "M" || w[0] == "L").flat_map(|w| [w[1], w[2]]).map(|n| n.parse::<f32>().unwrap());
                assert!(points.into_iter().all(|n| (-260.0..=780.0).contains(&n)), "{layer} {time}");
            }
            let now = pose(time);
            if let Some(b) = before {
                assert!((now.aim - b.aim).abs() < 0.08 && (now.ears - b.ears).abs() < 0.08 && (now.lens.0 - b.lens.0).hypot(now.lens.1 - b.lens.1) < 26.0, "salto a {time}");
            }
            before = Some(now);
        }
    }

    #[test]
    fn it_ends_up_sad_and_keeps_shaking_its_head() {
        assert!(pose(2.0).sad == 0.0 && pose(GIVES_UP + 2.0).sad == 1.0);
        let later: Vec<f32> = (0..60).map(|i| pose(60.0 + i as f32 * 0.05).aim).collect();
        assert!(later.iter().any(|a| *a > 0.7) && later.iter().any(|a| *a < -0.7));
    }
}
