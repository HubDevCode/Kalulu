//! Uscita audio. Il motore scrive in un anello, il sistema legge senza mai aspettare:
//! PipeWire su Linux, WASAPI su Windows, AAudio su Android, CoreAudio su iPhone.

use crate::decoder::RATE;
use kalulu_dj::Frame;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(target_os = "android")]
#[path = "output/aaudio.rs"]
pub(crate) mod system;
#[cfg(target_os = "ios")]
#[path = "output/coreaudio.rs"]
pub(crate) mod system;
#[cfg(target_os = "linux")]
#[path = "output/pipewire.rs"]
pub(crate) mod system;
#[cfg(windows)]
#[path = "output/wasapi.rs"]
pub(crate) mod system;

pub use system::SystemOutput;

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
    /// Ritardo del sistema e della scheda, in istanti.
    delay: AtomicU64,
    pub underruns: AtomicU64,
    effects: Mutex<Vec<Effect>>,
    /// Il rubinetto aperto, se il suono va altrove; 0 se esce da qui.
    tap: AtomicU64,
    taps: AtomicU64,
    /// Quante volte si è buttato l'audio pronto.
    cuts: AtomicU64,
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
            effects: Mutex::default(),
            tap: AtomicU64::new(0),
            taps: AtomicU64::new(0),
            cuts: AtomicU64::new(0),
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

    /// Non c'è più niente da sentire. Un apparecchio in rete ne tiene un po' anche quando qui è finito.
    pub fn is_drained(&self) -> bool {
        self.is_empty() && (self.tap.load(Relaxed) == 0 || self.delay.load(Relaxed) == 0)
    }

    /// Da adesso il suono si prende da qui e l'uscita del sistema tace.
    pub fn open_tap(self: &Arc<Self>) -> Tap {
        let id = self.taps.fetch_add(1, Relaxed) + 1;
        self.delay.store(0, Relaxed);
        self.tap.store(id, Release);
        Tap { ring: self.clone(), id, voice: Voice::default(), cuts: self.cuts.load(Relaxed) }
    }

    /// Il suono torna all'uscita del sistema; il rubinetto di prima non dà più niente.
    pub fn close_tap(&self) {
        self.tap.store(0, Release);
        self.delay.store(0, Relaxed);
    }

    /// Un effetto breve sopra alla musica, forte `sides` in ogni orecchio. Non passa dalla coda: si sente subito,
    /// anche mentre la musica cambia.
    pub fn effect(&self, sound: Arc<[Frame]>, sides: Frame) {
        // Dall'altra stanza, e in ritardo, non avrebbe senso.
        if self.tap.load(Relaxed) != 0 {
            return;
        }
        let mut all = self.effects.lock().unwrap();
        // Tanti insieme sarebbero solo confusione.
        if all.len() < EFFECTS {
            all.push(Effect { sound, sides, at: 0, born: Instant::now() });
        }
    }

    /// Somma gli effetti. Chi suona non può aspettare: se la lista è occupata tocca al giro dopo.
    fn sprinkle(&self, out: &mut [Frame]) {
        let Ok(mut all) = self.effects.try_lock() else { return };
        // Chi aspettava da un pezzo, con l'uscita spenta, non c'entra più con ciò che si vede.
        all.retain(|e| e.at > 0 || e.born.elapsed() < LATE);
        for effect in all.iter_mut() {
            let left = &effect.sound[effect.at..];
            for (frame, add) in out.iter_mut().zip(left) {
                for c in 0..2 {
                    frame[c] = (frame[c] + add[c] * effect.sides[c]).clamp(-1.0, 1.0);
                }
            }
            effect.at += left.len().min(out.len());
        }
        all.retain(|e| e.at < e.sound.len());
    }

    /// Butta l'audio pronto e non ancora suonato.
    pub fn flush(&self) {
        self.discard.store(self.written.load(Relaxed), Release);
        self.cuts.fetch_add(1, Release);
    }

    pub fn set_playing(&self, playing: bool) {
        self.playing.store(playing, Release);
    }

    pub fn set_volume(&self, volume: f32) {
        self.volume.store(volume.clamp(0.0, 1.0).to_bits(), Relaxed);
    }

    fn pull(&self, out: &mut [Frame], voice: &mut Voice) {
        if self.tap.load(Acquire) != 0 {
            return out.fill([0.0; 2]);
        }
        self.draw(out, voice);
        self.sprinkle(out);
    }

    fn draw(&self, out: &mut [Frame], voice: &mut Voice) {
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
        voice.from = at;
        let written = self.written.load(Acquire);
        for frame in &mut *out {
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

/// Il suono del motore, già mescolato, per chi lo manda da un'altra parte.
pub struct Tap {
    ring: Arc<Ring>,
    id: u64,
    voice: Voice,
    cuts: u64,
}

impl Tap {
    /// Falso se intanto il suono è tornato qui, o l'ha preso un altro.
    pub fn is_open(&self) -> bool {
        self.ring.tap.load(Acquire) == self.id
    }

    pub fn is_playing(&self) -> bool {
        self.ring.playing.load(Acquire)
    }

    /// Quanti istanti di musica sono già pronti.
    pub fn ready(&self) -> usize {
        RING - self.ring.space()
    }

    /// Vero una volta sola dopo un salto o un cambio di brano: quello già mandato non vale più.
    pub fn was_cut(&mut self) -> bool {
        let cuts = self.ring.cuts.load(Acquire);
        std::mem::replace(&mut self.cuts, cuts) != cuts
    }

    /// Riempie `out`, col silenzio dove la musica manca. Dice quanti istanti di musica ha preso.
    pub fn pull(&mut self, out: &mut [Frame]) -> usize {
        if !self.is_open() {
            out.fill([0.0; 2]);
            return 0;
        }
        self.ring.draw(out, &mut self.voice);
        // `draw` parte da quello che non è stato buttato.
        (self.ring.read.load(Relaxed) - self.voice.from) as usize
    }

    /// Quanti istanti di musica presi non si sono ancora sentiti.
    pub fn set_delay(&self, frames: usize) {
        if self.is_open() {
            self.ring.delay.store(frames as u64, Relaxed);
        }
    }
}

/// Quanti effetti insieme, e quanto può tardare uno.
const EFFECTS: usize = 24;
const LATE: Duration = Duration::from_millis(400);

struct Effect {
    sound: Arc<[Frame]>,
    sides: Frame,
    at: usize,
    born: Instant,
}

/// Stato del volume nel thread del sistema.
#[derive(Default)]
struct Voice {
    level: f32,
    volume: f32,
    last: Frame,
    tail: Frame,
    was_open: bool,
    /// Da dove è cominciata l'ultima lettura.
    from: u64,
}

#[derive(Debug, Clone, thiserror::Error)]
#[error("uscita audio: {0}")]
pub struct Error(pub(crate) String);

/// Dove va l'audio. Quella finta serve ai test e a chi non ha un dispositivo.
pub trait Output: Send {
    fn ring(&self) -> &Arc<Ring>;
    /// Accende o libera il dispositivo quando si è in pausa da un po'.
    fn set_active(&self, active: bool);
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
    fn an_effect_is_heard_over_the_music_and_then_goes_away() {
        let (ring, mut voice) = (Ring::default(), Voice::default());
        ring.effect(vec![[0.5, 0.5]; 15].into(), [1.0, 0.0]);
        // Si sente anche senza musica, e continua da dov'era.
        assert_eq!(pull(&ring, &mut voice, 10), vec![[0.5, 0.0]; 10]);
        let rest = pull(&ring, &mut voice, 10);
        assert_eq!((rest[4], rest[5]), ([0.5, 0.0], [0.0, 0.0]));
        assert!(ring.effects.lock().unwrap().is_empty());
        ring.effect(vec![[2.0, 2.0]; 4].into(), [1.0, 1.0]);
        assert_eq!(pull(&ring, &mut voice, 1), [[1.0, 1.0]]);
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
    fn dal_rubinetto_esce_quello_che_qui_non_si_sente_piu() {
        let ring = Arc::new(Ring::default());
        ring.set_playing(true);
        let (mut tap, mut voice) = (ring.open_tap(), Voice { volume: 1.0, ..Default::default() });
        ring.write(&[[0.5; 2]; 3000]);
        assert_eq!(pull(&ring, &mut voice, 100), vec![[0.0; 2]; 100]);
        let mut out = [[0.0; 2]; 2000];
        assert_eq!((tap.ready(), tap.pull(&mut out), tap.ready()), (3000, 2000, 1000));
        assert!(out[1999][0] > 0.4);
        // Preso non vuol dire sentito.
        tap.set_delay(1500);
        assert_eq!(ring.heard(), 500);
        assert_eq!(tap.pull(&mut out), 1000);
        assert!(ring.is_empty() && !ring.is_drained());
        tap.set_delay(0);
        assert!(ring.is_drained());
        assert!(!tap.was_cut());
        ring.flush();
        assert!(tap.was_cut() && !tap.was_cut());
        // Un rubinetto nuovo chiude quello di prima.
        let next = ring.open_tap();
        ring.write(&[[0.5; 2]; 100]);
        assert_eq!((tap.is_open(), tap.pull(&mut out), next.is_open()), (false, 0, true));
        ring.close_tap();
        assert!(!next.is_open());
        assert_ne!(pull(&ring, &mut voice, 100), vec![[0.0; 2]; 100]);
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
