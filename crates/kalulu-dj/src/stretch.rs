use crate::mix::{Frame, Source};

/// Cambia la velocità senza cambiare l'intonazione (WSOLA).
///
/// A ogni passo sfuma dal seguito naturale di ciò che sta suonando a un punto un po' più avanti
/// o indietro nel brano, scelto dove le due onde si somigliano di più.
pub struct Stretch<S> {
    src: S,
    /// Velocità di lettura: 1 = normale. Vale dal passo successivo.
    pub rate: f64,
    active: bool,
    hop: usize,
    search: usize,
    /// Audio letto dal brano; `next` e `ideal` sono posizioni qui dentro.
    input: Vec<Frame>,
    ended: bool,
    /// Dove continuerebbe il pezzo che sta suonando.
    next: usize,
    /// Dove si dovrebbe essere alla velocità giusta.
    ideal: f64,
    ready: Vec<Frame>,
    taken: usize,
}

impl<S: Source> Stretch<S> {
    pub fn new(src: S, rate: f64, sample_rate: u32) -> Self {
        let sr = f64::from(sample_rate);
        Self {
            src,
            rate,
            active: rate != 1.0,
            hop: (sr * 0.03) as usize,
            search: (sr * 0.01) as usize,
            input: Vec::new(),
            ended: false,
            next: 0,
            ideal: 0.0,
            ready: Vec::new(),
            taken: 0,
        }
    }

    /// Torna a leggere il brano così com'è, senza salti.
    pub fn release(&mut self) {
        self.active = false;
    }

    pub fn read(&mut self, out: &mut [Frame]) -> usize {
        let mut filled = 0;
        while filled < out.len() {
            if self.taken == self.ready.len() && !(self.active && self.step()) {
                break;
            }
            let n = (out.len() - filled).min(self.ready.len() - self.taken);
            out[filled..filled + n].copy_from_slice(&self.ready[self.taken..self.taken + n]);
            self.taken += n;
            filled += n;
        }
        if self.active || filled == out.len() {
            return filled;
        }
        // Finito di regolare la velocità: prima ciò che resta in memoria, poi il brano diretto.
        let left = &self.input[self.next.min(self.input.len())..];
        let n = left.len().min(out.len() - filled);
        out[filled..filled + n].copy_from_slice(&left[..n]);
        self.next += n;
        filled += n;
        if filled < out.len() && !self.ended {
            filled += self.src.read(&mut out[filled..]);
        }
        filled
    }

    /// Fa in modo che l'ingresso arrivi almeno a `end`, se il brano non è finito.
    fn load(&mut self, end: usize) {
        let have = self.input.len();
        if self.ended || have >= end {
            return;
        }
        self.input.resize(end, [0.0; 2]);
        let mut got = have;
        while got < end {
            let n = self.src.read(&mut self.input[got..end]);
            if n == 0 {
                self.ended = true;
                break;
            }
            got += n;
        }
        self.input.truncate(got);
    }

    /// Prepara il prossimo passo; falso a brano finito.
    fn step(&mut self) -> bool {
        let used = self.next.min((self.ideal as usize).saturating_sub(self.search)).min(self.input.len());
        if used > self.hop * 32 {
            self.input.drain(..used);
            self.next -= used;
            self.ideal -= used as f64;
        }
        let target = self.ideal.round() as usize;
        self.load(self.next.max(target + self.search) + self.hop);
        let len = self.hop.min(self.input.len().saturating_sub(self.next));
        self.taken = 0;
        self.ready.clear();
        if len == 0 {
            return false;
        }
        let to = self.best(target);
        for i in 0..len {
            let old = self.input[self.next + i];
            let new = self.input.get(to + i).copied().unwrap_or(old);
            let w = 0.5 - 0.5 * (std::f32::consts::PI * (i as f32 + 0.5) / self.hop as f32).cos();
            self.ready.push(std::array::from_fn(|c| old[c] + (new[c] - old[c]) * w));
        }
        self.next = to + len;
        self.ideal += len as f64 * self.rate;
        true
    }

    /// Il punto vicino a `target` che somiglia di più al seguito naturale.
    fn best(&self, target: usize) -> usize {
        let from = target.saturating_sub(self.search);
        let to = (target + self.search).min(self.input.len().saturating_sub(self.hop));
        if to <= from {
            return target.min(self.input.len());
        }
        // Prima un giro largo, poi uno fine attorno al migliore.
        let coarse = self.closest((from..=to).step_by(4), target, 4);
        self.closest(coarse.saturating_sub(3).max(from)..=(coarse + 3).min(to), target, 2)
    }

    fn closest(&self, places: impl Iterator<Item = usize>, target: usize, every: usize) -> usize {
        let mono = |f: &Frame| f[0] + f[1];
        let natural: Vec<f32> = self.input[self.next..].iter().take(self.hop).step_by(every).map(mono).collect();
        let score = |at: usize| {
            let (mut dot, mut power) = (0.0f32, 1e-9f32);
            for (f, n) in self.input[at..at + self.hop].iter().step_by(every).zip(&natural) {
                let v = mono(f);
                dot += v * n;
                power += v * v;
            }
            // A parità di somiglianza vince il punto più a tempo.
            let away = at.abs_diff(target) as f32 / self.search as f32;
            dot / power.sqrt() * (1.0 - 0.1 * away * dot.signum())
        };
        places.map(|at| (at, score(at))).max_by(|x, y| x.1.total_cmp(&y.1)).map_or(target, |x| x.0)
    }
}
