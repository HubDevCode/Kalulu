//! Ascolta il microfono, o quello che sta suonando il computer, per riconoscere un brano.

use kalulu_lang::tr;
use crate::output::Error;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

#[cfg(target_os = "android")]
#[path = "capture/aaudio.rs"]
mod system;
#[cfg(target_os = "ios")]
#[path = "capture/iphone.rs"]
mod system;
#[cfg(target_os = "linux")]
#[path = "capture/pipewire.rs"]
mod system;
#[cfg(windows)]
#[path = "capture/wasapi.rs"]
mod system;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Microphone,
    /// La musica che esce dal computer.
    System,
    /// Il nodo con questo nome.
    Node(String),
}

enum Heard {
    Audio(Vec<f32>),
    Failed(String),
}

/// Registra per `length` in un canale. `level` riceve l'intensità da 0 a 1 e può fermare tutto: in quel
/// caso il risultato è `None`.
pub fn record(
    source: &Source,
    rate: u32,
    length: Duration,
    mut level: impl FnMut(f32) -> bool,
) -> Result<Option<Vec<i16>>, Error> {
    let (sender, heard) = channel();
    let wanted = samples(length, rate);
    let mut audio: Vec<i16> = Vec::with_capacity(wanted);
    let whole = system::with(source, rate, sender, || {
        collect(&heard, wanted, &mut |part, loud| {
            audio.extend(part);
            level(loud)
        })
    })?;
    audio.truncate(wanted);
    Ok(whole.then_some(audio))
}

/// Come `record`, ma l'audio passa a `hear` man mano che arriva, con la sua intensità. Falso se è `hear` a
/// fermare tutto.
pub fn stream(source: &Source, rate: u32, length: Duration, mut hear: impl FnMut(&[i16], f32) -> bool) -> Result<bool, Error> {
    let (sender, heard) = channel();
    system::with(source, rate, sender, || collect(&heard, samples(length, rate), &mut hear))
}

fn samples(length: Duration, rate: u32) -> usize {
    (length.as_secs_f64() * f64::from(rate)) as usize
}

fn collect(heard: &Receiver<Heard>, wanted: usize, hear: &mut dyn FnMut(&[i16], f32) -> bool) -> Result<bool, Error> {
    let mut got = 0;
    let mut since = Instant::now();
    while got < wanted {
        match heard.recv_timeout(Duration::from_millis(100)) {
            Ok(Heard::Audio(part)) => {
                since = Instant::now();
                let peak = part.iter().fold(0f32, |m, s| m.max(s.abs()));
                let part: Vec<i16> = part.iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16).collect();
                got += part.len();
                if !hear(&part, peak.min(1.0)) {
                    return Ok(false);
                }
            }
            Ok(Heard::Failed(error)) => return Err(Error(error)),
            Err(_) if since.elapsed() > Duration::from_secs(5) => {
                return Err(Error(tr("no sound is coming in").into()));
            }
            Err(_) if !hear(&[], 0.0) => return Ok(false),
            Err(_) => {}
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hands_over_the_sound_as_it_arrives() {
        let (sender, heard) = channel();
        for _ in 0..4 {
            sender.send(Heard::Audio(vec![0.5; 100])).unwrap();
        }
        let mut parts = Vec::new();
        assert!(collect(&heard, 250, &mut |part, loud| { parts.push((part.len(), loud)); true }).unwrap());
        assert_eq!(parts, [(100, 0.5); 3]);
        assert!(!collect(&heard, 250, &mut |_, _| false).unwrap());
        sender.send(Heard::Failed("no".into())).unwrap();
        assert!(collect(&heard, 250, &mut |_, _| true).is_err());
    }

    /// Suona piano un tono e lo riascolta mentre esce. Da lanciare con un'uscita finta.
    #[cfg(windows)]
    #[test]
    #[ignore = "suona sull'uscita di Windows"]
    fn windows_hears_what_it_plays() {
        use crate::output::{Output, SystemOutput};
        let output = SystemOutput::open(None).unwrap();
        let ring = output.ring().clone();
        ring.set_volume(1.0);
        ring.set_playing(true);
        let (stop, stopped) = channel::<()>();
        let playing = std::thread::spawn(move || {
            let mut at = 0u32;
            while stopped.try_recv().is_err() {
                let n = ring.space().min(4800) as u32;
                let tone = |i: u32| (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.2;
                ring.write(&(at..at + n).map(|i| [tone(i); 2]).collect::<Vec<_>>());
                at = (at + n) % 48_000;
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        std::thread::sleep(Duration::from_millis(500));
        let heard = record(&Source::System, 16_000, Duration::from_secs(2), |_| true);
        let silence = record(&Source::Microphone, 16_000, Duration::from_secs(1), |_| false);
        stop.send(()).unwrap();
        playing.join().unwrap();
        assert!(silence.unwrap().is_none());
        let heard = heard.unwrap().unwrap();
        assert_eq!(heard.len(), 32_000);
        // Il tono passa per lo zero 880 volte al secondo.
        let turns = heard[8_000..24_000].windows(2).filter(|p| (p[0] < 0) != (p[1] < 0)).count();
        assert!((870..=890).contains(&turns), "{turns}");
        assert!(output.ring().heard() > 48_000);
    }

    /// Serve un nodo di prova che non suona: `KALULU_NODO=nome cargo test … -- --ignored`
    #[test]
    #[ignore = "usa PipeWire"]
    fn dal_vivo_ascolta() {
        let node = Source::Node(std::env::var("KALULU_NODO").unwrap());
        let mut top = 0f32;
        let audio = record(&node, 16_000, Duration::from_secs(2), |l| {
            top = top.max(l);
            true
        });
        println!(
            "{:?} campioni, picco {top}",
            audio.unwrap().map(|a| a.len())
        );
        assert!(
            record(&node, 16_000, Duration::from_secs(9), |_| false)
                .unwrap()
                .is_none()
        );
    }
}
