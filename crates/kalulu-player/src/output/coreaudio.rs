//! L'uscita dell'iPhone: l'unità RemoteIO di CoreAudio. La sessione (che cosa succede con le chiamate, le cuffie e lo
//! schermo spento) la tiene Swift, che avvisa con `audio` quando l'uscita va fatta ripartire.

use super::{Error, Output, Ring, Voice};
use crate::decoder::RATE;
use kalulu_dj::Frame;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::Ordering::*;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

type Unit = *mut c_void;

const fn code(name: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*name)
}

#[repr(C)]
struct Description {
    kind: u32,
    subtype: u32,
    maker: u32,
    flags: u32,
    mask: u32,
}

#[repr(C)]
struct Format {
    rate: f64,
    id: u32,
    flags: u32,
    packet_bytes: u32,
    packet_frames: u32,
    frame_bytes: u32,
    channels: u32,
    bits: u32,
    reserved: u32,
}

#[repr(C)]
struct Buffer {
    channels: u32,
    bytes: u32,
    data: *mut c_void,
}

#[repr(C)]
struct Buffers {
    count: u32,
    first: Buffer,
}

type Fill = extern "C" fn(*mut c_void, *mut u32, *const c_void, u32, u32, *mut Buffers) -> i32;

#[repr(C)]
struct Callback {
    call: Fill,
    context: *mut c_void,
}

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioComponentFindNext(after: *mut c_void, what: *const Description) -> *mut c_void;
    fn AudioComponentInstanceNew(component: *mut c_void, unit: *mut Unit) -> i32;
    fn AudioComponentInstanceDispose(unit: Unit) -> i32;
    fn AudioUnitSetProperty(unit: Unit, id: u32, scope: u32, element: u32, data: *const c_void, size: u32) -> i32;
    fn AudioUnitInitialize(unit: Unit) -> i32;
    fn AudioUnitUninitialize(unit: Unit) -> i32;
    fn AudioOutputUnitStart(unit: Unit) -> i32;
    fn AudioOutputUnitStop(unit: Unit) -> i32;
}

const STREAM_FORMAT: u32 = 8;
const MAXIMUM_FRAMES: u32 = 14;
const RENDER_CALLBACK: u32 = 23;
const GLOBAL: u32 = 0;
const INPUT: u32 = 1;
/// Numeri in virgola mobile, uno dopo l'altro.
const PACKED_FLOAT: u32 = 1 | 8;
/// A schermo spento iOS chiede blocchi grandi: di più non ne dà mai.
const LARGEST: u32 = 4096;

fn check(result: i32) -> Result<(), Error> {
    if result == 0 { Ok(()) } else { Err(Error(format!("CoreAudio: {result}"))) }
}

/// Quello che serve al thread audio: suo soltanto.
struct Context {
    ring: Arc<Ring>,
    voice: Voice,
}

struct Inner {
    unit: Unit,
    context: *mut Context,
    active: bool,
}

// SAFETY: l'unità si comanda da qualsiasi thread, uno alla volta; `context` lo tocca solo il thread audio.
unsafe impl Send for Inner {}

extern "C" fn fill(context: *mut c_void, _: *mut u32, _: *const c_void, _: u32, frames: u32, buffers: *mut Buffers) -> i32 {
    // SAFETY: CoreAudio chiama da un thread solo, con un blocco unico di `frames` istanti stereo.
    unsafe {
        let (context, buffer) = (&mut *context.cast::<Context>(), &(*buffers).first);
        let room = buffer.bytes as usize / size_of::<Frame>();
        let out = std::slice::from_raw_parts_mut(buffer.data.cast::<Frame>(), room.min(frames as usize));
        context.ring.pull(out, &mut context.voice);
    }
    0
}

