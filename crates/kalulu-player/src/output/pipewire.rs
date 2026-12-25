//! L'uscita del computer.

use kalulu_lang::tr;
use super::{Error, Output, Ring, Voice};
use crate::decoder::RATE;
use kalulu_dj::Frame;
use pipewire as pw;
use pw::spa::{self, param::audio, pod::Pod, utils::Direction};
use std::sync::atomic::Ordering::*;
use std::sync::{Arc, mpsc};
use std::time::Duration;

enum Command {
    Active(bool),
    Quit,
}

pub struct SystemOutput {
    ring: Arc<Ring>,
    commands: pw::channel::Sender<Command>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl SystemOutput {
    /// `target` è il nome del nodo su cui suonare; `None` per quello predefinito.
    pub fn open(target: Option<&str>) -> Result<Self, Error> {
        let ring = Arc::new(Ring::default());
        let (commands, receiver) = pw::channel::channel();
        let (ready, opened) = mpsc::channel();
        let (shared, target) = (ring.clone(), target.map(String::from));
        let thread = std::thread::Builder::new()
            .name("kalulu-pipewire".into())
            .spawn(move || {
                if let Err(e) = run(shared, target, receiver, &ready) {
                    ready.send(Err(Error(e.to_string()))).ok();
                }
            })
            .map_err(|e| Error(e.to_string()))?;
        let output = Self {
            ring,
            commands,
            thread: Some(thread),
        };
        opened
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| Error(tr("PipeWire isn't responding").into()))??;
        Ok(output)
    }
}

impl Output for SystemOutput {
    fn ring(&self) -> &Arc<Ring> {
        &self.ring
    }

    fn set_active(&self, active: bool) {
        self.commands.send(Command::Active(active)).ok();
    }
}

impl Drop for SystemOutput {
    fn drop(&mut self) {
        self.commands.send(Command::Quit).ok();
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

/// Il formato audio come lo vuole PipeWire: f32 a uno o due canali.
pub(crate) fn format(rate: u32, channels: u32) -> Result<Vec<u8>, pw::Error> {
    let mut info = audio::AudioInfoRaw::new();
    info.set_format(audio::AudioFormat::F32LE);
    info.set_rate(rate);
    info.set_channels(channels);
    let mut position = [0; audio::MAX_CHANNELS];
    if channels == 2 {
        position[0] = spa::sys::SPA_AUDIO_CHANNEL_FL;
        position[1] = spa::sys::SPA_AUDIO_CHANNEL_FR;
    } else {
        position[0] = spa::sys::SPA_AUDIO_CHANNEL_MONO;
    }
    info.set_position(position);
    let object = spa::pod::Object {
        type_: spa::utils::SpaTypes::ObjectParamFormat.as_raw(),
        id: spa::param::ParamType::EnumFormat.as_raw(),
        properties: info.into(),
    };
    let bytes = spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(object),
    );
    Ok(bytes.map_err(|_| pw::Error::CreationFailed)?.0.into_inner())
}

fn run(
    ring: Arc<Ring>,
    target: Option<String>,
    commands: pw::channel::Receiver<Command>,
    ready: &mpsc::Sender<Result<(), Error>>,
) -> Result<(), pw::Error> {
    pw::init();
    let main_loop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&main_loop, None)?;
    let core = context.connect_rc(None)?;
    let mut props = pw::properties::properties! {
        *pw::keys::MEDIA_TYPE => "Audio",
        *pw::keys::MEDIA_CATEGORY => "Playback",
        *pw::keys::MEDIA_ROLE => "Music",
        *pw::keys::APP_NAME => "Kalulu",
        *pw::keys::NODE_NAME => "kalulu",
        *pw::keys::NODE_LATENCY => "1024/48000",
        // Se la scheda sta a 44100 si converte una volta sola, dentro PipeWire.
        "node.rate" => "1/48000",
    };
    if let Some(target) = target {
        props.insert(*pw::keys::TARGET_OBJECT, target);
        // Se quel nodo sparisce non si finisce per sbaglio su un'altra uscita.
        props.insert("node.dont-fallback", "true");
    }
    let stream = pw::stream::StreamRc::new(core, tr("Music"), props)?;
    let quit = main_loop.clone();
    let _commands = commands.attach(main_loop.loop_(), {
        let stream = stream.clone();
        move |command| match command {
            Command::Active(active) => drop(stream.set_active(active)),
            Command::Quit => quit.quit(),
        }
    });
    let _listener = stream
        .add_local_listener_with_user_data((ring, Voice::default()))
        .process(|stream, (ring, voice)| {
            if let Ok(time) = stream.time() {
                let rate = time.rate();
                let delay = time.delay().max(0) as u64 * u64::from(rate.num) * u64::from(RATE)
                    / u64::from(rate.denom.max(1));
                ring.delay.store(delay + time.queued() / 8, Relaxed);
            }
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let wanted = buffer.requested() as usize;
            let Some(data) = buffer.datas_mut().first_mut() else {
                return;
            };
            let Some(bytes) = data.data() else { return };
            // SAFETY: ogni sequenza di byte è un f32 valido; la parte non allineata si lascia da parte.
            let (_, frames, _) = unsafe { bytes.align_to_mut::<Frame>() };
            let n = if wanted > 0 {
                wanted.min(frames.len())
            } else {
                frames.len()
            };
            ring.pull(&mut frames[..n], voice);
            let chunk = data.chunk_mut();
            *chunk.offset_mut() = 0;
            *chunk.stride_mut() = 8;
            *chunk.size_mut() = (n * 8) as u32;
        })
        .register()?;

    let bytes = format(RATE, 2)?;
    let mut params = [Pod::from_bytes(&bytes).ok_or(pw::Error::CreationFailed)?];
    let flags = pw::stream::StreamFlags::AUTOCONNECT
        | pw::stream::StreamFlags::MAP_BUFFERS
        | pw::stream::StreamFlags::RT_PROCESS;
    stream.connect(Direction::Output, None, flags, &mut params)?;
    ready.send(Ok(())).ok();
    main_loop.run();
    Ok(())
}
