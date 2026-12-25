//! Ascolta il microfono, o quello che sta suonando il computer, per riconoscere un brano.

use crate::output::Error;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

#[cfg(target_os = "android")]
#[path = "capture/aaudio.rs"]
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
    system::with(source, rate, sender, || collect(&heard, rate, length, &mut level))
}

fn collect(
    heard: &Receiver<Heard>,
    rate: u32,
    length: Duration,
    level: &mut dyn FnMut(f32) -> bool,
) -> Result<Option<Vec<i16>>, Error> {
    let wanted = (length.as_secs_f64() * f64::from(rate)) as usize;
    let mut audio: Vec<i16> = Vec::with_capacity(wanted);
    let mut since = Instant::now();
    while audio.len() < wanted {
        match heard.recv_timeout(Duration::from_millis(100)) {
            Ok(Heard::Audio(part)) => {
                since = Instant::now();
                let peak = part.iter().fold(0f32, |m, s| m.max(s.abs()));
                audio.extend(part.iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16));
                if !level(peak.min(1.0)) {
                    return Ok(None);
                }
            }
            Ok(Heard::Failed(error)) => return Err(Error(error)),
            Err(_) if since.elapsed() > Duration::from_secs(5) => {
                return Err(Error("non arriva nessun suono".into()));
            }
            Err(_) if !level(0.0) => return Ok(None),
            Err(_) => {}
        }
    }
    audio.truncate(wanted);
    Ok(Some(audio))
}

#[cfg(test)]
mod tests {
    use super::*;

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
