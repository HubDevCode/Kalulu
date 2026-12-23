//! Ascolta il microfono, o quello che sta suonando il computer, per riconoscere un brano.

use crate::output::{Error, format};
use pipewire as pw;
use pw::spa::pod::Pod;
use pw::spa::utils::Direction;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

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

struct Quit;

/// Registra per `length` in un canale. `level` riceve l'intensità da 0 a 1 e può fermare tutto: in quel
/// caso il risultato è `None`.
pub fn record(
    source: &Source,
    rate: u32,
    length: Duration,
    mut level: impl FnMut(f32) -> bool,
) -> Result<Option<Vec<i16>>, Error> {
    let (sender, heard) = channel();
    let (quit, commands) = pw::channel::channel();
    let source = source.clone();
    let thread = std::thread::spawn(move || {
        let failed = sender.clone();
        let hear = move |audio: &[f32]| drop(sender.send(Heard::Audio(audio.to_vec())));
        if let Err(e) = listen(&source, rate, hear, commands) {
            failed.send(Heard::Failed(e.to_string())).ok();
        }
    });
    let result = collect(&heard, rate, length, &mut level);
    quit.send(Quit).ok();
    thread.join().ok();
    result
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

fn listen(
    source: &Source,
    rate: u32,
    hear: impl FnMut(&[f32]) + 'static,
    commands: pw::channel::Receiver<Quit>,
) -> Result<(), pw::Error> {
    pw::init();
    let main_loop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&main_loop, None)?;
    let core = context.connect_rc(None)?;
    let mut props = pw::properties::properties! {
        *pw::keys::MEDIA_TYPE => "Audio",
        *pw::keys::MEDIA_CATEGORY => "Capture",
        *pw::keys::MEDIA_ROLE => "Music",
        *pw::keys::APP_NAME => "Kalulu",
        *pw::keys::NODE_NAME => "kalulu-ascolto",
    };
    match source {
        Source::Microphone => {}
        Source::System => props.insert(*pw::keys::STREAM_CAPTURE_SINK, "true"),
        Source::Node(name) => {
            props.insert(*pw::keys::TARGET_OBJECT, name.as_str());
            props.insert(*pw::keys::STREAM_CAPTURE_SINK, "true");
            props.insert("node.dont-fallback", "true");
        }
    }
    let stream = pw::stream::StreamRc::new(core, "Riconoscimento", props)?;
    let quit = main_loop.clone();
    let _commands = commands.attach(main_loop.loop_(), move |Quit| quit.quit());
    let _listener = stream
        .add_local_listener_with_user_data(hear)
        .process(|stream, hear| {
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let Some(data) = buffer.datas_mut().first_mut() else {
                return;
            };
            let (start, size) = (data.chunk().offset() as usize, data.chunk().size() as usize);
            let Some(bytes) = data.data().and_then(|b| b.get(start..start + size)) else {
                return;
            };
            let (samples, _) = bytes.as_chunks::<4>();
            hear(
                &samples
                    .iter()
                    .map(|s| f32::from_le_bytes(*s))
                    .collect::<Vec<_>>(),
            );
        })
        .register()?;
    let bytes = format(rate, 1)?;
    let mut params = [Pod::from_bytes(&bytes).ok_or(pw::Error::CreationFailed)?];
    let flags = pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS;
    stream.connect(Direction::Input, None, flags, &mut params)?;
    main_loop.run();
    Ok(())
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
