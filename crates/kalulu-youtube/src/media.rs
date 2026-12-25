//! L'audio di un brano mentre arriva: chi scarica scrive, il decoder legge e può saltare.

use kalulu_lang::{tr, trf};
use crate::client::Client;
use crate::sabr::{self, Bootstrap};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Da dove viene l'audio.
#[derive(Debug, Clone)]
pub enum Origin {
    Direct {
        client: &'static Client,
        url: String,
    },
    Sabr(Box<Bootstrap>),
}

/// Perché lo scarico si è fermato.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// 403 o 410: l'indirizzo non vale più.
    Forbidden,
    /// SABR vuole un token.
    Attestation,
    Network(String),
    Other(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Failure::Forbidden => f.write_str(tr("YouTube refused the audio")),
            Failure::Attestation => f.write_str(tr("YouTube asks for an attestation")),
            Failure::Network(e) => write!(f, "rete: {e}"),
            Failure::Other(e) => f.write_str(e),
        }
    }
}

/// Chiede un indirizzo nuovo per lo stesso file quando il primo smette di rispondere.
pub type Renew = Box<dyn FnMut(&Failure) -> Option<Origin> + Send>;

/// Dopo tanto buco in avanti conviene ricominciare lo scarico da lì invece di aspettare.
const AHEAD: u64 = 512 << 10;
const STALL: Duration = Duration::from_secs(30);

#[derive(Default)]
struct State {
    data: Vec<u8>,
    /// Intervalli già scritti, in ordine e separati.
    have: Vec<(u64, u64)>,
    /// Byte che il decoder sta aspettando.
    want: u64,
    /// Tempo del prossimo salto, detto dal player: serve a SABR, che ragiona in millisecondi.
    seek_ms: Option<u64>,
    position_ms: Option<u64>,
    failure: Option<Failure>,
    cancelled: bool,
}

impl State {
    /// Fine dell'intervallo già scritto che contiene `at`.
    fn end_at(&self, at: u64) -> Option<u64> {
        self.have
            .iter()
            .find(|(a, b)| *a <= at && at < *b)
            .map(|(_, b)| *b)
    }

    fn complete(&self) -> bool {
        self.have == [(0, self.data.len() as u64)]
    }

    /// Primo byte che manca da `at` in poi, o dall'inizio se dopo c'è tutto.
    fn missing_from(&self, at: u64) -> Option<u64> {
        let len = self.data.len() as u64;
        let next = |at: u64| Some(self.end_at(at).unwrap_or(at)).filter(|p| *p < len);
        next(at).or_else(|| next(0))
    }

    fn write(&mut self, start: u64, bytes: &[u8]) {
        let len = self.data.len() as u64;
        let end = (start + bytes.len() as u64).min(len);
        if start >= end {
            return;
        }
        self.data[start as usize..end as usize].copy_from_slice(&bytes[..(end - start) as usize]);
        let (mut a, mut b) = (start, end);
        self.have.retain(|&(x, y)| {
            let touches = x <= b && a <= y;
            if touches {
                a = a.min(x);
                b = b.max(y);
            }
            !touches
        });
        let at = self.have.partition_point(|&(x, _)| x < a);
        self.have.insert(at, (a, b));
    }
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
}

/// Un brano che si sta scaricando. Lasciandolo cadere lo scarico si ferma.
pub struct Download {
    shared: Arc<Shared>,
    len: u64,
}

impl Download {
    pub fn start(
        agent: ureq::Agent,
        origin: Origin,
        len: u64,
        duration_ms: u64,
        renew: Renew,
    ) -> Self {
        let shared = Arc::new(Shared::default());
        shared.lock().data = vec![0; len as usize];
        let worker = Worker {
            shared: shared.clone(),
            agent,
            len,
            duration_ms,
            misses: Default::default(),
        };
        std::thread::Builder::new()
            .name("kalulu-scarico".into())
            .spawn(move || worker.run(origin, renew))
            .expect("impossibile creare un thread");
        Self { shared, len }
    }

    /// Un file di un altro servizio, da un indirizzo normale. `renew` ne dà uno nuovo quando il primo scade.
    pub fn plain(
        agent: ureq::Agent,
        url: String,
        len: u64,
        duration_ms: u64,
        mut renew: impl FnMut() -> Option<String> + Send + 'static,
    ) -> Self {
        let origin = |url| Origin::Direct { client: &crate::client::PLAIN, url };
        Self::start(agent, origin(url), len, duration_ms, Box::new(move |_| renew().map(origin)))
    }

