//! Il coniglio di Kalulu disegnato a tratti, così si può muovere: respira quando aspetta, tende le
//! orecchie quando ascolta e, mentre cerca, le orecchie girano come antenne e le note gli corrono attorno.

use std::fmt::Write;

/// L'asse attorno a cui il coniglio è uguale dalle due parti.
const AXIS: f32 = 330.0;

const EAR: &str = "M 287 275 L 279 200 Q 252 110 208 89 C 186 79 178 92 179 122 C 181 180 206 240 246 300";
const BAND: &str = "M 287 275 Q 330 260 373 275";
const ARC: &str = "M 190 312 C 205 225 270 203 330 203 C 390 203 455 225 470 312";
const CUP: &str = "M 206 309 L 192 309 Q 163 311 161 342 L 161 376 Q 163 407 192 410 L 208 410";
const PAD: &str = "M 198 320 Q 202 304 216 304 Q 232 306 234 318 Q 217 345 213 385 L 214 412 L 198 412 Z";
const FACE: &str = "M 246 300 Q 212 345 207 405 C 200 452 226 484 262 497";
const SHOULDER: &str = "M 238 492 Q 206 522 195 575";
const MOUTH: &str = "M 287 442 Q 298 458 313 458 Q 330 456 330 430";
const NOSE: &str = "M 309 407 Q 330 401 351 407 Q 354 414 346 421 L 330 435 L 314 421 Q 306 414 309 407 Z";
const EYE: &str = "M 258 374 Q 279 394 300 374";
const NOTE: &str = "M 550 362 L 550 283 Q 556 302 574 309 Q 590 324 573 342";
const BALL: &str = "M 519 365 C 519 353 531 346 541 349 C 552 352 555 361 551 370 C 547 378 536 382 527 378 C 521 375 519 370 519 365 Z";
/// Il centro della nota e la sua orbita quando gira.
const NOTE_AT: (f32, f32) = (552.0, 328.0);
const ORBIT: (f32, f32) = (330.0, 322.0);

type Move<'a> = &'a dyn Fn(f32, f32) -> (f32, f32);

fn put(out: &mut String, shape: &str, place: Move) {
    let mut words = shape.split_ascii_whitespace();
    while let Some(word) = words.next() {
        match word.parse::<f32>() {
            Ok(x) => {
                let y = words.next().and_then(|y| y.parse().ok()).unwrap_or(0.0);
                let (x, y) = place(x, y);
                let _ = write!(out, "{x:.1} {y:.1} ");
            }
            Err(_) => {
                out.push_str(word);
                out.push(' ');
            }
        }
    }
}

fn turn((x, y): (f32, f32), (cx, cy): (f32, f32), angle: f32, size: f32) -> (f32, f32) {
    let ((s, c), dx, dy) = (angle.sin_cos(), (x - cx) * size, (y - cy) * size);
    (cx + dx * c - dy * s, cy + dx * s + dy * c)
}

