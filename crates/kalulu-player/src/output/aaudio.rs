//! L'uscita di Android. Se si staccano le cuffie il flusso muore: se ne apre un altro.

use super::{Error, Output, Ring, Voice};
use crate::decoder::RATE;
use kalulu_dj::Frame;
use std::ffi::{CStr, c_char, c_void};
use std::ptr;
use std::sync::atomic::Ordering::*;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

type Raw = *mut c_void;

#[link(name = "aaudio")]
unsafe extern "C" {
    fn AAudio_createStreamBuilder(builder: *mut Raw) -> i32;
    fn AAudio_convertResultToText(result: i32) -> *const c_char;
    fn AAudioStreamBuilder_setDirection(builder: Raw, direction: i32);
    fn AAudioStreamBuilder_setFormat(builder: Raw, format: i32);
    fn AAudioStreamBuilder_setSampleRate(builder: Raw, rate: i32);
    fn AAudioStreamBuilder_setChannelCount(builder: Raw, channels: i32);
    fn AAudioStreamBuilder_setPerformanceMode(builder: Raw, mode: i32);
    fn AAudioStreamBuilder_setDataCallback(builder: Raw, call: extern "C" fn(Raw, Raw, Raw, i32) -> i32, user: Raw);
    fn AAudioStreamBuilder_setErrorCallback(builder: Raw, call: extern "C" fn(Raw, Raw, i32), user: Raw);
    fn AAudioStreamBuilder_openStream(builder: Raw, stream: *mut Raw) -> i32;
    fn AAudioStreamBuilder_delete(builder: Raw) -> i32;
    fn AAudioStream_requestStart(stream: Raw) -> i32;
    fn AAudioStream_requestPause(stream: Raw) -> i32;
    fn AAudioStream_requestStop(stream: Raw) -> i32;
    fn AAudioStream_waitForStateChange(stream: Raw, now: i32, next: *mut i32, nanoseconds: i64) -> i32;
    fn AAudioStream_close(stream: Raw) -> i32;
    fn AAudioStream_getFramesWritten(stream: Raw) -> i64;
    fn AAudioStream_getFramesRead(stream: Raw) -> i64;
    fn AAudioStream_read(stream: Raw, buffer: *mut c_void, frames: i32, nanoseconds: i64) -> i32;
}

const OUTPUT: i32 = 0;
const INPUT: i32 = 1;
const FLOAT: i32 = 2;
/// Blocchi grandi e meno batteria: per la musica non serve rispondere in un lampo.
const POWER_SAVING: i32 = 11;
const STOPPING: i32 = 9;

fn check(result: i32) -> Result<(), Error> {
    if result >= 0 {
        return Ok(());
    }
    // SAFETY: AAudio restituisce sempre un testo fisso.
    let text = unsafe { CStr::from_ptr(AAudio_convertResultToText(result)) };
    Err(Error(text.to_string_lossy().into_owned()))
}

/// Un flusso aperto; lasciandolo cadere si chiude.
struct Stream(Raw);

// SAFETY: AAudio permette di comandare un flusso da qualsiasi thread, uno alla volta.
unsafe impl Send for Stream {}

impl Stream {
    fn open(direction: i32, rate: u32, channels: i32, set: impl FnOnce(Raw)) -> Result<Self, Error> {
        let (mut builder, mut stream) = (ptr::null_mut(), ptr::null_mut());
        // SAFETY: il costruttore è valido finché non si elimina, qui sotto.
        unsafe {
            check(AAudio_createStreamBuilder(&mut builder))?;
            AAudioStreamBuilder_setDirection(builder, direction);
            AAudioStreamBuilder_setFormat(builder, FLOAT);
            AAudioStreamBuilder_setSampleRate(builder, rate as i32);
            AAudioStreamBuilder_setChannelCount(builder, channels);
            set(builder);
            let opened = AAudioStreamBuilder_openStream(builder, &mut stream);
            AAudioStreamBuilder_delete(builder);
            check(opened)?;
        }
        Ok(Self(stream))
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: si aspetta che finisca l'ultima chiamata prima di chiudere; dopo non si usa più.
        unsafe {
            AAudioStream_requestStop(self.0);
            let mut next = 0;
            AAudioStream_waitForStateChange(self.0, STOPPING, &mut next, 500_000_000);
            AAudioStream_close(self.0);
        }
    }
}

/// Quello che serve al thread audio: suo soltanto.
struct Context {
    ring: Arc<Ring>,
    voice: Voice,
    owner: Weak<Mutex<Inner>>,
}

struct Inner {
    /// Prima il flusso, poi ciò che usa: si chiudono in quest'ordine.
    stream: Option<Stream>,
    context: *mut Context,
    active: bool,
}

// SAFETY: `context` lo tocca solo il thread audio, e si libera quando il flusso è chiuso.
unsafe impl Send for Inner {}