    /// Un file già in memoria, per esempio dalla cache.
    pub fn from_bytes(data: Vec<u8>) -> Self {
        let len = data.len() as u64;
        let state = State {
            have: vec![(0, len)],
            data,
            ..Default::default()
        };
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(state),
                changed: Condvar::new(),
            }),
            len,
        }
    }

    pub fn reader(&self) -> Reader {
        Reader {
            shared: self.shared.clone(),
            len: self.len,
            pos: 0,
        }
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Parte già scaricata, da 0 a 1.
    pub fn progress(&self) -> f64 {
        let done: u64 = self.shared.lock().have.iter().map(|(a, b)| b - a).sum();
        done as f64 / self.len.max(1) as f64
    }

    pub fn is_complete(&self) -> bool {
        self.shared.lock().complete()
    }

    /// Tutto il file, se è finito: da mettere in cache.
    pub fn bytes(&self) -> Option<Vec<u8>> {
        let state = self.shared.lock();
        state.complete().then(|| state.data.clone())
    }

    /// Aspetta il primo pezzo: solo allora si sa che l'indirizzo funziona davvero.
    pub fn wait_first(&self, limit: Duration) -> Result<(), Failure> {
        self.wait(limit, |s| s.end_at(0).is_some())
    }

    pub fn wait_complete(&self, limit: Duration) -> Result<(), Failure> {
        self.wait(limit, State::complete)
    }

    fn wait(&self, limit: Duration, done: impl Fn(&State) -> bool) -> Result<(), Failure> {
        let deadline = Instant::now() + limit;
        let mut state = self.shared.lock();
        while !done(&state) {
            if let Some(failure) = &state.failure {
                return Err(failure.clone());
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Failure::Network(tr("the audio isn't coming").into()));
            }
            state = self.shared.changed.wait_timeout(state, left).unwrap().0;
        }
        Ok(())
    }

    /// Da chiamare prima di un salto: dice a SABR da che punto ripartire.
    pub fn seek_hint(&self, ms: u64) {
        self.shared.lock().seek_ms = Some(ms);
    }

    /// A che punto è l'ascolto. Finché non si dice niente si scarica tutto subito.
    pub fn set_position(&self, ms: Option<u64>) {
        self.shared.lock().position_ms = ms;
    }

    pub fn failure(&self) -> Option<Failure> {
        self.shared.lock().failure.clone()
    }
}

impl Drop for Download {
    fn drop(&mut self) {
        self.shared.lock().cancelled = true;
        self.shared.changed.notify_all();
    }
}

/// Lettura per il decoder: aspetta i byte che non sono ancora arrivati.
pub struct Reader {
    shared: Arc<Shared>,
    len: u64,
    pos: u64,
}

impl Read for Reader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.len || out.is_empty() {
            return Ok(0);
        }
        let mut state = self.shared.lock();
        let started = Instant::now();
        loop {
            if let Some(end) = state.end_at(self.pos) {
                let n = out.len().min((end - self.pos) as usize);
                let from = self.pos as usize;
                out[..n].copy_from_slice(&state.data[from..from + n]);
                self.pos += n as u64;
                state.want = self.pos;
                return Ok(n);
            }
            if state.cancelled {
                return Err(io::Error::new(
                    io::ErrorKind::ConnectionAborted,
                    "scarico annullato",
                ));
            }
            if let Some(failure) = &state.failure {
                return Err(io::Error::other(failure.to_string()));
            }
            if started.elapsed() > STALL {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    tr("the audio isn't coming"),
                ));
            }
            if state.want != self.pos {
                state.want = self.pos;
                self.shared.changed.notify_all();
            }
            state = self
                .shared
                .changed
                .wait_timeout(state, Duration::from_secs(1))
                .unwrap()
                .0;
        }
    }
}

impl Seek for Reader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(n) => i128::from(n),
            SeekFrom::End(n) => i128::from(self.len) + i128::from(n),
            SeekFrom::Current(n) => i128::from(self.pos) + i128::from(n),
        };
        self.pos =
            u64::try_from(target).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        Ok(self.pos)
    }
}

struct Worker {
    shared: Arc<Shared>,
    agent: ureq::Agent,
    len: u64,
    duration_ms: u64,
    /// Giri SABR di fila che non hanno portato niente di nuovo.
    misses: std::cell::Cell<u64>,
}

