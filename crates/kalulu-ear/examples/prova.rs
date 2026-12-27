//! Prova dal vivo coi due servizi veri: `cargo run -p kalulu-ear --example prova -- brano.s16 …`
//! Con `SOLO_MELODIA=1` l'impronta tace. I file sono audio grezzo a 16 bit, un canale, 16000 campioni al secondo, dati alla velocità vera.

use kalulu_hum::Session;
use kalulu_services::recognize::{RATE, Recognizer};
use kalulu_youtube::{Locale, YouTube};
use std::time::{Duration, Instant};

fn main() {
    // Tutti insieme: ognuno dura quanto un ascolto.
    let all: Vec<_> = std::env::args().skip(1).map(|file| std::thread::spawn(move || (hear(&file), file))).collect();
    for one in all {
        let ((heard, secs), file) = one.join().unwrap();
        println!("{file}\n  {secs:.1} s: {heard}");
    }
}

fn hear(file: &str) -> (String, f32) {
    let bytes = std::fs::read(file).unwrap();
    let audio: Vec<i16> = bytes.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
    let recognizer = Recognizer::new(YouTube::new(Locale::system(), None), kalulu_data::Data::in_memory().unwrap());
    let alone = std::env::var_os("SOLO_MELODIA").is_some();
    let start = Instant::now();
    let heard = kalulu_ear::listen(
        |give| {
            let most = RATE as usize * kalulu_ear::LISTEN.as_secs() as usize;
            for (i, part) in audio[..audio.len().min(most)].chunks(RATE as usize / 20).enumerate() {
                std::thread::sleep((start + Duration::from_millis(50) * (i as u32 + 1)).saturating_duration_since(Instant::now()));
                if !give(part, 0.5) {
                    return Ok::<_, ()>(false);
                }
            }
            Ok(true)
        },
        move |audio| if alone { Ok(None) } else { recognizer.identify(audio).map_err(|e| e.to_string()) },
        Some(Session::start("it", "IT")),
        |_| true,
        || {},
    );
    let short = |hits: &[kalulu_hum::Hit]| hits.iter().take(4).map(|h| format!("{} {} – {}", h.sure.map_or("esatta".into(), |s| format!("{s}%")), h.title, h.artist)).collect::<Vec<_>>().join(" | ");
    let text = match heard.unwrap().unwrap() {
        kalulu_ear::Heard::Song(song, others) => format!("IMPRONTA {} – {} [{}]", song.title, song.artist, short(&others)),
        kalulu_ear::Heard::Tune(hits) => format!("MELODIA {}", short(&hits)),
        kalulu_ear::Heard::Perhaps(hits) => format!("FORSE {}", short(&hits)),
        other => format!("{other:?}"),
    };
    (text, start.elapsed().as_secs_f32())
}
