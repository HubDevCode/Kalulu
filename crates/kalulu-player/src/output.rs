//! Uscita audio con PipeWire. Il motore scrive in un anello, PipeWire legge senza mai aspettare.

use crate::decoder::RATE;
use kalulu_dj::Frame;
use pipewire as pw;
use pw::spa::{self, param::audio, pod::Pod, utils::Direction};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// Circa 170 ms: abbastanza da svegliarsi di rado, poco da sentire subito gli effetti.
const RING: usize = 8192;
/// Tempo per aprire e chiudere il volume senza schiocchi.
const FADE: f32 = RATE as f32 * 0.010;

/// L'anello e i comandi che valgono subito, senza passare dall'audio già pronto.
pub struct Ring {
    slots: Box<[AtomicU64]>,
    written: AtomicU64,
    read: AtomicU64,
    /// Fino a qui l'audio si butta: serve ai salti.
    discard: AtomicU64,
    playing: AtomicBool,
    volume: AtomicU32,
    /// Ritardo di PipeWire e della scheda, in istanti.
    delay: AtomicU64,
    pub underruns: AtomicU64,
}

fn pack(f: Frame) -> u64 {
    u64::from(f[0].to_bits()) << 32 | u64::from(f[1].to_bits())
}

fn unpack(v: u64) -> Frame {
    [f32::from_bits((v >> 32) as u32), f32::from_bits(v as u32)]
}

impl Default for Ring {
    fn default() -> Self {
        Self {
            slots: (0..RING).map(|_| AtomicU64::new(0)).collect(),
            written: AtomicU64::new(0),
            read: AtomicU64::new(0),
            discard: AtomicU64::new(0),
            playing: AtomicBool::new(false),
            volume: AtomicU32::new(1f32.to_bits()),
            delay: AtomicU64::new(0),
            underruns: AtomicU64::new(0),
        }
    }
}

impl Ring {
    pub fn space(&self) -> usize {
        RING - self
            .written
            .load(Relaxed)
            .saturating_sub(self.read.load(Acquire).max(self.discard.load(Relaxed)))
            as usize
    }

    /// Quanti istanti mancano perché si senta ciò che si scrive adesso.
    pub fn waiting(&self) -> usize {
        RING - self.space() + self.delay.load(Relaxed) as usize
    }

    /// Scrive tutto: chi chiama ha controllato [`Ring::space`].
    pub fn write(&self, frames: &[Frame]) {
        let at = self.written.load(Relaxed);
        for (i, frame) in frames.iter().enumerate() {
            self.slots[(at as usize + i) % RING].store(pack(*frame), Relaxed);
        }
        self.written.store(at + frames.len() as u64, Release);
    }

    pub fn written(&self) -> u64 {
        self.written.load(Relaxed)
    }

    /// Istante che si sta sentendo adesso.
    pub fn heard(&self) -> u64 {
        let read = self.read.load(Acquire).max(self.discard.load(Relaxed));
        read.saturating_sub(self.delay.load(Relaxed))
            .max(self.discard.load(Relaxed))
    }

    pub fn is_empty(&self) -> bool {
        self.space() == RING
    }

    /// Butta l'audio pronto e non ancora suonato.
    pub fn flush(&self) {
        self.discard.store(self.written.load(Relaxed), Release);
    }

    pub fn set_playing(&self, playing: bool) {
        self.playing.store(playing, Release);
    }

    pub fn set_volume(&self, volume: f32) {
        self.volume.store(volume.clamp(0.0, 1.0).to_bits(), Relaxed);
    }

    fn pull(&self, out: &mut [Frame], voice: &mut Voice) {
        let playing = self.playing.load(Acquire);
        let volume = f32::from_bits(self.volume.load(Relaxed));
        let discard = self.discard.load(Acquire);
        let mut at = self.read.load(Relaxed);
        if discard > at {
            // Il pezzo nuovo entra in 10 ms, quello vecchio sfuma dall'ultimo valore.
            voice.level = 0.0;
            voice.tail = voice.last;
            at = discard;
        }
        let written = self.written.load(Acquire);
        for frame in out {
            let open = playing && at < written;
            // In pausa si finisce di chiudere il volume leggendo ancora, poi ci si ferma.
            let fading = !playing && voice.level > 0.0 && at < written;
            let mut sample = [0.0; 2];
            if open || fading {
                sample = unpack(self.slots[at as usize % RING].load(Relaxed));
                at += 1;
            } else if playing && voice.was_open {
                self.underruns.fetch_add(1, Relaxed);
                voice.tail = voice.last;
            }
            if !open && !fading {
                voice.level = 0.0;
            }
            voice.was_open = open;
            voice.level = (voice.level + if open { 1.0 } else { -1.0 } / FADE).clamp(0.0, 1.0);
            voice.volume += (volume - voice.volume) * 0.002;
            for c in 0..2 {
                voice.tail[c] *= 0.99;
                frame[c] = sample[c] * voice.level * voice.volume + voice.tail[c];
            }
            voice.last = *frame;
        }
        self.read.store(at, Release);
    }
}

