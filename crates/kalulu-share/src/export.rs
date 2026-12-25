//! Un video dall'inizio alla fine: il pezzo di brano, le immagini una per una e il file.

use kalulu_lang::tr;
use crate::film::{Clip, Film, frames};
use crate::pulse::{FPS, Pulse};
use crate::{Poster, Style, Sung};
use kalulu_player::RATE;
use kalulu_player::decoder::{Decoder, Media};
use kalulu_player::record::{Size, Writer};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

/// Larghezza normale e in alta definizione.
const WIDTHS: (u32, u32) = (720, 1080);
/// Quanto ci mette la musica a salire e a spegnersi, in secondi.
const FADE_IN: f32 = 0.12;
const FADE_OUT: f32 = 0.7;

/// Quanto è pronto e se fermarsi. Lo guarda chi aspetta, da un altro thread.
#[derive(Default)]
pub struct Progress {
    done: AtomicU32,
    pub stop: AtomicBool,
}

impl Progress {
    /// Da 0 a 1.
    pub fn part(&self) -> f32 {
        self.done.load(Relaxed) as f32 / 1000.0
    }
}

/// Un video da scrivere.
pub struct Job {
    pub poster: Poster,
    pub style: Style,
    pub lines: Vec<Sung>,
    pub clip: Option<Clip>,
    /// Il pezzo di brano, com'esce da [`listen`].
    pub sound: Vec<[f32; 2]>,
    pub start: f32,
    pub path: PathBuf,
}

/// Il pezzo di brano che comincia a `start` e dura `seconds`. Più corto se il brano finisce prima.
pub fn listen(media: Box<dyn Media>, start: f32, seconds: f32, stop: &AtomicBool) -> Result<Vec<[f32; 2]>, String> {
    let mut decoder = Decoder::open(media).map_err(|e| e.to_string())?;
    if start > 0.0 {
        decoder.seek((start * 1000.0) as u64).map_err(|e| e.to_string())?;
    }
    let most = (seconds * RATE as f32) as usize;
    let mut sound = Vec::with_capacity(most + 4096);
    while sound.len() < most && !stop.load(Relaxed) && decoder.next(&mut sound).map_err(|e| e.to_string())? {}
    sound.truncate(most);
    if sound.is_empty() { Err(tr("the chosen clip is empty").into()) } else { Ok(sound) }
}

/// Alza e abbassa il volume ai due capi, così non si sente lo stacco.
fn fade(sound: &mut [[f32; 2]]) {
    let (up, down, long) = ((FADE_IN * RATE as f32) as usize, (FADE_OUT * RATE as f32) as usize, sound.len());
    for (i, s) in sound.iter_mut().enumerate() {
        let gain = (i as f32 / up as f32).min((long - i) as f32 / down as f32).min(1.0);
        if gain < 1.0 {
            *s = s.map(|v| v * gain);
        }
    }
}

/// Scrive il video. `Ok(false)` se lo si è fermato: il file a metà viene tolto.
pub fn export(mut job: Job, progress: &Progress) -> Result<bool, String> {
    let pulse = Pulse::of(&job.sound);
    let count = frames(job.sound.len() as f32 / RATE as f32).max(1);
    fade(&mut job.sound);
    let width = if job.style.sharp { WIDTHS.1 } else { WIDTHS.0 };
    let mut film = Film::new(&job.poster, &job.style, job.lines, job.clip.as_ref(), pulse, job.start, width);
    let (width, height) = film.size();
    let done = (|| {
        let mut writer = Writer::create(&job.path, Size { width, height, rate: FPS }).map_err(|e| e.to_string())?;
        let mut pixels = vec![255; (width * height * 4) as usize];
        // Due processori restano liberi: la musica e l'interfaccia vanno avanti.
        let hands = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(2)).clamp(1, 6);
        let step = (RATE / FPS) as usize;
        for n in 0..count {
            if progress.stop.load(Relaxed) {
                return Ok(false);
            }
            film.draw(n as f32 / FPS as f32, &mut pixels, hands);
            writer.picture(&pixels).map_err(|e| e.to_string())?;
            let from = (n as usize * step).min(job.sound.len());
            writer.sound(&job.sound[from..(from + step).min(job.sound.len())]).map_err(|e| e.to_string())?;
            progress.done.store((n + 1) * 1000 / count, Relaxed);
        }
        writer.finish().map_err(|e| e.to_string())?;
        Ok(true)
    })();
    if !matches!(done, Ok(true)) {
        std::fs::remove_file(&job.path).ok();
    }
    done
}
