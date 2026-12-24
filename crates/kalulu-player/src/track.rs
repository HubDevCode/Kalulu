//! Un brano in riproduzione: un thread lo decodifica in anticipo, il motore lo legge.

use crate::decoder::{Decoder, Error, Media, RATE};
use kalulu_dj::{Frame, Source};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

/// Quanto audio si tiene pronto.
const AHEAD: usize = 8 * RATE as usize;

#[derive(Default)]
struct State {
    frames: VecDeque<Frame>,
    /// Istante del brano a cui corrisponde il primo di `frames`.
    position: u64,
    seek: Option<u64>,
    generation: u64,
    ended: bool,
    error: Option<Error>,
    duration_ms: Option<u64>,
    /// Ultimi due istanti letti.
    last: [Frame; 2],
    closed: bool,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
}

/// Lasciandolo cadere il thread di decodifica si ferma.
pub struct Track {
    shared: Arc<Shared>,
    /// Volume che pareggia i brani tra loro.
    gain: AtomicU32,
}

/// Avvisa chi scarica del punto in cui si sta per saltare.
pub type SeekHint = Box<dyn Fn(u64) + Send>;

impl Track {
    pub fn new(media: Box<dyn Media>, start_ms: u64, gain: f32, hint: SeekHint) -> Self {
        let state = State {
            position: frames_of(start_ms),
            ..Default::default()
        };
        let shared = Arc::new(Shared {
            state: Mutex::new(state),
            changed: Condvar::new(),
        });
        let worker = shared.clone();
        std::thread::Builder::new()
            .name("kalulu-decodifica".into())
            .spawn(move || {
                let result = decode(&worker, media, start_ms, &hint);
                let mut state = worker.lock();
                state.error = result.err();
                state.ended = true;
                worker.changed.notify_all();
            })
            .expect("impossibile creare un thread");
        Self {
            shared,
            gain: AtomicU32::new(gain.to_bits()),
        }
    }

    /// Senza audio: il brano lo suona un altro apparecchio.
    pub fn empty() -> Self {
        let state = State {
            ended: true,
            ..Default::default()
        };
        let shared = Shared {
            state: Mutex::new(state),
            changed: Condvar::new(),
        };
        Self {
            shared: Arc::new(shared),
            gain: AtomicU32::new(1f32.to_bits()),
        }
    }

    pub fn gain(&self) -> f32 {
        f32::from_bits(self.gain.load(Relaxed))
    }

    pub fn set_gain(&self, gain: f32) {
        self.gain.store(gain.to_bits(), Relaxed);
    }

    /// Istanti pronti da leggere.
    pub fn buffered(&self) -> usize {
        self.shared.lock().frames.len()
    }

    /// Vero se si possono leggere `n` istanti, o tutti quelli rimasti prima della fine.
    pub fn ready(&self, n: usize) -> bool {
        let state = self.shared.lock();
        state.seek.is_none() && (state.frames.len() >= n || state.ended)
    }

    /// Aspetta il primo audio, o un errore.
    pub fn wait_ready(&self, n: usize, limit: std::time::Duration) -> bool {
        let state = self.shared.lock();
        let waiting = |s: &mut State| s.seek.is_some() || (s.frames.len() < n && !s.ended);
        !self
            .shared
            .changed
            .wait_timeout_while(state, limit, waiting)
            .unwrap()
            .1
            .timed_out()
    }

    pub fn finished(&self) -> bool {
        let state = self.shared.lock();
        state.ended && state.frames.is_empty() && state.seek.is_none()
    }

    /// Errore che ha fermato la decodifica, da guardare quando l'audio pronto è finito.
    pub fn error(&self) -> Option<Error> {
        self.shared.lock().error.clone()
    }

    pub fn position(&self) -> u64 {
        self.shared.lock().position
    }

    pub fn duration_ms(&self) -> Option<u64> {
        self.shared.lock().duration_ms
    }

    /// Rimette indietro gli ultimi due istanti letti.
    pub fn unread(&self) {
        let mut state = self.shared.lock();
        if state.seek.is_none() && state.position >= 2 {
            let [a, b] = state.last;
            state.frames.push_front(b);
            state.frames.push_front(a);
            state.position -= 2;
        }
    }

    pub fn seek(&self, ms: u64) {
        let mut state = self.shared.lock();
        let target = frames_of(ms);
        let skip = target
            .checked_sub(state.position)
            .filter(|s| *s < state.frames.len() as u64 && state.seek.is_none());
        if let Some(skip) = skip {
            // È già decodificato: niente da aspettare.
            state.frames.drain(..skip as usize);
        } else {
            state.frames.clear();
            state.seek = Some(ms);
            state.generation += 1;
            state.ended = false;
        }
        state.position = target;
        self.shared.changed.notify_all();
    }
}

