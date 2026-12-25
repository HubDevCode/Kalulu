//! Disegna tutti gli stili per guardarli: `cargo run -p kalulu-share --example tavola -- immagini|video|clip CARTELLA [filtro]`.
//! Con `clip` scrive i video veri, con un suono inventato. `COPERTINA`, `CANVAS`, `TINTA`, `UMORE`, `FORMATO`,
//! `LARGO` e `PAROLE=1` cambiano ciò che si vede.

use kalulu_share::{Clip, FILMS, Film, Job, Need, PAGES, Poster, Progress, Pulse, Style, Sung, export};
use std::f32::consts::TAU;
use std::path::PathBuf;
use std::sync::Arc;

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// Una copertina finta: un tramonto.
fn cover() -> image::RgbImage {
    image::RgbImage::from_fn(640, 640, |x, y| {
        let (u, v) = (x as f32 / 640.0, y as f32 / 640.0);
        let sun = ((u - 0.62).hypot(v - 0.42) < 0.17) as u8;
        let hill = v > 0.72 + 0.08 * (u * 7.0).sin();
        let near = v > 0.84 + 0.06 * (u * 11.0 + 1.0).cos();
        image::Rgb(match (near, hill, sun) {
            (true, ..) => [28, 14, 44],
            (_, true, _) => [92, 34, 84],
            (.., 1) => [255, 226, 150],
            _ => [(250.0 - 70.0 * v) as u8, (150.0 - 90.0 * v) as u8, (90.0 + 60.0 * v) as u8],
        })
    })
}

/// Cassa, basso e un accordo: quanto basta per vedere il ritmo.
fn sound(seconds: f32) -> Vec<[f32; 2]> {
    (0..(seconds * 48_000.0) as usize)
        .map(|i| {
            let t = i as f32 / 48_000.0;
            let kick = (TAU * 55.0 * t).sin() * (-(t % 0.5) * 12.0).exp() * 0.6;
            let hat = ((i as f32 * 12.9898).sin() * 43_758.547).fract() * (-((t + 0.25) % 0.5) * 40.0).exp() * 0.12;
            let chord: f32 = [220.0, 277.2, 329.6, 440.0].iter().map(|f| (TAU * f * t).sin()).sum::<f32>() * 0.05 * (0.6 + 0.4 * (t * 1.3).sin());
            [kick + hat + chord, kick - hat + chord]
        })
        .collect()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (what, folder) = (args.next().expect("immagini, video o clip"), PathBuf::from(args.next().expect("una cartella")));
    let filter = args.next().unwrap_or_default();
    std::fs::create_dir_all(&folder).unwrap();
    let number = |name: &str| var(name).and_then(|v| v.parse::<usize>().ok());
    let picture = var("COPERTINA").map_or_else(cover, |p| image::open(p).unwrap().into_rgb8());
    let lines = ["Conto i passi sulla strada", "e la notte mi risponde", "Resta ancora un altro giro", "finché il giorno non ci vede", "Corri piano, corri piano"];
    let words = number("PAROLE").is_some();
    let poster = Poster {
        lines: if words { lines[..3].iter().map(|l| (*l).into()).collect() } else { Vec::new() },
        title: var("TITOLO").unwrap_or_else(|| "Luci di mezzanotte".into()),
        artist: "Vera Nova".into(),
        cover: var("SENZA").is_none().then(|| Arc::new(picture)),
        tint: [235, 104, 88],
        icon: "natale".into(),
        address: "https://song.link/y/dQw4w9WgXcQ".into(),
        at: 74.0,
        length: 213.0,
        ..Default::default()
    };
    let mut base = Style {
        format: number("FORMATO").unwrap_or(1),
        mood: number("UMORE").unwrap_or(0),
        seed: var("TINTA").unwrap_or_default(),
        back: number("SFONDO").unwrap_or(0),
        film_back: number("SFONDO").unwrap_or(0),
        align: number("RIGA").unwrap_or(0) as u8,
        place: number("FIRMA").unwrap_or(0),
        bar: number("BARRA").is_some(),
        code: number("CODICE").is_some(),
        strength: number("FORZA").map_or(1.0, |f| f as f32 / 100.0),
        seconds: number("DURATA").unwrap_or(6) as f32,
        sharp: number("NITIDO").is_some(),
        effect: number("EFFETTO").unwrap_or(0),
        cover: var("NUDO").is_none(),
        words: var("MUTO").is_none(),
        ..Default::default()
    };
    // Un pezzo spostato: quale, dove e quanto grande, per esempio «2,0.5,0.1,1.4».
    for one in var("SPOSTA").unwrap_or_default().split(' ').filter(|o| !o.is_empty()) {
        let v: Vec<f32> = one.split(',').map(|n| n.parse().unwrap()).collect();
        base.spots[v[0] as usize] = kalulu_share::Spot { moved: true, x: v[1], y: v[2], size: v[3] };
    }
    let width = number("LARGO").unwrap_or(360) as u32;
    let sung: Vec<Sung> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let (start, count) = (73.4 + i as f32 * 2.4, l.split_whitespace().count() as f32);
            let words = l.split_whitespace().enumerate().map(|(n, w)| (w.to_owned(), start + n as f32 * 1.9 / count, start + (n + 1) as f32 * 1.9 / count));
            Sung { text: (*l).into(), start, end: start + 2.1, words: if i % 2 == 0 { words.collect() } else { Vec::new() } }
        })
        .collect();
    let clip = var("CANVAS").map(|p| Clip(p.into()));
    if what == "immagini" {
        for (layout, page) in PAGES.iter().enumerate().filter(|(_, p)| p.name.contains(&filter)) {
            let start = std::time::Instant::now();
            let drawn = poster.draw(&Style { layout, ..base.clone() }, width).unwrap();
            println!("{layout:02} {} {:.0} ms", page.name, start.elapsed().as_secs_f32() * 1000.0);
            drawn.save(folder.join(format!("i{layout:02}.png"))).unwrap();
        }
        return;
    }
    let sound = sound(base.seconds);
    for (film, style) in FILMS.iter().enumerate().filter(|(_, f)| f.name.contains(&filter)) {
        if style.need == Need::Clip && clip.is_none() {
            continue;
        }
        let wanted = Style { film, ..base.clone() };
        let start = std::time::Instant::now();
        if what == "clip" {
            let path = folder.join(format!("v{film:02}.mp4"));
            let job = Job { poster: poster.clone(), style: wanted, lines: sung.clone(), clip: clip.clone(), sound: sound.clone(), start: 74.0, path };
            assert_eq!(export(job, &Progress::default()), Ok(true));
            println!("{film:02} {} {:.1} s", style.name, start.elapsed().as_secs_f32());
            continue;
        }
        let mut reel = Film::new(&poster, &wanted, sung.clone(), clip.as_ref(), Pulse::of(&sound), 74.0, width);
        let (w, h) = reel.size();
        let mut pixels = vec![0; (w * h * 4) as usize];
        for (i, t) in [0.0, 1.05, 2.6].into_iter().enumerate() {
            reel.draw(t, &mut pixels, 4);
            image::RgbaImage::from_raw(w, h, pixels.clone()).unwrap().save(folder.join(format!("v{film:02}-{i}.png"))).unwrap();
        }
        println!("{film:02} {} {:.0} ms", style.name, start.elapsed().as_secs_f32() * 1000.0);
    }
}
