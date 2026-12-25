//! Prova senza finestra: disegna ogni scheda a più istanti, le immagini da condividere e i passaggi, e misura
//! quanto costa un fotogramma. `cargo run -p kalulu-wrapped --example schede -- cartella [nome-scheda]`

use kalulu_wrapped::cards::Card;
use kalulu_wrapped::lettering::hex;
use kalulu_wrapped::show::Show;
use kalulu_wrapped::space::Color;
use kalulu_wrapped::tale::{Age, Diary, Play, Tale, Track};
use kalulu_wrapped::{Area, Lettering, Painter, Picture, Rabbit, fontdb, still};
use std::fmt::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

#[allow(dead_code)]
#[path = "../../kalulu-app/src/bunny.rs"]
mod bunny;

const RABBIT: Rabbit = Rabbit { draw: bunny::draw, intro: bunny::intro };
const NAMES: [&str; 14] = ["Aurora Lenta", "I Sommersi", "Vetro", "Nadia Corelli", "Bosco Verticale", "Ottanta Leghe", "Le Maree", "Kite", "Polvere", "Sala Prove", "Eco Park", "Mirtillo", "Tram Notturno", "Cassiopea"];
const WORDS: [&str; 16] = ["Marea", "Via lattea", "Senza rete", "Neon", "Ritorno a casa", "Domenica mattina", "Controluce", "Aspettando il temporale sul tetto", "Zero", "Fuori stagione", "Lampioni", "Il tuo nome", "Oltremare", "Saturno", "Pioggia", "Novembre"];
const INKS: [Color; 9] = [[217, 88, 58], [58, 120, 200], [150, 60, 170], [40, 150, 120], [230, 170, 50], [190, 50, 90], [70, 80, 160], [120, 160, 60], [40, 40, 60]];

fn chance(seed: usize) -> f32 {
    kalulu_wrapped::motion::chance(seed as u32)
}

/// Un anno finto ma verosimile.
fn diary(plays: usize) -> Diary {
    let tracks: Vec<Track> = (0..160)
        .map(|i| {
            let artist = (chance(i * 3 + 1).powf(1.4) * NAMES.len() as f32) as usize;
            let album = i % 3;
            Track { title: if i < 16 { WORDS[i].into() } else { format!("{} {}", WORDS[i % 16], i / 16) }, artists: vec![NAMES[artist].into()], album: Some(format!("{} di {}", WORDS[(artist * 3 + album) % 16], NAMES[artist])), cover: Some(format!("{artist}-{album}")), playable: true }
        })
        .collect();
    let mut all: Vec<Play> = (0..plays)
        .map(|i| {
            let day = (chance(i * 5 + 7) * 356.0) as u16;
            let day = if i % 40 == 3 { 205 } else { day };
            // I gusti cambiano nell'anno.
            let shift = usize::from(day / 60) * 3;
            let track = ((chance(i * 5 + 8).powf(2.6) * 120.0) as usize + if i % 3 == 0 { shift } else { 0 }) % 160;
            let hour = ((21.0 + (chance(i * 5 + 9) - 0.5) * 9.0 + (chance(i * 5 + 10) - 0.5) * 9.0) as u8) % 24;
            Play { track, day, hour: Some(hour), ms: 150_000 + (chance(i * 5 + 11) * 120_000.0) as u32 }
        })
        .filter(|p| !(230..236).contains(&p.day) && !(p.track == 5 && (60..190).contains(&p.day)))
        .collect();
    all.sort_by_key(|p| (p.day, p.hour));
    Diary {
        year: 2026,
        today: 358,
        tracks,
        plays: all,
        knows_before: plays > 100,
        old_tracks: (0..60).collect(),
        old_artists: ["vetro", "aurora lenta", "i sommersi", "nadia corelli"].map(String::from).into(),
        age: (plays > 100).then_some(Age { age: 27, average: 2011, decade: 2010 }),
    }
}