fn frames_of(ms: u64) -> u64 {
    ms * u64::from(RATE) / 1000
}

impl Drop for Track {
    fn drop(&mut self) {
        self.shared.lock().closed = true;
        self.shared.changed.notify_all();
    }
}

impl Source for &Track {
    fn read(&mut self, out: &mut [Frame]) -> usize {
        let gain = self.gain();
        let mut state = self.shared.lock();
        let n = out.len().min(state.frames.len());
        for to in &mut out[..n] {
            let from = state.frames.pop_front().expect("contati sopra");
            state.last = [state.last[1], from];
            *to = from.map(|s| s * gain);
        }
        state.position += n as u64;
        self.shared.changed.notify_all();
        n
    }
}

/// Un brano condiviso tra motore e mixer.
#[derive(Clone)]
pub struct Shelf(pub Arc<Track>);

impl Source for Shelf {
    fn read(&mut self, out: &mut [Frame]) -> usize {
        (&*self.0).read(out)
    }
}

fn decode(
    shared: &Shared,
    media: Box<dyn Media>,
    start_ms: u64,
    hint: &SeekHint,
) -> Result<(), Error> {
    let mut decoder = Decoder::open(media)?;
    shared.lock().duration_ms = decoder.duration_ms();
    let mut seek = Some(start_ms).filter(|ms| *ms > 0);
    let mut generation = 0;
    let mut block = Vec::new();
    loop {
        if let Some(ms) = seek.take() {
            hint(ms);
            decoder.seek(ms)?;
        }
        block.clear();
        // Senza lucchetto: può aspettare la rete.
        let more = decoder.next(&mut block);
        let mut state = shared.lock();
        if state.generation == generation {
            state.frames.extend(&block);
            state.ended = !more?;
            shared.changed.notify_all();
        }
        // Fermo se c'è abbastanza audio o se il brano è finito, finché non si salta altrove.
        let wait =
            |s: &mut State| !s.closed && s.seek.is_none() && (s.ended || s.frames.len() >= AHEAD);
        state = shared.changed.wait_while(state, wait).unwrap();
        if state.closed {
            return Ok(());
        }
        seek = state.seek.take();
        generation = state.generation;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Cursor;
    use std::time::Duration;

    /// Un brano in cui il valore di ogni istante dice a che secondo è.
    pub fn wav(seconds: u32) -> Vec<u8> {
        crate::decoder::tests::wav(seconds, RATE)
    }

    pub fn track(seconds: u32, start_ms: u64) -> Track {
        Track::new(
            Box::new(Cursor::new(wav(seconds))),
            start_ms,
            1.0,
            Box::new(|_| {}),
        )
    }

    pub fn second_of(frame: Frame) -> i32 {
        (frame[0] * 32.768).round() as i32 - 1
    }

    #[test]
    fn legge_salta_e_finisce() {
        let t = track(20, 0);
        assert!(t.wait_ready(100, Duration::from_secs(5)));
        let mut out = vec![[0.0; 2]; 480];
        assert_eq!((&t).read(&mut out), 480);
        assert_eq!((second_of(out[0]), t.position()), (0, 480));
        // Avanti di poco: nell'audio già pronto. Molto avanti e indietro: un salto vero.
        for ms in [2000, 15_000, 1000] {
            t.seek(ms);
            assert!(t.wait_ready(480, Duration::from_secs(5)));
            (&t).read(&mut out);
            assert_eq!(second_of(out[0]), ms as i32 / 1000);
        }
        t.seek(19_990);
        assert!(t.wait_ready(48_000, Duration::from_secs(5)));
        assert_eq!((&t).read(&mut out), 480);
        assert!(t.finished() && t.error().is_none());
        // Dopo la fine si può ancora tornare indietro.
        t.seek(5000);
        assert!(t.wait_ready(480, Duration::from_secs(5)));
        assert_eq!((&t).read(&mut out), 480);
        assert_eq!(second_of(out[0]), 5);
    }

    #[test]
    fn parte_da_meta() {
        let t = track(10, 7000);
        assert!(t.wait_ready(480, Duration::from_secs(5)));
        let mut out = vec![[0.0; 2]; 480];
        (&t).read(&mut out);
        assert_eq!(
            (second_of(out[0]), t.position(), t.duration_ms()),
            (7, 7 * 48_000 + 480, Some(10_000))
        );
    }

    #[test]
    fn un_file_rovinato_finisce_con_errore() {
        let t = Track::new(
            Box::new(Cursor::new(vec![9; 9000])),
            0,
            1.0,
            Box::new(|_| {}),
        );
        assert!(t.wait_ready(1, Duration::from_secs(5)));
        assert!(t.finished() && t.error().is_some());
    }
}
