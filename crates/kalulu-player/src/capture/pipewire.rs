//! La registrazione sul computer.

use kalulu_lang::tr;
use super::{Heard, Source};
use crate::output::system::format;
use pipewire as pw;
use pw::spa::pod::Pod;
use pw::spa::utils::Direction;
use std::sync::mpsc::Sender;

struct Quit;

/// Ascolta finché `during` lavora.
pub fn with<T>(source: &Source, rate: u32, sender: Sender<Heard>, during: impl FnOnce() -> T) -> T {
    let (quit, commands) = pw::channel::channel();
    let source = source.clone();
    let thread = std::thread::spawn(move || {
        let failed = sender.clone();
        let hear = move |audio: &[f32]| drop(sender.send(Heard::Audio(audio.to_vec())));
        if let Err(e) = listen(&source, rate, hear, commands) {
            failed.send(Heard::Failed(e.to_string())).ok();
        }
    });
    let result = during();
    quit.send(Quit).ok();
    thread.join().ok();
    result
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
    let stream = pw::stream::StreamRc::new(core, tr("Recognition"), props)?;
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