impl Inner {
    fn open(ring: &Arc<Ring>) -> Result<Self, Error> {
        let what = Description { kind: code(b"auou"), subtype: code(b"rioc"), maker: code(b"appl"), flags: 0, mask: 0 };
        let frame = size_of::<Frame>() as u32;
        let format = Format {
            rate: RATE.into(), id: code(b"lpcm"), flags: PACKED_FLOAT,
            packet_bytes: frame, packet_frames: 1, frame_bytes: frame, channels: 2, bits: 32, reserved: 0,
        };
        let context = Box::into_raw(Box::new(Context { ring: ring.clone(), voice: Voice::default() }));
        let largest = LARGEST;
        let mut inner = Self { unit: ptr::null_mut(), context, active: false };
        // SAFETY: le strutture sono quelle di AudioToolbox e vivono per tutta la chiamata; `context` finché c'è l'unità.
        unsafe {
            let component = AudioComponentFindNext(ptr::null_mut(), &what);
            if component.is_null() {
                return Err(Error("CoreAudio: RemoteIO".into()));
            }
            check(AudioComponentInstanceNew(component, &mut inner.unit))?;
            let set = |id, scope, data: *const c_void, size: usize| check(AudioUnitSetProperty(inner.unit, id, scope, 0, data, size as u32));
            set(STREAM_FORMAT, INPUT, (&raw const format).cast(), size_of::<Format>())?;
            set(MAXIMUM_FRAMES, GLOBAL, (&raw const largest).cast(), size_of::<u32>())?;
            let callback = Callback { call: fill, context: context.cast() };
            set(RENDER_CALLBACK, INPUT, (&raw const callback).cast(), size_of::<Callback>())?;
            check(AudioUnitInitialize(inner.unit))?;
        }
        Ok(inner)
    }

    fn run(&mut self, on: bool) -> Result<(), Error> {
        self.active = on;
        // SAFETY: l'unità è aperta.
        check(unsafe { if on { AudioOutputUnitStart(self.unit) } else { AudioOutputUnitStop(self.unit) } })
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        // SAFETY: fermata l'unità nessuno usa più `context`, nato da `Box::into_raw`.
        unsafe {
            if !self.unit.is_null() {
                AudioOutputUnitStop(self.unit);
                AudioUnitUninitialize(self.unit);
                AudioComponentInstanceDispose(self.unit);
            }
            drop(Box::from_raw(self.context));
        }
    }
}

pub struct SystemOutput {
    ring: Arc<Ring>,
    inner: Arc<Mutex<Inner>>,
}

fn lock(inner: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    inner.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Quanto ci mette il suono ad arrivare alle orecchie: con le cuffie senza filo si sente, e il testo va spostato.
fn measure(ring: &Ring) {
    let seconds: f64 = kalulu_phone::ask("latency", "").parse().unwrap_or_default();
    ring.delay.store((seconds.clamp(0.0, 2.0) * f64::from(RATE)) as u64, Relaxed);
}

/// Dopo una telefonata, o quando iOS ha rifatto da capo il suono: si riparte se si stava suonando.
fn again(ring: &Arc<Ring>, inner: &Weak<Mutex<Inner>>, anew: bool) {
    let Some(shared) = inner.upgrade() else { return };
    let mut inner = lock(&shared);
    let active = inner.active;
    if anew {
        match Inner::open(ring) {
            Ok(fresh) => *inner = fresh,
            Err(e) => return eprintln!("{e}"),
        }
    }
    if active && let Err(e) = inner.run(true) {
        eprintln!("{e}");
    }
    drop(inner);
    measure(ring);
}

impl SystemOutput {
    /// Dove suonare lo sceglie iOS: `target` serve solo sul computer.
    pub fn open(_target: Option<&str>) -> Result<Self, Error> {
        let ring = Arc::new(Ring::default());
        let inner = Arc::new(Mutex::new(Inner::open(&ring)?));
        let (to, owner) = (ring.clone(), Arc::downgrade(&inner));
        kalulu_phone::on("audio", move |what| {
            let (to, owner, anew) = (to.clone(), owner.clone(), what == "anew");
            std::thread::spawn(move || again(&to, &owner, anew));
        });
        Ok(Self { ring, inner })
    }
}

impl Output for SystemOutput {
    fn ring(&self) -> &Arc<Ring> {
        &self.ring
    }

    fn set_active(&self, active: bool) {
        if active {
            // Prende la parola: le altre app si fermano solo quando Kalulu suona davvero.
            kalulu_phone::ask("session", "play");
        }
        if let Err(e) = lock(&self.inner).run(active) {
            eprintln!("{e}");
        }
        if active {
            measure(&self.ring);
        }
    }
}
