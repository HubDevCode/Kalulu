//! Quanta memoria chiede davvero la separazione.
//! `QUANTE=2 cargo test -p kalulu-stems --test memoria -- --ignored --nocapture`

use kalulu_player::Splitter;
use kalulu_stems::Model;
use std::time::Instant;

fn memory(what: &str) -> u64 {
    let text = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = text.lines().find(|l| l.starts_with(what)).unwrap();
    line.split_whitespace().nth(1).unwrap().parse::<u64>().unwrap() / 1024
}

#[test]
#[ignore = "vuole il modello da 166 MB"]
fn la_separazione_sta_in_poca_memoria() {
    let dir = std::path::PathBuf::from(std::env::var("HOME").unwrap()).join(".cache/kalulu/modelli");
    let model = Model::find(&dir).expect("il modello non è scaricato");
    let number = |name: &str, or: usize| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let (at_once, seconds) = (number("QUANTE", 1), number("SECONDI", 12));
    let mix: Vec<[f32; 2]> = (0..44_100 * seconds).map(|i| [0.3 * (i as f32 * 0.02).sin(); 2]).collect();
    println!("prima {} MB", memory("VmRSS"));
    for round in 0..2 {
        let start = Instant::now();
        std::thread::scope(|s| {
            for _ in 0..at_once {
                s.spawn(|| model.split(&mix, &|| true).unwrap());
            }
        });
        println!("giro {round}: {:.1} s, dopo {} MB, massimo {} MB", start.elapsed().as_secs_f32(), memory("VmRSS"), memory("VmHWM"));
    }
    assert!(memory("VmHWM") < 2500, "{} MB", memory("VmHWM"));
}