enum Stop {
    /// Il decoder è saltato altrove, o questo tratto è finito.
    Jump,
    Cancelled,
    Failed(Failure),
}

impl Worker {
    fn run(self, mut origin: Origin, mut renew: Renew) {
        let mut retries = 0;
        loop {
            let before = self.received();
            let stop = match &origin {
                Origin::Direct { client, url } => self.direct(client, url),
                Origin::Sabr(b) => self.sabr(b),
            };
            if self.received() > before {
                retries = 0;
            }
            match stop {
                Stop::Cancelled => return,
                Stop::Jump => {}
                Stop::Failed(Failure::Network(_)) if retries < 4 => {
                    retries += 1;
                    std::thread::sleep(Duration::from_millis(250 << retries));
                }
                Stop::Failed(failure) => match renew(&failure) {
                    Some(new) => origin = new,
                    None => {
                        self.shared.lock().failure = Some(failure);
                        self.shared.changed.notify_all();
                        return;
                    }
                },
            }
            // Finito: resta solo da servire i salti nei punti che mancano.
            let mut state = self.shared.lock();
            while !state.cancelled && state.complete() {
                state = self.shared.changed.wait(state).unwrap();
            }
            if state.cancelled {
                return;
            }
        }
    }

    fn received(&self) -> u64 {
        self.shared.lock().have.iter().map(|(a, b)| b - a).sum()
    }

    fn direct(&self, client: &Client, url: &str) -> Stop {
        let (from, to) = {
            let state = self.shared.lock();
            let Some(from) = state.missing_from(state.want) else {
                return Stop::Jump;
            };
            // Chiedere tutto insieme fa rallentare YouTube.
            let chunk = if matches!(client.name, "ANDROID_VR" | "TVHTML5_SIMPLY") {
                512 << 10
            } else {
                1 << 20
            };
            let next = state
                .have
                .iter()
                .map(|h| h.0)
                .find(|a| *a > from)
                .unwrap_or(self.len);
            (from, (from + chunk).min(next).min(self.len))
        };
        let network = |e: &dyn std::fmt::Display| Stop::Failed(Failure::Network(e.to_string()));
        let mut request = self
            .agent
            .get(url)
            .config()
            .http_status_as_error(false)
            .build();
        for (name, value) in client.media_headers() {
            request = request.header(name, value);
        }
        let mut reply = match request
            .header("Range", format!("bytes={from}-{}", to - 1))
            .call()
        {
            Ok(reply) => reply,
            Err(e) => return network(&e),
        };
        match reply.status().as_u16() {
            206 => {}
            200 if from == 0 => {}
            401 | 403 | 410 => return Stop::Failed(Failure::Forbidden),
            status @ (408 | 425 | 429 | 500..) => return network(&trf!("answer {status}", status = status)),
            status => return Stop::Failed(Failure::Other(trf!("the audio answered {status}", status = status))),
        }
        let mut reader = reply.body_mut().as_reader().take(to - from);
        let mut buffer = vec![0; 32 << 10];
        let mut at = from;
        while at < to {
            let n = match reader.read(&mut buffer) {
                Ok(0) => return network(&"audio interrotto"),
                Ok(n) => n,
                Err(e) => return network(&e),
            };
            let mut state = self.shared.lock();
            if state.cancelled {
                return Stop::Cancelled;
            }
            state.write(at, &buffer[..n]);
            at += n as u64;
            self.shared.changed.notify_all();
            let want = state.want;
            if state.end_at(want).is_none() && want < self.len && !(at..at + AHEAD).contains(&want)
            {
                return Stop::Jump;
            }
        }
        Stop::Jump
    }

