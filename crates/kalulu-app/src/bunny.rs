//! Il coniglio di Kalulu disegnato a tratti, così si può muovere: respira quando aspetta, tende le
//! orecchie quando ascolta e, mentre cerca, le orecchie girano come antenne e le note gli corrono attorno.

use std::fmt::Write;

/// L'asse attorno a cui il coniglio è uguale dalle due parti.
pub(crate) const AXIS: f32 = 330.0;

pub(crate) const EAR: &str = "M 287 275 L 279 200 Q 252 110 208 89 C 186 79 178 92 179 122 C 181 180 206 240 246 300";
pub(crate) const BAND: &str = "M 287 275 Q 330 260 373 275";
pub(crate) const ARC: &str = "M 190 312 C 205 225 270 203 330 203 C 390 203 455 225 470 312";
pub(crate) const CUP: &str = "M 206 309 L 192 309 Q 163 311 161 342 L 161 376 Q 163 407 192 410 L 208 410";
pub(crate) const PAD: &str = "M 198 320 Q 202 304 216 304 Q 232 306 234 318 Q 217 345 213 385 L 214 412 L 198 412 Z";
pub(crate) const FACE: &str = "M 246 300 Q 212 345 207 405 C 200 452 226 484 262 497";
pub(crate) const SHOULDER: &str = "M 238 492 Q 206 522 195 575";
pub(crate) const MOUTH: &str = "M 287 442 Q 298 458 313 458 Q 330 456 330 430";
pub(crate) const NOSE: &str = "M 309 407 Q 330 401 351 407 Q 354 414 346 421 L 330 435 L 314 421 Q 306 414 309 407 Z";
pub(crate) const EYE: &str = "M 258 374 Q 279 394 300 374";
const NOTE: &str = "M 550 362 L 550 283 Q 556 302 574 309 Q 590 324 573 342";
const BALL: &str = "M 519 365 C 519 353 531 346 541 349 C 552 352 555 361 551 370 C 547 378 536 382 527 378 C 521 375 519 370 519 365 Z";
/// Il centro della nota e la sua orbita quando gira.
const NOTE_AT: (f32, f32) = (552.0, 328.0);
const ORBIT: (f32, f32) = (330.0, 322.0);

pub(crate) type Move<'a> = &'a dyn Fn(f32, f32) -> (f32, f32);

