//! Prova il pilota automatico su file veri: `cargo run --release -p kalulu-player --example pilota -- uscita.wav brani…`.
//! Misura ogni mossa (volume, picchi, ritorno esatto al brano) e ogni tocco nei passaggi, e salva un assaggio di ciascuno.

use kalulu_dj::{ANALYSIS_RATE, Analysis, Console, Flight, Frame, Gesture, Grid, Mixer, Mode, Settings, Source, VecSource, accents, analyze, moments, plan};
use kalulu_player::{RATE, decoder::{Decoder, decode_mono}, write_wav};
use std::{collections::BTreeMap, fs::File};

fn read(path: &str) -> Vec<Frame> {
    let mut decoder = Decoder::stereo(Box::new(File::open(path).unwrap()), RATE).unwrap();
    let mut all = Vec::new();
    while decoder.next(&mut all).unwrap() {}
    all
}

fn at(s: f64) -> usize {
    (s.max(0.0) * f64::from(RATE)) as usize
}

fn db(v: &[Frame]) -> f64 {
    10.0 * (v.iter().map(|f| f64::from(f[0] * f[0] + f[1] * f[1]) / 2.0).sum::<f64>() / v.len().max(1) as f64).max(1e-9).log10()
}

fn peak(v: &[Frame]) -> f32 {
    v.iter().flatten().fold(0.0, |m, x| m.max(x.abs()))
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().expect("dove salvare");
    let songs: Vec<(Vec<Frame>, Analysis)> = std::thread::scope(|s| {
        let work: Vec<_> = args.map(|p| s.spawn(move || (read(&p), analyze(&decode_mono(Box::new(File::open(&p).unwrap()), ANALYSIS_RATE as u32, || true).unwrap())))).collect();
        work.into_iter().map(|w| w.join().unwrap()).collect()
    });
    let mut tastes: BTreeMap<Gesture, Vec<Frame>> = BTreeMap::new();
    for (audio, a) in &songs {
        let Some(grid) = Grid::of(a) else { continue };
        for energy in [0.5, 0.8, 1.0] {
            for m in moments(a, &Flight { energy, stems: false, from: 0.0, to: a.duration }) {
                let (from, to) = (grid.seconds((m.from - 1.0) * 4.0), grid.seconds((m.to - 1.0) * 4.0));
                let (start, end) = (at(from - 5.0), at(to + 5.0).min(audio.len()));
                let mut console = Console::new(RATE);
                console.load(Some(grid), m.cues.clone(), None, 1.0, start as u64);
                let mut made = audio[start..end].to_vec();
                let mut i = 0;
                while i < made.len() {
                    let n = console.until_end(console.until_next((start + i) as u64, 512.min(made.len() - i)));
                    console.process((start + i) as u64, &mut made[i..i + n]);
                    i += n;
                }
                let (x, y) = (at(from) - start, at(to) - start);
                let back = made[made.len() - at(1.0)..].iter().zip(&audio[end - at(1.0)..end]).map(|(p, q)| (p[0] - q[0]).abs()).fold(0.0, f32::max);
                println!("{:<11} e{energy} {:>5.0}s {:>4.1}s  dentro {:+5.1} dB  dopo {:+5.1} dB  picco {:.2} (era {:.2})  resto {back:.4}", format!("{:?}", m.trick), from, to - from, db(&made[x..y]) - db(&audio[start + x..start + y]), db(&made[y..y + at(1.0)]) - db(&audio[start + y..start + y + at(1.0)]), peak(&made), peak(&audio[start..end]));
                tastes.entry(m.trick).or_insert(made);
            }
        }
    }
    let settings = Settings { mode: Mode::Dj, ..Default::default() };
    let mut mixes = Vec::new();
    for (i, (x, a)) in songs.iter().enumerate() {
        for (y, b) in songs.iter().enumerate().filter(|(j, _)| *j != i).map(|s| s.1) {
            let Some(plain) = plan(Some(a), Some(b), &settings) else { continue };
            let Some(accent) = accents(&plain, a, b, 0.8) else { continue };
            let start = plain.out_start.unwrap();
            let run = |t: &kalulu_dj::Transition| {
                let source = |v: &[Frame], s: f64| VecSource::new(v[at(s).min(v.len())..].to_vec());
                let mut mixer = Mixer::new(t.clone(), source(x, start - 4.0), source(y, t.in_offset), RATE, at(4.0));
                let mut made = vec![[0.0; 2]; at(t.length + 14.0)];
                let n = mixer.read(&mut made);
                made.truncate(n);
                made
            };
            let touched = kalulu_dj::Transition { accent: Some(accent.clone()), ..plain.clone() };
            let (p, t) = (run(&plain), run(&touched));
            let mid = at(4.0)..at(4.0 + plain.length).min(t.len());
            let tail = at(4.0 + plain.length + 5.0).min(t.len())..t.len();
            let left = t[tail.clone()].iter().zip(&p[tail]).map(|(p, q)| (p[0] - q[0]).abs()).fold(0.0, f32::max);
            println!("passaggio {:?} + {:?}: {:+.1} dB, picco {:.2} (era {:.2}), resto {left:.4}", plain.style, accent.trick, db(&t[mid.clone()]) - db(&p[mid]), peak(&t), peak(&p));
            mixes.push((format!("{:?}{:?}", plain.style, accent.trick), t));
        }
    }
    let mut demo = Vec::new();
    let mut add = |name: String, mut v: Vec<Frame>| {
        println!("{:>3}:{:02} {name}", demo.len() / at(60.0), demo.len() / at(1.0) % 60);
        let n = v.len();
        for i in 0..at(0.3).min(n / 2) {
            let k = i as f32 / at(0.3) as f32;
            v[i] = v[i].map(|x| x * k);
            v[n - 1 - i] = v[n - 1 - i].map(|x| x * k);
        }
        demo.extend(v);
        demo.extend(vec![[0.0; 2]; at(0.6)]);
    };
    println!("\nassaggio:");
    tastes.into_iter().for_each(|(t, v)| add(format!("{t:?}"), v));
    mixes.sort_by(|a, b| a.0.cmp(&b.0));
    mixes.dedup_by(|a, b| a.0 == b.0);
    mixes.into_iter().take(8).for_each(|(n, v)| add(format!("passaggio {n}"), v));
    write_wav(std::path::Path::new(&out), &demo).unwrap();
}