    fn sabr(&self, b: &Bootstrap) -> Stop {
        let misses = self.misses.get();
        let start_ms = {
            let mut state = self.shared.lock();
            let Some(from) = state.missing_from(state.want) else {
                return Stop::Jump;
            };
            let hint = state.seek_ms.take();
            if from == 0 || state.have.is_empty() {
                0
            } else {
                // Senza un tempo esatto si stima dal byte, un po' prima per non mancarlo.
                let guess = (u128::from(from) * u128::from(self.duration_ms)
                    / u128::from(self.len.max(1))) as u64;
                let near = hint.filter(|ms| misses == 0 && ms.abs_diff(guess) < 60_000);
                near.unwrap_or(guess.saturating_sub(5_000 + 20_000 * misses))
            }
        };
        let mut sink = SabrSink {
            worker: self,
            at: None,
            known: 0,
        };
        let before = self.received();
        let result = sabr::run(&self.agent, b, start_ms, &mut sink);
        let elsewhere = sink.elsewhere();
        if self.shared.lock().cancelled {
            return Stop::Cancelled;
        }
        let ok = result.is_ok() || elsewhere;
        let misses = if self.received() > before {
            0
        } else {
            misses + 1
        };
        self.misses.set(misses);
        match result {
            _ if ok && misses > 4 => {
                Stop::Failed(Failure::Other(tr("SABR won't send the missing piece").into()))
            }
            _ if ok => Stop::Jump,
            Ok(()) => Stop::Jump,
            Err(e) => Stop::Failed(match e.kind {
                sabr::Kind::Attestation => Failure::Attestation,
                sabr::Kind::Http(401 | 403 | 410) | sabr::Kind::Reload => Failure::Forbidden,
                sabr::Kind::Transport => Failure::Network(e.message),
                _ => Failure::Other(e.message),
            }),
        }
    }
}

struct SabrSink<'a> {
    worker: &'a Worker,
    /// Primo byte non ancora ricevuto di questo giro.
    at: Option<u64>,
    /// Segmenti di fila che c'erano già.
    known: u32,
}

impl SabrSink<'_> {
    /// Quello che serve non arriverà da questo giro: meglio ricominciare da un altro punto.
    fn elsewhere(&self) -> bool {
        let Some(at) = self.at else { return false };
        let state = self.worker.shared.lock();
        let missing = state.want < self.worker.len && state.end_at(state.want).is_none();
        self.known > 3 || (missing && !(at..at + AHEAD).contains(&state.want))
    }
}

impl sabr::Sink for SabrSink<'_> {
    fn chunk(&mut self, start: u64, data: &[u8]) {
        let end = start + data.len() as u64;
        let mut state = self.worker.shared.lock();
        let known = state.end_at(start).is_some_and(|e| e >= end);
        state.write(start, data);
        self.worker.shared.changed.notify_all();
        // Il file parte sempre dall'inizializzazione: si giudica solo dall'audio vero in poi.
        if start > 0 {
            self.at = Some(end);
            self.known = if known { self.known + 1 } else { 0 };
        }
    }

    fn position_ms(&self) -> Option<u64> {
        self.worker.shared.lock().position_ms
    }

    fn cancelled(&self) -> bool {
        self.worker.shared.lock().cancelled || self.elsewhere()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unisce_gli_intervalli() {
        let mut s = State {
            data: vec![0; 10],
            ..Default::default()
        };
        s.write(6, &[6, 7]);
        s.write(0, &[1, 2]);
        assert_eq!(s.have, [(0, 2), (6, 8)]);
        assert_eq!((s.missing_from(0), s.missing_from(6)), (Some(2), Some(8)));
        s.write(2, &[3; 4]);
        assert_eq!(s.have, [(0, 8)]);
        s.write(8, &[9; 5]);
        assert!(s.complete());
        assert_eq!(s.missing_from(3), None);
        assert_eq!(s.data, [1, 2, 3, 3, 3, 3, 6, 7, 9, 9]);
    }

    #[test]
    fn dopo_la_fine_torna_a_riempire_i_buchi() {
        let mut s = State {
            data: vec![0; 10],
            ..Default::default()
        };
        s.write(5, &[0; 5]);
        assert_eq!(s.missing_from(7), Some(0));
    }

    #[test]
    fn legge_e_salta_in_un_file_completo() {
        let d = Download::from_bytes((0..100).collect());
        let mut r = d.reader();
        r.seek(SeekFrom::End(-3)).unwrap();
        let mut out = Vec::new();
        r.read_to_end(&mut out).unwrap();
        assert_eq!(out, [97, 98, 99]);
        assert_eq!(d.bytes().unwrap().len(), 100);
    }

    #[test]
    fn chi_legge_aspetta_chi_scrive() {
        let shared = Arc::new(Shared::default());
        shared.lock().data = vec![0; 4];
        let mut reader = Reader {
            shared: shared.clone(),
            len: 4,
            pos: 0,
        };
        let thread = std::thread::spawn(move || {
            let mut out = Vec::new();
            reader.read_to_end(&mut out).map(|_| out)
        });
        std::thread::sleep(Duration::from_millis(20));
        shared.lock().write(0, &[1, 2, 3, 4]);
        shared.changed.notify_all();
        assert_eq!(thread.join().unwrap().unwrap(), [1, 2, 3, 4]);
    }
}