impl Inner {
    fn close(&mut self) {
        self.stream = None;
        if !self.context.is_null() {
            // SAFETY: viene da `Box::into_raw` e il flusso che lo usava è chiuso.
            drop(unsafe { Box::from_raw(self.context) });
            self.context = ptr::null_mut();
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.close();
    }
}

pub struct SystemOutput {
    ring: Arc<Ring>,
    inner: Arc<Mutex<Inner>>,
}

fn lock(inner: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    inner.lock().unwrap_or_else(PoisonError::into_inner)
}

extern "C" fn fill(stream: Raw, context: Raw, data: Raw, frames: i32) -> i32 {
    // SAFETY: AAudio chiama da un thread solo, con `frames` istanti stereo in virgola mobile.
    unsafe {
        let context = &mut *context.cast::<Context>();
        let queued = AAudioStream_getFramesWritten(stream) - AAudioStream_getFramesRead(stream);
        context.ring.delay.store(queued.max(0) as u64, Relaxed);
        let out = std::slice::from_raw_parts_mut(data.cast::<Frame>(), frames.max(0) as usize);
        context.ring.pull(out, &mut context.voice);
    }
    0
}

/// Il dispositivo è sparito. Da qui non si può chiudere niente: lo fa un altro thread.
extern "C" fn lost(_: Raw, context: Raw, _: i32) {
    // SAFETY: il contesto vive più del flusso che sta chiamando.
    let owner = unsafe { (*context.cast::<Context>()).owner.clone() };
    std::thread::spawn(move || {
        // Mentre si passa da un'uscita all'altra Android può rifiutare per un po'.
        for (turn, wait) in [0, 200, 500, 1000, 2000, 4000].into_iter().enumerate() {
            std::thread::sleep(Duration::from_millis(wait));
            let Some(inner) = owner.upgrade() else { return };
            // Ripartendo ne ha già aperto uno chi comanda.
            if turn > 0 && lock(&inner).stream.is_some() {
                return;
            }
            match start(&inner) {
                Ok(()) => return,
                Err(e) => eprintln!("{e}"),
            }
        }
    });
}

/// Apre un flusso nuovo al posto di quello che c'è.
fn start(shared: &Arc<Mutex<Inner>>) -> Result<(), Error> {
    let mut inner = lock(shared);
    if inner.context.is_null() {
        return Ok(());
    }
    inner.stream = None;
    let context = inner.context;
    let stream = Stream::open(OUTPUT, RATE, 2, |builder| {
        // SAFETY: `context` resta valido finché il flusso è aperto.
        unsafe {
            AAudioStreamBuilder_setPerformanceMode(builder, POWER_SAVING);
            AAudioStreamBuilder_setDataCallback(builder, fill, context.cast());
            AAudioStreamBuilder_setErrorCallback(builder, lost, context.cast());
        }
    })?;
    if inner.active {
        // SAFETY: il flusso è appena stato aperto.
        check(unsafe { AAudioStream_requestStart(stream.0) })?;
    }
    inner.stream = Some(stream);
    Ok(())
}

impl SystemOutput {
    /// Android sceglie da sé dove suonare: `target` serve solo sul computer.
    pub fn open(_target: Option<&str>) -> Result<Self, Error> {
        let ring = Arc::new(Ring::default());
        let inner = Arc::new_cyclic(|owner| {
            let context = Context { ring: ring.clone(), voice: Voice::default(), owner: owner.clone() };
            Mutex::new(Inner { stream: None, context: Box::into_raw(Box::new(context)), active: true })
        });
        start(&inner)?;
        Ok(Self { ring, inner })
    }
}

impl Output for SystemOutput {
    fn ring(&self) -> &Arc<Ring> {
        &self.ring
    }

    fn set_active(&self, active: bool) {
        let mut inner = lock(&self.inner);
        inner.active = active;
        let result = match &inner.stream {
            // SAFETY: il flusso è aperto finché si tiene il lucchetto.
            Some(stream) => unsafe {
                if active { AAudioStream_requestStart(stream.0) } else { AAudioStream_requestPause(stream.0) }
            },
            None => -1,
        };
        drop(inner);
        // Morto mentre era in pausa: senza aprirne un altro la musica andrebbe avanti muta.
        if active && result < 0 {
            if let Err(e) = start(&self.inner) {
                eprintln!("{e}");
            }
        }
    }
}

impl Drop for SystemOutput {
    fn drop(&mut self) {
        lock(&self.inner).close();
    }
}

/// Il microfono: legge finché `hear` dice di continuare.
pub(crate) fn microphone(rate: u32, mut hear: impl FnMut(&[f32]) -> bool) -> Result<(), Error> {
    let stream = Stream::open(INPUT, rate, 1, |_| {})?;
    let mut part = vec![0f32; rate as usize / 20];
    // SAFETY: il flusso è aperto e `part` contiene i campioni chiesti.
    unsafe {
        check(AAudioStream_requestStart(stream.0))?;
        loop {
            let read = AAudioStream_read(stream.0, part.as_mut_ptr().cast(), part.len() as i32, 200_000_000);
            check(read)?;
            if !hear(&part[..read as usize]) {
                return Ok(());
            }
        }
    }
}