fn cover(letters: &Lettering, i: usize) -> (Picture, Color) {
    let (a, b) = (INKS[i % 9], INKS[(i * 4 + 3) % 9]);
    let mut svg = format!(r#"<rect width="100" height="100" fill="{}"/>"#, hex(a));
    for k in 0..4 {
        let r = |n: usize| chance(i * 31 + k * 7 + n) * 100.0;
        let _ = match i % 3 {
            0 => write!(svg, r#"<circle cx="{}" cy="{}" r="{}" fill="{}" fill-opacity="0.8"/>"#, r(0), r(1), 12.0 + r(2) * 0.3, hex(b)),
            1 => write!(svg, r#"<rect x="{}" y="0" width="{}" height="100" fill="{}" fill-opacity="0.75"/>"#, r(0), 4.0 + r(1) * 0.16, hex(b)),
            _ => write!(svg, r#"<path d="M{} 100 L{} {} L100 100 Z" fill="{}" fill-opacity="0.7"/>"#, r(0), r(1), r(2) * 0.8, hex(b)),
        };
    }
    letters.text(&mut svg, WORDS[i % 16].split(' ').next().unwrap(), (8.0, 90.0), 15.0, 900, [255, 250, 240], 1.0, 0);
    (letters.picture(&svg, (100.0, 100.0), 4.8), a)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(args.next().expect("dove scrivo le immagini?"));
    let only = args.next().unwrap_or_default();
    std::fs::create_dir_all(&folder).unwrap();
    let mut fonts = fontdb::Database::new();
    fonts.load_system_fonts();
    let fonts = Arc::new(fonts);
    let letters = || Lettering::new(fonts.clone(), "");
    let few = only == "pochi";
    let tale = Arc::new(Tale::new(&diary(if few { 6 } else { 4200 })).unwrap());
    let mut show = Show::new(tale.clone(), letters());
    let mut painter = Painter::new(tale.clone(), letters(), RABBIT);
    for url in tale.covers() {
        let (a, b) = url.split_once('-').unwrap();
        let (picture, tint) = cover(&painter.letters, a.parse::<usize>().unwrap() * 3 + b.parse::<usize>().unwrap());
        painter.hang(url.clone(), picture);
        show.tint(url, tint);
    }
    println!("{} schede: {:?}", show.cards.len(), show.cards);
    if let Some(p) = &tale.persona {
        println!("{p:?}");
    }
    let screens = [("tel", Area { w: 412.0, h: 915.0, top: 92.0, low: 92.0 }), ("pc", Area { w: 1440.0, h: 900.0, top: 60.0, low: 70.0 })];
    let mut board: Vec<image::RgbImage> = Vec::new();
    let cards = show.cards.clone();
    for (i, card) in cards.into_iter().enumerate() {
        if !few && !only.is_empty() && only != "passaggi" && only != card.name() {
            continue;
        }
        if only == "passaggi" {
            break;
        }
        for (screen, area) in screens {
            show.resize(area);
            let times = [0.4, 1.0, 1.6, 2.4, 4.0, card.pose()];
            let scale = if screen == "tel" { 1.0 } else { 0.5 };
            let (w, h) = ((area.w * scale) as u32, (area.h * scale) as u32);
            // Più istanti affiancati, con le scritte.
            let mut strip = image::RgbImage::new(w * 3 + 16, h * 2 + 8);
            for (n, t) in times.into_iter().enumerate() {
                show.jump(i);
                while show.time() < t {
                    if show.asking() && t > 4.5 && show.time() > 3.0 {
                        show.pick(1);
                    }
                    if show.tick(1.0 / 60.0, 0.0) {
                        break;
                    }
                }
                let shot = live(&show, &mut painter, w, h);
                image::imageops::replace(&mut strip, &shot, (n as u32 % 3 * (w + 8)).into(), (n as u32 / 3 * (h + 8)).into());
            }
            strip.save(folder.join(format!("{:02}-{}-{screen}.png", i + 1, card.name()))).unwrap();
        }
        for (name, square) in [("storia", false), ("quadrata", true)] {
            let (frame, page) = show.poster(card, square);
            let picture = still(&mut painter, &frame, &page, 1080);
            if !square {
                board.push(image::imageops::thumbnail(&picture, 360, 640));
            }
            image::imageops::thumbnail(&picture, 540, if square { 540 } else { 960 }).save(folder.join(format!("{:02}-{}-{name}.png", i + 1, card.name()))).unwrap();
        }
    }
    if board.len() > 3 {
        let wide = 6;
        let mut all = image::RgbImage::from_pixel(wide * 372 + 12, board.len().div_ceil(6) as u32 * 652 + 12, image::Rgb([20, 18, 24]));
        for (i, one) in board.iter().enumerate() {
            let i = i as u32;
            image::imageops::replace(&mut all, one, (12 + i % wide * 372).into(), (12 + i / wide * 652).into());
        }
        all.save(folder.join("tavola.png")).unwrap();
    }
    if only == "passaggi" {
        show.resize(screens[0].1);
        let mut strip = image::RgbImage::new(6 * 214, 4 * 464);
        for kind in 0..4 {
            show.jump(5 + kind);
            (0..400).for_each(|_| { show.tick(0.01, 0.0); });
            show.next();
            for n in 0..6u32 {
                (0..12).for_each(|_| { show.tick(0.01, 0.0); });
                image::imageops::replace(&mut strip, &live(&show, &mut painter, 206, 457), (n * 214).into(), (kind as u32 * 464).into());
            }
        }
        strip.save(folder.join("passaggi.png")).unwrap();
    }
    time(&mut show, &mut painter);
}

/// Come si vede nell'app: scena e scritte in quell'istante.
fn live(show: &Show, painter: &mut Painter, w: u32, h: u32) -> image::RgbImage {
    let frame = show.frame();
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    painter.render(&frame, &mut pixels, w as usize, 8);
    let mut svg = String::new();
    for line in show.page().lines {
        let look = line.look(show.time());
        if look.alpha > 0.01 {
            let x = line.x + line.w * f32::from(line.align) / 2.0 + look.dx;
            painter.letters.text(&mut svg, &line.text, (x, line.y + look.dy + line.size * 1.2 * 0.79), line.size * look.scale, line.weight, line.ink, look.alpha, line.align);
        }
    }
    if let Some(sheet) = painter.letters.sheet(&svg, (frame.area.w, frame.area.h), w as f32 / frame.area.w) {
        for (to, from) in pixels.chunks_exact_mut(4).zip(sheet.data().chunks_exact(4)) {
            let under = 255 - u32::from(from[3]);
            for k in 0..3 {
                to[k] = (u32::from(from[k]) + u32::from(to[k]) * under / 255).min(255) as u8;
            }
        }
    }
    image::RgbImage::from_raw(w, h, pixels.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect()).unwrap()
}

/// Millisecondi per fotogramma, a 540x1199 come sul telefono, con quattro mani e con una.
fn time(show: &mut Show, painter: &mut Painter) {
    show.resize(Area { w: 412.0, h: 915.0, top: 92.0, low: 92.0 });
    let mut pixels = vec![0u8; 540 * 1199 * 4];
    for hands in [4, 1] {
        for i in 0..show.cards.len() {
            show.jump(i);
            let (mut sum, mut worst, mut n) = (0.0, 0.0f64, 0);
            while show.time() < 6.0 && show.index() == i && !show.resting() {
                show.tick(0.05, 0.2);
                let start = Instant::now();
                let frame = show.frame();
                painter.render(&frame, &mut pixels, 540, hands);
                let took = start.elapsed().as_secs_f64() * 1000.0;
                (sum, worst, n) = (sum + took, worst.max(took), n + 1);
            }
            println!("mani {hands}  {:<16} media {:5.1} ms  peggiore {:5.1} ms", show.cards[i].name(), sum / f64::from(n.max(1)), worst);
        }
    }
}
