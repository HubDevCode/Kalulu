//! La registrazione su Windows: il microfono, o ciò che esce dalle casse.

use super::{Heard, Source};
use crate::output::system::{Com, devices, format};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient, IAudioClient,
    eCapture, eMultimedia, eRender,
};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::core::{HSTRING, Result};

/// Quanto può tenere da parte Windows, in centinaia di nanosecondi: mezzo secondo.
const KEPT: i64 = 5_000_000;
const PAUSE: Duration = Duration::from_millis(20);
/// Se nessuno suona Windows non manda niente: oltre questo ritardo il silenzio lo si mette qui.
const LATE: Duration = Duration::from_millis(300);

/// Ascolta finché `during` lavora.
pub fn with<T>(source: &Source, rate: u32, sender: Sender<Heard>, during: impl FnOnce() -> T) -> T {
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            if let Err(e) = listen(source, rate, &sender, &stop) {
                sender.send(Heard::Failed(e.message())).ok();
            }
        });
        let result = during();
        stop.store(true, Relaxed);
        result
    })
}

fn listen(source: &Source, rate: u32, sender: &Sender<Heard>, stop: &AtomicBool) -> Result<()> {
    let _com = Com::start()?;
    let all = devices()?;
    // SAFETY: firme di WASAPI; ogni pezzo preso si rende prima di chiederne un altro.
    unsafe {
        let device = match source {
            Source::Microphone => all.GetDefaultAudioEndpoint(eCapture, eMultimedia)?,
            Source::System => all.GetDefaultAudioEndpoint(eRender, eMultimedia)?,
            Source::Node(name) => all.GetDevice(&HSTRING::from(name.as_str()))?,
        };
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let outside = if *source == Source::Microphone { 0 } else { AUDCLNT_STREAMFLAGS_LOOPBACK };
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            outside | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            KEPT,
            0,
            &format(rate, 1),
            None,
        )?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let (start, mut heard) = (Instant::now(), 0usize);
        while !stop.load(Relaxed) {
            std::thread::sleep(PAUSE);
            while capture.GetNextPacketSize()? > 0 {
                let (mut data, mut count, mut flags) = (std::ptr::null_mut(), 0, 0);
                capture.GetBuffer(&mut data, &mut count, &mut flags, None, None)?;
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
                let part = if silent { vec![0.0; count as usize] } else { std::slice::from_raw_parts(data.cast::<f32>(), count as usize).to_vec() };
                capture.ReleaseBuffer(count)?;
                heard += part.len();
                sender.send(Heard::Audio(part)).ok();
            }
            let due = (start.elapsed().saturating_sub(LATE).as_secs_f64() * f64::from(rate)) as usize;
            if outside != 0 && due > heard {
                sender.send(Heard::Audio(vec![0.0; due - heard])).ok();
                heard = due;
            }
        }
        let _ = client.Stop();
    }
    Ok(())
}
