//! Prove dal vivo dei client di YouTube.

use kalulu_youtube::{Hints, Locale, Options, YouTube, catalog::CATALOG};
use std::time::{Duration, Instant};

/// Prova un profilo alla volta: quanto ci mette a partire e a finire.
pub fn clients(id: &str, only: &[&str]) {
    let yt = YouTube::new(Locale::system(), None);
    for profile in CATALOG.iter().filter(|p| only.is_empty() || only.contains(&p.id)) {
        let options = Options { hints: Hints { force: Some(profile.id.into()), ..Default::default() }, ..Default::default() };
        let start = Instant::now();
        match yt.open(id, &options) {
            Ok(audio) => {
                let first = start.elapsed().as_millis();
                let end = audio.download.wait_complete(Duration::from_secs(20));
                println!(
                    "{:22} itag {:3} primo {first} ms, {:.0}% in {} ms {}",
                    profile.id, audio.format.itag, audio.download.progress() * 100.0, start.elapsed().as_millis(),
                    end.err().map(|e| e.to_string()).unwrap_or_default(),
                );
            }
            Err(e) => println!("{:22} {} ms: {e}", profile.id, start.elapsed().as_millis()),
        }
    }
}