/// Stato del volume nel thread di PipeWire.
#[derive(Default)]
struct Voice {
    level: f32,
    volume: f32,
    last: Frame,
    tail: Frame,
    was_open: bool,
}

#[derive(Debug, Clone, thiserror::Error)]
#[error("uscita audio: {0}")]
pub struct Error(pub(crate) String);

/// Dove va l'audio. Quella finta serve ai test e a chi non ha PipeWire.
pub trait Output: Send {
    fn ring(&self) -> &Arc<Ring>;
    /// Accende o libera il dispositivo quando si è in pausa da un po'.
    fn set_active(&self, active: bool);
}

enum Command {
    Active(bool),
    Quit,
}

pub struct PipeWire {
    ring: Arc<Ring>,
    commands: pw::channel::Sender<Command>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl PipeWire {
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
            .map_err(|_| Error("PipeWire non risponde".into()))??;
        Ok(output)
    }
}

impl Output for PipeWire {
    fn ring(&self) -> &Arc<Ring> {
        &self.ring
    }

    fn set_active(&self, active: bool) {
        self.commands.send(Command::Active(active)).ok();
    }
}

impl Drop for PipeWire {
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
    let stream = pw::stream::StreamRc::new(core, "Musica", props)?;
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

/// Un'uscita che consuma l'audio al ritmo giusto senza suonarlo, e lo può registrare.
pub struct Silent {
    ring: Arc<Ring>,
    stop: Arc<AtomicBool>,
    recorded: Arc<Mutex<Vec<Frame>>>,
}

impl Silent {
    /// `speed` volte più veloce del normale.
    pub fn new(speed: f64, record: bool) -> Self {
        let (ring, stop) = (Arc::new(Ring::default()), Arc::new(AtomicBool::new(false)));
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let (r, s, rec) = (ring.clone(), stop.clone(), recorded.clone());
        std::thread::spawn(move || {
            let mut voice = Voice {
                volume: 1.0,
                ..Default::default()
            };
            let mut block = [[0.0; 2]; 480];
            let started = Instant::now();
            let mut done = 0.0;
            while !s.load(Relaxed) {
                r.pull(&mut block, &mut voice);
                if record {
                    rec.lock().unwrap().extend(block);
                }
                done += 0.01 / speed;
                if let Some(wait) = Duration::from_secs_f64(done).checked_sub(started.elapsed()) {
                    std::thread::sleep(wait);
                }
            }
        });
        Self {
            ring,
            stop,
            recorded,
        }
    }

    pub fn recording(&self) -> Arc<Mutex<Vec<Frame>>> {
        self.recorded.clone()
    }
}

impl Output for Silent {
    fn ring(&self) -> &Arc<Ring> {
        &self.ring
    }

    fn set_active(&self, _: bool) {}
}

impl Drop for Silent {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pull(ring: &Ring, voice: &mut Voice, n: usize) -> Vec<Frame> {
        let mut out = vec![[0.0; 2]; n];
        ring.pull(&mut out, voice);
        out
    }

    #[test]
    fn apre_e_chiude_senza_schiocchi() {
        let ring = Ring::default();
        let mut voice = Voice {
            volume: 1.0,
            ..Default::default()
        };
        ring.write(&[[0.5; 2]; 4000]);
        ring.set_playing(true);
        let mut all = pull(&ring, &mut voice, 1000);
        assert!((all[999][0] - 0.5).abs() < 1e-3);
        ring.set_playing(false);
        all.extend(pull(&ring, &mut voice, 1000));
        assert_eq!(all[1999], [0.0; 2]);
        // In pausa si è letto solo il tempo della chiusura.
        assert_eq!(ring.heard(), 1480);
        ring.set_playing(true);
        ring.flush();
        ring.write(&[[-0.5; 2]; 1000]);
        all.extend(pull(&ring, &mut voice, 900));
        assert!((all[2899][0] + 0.5).abs() < 1e-3);
        let step = all
            .windows(2)
            .map(|w| (w[1][0] - w[0][0]).abs())
            .fold(0.0, f32::max);
        assert!(step < 0.01, "salto di {step}");
    }

    #[test]
    fn spazio_e_giro_dell_anello() {
        let ring = Ring::default();
        let mut voice = Voice::default();
        ring.set_playing(true);
        for _ in 0..5 {
            assert_eq!(ring.space(), RING);
            ring.write(&vec![[0.1; 2]; RING]);
            assert_eq!(ring.space(), 0);
            pull(&ring, &mut voice, RING);
        }
        assert!(ring.is_empty());
        assert_eq!(ring.underruns.load(Relaxed), 0);
        pull(&ring, &mut voice, 100);
        assert_eq!(ring.underruns.load(Relaxed), 1);
    }
}
