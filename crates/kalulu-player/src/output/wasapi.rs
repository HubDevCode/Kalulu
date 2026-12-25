//! L'uscita di Windows. Se il dispositivo sparisce, o se ne sceglie un altro, si riapre su quello giusto.

use kalulu_lang::tr;
use super::{Error, Output, Ring, Voice};
use crate::decoder::RATE;
use kalulu_dj::Frame;
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::{Arc, mpsc};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE, PROPERTYKEY, WAIT_FAILED, WAIT_TIMEOUT};
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AudioCategory_Media, AudioClientProperties, DEVICE_STATE,
    EDataFlow, ERole, IAudioClient2, IAudioRenderClient, IMMDevice, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, WAVEFORMATEX, eMultimedia, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::{AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW, SetEvent, WaitForMultipleObjects, WaitForSingleObject};
use windows::core::{HSTRING, PCWSTR, Result, implement, w};

/// `WAVE_FORMAT_IEEE_FLOAT`.
const FLOAT: u16 = 3;
/// Quanto audio si prepara, in centinaia di nanosecondi: 40 ms.
const AHEAD: i64 = 400_000;
/// Senza un dispositivo si riprova ogni tanto, anche se Windows non avvisa.
const RETRY: u32 = 1_000;

/// Il formato audio come lo vuole Windows: f32 a uno o due canali.
pub(crate) fn format(rate: u32, channels: u16) -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: FLOAT,
        nChannels: channels,
        nSamplesPerSec: rate,
        nAvgBytesPerSec: rate * u32::from(channels) * 4,
        nBlockAlign: channels * 4,
        wBitsPerSample: 32,
        cbSize: 0,
    }
}

/// COM per questo thread, finché serve.
pub(crate) struct Com;

impl Com {
    pub(crate) fn start() -> Result<Self> {
        // SAFETY: ogni inizio riuscito ha la sua fine in `drop`, nello stesso thread.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().map(|()| Self) }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: vedi `start`.
        unsafe { CoUninitialize() };
    }
}

