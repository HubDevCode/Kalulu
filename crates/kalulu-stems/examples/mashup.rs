//! Prova a mano le parti separate in un remix vero: la voce del secondo brano sulla base del primo.
//! `cargo run -p kalulu-stems --example mashup -- CARTELLA_DEL_MODELLO base.m4a voce.m4a`

use kalulu_dj::{ANALYSIS_RATE, Analysis, Clip, Grid, Kind, Knob, Material, Parts, RemixShelf, Score, ScoreError, analyze, render, sections};
use kalulu_player::decoder::{Decoder, decode_mono};
use kalulu_player::{SPLIT_RATE, Splitter};
use std::fs::File;
use std::sync::Arc;
use std::time::Instant;

struct Files {
    model: kalulu_stems::Model,
    songs: Vec<(String, Arc<Analysis>)>,
}

impl RemixShelf for Files {
    fn analysis(&self, id: &str) -> Result<Arc<Analysis>, ScoreError> {
        Ok(self.songs[id.parse::<usize>().unwrap()].1.clone())
    }
    fn material(&self, id: &str, from: f64, length: f64, parts: bool) -> Result<Material, ScoreError> {
        let mut decoder = Decoder::stereo(Box::new(File::open(&self.songs[id.parse::<usize>().unwrap()].0).unwrap()), SPLIT_RATE).unwrap();
        decoder.seek((from * 1000.0) as u64).unwrap();
        let wanted = (length * f64::from(SPLIT_RATE)) as usize;
        let mut mix = Vec::new();
        while mix.len() < wanted && decoder.next(&mut mix).unwrap() {}
        mix.truncate(wanted);
        let start = Instant::now();
        let parts = parts.then(|| Parts::new(&mix, self.model.split(&mix, &|| true).unwrap()));
        if let Some(p) = &parts {
            println!("{id}: {length:.0} s separati in {:.1} s; batteria, basso, strumenti, voce: {:.0?} dB", start.elapsed().as_secs_f64(), p.loudness(0, p.len()));
        }
        Ok(Material { mix, parts: parts.map(Arc::new) })
    }
    fn progress(&self, _: f64) -> bool {
        true
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let model = kalulu_stems::Model::find(args.next().unwrap().as_ref()).expect("manca il modello");
    let songs: Vec<_> = args.map(|p| { let a = analyze(&decode_mono(Box::new(File::open(&p).unwrap()), ANALYSIS_RATE as u32, || true).unwrap()); (p, Arc::new(a)) }).collect();
    let peak = |a: &Analysis| { let g = Grid::of(a).unwrap(); (g.beat(sections(a).iter().filter(|s| s.kind == Kind::Peak).nth(1).map_or(a.duration / 2.0, |s| s.start)) / 4.0).round() * 4.0 };
    let bpm = songs[0].1.bpm;
    println!("{:.1} e {:.1} bpm, {:?} e {:?}", bpm, songs[1].1.bpm, songs[0].1.camelot(), songs[1].1.camelot());
    let clip = |song: usize, from: f64, parts: Vec<Knob>| Clip { song: song.to_string(), beats: 64.0, from, parts, ..Default::default() };
    let score = Score {
        name: "mashup".into(),
        bpm,
        songs: (0..2).map(|i| (i.to_string(), i.to_string())).collect(),
        clips: vec![clip(0, peak(&songs[0].1), vec![Knob::Drums, Knob::Bass, Knob::Other]), clip(1, peak(&songs[1].1), vec![Knob::Voice])],
        ..Default::default()
    };
    let (frames, report) = render(&score, &Files { model, songs }, SPLIT_RATE).unwrap();
    let mono: Vec<f32> = frames.chunks(4).map(|c| c.iter().map(|f| f[0] + f[1]).sum::<f32>() / (2 * c.len()) as f32).collect();
    let again = analyze(&mono);
    println!("{report:?}\nriascoltato: {:.2} bpm, sicuro {:.2}", again.bpm, again.beat_confidence);
}
