//! Ascolto dal terminale: serve a provare il player vero, con rete e PipeWire.

use kalulu_dj::Mode;
use kalulu_player::{
    Event, SystemOutput, Controls, Online, Output, Player, Settings, Silent, cache::AudioCache,
};
use kalulu_youtube::pages::Song;
use kalulu_youtube::{Locale, YouTube, video_id};
use std::io::BufRead;
use std::time::{Duration, Instant};

/// `mode` è "niente", "dissolvenza" o "dj"; `output` è un nodo PipeWire, "-" per quello normale o "muto".
/// Dallo stdin: `p` pausa, `n` avanti, `b` indietro, `s SECONDI` salta, `v 0-100` volume, `q` esce.
pub fn run(mode: &str, output: &str, songs: &[&str]) -> crate::Res<()> {
    let cache = std::env::temp_dir().join("kalulu-prova");
    let youtube = YouTube::new(Locale::system(), Some(cache.join("youtube")));
    youtube.warm();
    let audio = AudioCache::new(cache.join("audio"));
    let library = Online::new(youtube, audio, Box::new(|_| None), Box::new(|songs| songs));
    let output: Box<dyn Output> = match output {
        "muto" => Box::new(Silent::new(1.0, false)),
        "-" => Box::new(SystemOutput::open(None)?),
        node => Box::new(SystemOutput::open(Some(node))?),
    };
    let mut settings = Settings::default();
    settings.transition.mode = match mode {
        "dissolvenza" => Mode::Crossfade,
        "dj" => Mode::Dj,
        _ => Mode::Off,
    };
    let player = Player::new(library, output, settings);
    let _controls = Controls::start(player.clone(), || {}, || std::process::exit(0));
    let songs = songs.iter().map(|s| {
        video_id(s).map(|id| Song {
            id: id.into(),
            title: id.into(),
            ..Default::default()
        })
    });
    let songs = songs.collect::<Result<Vec<_>, _>>()?;
    let start = Instant::now();
    let events = player.subscribe();
    player.play(songs, 0, None);
    let watched = player.clone();
    std::thread::spawn(move || {
        loop {
            let ms = start.elapsed().as_millis();
            match events.recv_timeout(Duration::from_secs(2)) {
                Ok(Event::State(s)) => println!(
                    "{ms:>7} {:?}, {} in coda, {} ms",
                    s.status,
                    s.queue.entries().len(),
                    s.duration_ms
                ),
                Ok(Event::Started { song, .. }) => println!("{ms:>7} parte {}", song.title),
                Ok(Event::Listened { song, heard_ms, .. }) => {
                    println!("{ms:>7} ascoltato {} per {heard_ms} ms", song.title)
                }
                Ok(Event::Dj) => println!(
                    "{ms:>7} prossimo passaggio: {:?}",
                    watched.next_transition().map(|t| t.style)
                ),
                Err(_) => {
                    let p = watched.position();
                    let mix = p
                        .mix
                        .map_or(String::new(), |m| format!(", mix {:.0}%", m * 100.0));
                    println!(
                        "{ms:>7} a {} ms, scaricato {:.0}%{mix}",
                        p.ms,
                        p.loaded * 100.0
                    );
                }
            }
        }
    });
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let (command, value) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        println!("{:>7} > {line}", start.elapsed().as_millis());
        match command {
            "p" => player.toggle(),
            "n" => player.next(),
            "b" => player.previous(),
            "s" => player.seek(value.parse::<u64>()? * 1000),
            "v" => player.set_volume(value.parse::<f32>()? / 100.0),
            "q" => break,
            _ => println!("p, n, b, s SECONDI, v 0-100, q"),
        }
    }
    Ok(())
}