pub(crate) fn devices() -> Result<IMMDeviceEnumerator> {
    // SAFETY: COM è acceso in chi chiama.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

/// Un segnale tra thread.
struct Bell(HANDLE);

// SAFETY: le maniglie degli eventi si usano da qualunque thread.
unsafe impl Send for Bell {}
// SAFETY: come sopra.
unsafe impl Sync for Bell {}

impl Bell {
    fn new() -> Result<Self> {
        // SAFETY: nessuna condizione; si chiude in `drop`.
        unsafe { CreateEventW(None, false, false, None).map(Self) }
    }

    fn ring(&self) {
        // SAFETY: la maniglia è aperta finché esiste `self`.
        unsafe { SetEvent(self.0).ok() };
    }

    fn wait(&self, ms: u32) {
        // SAFETY: come sopra.
        unsafe { WaitForSingleObject(self.0, ms) };
    }
}

impl Drop for Bell {
    fn drop(&mut self) {
        // SAFETY: è nostra e non la usa più nessuno.
        unsafe { CloseHandle(self.0).ok() };
    }
}

/// Quello che il thread dell'audio deve sapere dagli altri.
struct Shared {
    active: AtomicBool,
    quit: AtomicBool,
    /// Il dispositivo predefinito è un altro.
    moved: AtomicBool,
    bell: Bell,
}

impl Shared {
    fn say(&self, what: &AtomicBool, value: bool) {
        what.store(value, Release);
        self.bell.ring();
    }

    /// Si va avanti a suonare su questo dispositivo.
    fn stays(&self) -> bool {
        self.active.load(Acquire) && !self.quit.load(Acquire) && !self.moved.load(Acquire)
    }
}

pub struct SystemOutput {
    ring: Arc<Ring>,
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl SystemOutput {
    /// `target` è il codice del dispositivo su cui suonare; `None` per quello predefinito.
    pub fn open(target: Option<&str>) -> std::result::Result<Self, Error> {
        let ring = Arc::new(Ring::default());
        let failed = |e: windows::core::Error| Error(e.message());
        let bell = Bell::new().map_err(failed)?;
        let shared = Arc::new(Shared { active: AtomicBool::new(true), quit: AtomicBool::new(false), moved: AtomicBool::new(false), bell });
        let (ready, opened) = mpsc::channel();
        let (mine, state, target) = (ring.clone(), shared.clone(), target.map(HSTRING::from));
        let thread = std::thread::Builder::new()
            .name("kalulu-wasapi".into())
            .spawn(move || {
                if let Err(e) = run(&mine, &state, target.as_ref(), &ready) {
                    ready.send(Err(Error(e.message()))).ok();
                }
            })
            .map_err(|e| Error(e.to_string()))?;
        let output = Self { ring, shared, thread: Some(thread) };
        opened.recv_timeout(Duration::from_secs(5)).map_err(|_| Error(tr("Windows audio isn't responding").into()))??;
        Ok(output)
    }
}

impl Output for SystemOutput {
    fn ring(&self) -> &Arc<Ring> {
        &self.ring
    }

    fn set_active(&self, active: bool) {
        self.shared.say(&self.shared.active, active);
    }
}

impl Drop for SystemOutput {
    fn drop(&mut self) {
        self.shared.say(&self.shared.quit, true);
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

/// Windows avvisa qui quando cambia qualcosa tra i dispositivi.
#[implement(IMMNotificationClient)]
struct Watcher(Arc<Shared>);

impl IMMNotificationClient_Impl for Watcher_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        // Chi aspettava un dispositivo può riprovare subito.
        self.0.bell.ring();
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eMultimedia {
            self.0.say(&self.0.moved, true);
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

fn run(ring: &Ring, shared: &Arc<Shared>, target: Option<&HSTRING>, ready: &mpsc::Sender<std::result::Result<(), Error>>) -> Result<()> {
    let _com = Com::start()?;
    let all = devices()?;
    let watcher: IMMNotificationClient = Watcher(shared.clone()).into();
    // Con un dispositivo scelto non interessa quale sia quello predefinito.
    if target.is_none() {
        // SAFETY: `watcher` si toglie prima di lasciarlo cadere.
        unsafe { all.RegisterEndpointNotificationCallback(&watcher)? };
    }
    ready.send(Ok(())).ok();
    let mut voice = Voice::default();
    while !shared.quit.load(Acquire) {
        if !shared.active.load(Acquire) {
            shared.bell.wait(u32::MAX);
            continue;
        }
        shared.moved.store(false, Release);
        // SAFETY: gli oggetti di COM si usano solo in questo thread.
        let played = unsafe { pick(&all, target).and_then(|device| play(&device, ring, shared, &mut voice)) };
        if played.is_err() && shared.stays() {
            ring.delay.store(0, Relaxed);
            shared.bell.wait(RETRY);
        }
    }
    if target.is_none() {
        // SAFETY: registrato qui sopra.
        unsafe { all.UnregisterEndpointNotificationCallback(&watcher).ok() };
    }
    Ok(())
}

unsafe fn pick(all: &IMMDeviceEnumerator, target: Option<&HSTRING>) -> Result<IMMDevice> {
    // SAFETY: il nome finisce con zero.
    unsafe {
        match target {
            Some(name) => all.GetDevice(name),
            None => all.GetDefaultAudioEndpoint(eRender, eMultimedia),
        }
    }
}

/// Suona finché il dispositivo è quello giusto; un errore vuol dire che non c'è più.
unsafe fn play(device: &IMMDevice, ring: &Ring, shared: &Shared, voice: &mut Voice) -> Result<()> {
    // SAFETY: firme di WASAPI; ogni pezzo chiesto si rende prima di chiederne un altro.
    unsafe {
        let client: IAudioClient2 = device.Activate(CLSCTX_ALL, None)?;
        // Solo un'indicazione: senza si suona lo stesso.
        let kind = AudioClientProperties { cbSize: size_of::<AudioClientProperties>() as u32, eCategory: AudioCategory_Media, ..Default::default() };
        let _ = client.SetClientProperties(&kind);
        // Se la scheda sta a un'altra frequenza si converte una volta sola, dentro Windows.
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, AHEAD, 0, &format(RATE, 2), None)?;
        let hungry = Bell::new()?;
        client.SetEventHandle(hungry.0)?;
        let size = client.GetBufferSize()?;
        let latency = client.GetStreamLatency().unwrap_or(0).max(0) as u64 * u64::from(RATE) / 10_000_000;
        let render: IAudioRenderClient = client.GetService()?;
        let mut task = 0;
        let priority = AvSetMmThreadCharacteristicsW(w!("Audio"), &mut task);
        let mut fill = || -> Result<()> {
            let queued = client.GetCurrentPadding()?;
            ring.delay.store(u64::from(queued) + latency, Relaxed);
            let room = size.saturating_sub(queued);
            if room > 0 {
                let data = render.GetBuffer(room)?;
                ring.pull(std::slice::from_raw_parts_mut(data.cast::<Frame>(), room as usize), voice);
                render.ReleaseBuffer(room, 0)?;
            }
            Ok(())
        };
        let result = (|| {
            fill()?;
            client.Start()?;
            while shared.stays() {
                match WaitForMultipleObjects(&[hungry.0, shared.bell.0], false, 2_000) {
                    WAIT_FAILED => return Err(windows::core::Error::from_thread()),
                    // Il dispositivo si è addormentato o è sparito: lo dice la prossima domanda.
                    WAIT_TIMEOUT => drop(client.GetCurrentPadding()?),
                    _ => fill()?,
                }
            }
            Ok(())
        })();
        let _ = client.Stop();
        if let Ok(priority) = priority {
            let _ = AvRevertMmThreadCharacteristics(priority);
        }
        result
    }
}