pub(crate) fn put(out: &mut String, shape: &str, place: Move) {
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

pub(crate) fn turn((x, y): (f32, f32), (cx, cy): (f32, f32), angle: f32, size: f32) -> (f32, f32) {
    let ((s, c), dx, dy) = (angle.sin_cos(), (x - cx) * size, (y - cy) * size);
    (cx + dx * c - dy * s, cy + dx * s + dy * c)
}

/// Un braccio pieno: due linee che partono dalla spalla e si chiudono tonde attorno alla zampa. `wide` è
/// la metà della larghezza, alla spalla e alla zampa.
pub(crate) fn limb(out: &mut String, from: (f32, f32), elbow: (f32, f32), hand: (f32, f32), wide: (f32, f32)) {
    const STEPS: usize = 12;
    let at = |t: f32| {
        let one = |a: f32, b: f32, c: f32| (1.0 - t).powi(2) * a + 2.0 * (1.0 - t) * t * b + t * t * c;
        let slope = |a: f32, b: f32, c: f32| (1.0 - t) * (b - a) + t * (c - b);
        let (dx, dy) = (slope(from.0, elbow.0, hand.0), slope(from.1, elbow.1, hand.1));
        let long = dx.hypot(dy).max(0.01);
        // La zampa è un po' più grossa del polso.
        let half = wide.0 + (wide.1 - wide.0) * part(t, 0.55, 0.95) - 3.0 * hump(t, 0.3, 0.8);
        ((one(from.0, elbow.0, hand.0), one(from.1, elbow.1, hand.1)), (dx / long, dy / long), half)
    };
    let mut line = |x: f32, y: f32, first: bool| {
        let _ = write!(out, "{} {x:.1} {y:.1} ", if first { 'M' } else { 'L' });
    };
    for i in 0..=STEPS {
        let (p, d, half) = at(i as f32 / STEPS as f32);
        line(p.0 - d.1 * half, p.1 + d.0 * half, i == 0);
    }
    let (p, d, half) = at(1.0);
    for i in 1..10 {
        let (s, c) = (i as f32 / 10.0 * std::f32::consts::PI).sin_cos();
        line(p.0 + (-d.1 * c + d.0 * s) * half, p.1 + (d.0 * c + d.1 * s) * half, false);
    }
    for i in (0..=STEPS).rev() {
        let (p, d, half) = at(i as f32 / STEPS as f32);
        line(p.0 + d.1 * half, p.1 - d.0 * half, false);
    }
}

/// Come sta il coniglio del tasto, oltre a respirare. Tutto va da 0 a 1 e si può mescolare.
#[derive(Clone, Copy, Default)]
pub struct Act {
    /// Quanto sta cercando.
    pub search: f32,
    /// Quanto è forte ciò che sente.
    pub loud: f32,
    /// Quanto sta ballando.
    pub dance: f32,
    /// A che punto è della festa per averlo trovato.
    pub joy: f32,
}

/// Il coniglio che aspetta, ascolta e cerca.
pub fn draw(solid: bool, time: f32, search: f32, loud: f32) -> String {
    acting(solid, time, Act { search, loud, ..Act::default() })
}

/// I tratti (`solid` falso) o le parti piene, con `time` in secondi. Il disegno sta in un quadrato di 560
/// unità che parte da 50; ballando le note arrivano da più lontano, fino a 450 unità dal centro.
pub fn acting(solid: bool, time: f32, act: Act) -> String {
    let Act { search, loud, dance, joy } = act;
    let party = part(joy, 0.0, 0.12);
    // Il salto della festa prende il posto del ballo: sommati uscirebbe dal disegno.
    let dance = dance * (1.0 - party);
    let still = (1.0 - dance).min(1.0 - party);
    let beat = (time * (1.8 + 4.2 * search)).sin();
    // Ogni tanto, da fermo, un orecchio si scuote.
    let twitch = {
        let t = time % 4.5;
        if t < 0.5 { (t * 38.0).sin() * (1.0 - t * 2.0) * 0.09 } else { 0.0 }
    };
    // Il ballo: un passo di qua e uno di là, con un saltello in mezzo.
    let step = time * std::f32::consts::TAU / 1.1;
    let (sway, bounce) = (step.sin() * dance, step.cos().abs() * dance);
    let jump = hump(joy, 0.14, 0.5) + 0.5 * hump(joy, 0.56, 0.8);
    let crouch = hump(joy, 0.0, 0.16) + 0.6 * hump(joy, 0.48, 0.58);
    let tilt = beat * (0.012 + 0.035 * search) * still + 0.13 * sway;
    let lift = -beat.abs() * (3.0 + 8.0 * search) * still - loud * 10.0 - (22.0 + 16.0 * loud) * bounce - 95.0 * jump;
    let tall = 1.0 + 0.05 * bounce - 0.045 * (dance - bounce) + 0.07 * jump - 0.13 * crouch;
    let body = |x: f32, y: f32| {
        let (x, y) = (AXIS + (x - AXIS) * (2.0 - tall), 560.0 + (y - 560.0) * tall);
        let (x, y) = turn((x, y + lift), (AXIS, 560.0), tilt, 1.0);
        (x + 20.0 * sway, y)
    };
    let ear = |x: f32, y: f32, side: f32| {
        // Ballando le orecchie arrivano un po' dopo la testa; `side` a destra è girato.
        let late = (step - 0.9).sin() * dance * if side > 0.0 { 0.3 } else { -0.3 };
        let swing = search * 0.2 * (time * 6.0 + side).sin() - loud * 0.08 + if side > 0.0 { twitch * still } else { 0.0 } + late - 0.16 * jump;
        // Si piega dalla punta: la base resta attaccata.
        let bend = ((285.0 - y) / 200.0).clamp(0.0, 1.0);
        turn((x, y), (262.0, 285.0), swing * bend, 1.0 + (loud * 0.12 + 0.1 * jump) * bend)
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
        let search = search * (1.0 - party);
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
        // Contento canta a bocca aperta; ballando una battuta sì e una no.
        if party > 0.5 || (dance > 0.6 && (time / 1.1) as u32 % 4 > 1) {
            put(&mut out, TONGUE, left);
        }
        if search * (1.0 - party) < 0.5 {
            put(&mut out, EYE, left);
            put(&mut out, EYE, right);
        }
        // Le spalle restano ferme: dondola la testa. Ballando la seguono un po'.
        let follow = |x: f32, y: f32| (x + 9.0 * sway, y + (lift + 10.0 * loud) * 0.3 * dance.max(party) - 60.0 * jump);
        // Le zampe vanno su una alla volta; quando lo trova, tutte e due.
        let arms = dance.max(party);
        for side in [-1.0f32, 1.0] {
            // La spalla arriva fin dove comincia il braccio.
            let cut = 1.0 - 0.5 * arms;
            let on = |t: f32| (AXIS + side * ((1.0 - t).powi(2) * 92.0 + 2.0 * (1.0 - t) * t * 124.0 + t * t * 135.0), (1.0 - t).powi(2) * 492.0 + 2.0 * (1.0 - t) * t * 522.0 + t * t * 575.0);
            for i in 0..=8 {
                let (x, y) = on(cut * i as f32 / 8.0);
                let (x, y) = follow(x, y);
                let _ = write!(out, "{} {x:.1} {y:.1} ", if i == 0 { 'M' } else { 'L' });
            }
            if arms > 0.04 {
                let up = (0.5 + 0.5 * side * sway) * (1.0 - party) + party * (0.8 + 0.4 * jump);
                let from = follow(AXIS + side * 112.0, 561.0);
                let to = |x: f32, y: f32| (from.0 + (AXIS + side * x + 14.0 * sway - from.0) * arms, from.1 + (y + lift * 0.3 - from.1) * arms);
                let (elbow, hand) = (to(226.0, 588.0 - 26.0 * up), to(230.0 + 8.0 * up, 488.0 - 96.0 * up));
                limb(&mut out, from, elbow, hand, (32.0 * arms, 35.0 * arms));
            }
        }
    }
    let shape = if solid { BALL } else { NOTE };
    let mut note = |at: (f32, f32), size: f32, lean: f32| {
        if size > 0.05 {
            put(&mut out, shape, &|x, y| {
                let (x, y) = turn((x, y), NOTE_AT, lean, size);
                (x + at.0 - NOTE_AT.0, y + at.1 - NOTE_AT.1)
            });
        }
    };
    // La nota salta accanto al coniglio; cercando diventano tre e gli girano attorno.
    for i in 0..3 {
        let size = if i == 0 { 1.0 } else { search };
        let angle = time * 2.4 + i as f32 * std::f32::consts::TAU / 3.0;
        let round = (ORBIT.0 + angle.cos() * 292.0, ORBIT.1 + angle.sin() * 292.0);
        let home = (NOTE_AT.0, NOTE_AT.1 - (time * 2.2).sin().abs() * 8.0 - loud * 46.0);
        let at = (home.0 + (round.0 - home.0) * search, home.1 + (round.1 - home.1) * search);
        let lean = (time * 2.2 + i as f32).sin() * (0.06 + 0.12 * search + loud * 0.2);
        note(at, size * (1.0 - 0.2 * search) * still, lean);
    }
    // Ballando gli arrivano da ogni parte e, vicino a lui, svaniscono.
    if dance > 0.05 {
        for (i, angle) in [-2.75f32, -0.3, -1.95, 0.35, -1.15, 2.85].into_iter().enumerate() {
            let life = (time * 0.42 + i as f32 / 6.0).fract();
            let near = 1.0 - (1.0 - life).powi(2);
            let angle = angle + 0.22 * (time * 1.6 + i as f32).sin();
            let far = 352.0 - 112.0 * near;
            let size = (life * std::f32::consts::PI).sin().powf(0.6) * (0.72 + 0.3 * loud) * dance;
            note((ORBIT.0 + angle.cos() * far, ORBIT.1 + 8.0 + angle.sin() * far * 0.96 - 16.0 * bounce), size, (time * 5.7 + i as f32).sin() * 0.22);
        }
    }
    // Trovato: le note schizzano via.
    if joy > 0.16 && joy < 0.8 {
        let out = (joy - 0.16) / 0.64;
        let far = 220.0 + 200.0 * (1.0 - (1.0 - out).powi(3));
        for (i, angle) in [-2.8f32, -2.2, -1.57, -0.94, -0.34].into_iter().enumerate() {
            note((ORBIT.0 + angle.cos() * far, ORBIT.1 + 20.0 + angle.sin() * far), 0.85 * (1.0 - out), (i as f32 - 2.0) * 0.25);
        }
    }
    out
}

/// Come sta il coniglio in un istante dell'avvio.
#[derive(Clone, Copy)]
struct Pose {
    size: f32,
    /// Negativo in alto.
    lift: f32,
    /// Più di 1 si allunga, meno di 1 si schiaccia.
    stretch: f32,
    tilt: f32,
    /// Quanto si piegano le orecchie, sinistra e destra, e quanto si allungano.
    ears: [f32; 2],
    long: f32,
    /// Quanto sono aperti gli occhi, e dove guardano.
    eyes: [f32; 2],
    look: f32,
    mouth: Mouth,
    note: f32,
    /// Le note che schizzano via quando atterra, da 0 a 1.
    burst: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Mouth {
    Smile,
    Oh,
    Tongue,
}

/// La parte di strada fatta tra due istanti, da 0 a 1, morbida.
pub(crate) fn part(t: f32, from: f32, to: f32) -> f32 {
    let p = ((t - from) / (to - from)).clamp(0.0, 1.0);
    p * p * (3.0 - 2.0 * p)
}

/// Sale e torna giù tra due istanti.
pub(crate) fn hump(t: f32, from: f32, to: f32) -> f32 {
    let p = ((t - from) / (to - from)).clamp(0.0, 1.0);
    4.0 * p * (1.0 - p)
}

/// La storia: spunta che dorme, sente una nota, si sveglia di colpo, si guarda attorno, strizza l'occhio
/// e fa un salto con la linguaccia. Se c'è ancora da aspettare va a tempo e ogni tanto fa una faccia.
fn pose(t: f32) -> Pose {
    // Dopo la storia, un giro di 3,2 secondi: quattro battute da 0,4 e una faccia.
    let looped = (t - STORY).max(0.0) % 3.2;
    let dancing = part(t, STORY, STORY + 0.25);
    let beat = (looped / 0.4 * std::f32::consts::PI).sin().abs() * dancing;
    let sway = (looped / 0.8 * std::f32::consts::TAU).sin() * dancing;

    let pop = (t / 0.45).clamp(0.0, 1.0) - 1.0;
    let jump = hump(t, 2.0, 2.45);
    let hop = hump(t, 1.0, 1.22);
    let crouch = hump(t, 1.82, 2.02) + hump(t, 2.43, 2.62) * 0.9 + hump(t, 0.93, 1.01) * 0.3;
    let sleeping = 1.0 - part(t, 0.98, 1.06);
    let awake = 1.0 - sleeping;
    let wink = part(t, 1.55, 1.6) - part(t, 1.76, 1.8);
    let face = if t < STORY { 0 } else { ((t - STORY) / 3.2) as u32 % 3 + 1 };
    let grimace = if t < STORY { 0.0 } else { part(looped, 1.6, 1.7) - part(looped, 2.8, 2.9) };
    // A tempo gli occhi sono chiusi e contenti; si aprono per la faccia.
    let open = awake * (1.0 - dancing) + grimace;
    let mut eyes = [open, open * (1.0 - wink)];
    let mut mouth = if (1.0..1.24).contains(&t) { Mouth::Oh } else { Mouth::Smile };
    if (2.02..2.5).contains(&t) {
        (mouth, eyes) = (Mouth::Tongue, [1.35, 0.7]);
    }
    if grimace > 0.5 {
        match face {
            1 => (mouth, eyes) = (Mouth::Tongue, [1.0, 0.0]),
            2 => (mouth, eyes) = (Mouth::Oh, [1.4, 1.4]),
            _ => (mouth, eyes) = (Mouth::Tongue, [0.6, 1.4]),
        }
    }
    let twitch = |from: f32| hump(t, from, from + 0.2) * 0.2 * (t * 50.0).sin();
    Pose {
        size: 1.0 + 2.4 * pop.powi(3) + 1.4 * pop.powi(2),
        lift: -150.0 * jump - 34.0 * hop - 16.0 * beat + 5.0 * (t * 3.2).sin() * sleeping,
        stretch: 1.0 + 0.1 * hump(t, 2.02, 2.24) + 0.05 * hop - 0.15 * crouch - 0.03 * beat,
        tilt: -0.05 * sleeping * part(t, 0.3, 0.6) + 0.07 * sway + 0.05 * wink + 0.1 * (looped * 9.0).sin() * grimace * f32::from(face == 3),
        // Le orecchie restano indietro quando salta: giù mentre sale, su mentre scende.
        ears: [
            -0.42 * sleeping * (1.0 - part(t, 0.5, 0.62) * 0.7) + twitch(0.5) - 0.5 * hump(t, 2.02, 2.24) + 0.25 * hump(t, 2.3, 2.6) - 0.1 * beat,
            -0.5 * sleeping * (1.0 - part(t, 0.72, 0.84) * 0.7) + twitch(0.72) - 0.5 * hump(t, 2.02, 2.24) + 0.25 * hump(t, 2.3, 2.6) - 0.4 * wink + 0.12 * sway,
        ],
        long: 1.0 + 0.16 * hump(t, 1.0, 1.3) + 0.1 * jump,
        eyes,
        look: -12.0 * (part(t, 1.24, 1.32) - part(t, 1.38, 1.46)) + 12.0 * (part(t, 1.38, 1.46) - part(t, 1.52, 1.58)),
        mouth,
        note: part(t, 0.45, 0.65),
        burst: if t < 2.43 { 0.0 } else { ((t - 2.43) / 0.55).min(1.0) },
    }
}

/// Quanto dura la storia prima di ripetersi.
const STORY: f32 = 2.65;
const OH: &str = "M 312 455 C 312 441 348 441 348 455 C 348 481 312 481 312 455 Z";
const TONGUE: &str = "M 311 458 L 311 474 C 311 499 349 499 349 474 L 349 458";

/// Il coniglio che saluta all'avvio, `time` secondi dopo. Il disegno sta in un quadrato di 900 unità che
/// parte da -120, -230: c'è posto per saltare.
pub fn intro(solid: bool, time: f32, leave: f32) -> String {
    let pose = pose(time);
    // Per uscire si rannicchia e salta fuori dallo schermo.
    let (crouch, away) = (hump(leave, 0.0, 0.4), part(leave, 0.2, 1.0));
    let tall = pose.stretch - 0.22 * crouch + 0.2 * away;
    let wide = 2.0 - pose.stretch + 0.2 * crouch - 0.12 * away;
    let body = |x: f32, y: f32| {
        let (x, y) = (AXIS + (x - AXIS) * wide, 575.0 + (y - 575.0) * tall);
        let (x, y) = turn((x, y), (AXIS, 575.0), pose.tilt, 1.0);
        // Spunta dal centro della forma.
        let y = 360.0 + (y + pose.lift - 190.0 * away - 360.0) * pose.size;
        (AXIS + (x - AXIS) * pose.size, y)
    };
    let ear = |x: f32, y: f32, side: usize| {
        let bend = ((285.0 - y) / 200.0).clamp(0.0, 1.0);
        turn((x, y), (262.0, 285.0), (pose.ears[side] - 0.4 * away) * bend, 1.0 + (pose.long - 1.0) * bend)
    };
    let left: Move = &|x, y| body(x, y);
    let right: Move = &|x, y| body(2.0 * AXIS - x, y);
    let mut out = String::new();
    let open = if away > 0.0 { [1.3, 1.3] } else { pose.eyes };
    if solid {
        for side in [left, right] {
            put(&mut out, PAD, side);
        }
        put(&mut out, NOSE, left);
        for (x, open) in [279.0, 381.0].into_iter().zip(open) {
            if open >= 0.25 {
                let (x, y) = body(x + pose.look, 378.0);
                let (w, h) = (9.5 * open.max(0.8) * pose.size, 14.0 * open * pose.size);
                let _ = write!(out, "M {:.1} {y:.1} A {w:.1} {h:.1} 0 1 0 {:.1} {y:.1} A {w:.1} {h:.1} 0 1 0 {:.1} {y:.1} Z ", x - w, x + w, x - w);
            }
        }
    } else {
        put(&mut out, EAR, &|x, y| { let (x, y) = ear(x, y, 0); body(x, y) });
        put(&mut out, EAR, &|x, y| { let (x, y) = ear(x, y, 1); body(2.0 * AXIS - x, y) });
        for shape in [BAND, ARC] {
            put(&mut out, shape, left);
        }
        for shape in [CUP, FACE, SHOULDER] {
            put(&mut out, shape, left);
            put(&mut out, shape, right);
        }
        let mouth = if away > 0.0 { Mouth::Tongue } else { pose.mouth };
        if mouth == Mouth::Oh {
            put(&mut out, OH, left);
        } else {
            put(&mut out, MOUTH, left);
            put(&mut out, MOUTH, right);
        }
        if mouth == Mouth::Tongue {
            put(&mut out, TONGUE, left);
        }
        for (side, open) in [left, right].into_iter().zip(open) {
            if open < 0.25 {
                put(&mut out, EYE, side);
            }
        }
    }
    // La prima nota lo sveglia; quando atterra ne volano via altre.
    let shape = if solid { BALL } else { NOTE };
    let mut note = |at: (f32, f32), size: f32, lean: f32| {
        if size > 0.05 {
            put(&mut out, shape, &|x, y| {
                let (x, y) = turn((x, y), NOTE_AT, lean, size);
                (x + at.0 - NOTE_AT.0, y + at.1 - NOTE_AT.1)
            });
        }
    };
    let swing = (time * 5.0).sin();
    note((NOTE_AT.0 + 14.0, NOTE_AT.1 - 60.0 * (1.0 - pose.note) - swing.abs() * 12.0 - 190.0 * away), pose.note * (1.0 - away), swing * 0.14);
    if pose.burst > 0.0 && pose.burst < 1.0 {
        let far = 1.0 - (1.0 - pose.burst).powi(3);
        for (i, angle) in [-2.75f32, -2.1, -1.05, -0.4].into_iter().enumerate() {
            let radius = 210.0 + 170.0 * far;
            note((ORBIT.0 + angle.cos() * radius, ORBIT.1 + 40.0 + angle.sin() * radius), 0.75 * (1.0 - pose.burst), (i as f32 - 1.5) * 0.3);
        }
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
    fn the_greeting_has_room_and_never_jerks() {
        let mut before: Option<Pose> = None;
        for i in 0..900 {
            let time = i as f32 / 60.0;
            for solid in [true, false] {
                let path = intro(solid, time, 0.0);
                assert!(!path.contains("NaN"));
                let words: Vec<&str> = path.split_ascii_whitespace().collect();
                // Solo i punti: gli archi hanno anche i raggi e le bandierine.
                let points = words.windows(3).filter(|w| w[0] == "M" || w[0] == "L").flat_map(|w| [w[1], w[2]]).map(|n| n.parse::<f32>().unwrap());
                assert!(points.into_iter().all(|n| (-230.0..=780.0).contains(&n)), "{time}");
            }
            let now = pose(time);
            if let Some(before) = before {
                assert!((now.lift - before.lift).abs() < 30.0 && (now.stretch - before.stretch).abs() < 0.06 && (now.tilt - before.tilt).abs() < 0.05, "salto a {time}");
            }
            before = Some(now);
        }
    }

    #[test]
    fn dancing_and_cheering_stay_on_the_page() {
        for i in 0..400 {
            for (dance, joy) in [(1.0, 0.0), (0.4, 0.0), (0.0, i as f32 / 400.0), (1.0, i as f32 / 400.0)] {
                for solid in [true, false] {
                    let path = acting(solid, i as f32 * 0.05, Act { loud: 1.0, dance, joy, search: 0.0 });
                    assert!(numbers(&path).iter().all(|n| (-120.0..=780.0).contains(n)), "{i} {dance} {joy}");
                }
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

    /// Un foglio con la storia dell'avvio, un disegno ogni 0,15 secondi.
    #[test]
    #[ignore]
    fn greeting_pictures() {
        let dir = std::env::var("DISEGNI").expect("cartella");
        let mut all = String::new();
        for i in 0..40 {
            let (time, leave) = if i < 34 { (i as f32 * 0.15, 0.0) } else { (2.7, (i - 33) as f32 / 6.0) };
            let (x, y) = (i % 8 * 920, i / 8 * 920);
            all += &format!(r##"<g transform="translate({} {})"><path d="{}" fill="none" stroke="#fff" stroke-width="17" stroke-linecap="round" stroke-linejoin="round"/><path d="{}" fill="#fff"/></g>"##, x + 120, y + 230, intro(false, time, leave), intro(true, time, leave));
        }
        std::fs::write(format!("{dir}/avvio.svg"), format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="1000" viewBox="0 0 7360 4600"><rect width="7360" height="4600" fill="#7a5af0"/>{all}</svg>"##)).unwrap();
    }
}
