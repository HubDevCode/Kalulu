//! Prova a mano un remix con dei file veri: `cargo run -p kalulu-player --example remix -- uscita.wav a.m4a b.m4a`.
//! Scrive che cosa ha capito dei brani, e poi riascolta il risultato per vedere se è a tempo.

use kalulu_dj::{ANALYSIS_RATE, Analysis, Clip, Grid, Knob, Material, RemixShelf, Score, ScoreError, Trick, TrickKind, analyze, render, sections};
use kalulu_player::decoder::{Decoder, RATE, decode_mono};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::sync::Arc;

struct Files(HashMap<String, (String, Arc<Analysis>)>);

impl RemixShelf for Files {
    fn analysis(&self, id: &str) -> Result<Arc<Analysis>, ScoreError> {
        Ok(self.0[id].1.clone())
    }
    fn material(&self, id: &str, from: f64, length: f64, _: bool) -> Result<Material, ScoreError> {
        let mut decoder = Decoder::stereo(Box::new(File::open(&self.0[id].0).unwrap()), RATE).unwrap();
        decoder.seek((from * 1000.0) as u64).unwrap();
        let wanted = (length * f64::from(RATE)) as usize;
        let mut mix = Vec::new();
        while mix.len() < wanted && decoder.next(&mut mix).unwrap() {}
        mix.truncate(wanted);
        Ok(Material { mix, parts: None })
    }
    fn progress(&self, _: f64) -> bool {
        true
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().expect("dove salvare");
    let listen = |path: &str| analyze(&decode_mono(Box::new(File::open(path).unwrap()), ANALYSIS_RATE as u32, || true).unwrap());
    let files: Vec<(String, (String, Arc<Analysis>))> = args.zip(["a", "b"]).map(|(p, n)| (n.to_string(), (p.clone(), Arc::new(listen(&p))))).collect();
    for (name, (_, a)) in &files {
        let forms: Vec<String> = sections(a).iter().map(|s| format!("{:.0}-{:.0} {:?}", s.start, s.end, s.kind)).collect();
        println!("{name}: {:.1} bpm, {:?}, sicuro {:.2}; {}", a.bpm, a.camelot(), a.beat_confidence, forms.join(", "));
    }
    let bpm = files[0].1.1.bpm;
    let peak = |a: &Analysis| {
        let g = Grid::of(a).unwrap();
        let s = sections(a).iter().find(|s| s.kind == kalulu_dj::Kind::Peak).map_or(a.duration / 3.0, |s| s.start);
        (g.beat(s) / 4.0).round() * 4.0
    };
    // I battiti di `from` sono quelli del remix: un brano a metà tempo ne conta il doppio.
    let fold = |a: &Analysis| [1.0, 2.0, 0.5].map(|f| bpm / (a.bpm * f)).into_iter().min_by(|x, y| x.ln().abs().total_cmp(&y.ln().abs())).unwrap() * a.bpm / bpm;
    let (a, b) = (&files[0].1.1, &files[1 % files.len()].1.1);
    let (pa, pb) = (peak(a), peak(b) / fold(b));
    let second = if files.len() > 1 { "b" } else { "a" };
    let score = Score {
        name: "prova".into(),
        bpm,
        songs: files.iter().map(|f| (f.0.clone(), f.0.clone())).collect(),
        clips: vec![
            Clip { song: "a".into(), at: 0.0, beats: 32.0, from: (pa - 32.0).max(0.0), lines: BTreeMap::from([(Knob::Filter, vec![[16.0, 0.0], [31.5, 0.6]])]), moves: vec![Trick { kind: TrickKind::Roll, at: 28.0, beats: 2.0, slice: 0.5 }, Trick { kind: TrickKind::Roll, at: 30.0, beats: 1.5, slice: 0.25 }, Trick { kind: TrickKind::Cut, at: 31.5, beats: 0.5, slice: 0.25 }], ..Default::default() },
            Clip { song: second.into(), at: 32.0, beats: 64.0, from: pb.max(0.0), ..Default::default() },
            Clip { song: "a".into(), at: 80.0, beats: 48.0, from: pa, lines: BTreeMap::from([(Knob::Low, vec![[0.0, -40.0], [15.9, -40.0], [16.0, 0.0]]), (Knob::Volume, vec![[0.0, 0.0], [8.0, 1.0]])]), ..Default::default() },
        ],
        ..Default::default()
    };
    let shelf = Files(files.into_iter().collect());
    let start = std::time::Instant::now();
    let (frames, report) = render(&score, &shelf, RATE).unwrap();
    println!("{report:#?} in {:?}", start.elapsed());
    kalulu_player::write_wav(out.as_ref(), &frames).unwrap();
    let again = listen(&out);
    println!("riascoltato: {:.2} bpm (volevo {bpm:.2}), sicuro {:.2}, primo battito a {:.3} s", again.bpm, again.beat_confidence, again.beat_at(0).rem_euclid(again.beat_period()));
    // Scatti tra un istante e l'altro: uno schiocco è un salto isolato molto più grande di quelli attorno.
    let jump = |i: usize| (frames[i][0] - frames[i - 1][0]).abs();
    let clicks = (200..frames.len() - 200).filter(|&i| jump(i) > 0.35 && (i - 12..i + 12).filter(|j| *j != i).map(jump).fold(0.0, f32::max) < jump(i) * 0.25).count();
    println!("schiocchi sospetti: {clicks}");
}