/// I tratti (`solid` falso) o le parti piene. `time` in secondi, `search` quanto sta cercando e `loud`
/// quanto è forte ciò che sente, da 0 a 1. Il disegno sta in un quadrato di 560 unità che parte da 50.
pub fn draw(solid: bool, time: f32, search: f32, loud: f32) -> String {
    let beat = (time * (1.8 + 4.2 * search)).sin();
    // Ogni tanto, da fermo, un orecchio si scuote.
    let twitch = {
        let t = time % 4.5;
        if t < 0.5 { (t * 38.0).sin() * (1.0 - t * 2.0) * 0.09 } else { 0.0 }
    };
    let tilt = beat * (0.012 + 0.035 * search);
    let lift = -beat.abs() * (3.0 + 8.0 * search) - loud * 10.0;
    let body = |x: f32, y: f32| turn((x, y + lift), (AXIS, 560.0), tilt, 1.0);
    let ear = |x: f32, y: f32, side: f32| {
        let swing = search * 0.2 * (time * 6.0 + side).sin() - loud * 0.08 + if side > 0.0 { twitch } else { 0.0 };
        // Si piega dalla punta: la base resta attaccata.
        let bend = ((285.0 - y) / 200.0).clamp(0.0, 1.0);
        turn((x, y), (262.0, 285.0), swing * bend, 1.0 + loud * 0.12 * bend)
    };
    let left: Move = &|x, y| body(x, y);
    let right: Move = &|x, y| body(2.0 * AXIS - x, y);
    let mut out = String::new();
    if solid {
        for side in [left, right] {
            put(&mut out, PAD, side);
        }
        put(&mut out, NOSE, left);
        // Cercando apre gli occhi e si guarda attorno.
        if search > 0.05 {
            for x in [279.0, 381.0] {
                let (x, y) = body(x + (time * 2.6).sin() * 7.0 * search, 376.0);
                let (w, h) = (9.0, 13.0 * search);
                let _ = write!(out, "M {:.1} {y:.1} A {w} {h:.1} 0 1 0 {:.1} {y:.1} A {w} {h:.1} 0 1 0 {:.1} {y:.1} Z ", x - w, x + w, x - w);
            }
        }
    } else {
        put(&mut out, EAR, &|x, y| { let (x, y) = ear(x, y, 0.0); body(x, y) });
        put(&mut out, EAR, &|x, y| { let (x, y) = ear(x, y, 1.9); body(2.0 * AXIS - x, y) });
        for shape in [BAND, ARC] {
            put(&mut out, shape, left);
        }
        for shape in [CUP, FACE, MOUTH] {
            put(&mut out, shape, left);
            put(&mut out, shape, right);
        }
        if search < 0.5 {
            put(&mut out, EYE, left);
            put(&mut out, EYE, right);
        }
        // Le spalle restano ferme: dondola la testa.
        put(&mut out, SHOULDER, &|x, y| (x, y));
        put(&mut out, SHOULDER, &|x, y| (2.0 * AXIS - x, y));
    }
    // La nota salta accanto al coniglio; cercando diventano tre e gli girano attorno.
    for i in 0..3 {
        let size = if i == 0 { 1.0 } else { search };
        if size < 0.05 {
            continue;
        }
        let angle = time * 2.4 + i as f32 * std::f32::consts::TAU / 3.0;
        let round = (ORBIT.0 + angle.cos() * 292.0, ORBIT.1 + angle.sin() * 292.0);
        let home = (NOTE_AT.0, NOTE_AT.1 - (time * 2.2).sin().abs() * 8.0 - loud * 46.0);
        let at = (home.0 + (round.0 - home.0) * search, home.1 + (round.1 - home.1) * search);
        let lean = (time * 2.2 + i as f32).sin() * (0.06 + 0.12 * search + loud * 0.2);
        let shape = if solid { BALL } else { NOTE };
        put(&mut out, shape, &|x, y| {
            let (x, y) = turn((x, y), NOTE_AT, lean, size * (1.0 - 0.2 * search));
            (x + at.0 - NOTE_AT.0, y + at.1 - NOTE_AT.1)
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(path: &str) -> Vec<f32> {
        path.split_ascii_whitespace().filter_map(|w| w.parse().ok()).collect()
    }

    #[test]
    fn it_always_stays_in_its_square() {
        for i in 0..400 {
            for (search, loud) in [(0.0, 0.0), (0.0, 1.0), (0.5, 0.0), (1.0, 0.0)] {
                let all = numbers(&draw(false, i as f32 * 0.05, search, loud));
                assert!(all.iter().all(|n| (-20.0..=680.0).contains(n)), "{i} {search} {loud}");
            }
        }
    }

    #[test]
    fn searching_opens_the_eyes_and_makes_more_notes() {
        assert!(draw(true, 1.0, 1.0, 0.0).contains('A') && !draw(true, 1.0, 0.0, 0.0).contains('A'));
        assert!(draw(false, 1.0, 1.0, 0.0).matches('M').count() > draw(false, 1.0, 0.0, 0.0).matches('M').count() - 2);
    }

    /// Scrive i disegni per guardarli: `cargo test -- --ignored bunny_pictures`.
    #[test]
    #[ignore]
    fn bunny_pictures() {
        let dir = std::env::var("DISEGNI").expect("cartella");
        for (i, (time, search, loud)) in [(0.0, 0.0, 0.0), (1.0, 0.0, 0.8), (1.1, 1.0, 0.0), (1.5, 1.0, 0.0)].into_iter().enumerate() {
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="420" height="420" viewBox="50 50 560 560"><rect x="50" y="50" width="560" height="560" fill="#7a5af0"/><path d="{}" fill="none" stroke="#fff" stroke-width="17" stroke-linecap="round" stroke-linejoin="round"/><path d="{}" fill="#fff"/></svg>"##,
                draw(false, time, search, loud),
                draw(true, time, search, loud)
            );
            std::fs::write(format!("{dir}/coniglio{i}.svg"), svg).unwrap();
        }
    }
}
