use rustfft::{FftPlanner, num_complex::Complex};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Frequenza dell'audio mono letto dall'analisi.
pub const ANALYSIS_RATE: usize = 11025;
/// Colonne al secondo di [`Analysis::wave`].
pub const WAVE_RATE: usize = 45;
const RATE: f64 = ANALYSIS_RATE as f64;

/// Quello che il pianificatore sa di un brano. I tempi sono in secondi.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    pub duration: f64,
    pub bpm: f64,
    /// 0..1
    pub beat_confidence: f64,
    pub first_beat: f64,
    /// Indice modulo 4 dei battiti forti.
    pub downbeat_phase: i64,
    /// Nota fondamentale, 0 = Do.
    pub key: usize,
    pub minor: bool,
    pub key_confidence: f64,
    /// Volume medio della parte udibile, in dBFS.
    pub loudness_db: f64,
    pub first_sound: f64,
    pub last_sound: f64,
    pub intro_end: f64,
    pub outro_start: f64,
    /// Volume di ogni secondo, 0..1 rispetto alle parti forti.
    pub energy: Vec<f32>,
    pub mean_energy: f64,
    /// Picco di bassi, medi e alti, [`WAVE_RATE`] volte al secondo: serve a disegnare l'onda.
    #[serde(default)]
    pub wave: Vec<[u8; 3]>,
    /// Inizi di battuta su cui entrano di colpo cassa e bassi, dopo una parte vuota.
    #[serde(default)]
    pub drops: Vec<f64>,
}

impl Analysis {
    /// Secondi per battito, 0 se il tempo non è noto.
    pub fn beat_period(&self) -> f64 {
        if self.bpm <= 0.0 { 0.0 } else { 60.0 / self.bpm }
    }

    pub fn beat_at(&self, k: i64) -> f64 {
        self.first_beat + k as f64 * self.beat_period()
    }

    pub fn is_downbeat(&self, k: i64) -> bool {
        (k - self.downbeat_phase).rem_euclid(4) == 0
    }

    /// Tonalità sulla ruota Camelot, per esempio `8A`.
    pub fn camelot(&self) -> Option<String> {
        (self.key_confidence > 0.0)
            .then(|| format!("{}{}", self.camelot_number(), if self.minor { 'A' } else { 'B' }))
    }

    pub fn key_name(&self) -> String {
        // I caratteri di Android non hanno né ♭ né ♯.
        const NAMES: [&str; 12] = if cfg!(target_os = "android") {
            ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"]
        } else {
            ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"]
        };
        format!("{}{}", NAMES[self.key % 12], if self.minor { "m" } else { "" })
    }

    fn camelot_number(&self) -> i64 {
        let major = if self.minor { (self.key + 3) % 12 } else { self.key % 12 };
        // Ogni quinta (7 semitoni) è un passo sulla ruota; Do maggiore è 8.
        ((major * 7 % 12 + 7) % 12 + 1) as i64
    }
}

/// 0 per la stessa tonalità, 1 per una vicina sulla ruota, di più per quelle che stonano.
pub fn camelot_distance(a: &Analysis, b: &Analysis) -> i64 {
    if a.key_confidence <= 0.0 || b.key_confidence <= 0.0 {
        return 2;
    }
    let d = (a.camelot_number() - b.camelot_number()).rem_euclid(12);
    let d = d.min(12 - d);
    if a.minor != b.minor { d + 1 } else { d }
}

/// Analizza campioni mono a [`ANALYSIS_RATE`]. Sotto i 4 secondi resta vuota.
pub fn analyze(samples: &[f32]) -> Analysis {
    let mut a = Analysis { duration: samples.len() as f64 / RATE, ..Default::default() };
    if samples.len() < ANALYSIS_RATE * 4 {
        return a;
    }
    levels(&mut a, samples);
    let (env, low, fps) = onset_envelope(samples);
    tempo(&mut a, &env, &low, fps);
    key(&mut a, samples);
    sections(&mut a);
    a.wave = wave(samples);
    a.drops = drops(&a);
    downbeats_from_drops(&mut a);
    a
}

/// Un drop cade sempre su un battito forte: se la maggior parte concorda, la battuta comincia lì.
fn downbeats_from_drops(a: &mut Analysis) {
    if a.drops.is_empty() {
        return;
    }
    let (first, period) = (a.first_beat, a.beat_period());
    let beat = |t: &f64| ((t - first) / period).round() as i64;
    let mut votes = [0; 4];
    a.drops.iter().for_each(|t| votes[beat(t).rem_euclid(4) as usize] += 1);
    let most = (0..4).max_by_key(|&i| votes[i]).unwrap_or(0);
    if votes[most] * 2 > a.drops.len() {
        a.downbeat_phase = most as i64;
    }
    // Quello che resta fuori dalla battuta non serve a un DJ.
    let phase = a.downbeat_phase;
    let keep: Vec<f64> = a.drops.iter().copied().filter(|t| (beat(t) - phase).rem_euclid(4) == 0).collect();
    a.drops = keep;
}

/// Cerca i drop: i bassi quasi spariscono per un po' e tornano tutti insieme.
fn drops(a: &Analysis) -> Vec<f64> {
    const AROUND: f64 = 5.0;
    if a.bpm <= 0.0 {
        return Vec::new();
    }
    let rate = WAVE_RATE as f64;
    let low: Vec<f64> = a.wave.iter().map(|w| (f64::from(w[0]) / 255.0).powi(2)).collect();
    let level = |from: f64, to: f64| {
        let at = |t: f64| ((t * rate).max(0.0) as usize).min(low.len());
        let part = &low[at(from)..at(to)];
        (part.iter().sum::<f64>() / part.len().max(1) as f64).sqrt()
    };
    let seconds: Vec<f64> = (0..a.duration as usize).map(|i| level(i as f64, i as f64 + 1.0)).collect();
    let mut sorted = seconds;
    sorted.sort_by(f64::total_cmp);
    let full = sorted.get(sorted.len() * 9 / 10).copied().unwrap_or(0.0);
    let mut found: Vec<(f64, f64)> = Vec::new();
    let beats = (a.duration / a.beat_period()) as i64;
    for t in (0..beats).map(|k| a.beat_at(k)) {
        if t < a.first_sound + AROUND || t > a.last_sound - 2.0 * AROUND {
            continue;
        }
        // Un istante di margine: la cassa può cadere appena prima del battito stimato.
        let (before, after) = (level(t - AROUND, t - 0.06), level(t - 0.06, t + AROUND));
        if after < 0.55 * full || before > 0.45 * after {
            continue;
        }
        let jump = after - before;
        match found.last_mut() {
            Some(last) if t - last.0 < 2.0 * AROUND => {
                if jump > last.1 {
                    *last = (t, jump);
                }
            }
            _ => found.push((t, jump)),
        }
    }
    found.into_iter().map(|f| f.0).collect()
}

/// Divide il suono in bassi (sotto i 200 Hz), medi e alti (sopra i 2 kHz) e ne tiene i picchi.
fn wave(x: &[f32]) -> Vec<[u8; 3]> {
    let coefficient = |hz: f64| (1.0 - (-2.0 * PI * hz / RATE).exp()) as f32;
    let (bass, middle) = (coefficient(200.0), coefficient(2000.0));
    // Due passaggi per banda: un taglio più netto.
    let (mut b, mut m) = ([0.0f32; 2], [0.0f32; 2]);
    let peaks: Vec<[f32; 3]> = x
        .chunks(ANALYSIS_RATE / WAVE_RATE)
        .map(|part| {
            let mut peak = [0.0f32; 3];
            for &s in part {
                b[0] += bass * (s - b[0]);
                b[1] += bass * (b[0] - b[1]);
                m[0] += middle * (s - m[0]);
                m[1] += middle * (m[0] - m[1]);
                for (p, v) in peak.iter_mut().zip([b[1], m[1] - b[1], s - m[1]]) {
                    *p = p.max(v.abs());
                }
            }
            peak
        })
        .collect();
    let top = peaks.iter().flatten().fold(0.0f32, |a, &v| a.max(v)).max(1e-6);
    peaks.iter().map(|p| p.map(|v| (v / top * 255.0) as u8)).collect()
}

fn power(x: &[f32]) -> f64 {
    x.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / x.len() as f64
}

fn levels(a: &mut Analysis, x: &[f32]) {
    const SILENCE: f64 = 0.004; // circa -48 dBFS
    let rms: Vec<f64> = x.as_chunks::<{ ANALYSIS_RATE / 20 }>().0.iter().map(|w| power(w).sqrt()).collect();
    if let Some(first) = rms.iter().position(|&r| r >= SILENCE) {
        let last = rms.iter().rposition(|&r| r >= SILENCE).unwrap_or(first);
        a.first_sound = first as f64 / 20.0;
        a.last_sound = (last + 1) as f64 / 20.0;
        let audible = &rms[first..=last];
        let mean = audible.iter().map(|r| r * r).sum::<f64>() / audible.len() as f64;
        a.loudness_db = 10.0 * (mean + 1e-12).log10();
    }
    let db: Vec<f64> =
        x.as_chunks::<ANALYSIS_RATE>().0.iter().map(|s| 10.0 * (power(s) + 1e-12).log10()).collect();
    let mut sorted = db.clone();
    sorted.sort_by(f64::total_cmp);
    let top = sorted[sorted.len() * 95 / 100];
    // 0 a 30 dB sotto le parti forti, 1 sulle parti forti.
    a.energy = db.iter().map(|e| ((e - top + 30.0) / 30.0).clamp(0.0, 1.0) as f32).collect();
    a.mean_energy = a.energy.iter().map(|&e| f64::from(e)).sum::<f64>() / a.energy.len() as f64;
}

const ONSET_FFT: usize = 512;
const ONSET_HOP: usize = 64;

/// Quanto cresce lo spettro a ogni istante: su tutta la banda, sui bassi, e i fotogrammi al secondo.
fn onset_envelope(x: &[f32]) -> (Vec<f64>, Vec<f64>, f64) {
    let fps = RATE / ONSET_HOP as f64;
    let window = hann(ONSET_FFT);
    let fft = FftPlanner::new().plan_fft_forward(ONSET_FFT);
    let max_bin = ONSET_FFT / 2 * 5000 / (ANALYSIS_RATE / 2);
    let low_bin = (ONSET_FFT * 150 / ANALYSIS_RATE).max(2);
    let mut buf = vec![Complex::new(0.0, 0.0); ONSET_FFT];
    let mut scratch = vec![Complex::new(0.0, 0.0); fft.get_inplace_scratch_len()];
    let mut prev = vec![0.0; max_bin];
    let (mut env, mut low) = (Vec::new(), Vec::new());
    for frame in x.windows(ONSET_FFT).step_by(ONSET_HOP) {
        for ((b, &s), w) in buf.iter_mut().zip(frame).zip(&window) {
            *b = Complex::new(f64::from(s) * w, 0.0);
        }
        fft.process_with_scratch(&mut buf, &mut scratch);
        let (mut all, mut bass) = (0.0, 0.0);
        for k in 1..max_bin {
            let m = (100.0 * buf[k].norm()).ln_1p();
            let rise = (m - prev[k]).max(0.0);
            all += rise;
            if k <= low_bin {
                bass += rise;
            }
            prev[k] = m;
        }
        env.push(all);
        low.push(bass);
    }
    let half = (fps / 2.0) as usize;
    (detrend(&env, half), detrend(&low, half), fps)
}

/// Toglie la media mobile e tiene la parte positiva.
fn detrend(v: &[f64], half: usize) -> Vec<f64> {
    let mut sums = vec![0.0];
    for x in v {
        sums.push(sums[sums.len() - 1] + x);
    }
    v.iter()
        .enumerate()
        .map(|(i, x)| {
            let (lo, hi) = (i.saturating_sub(half), (i + half + 1).min(v.len()));
            (x - (sums[hi] - sums[lo]) / (hi - lo) as f64).max(0.0)
        })
        .collect()
}

fn interp(v: &[f64], x: f64) -> f64 {
    if x < 0.0 {
        return 0.0;
    }
    let i = x as usize;
    if i + 1 >= v.len() {
        return 0.0;
    }
    let f = x - i as f64;
    v[i] * (1.0 - f) + v[i + 1] * f
}

fn mean(v: &[f64]) -> f64 {
    if v.is_empty() { 0.0 } else { v.iter().sum::<f64>() / v.len() as f64 }
}

/// Somma e numero dei colpi su una griglia che parte da `phase`.
fn grid(env: &[f64], phase: f64, period: f64) -> (f64, usize) {
    let end = env.len() as f64 - 1.0;
    let (mut sum, mut n, mut t) = (0.0, 0, phase);
    while t < end {
        sum += interp(env, t);
        n += 1;
        t += period;
    }
    (sum, n)
}

/// Allarga i colpi di qualche centesimo di secondo e toglie la media, per confrontarli tra loro.
fn soften(env: &[f64]) -> Vec<f64> {
    let window = hann(9);
    let soft: Vec<f64> =
        env.windows(9).map(|w| w.iter().zip(&window).map(|(e, h)| e * h).sum()).collect();
    let m = mean(&soft);
    soft.iter().map(|v| v - m).collect()
}

/// Quanto il ritmo somiglia a sé stesso `lag` fotogrammi dopo, circa da -1 a 1.
fn repeats(soft: &[f64], lag: f64) -> f64 {
    let n = soft.len().saturating_sub(lag as usize + 2);
    let (mut same, mut all) = (0.0, 0.0);
    // I colpi ora sono larghi: un fotogramma ogni 3 basta.
    for i in (0..n).step_by(3) {
        same += soft[i] * interp(soft, i as f64 + lag);
        all += soft[i] * soft[i];
    }
    if all > 0.0 { same / all } else { 0.0 }
}

fn tempo(a: &mut Analysis, onsets: &[f64], low: &[f64], fps: f64) {
    if (onsets.len() as f64) < fps * 8.0 {
        return;
    }
    // Cassa e basso stanno sui battiti, i piatti spesso in mezzo: i bassi pesano il doppio.
    let (mo, ml) = (mean(onsets), mean(low));
    let part = |v: f64, m: f64| if m > 0.0 { v / m } else { 0.0 };
    let env: Vec<f64> =
        onsets.iter().zip(low).map(|(&o, &l)| part(o, mo) + 2.0 * part(l, ml)).collect();
    let env_mean = mean(&env).max(1e-9);
    let soft = soften(&env);

    // Forza media sui battiti di una griglia, alla fase migliore: guarda tutto il brano.
    let comb = |bpm: f64, steps: usize| {
        let period = fps * 60.0 / bpm;
        (0..steps)
            .map(|s| {
                let (sum, n) = grid(&env, period * s as f64 / steps as f64, period);
                if n > 0 { sum / n as f64 } else { 0.0 }
            })
            .fold(0.0, f64::max)
            / env_mean
    };
    // Quanto il ritmo si ripete a ogni battito e a ogni battuta, favorendo i tempi più comuni.
    let repeat = |bpm: f64| {
        let beat = fps * 60.0 / bpm;
        let w = (bpm / 118.0).log2();
        let prior = (-0.5 * w * w / (0.8 * 0.8)).exp();
        (0.1 + repeats(&soft, beat).max(0.0) + repeats(&soft, 4.0 * beat).max(0.0)) * prior
    };
    // Prima i candidati: le cime della curva da 60 a 190 BPM.
    let curve: Vec<(f64, f64)> =
        (0..=520).map(|i| 60.0 + 0.25 * f64::from(i)).map(|bpm| (bpm, repeat(bpm))).collect();
    let mut peaks: Vec<f64> = Vec::new();
    let mut ranked = curve;
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (bpm, _) in ranked {
        if peaks.len() < 6 && peaks.iter().all(|p| (p - bpm).abs() > 3.0) {
            peaks.push(bpm);
        }
    }
    // Poi la griglia su tutto il brano, a passi fini: anche 0,1 BPM di errore la fa scivolare.
    let (mut best, mut best_score, mut peak) = (0.0, -1.0, 0.0);
    let mut tried = Vec::new();
    for centre in peaks {
        let (raw, bpm) = (-75..=75)
            .map(|i| centre + 0.02 * f64::from(i))
            .map(|bpm| (comb(bpm, 24), bpm))
            .fold((0.0, centre), |a, b| if b.0 > a.0 { b } else { a });
        // Un tempo vero regge anche alla metà e al doppio.
        let score = (raw + 0.5 * comb(bpm / 2.0, 24) + 0.5 * comb(bpm * 2.0, 24)) * repeat(bpm);
        if score > best_score {
            (best, best_score, peak) = (bpm, score, raw);
        }
        tried.push((bpm, raw));
    }
    // Con ritmi pieni di terzine può vincere un tempo a 4/3 o 3/2 di quello vero. Lo tradisce la battuta:
    // quella vera si ripete molto meglio.
    let turns = |bpm: f64, beats: f64| repeats(&soft, beats * fps * 60.0 / bpm);
    let better = tried.into_iter().find(|&(bpm, _)| {
        let related = [0.75, 1.5].iter().any(|r| (bpm / best / r - 1.0).abs() < 0.01);
        related && turns(bpm, 4.0) > 1.8 * turns(best, 4.0).max(0.1) && turns(bpm, 1.0) > 0.6 * turns(best, 1.0)
    });
    (best, peak) = better.unwrap_or((best, peak));
    let usual = (0..27).map(|i| comb(60.0 + 4.87 * f64::from(i), 24)).sum::<f64>() / 27.0;
    a.beat_confidence = ((peak / usual - 1.15) / 1.5).clamp(0.0, 1.0);

    // Ritocco di tempo e fase su tutto il brano.
    let (mut refined, mut phase, mut top) = (best, 0.0, -1.0);
    for i in -15..=15 {
        let bpm = best * (1.0 + f64::from(i) * 0.0001);
        let period = fps * 60.0 / bpm;
        for s in 0..48 {
            let ph = period * f64::from(s) / 48.0;
            let (sum, _) = grid(&env, ph, period);
            if sum > top {
                (refined, phase, top) = (bpm, ph, sum);
            }
        }
    }
    let period = fps * 60.0 / refined;
    let coarse = phase;
    for i in -10..=10 {
        let ph = coarse + period / 480.0 * f64::from(i);
        let (sum, _) = grid(&env, ph, period);
        if sum > top {
            (phase, top) = (ph, sum);
        }
    }
    a.bpm = (refined * 100.0).round() / 100.0;
    a.first_beat = (phase + (ONSET_FFT / 2 / ONSET_HOP) as f64) / fps;

    // Il battito forte porta i colpi di basso più forti.
    let mut bars = [0.0; 4];
    let (mut t, mut k) = (phase, 0);
    while t < env.len() as f64 - 1.0 {
        bars[k % 4] += (-2..=2).map(|d| interp(low, t + f64::from(d))).fold(0.0, f64::max);
        k += 1;
        t += period;
    }
    a.downbeat_phase =
        (0..4).fold(0, |b, i| if bars[i] > bars[b] { i } else { b }) as i64;
}

const MAJOR: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const MINOR: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];

/// Tonalità: confronta le note più presenti con i profili di Krumhansl.
fn key(a: &mut Analysis, x: &[f32]) {
    const SIZE: usize = 4096;
    let window = hann(SIZE);
    let fft = FftPlanner::new().plan_fft_forward(SIZE);
    // Per ogni frequenza utile: nota e peso, più alto vicino al centro della nota.
    let bins: Vec<(usize, usize, f64)> = (1..SIZE / 2)
        .filter_map(|k| {
            let f = k as f64 * RATE / SIZE as f64;
            if !(55.0..=2000.0).contains(&f) {
                return None;
            }
            let midi = 69.0 + 12.0 * (f / 440.0).log2();
            let note = midi.round();
            let weight = (1.0 - 2.0 * (midi - note).abs()).max(0.0);
            Some((k, (note as i64).rem_euclid(12) as usize, weight))
        })
        .collect();
    let mut chroma = [0.0; 12];
    let mut heard = false;
    for block in x.as_chunks::<SIZE>().0 {
        let mut buf: Vec<_> =
            block.iter().zip(&window).map(|(&s, w)| Complex::new(f64::from(s) * w, 0.0)).collect();
        fft.process(&mut buf);
        let mut frame = [0.0; 12];
        for &(k, note, weight) in &bins {
            frame[note] += buf[k].norm() * weight;
        }
        let total: f64 = frame.iter().sum();
        if total > 1e-6 {
            heard = true;
            for (c, f) in chroma.iter_mut().zip(frame) {
                *c += (f / total).sqrt();
            }
        }
    }
    if !heard {
        return;
    }
    let mut cands: Vec<(f64, usize, bool)> = (0..12)
        .flat_map(|k| [(k, false), (k, true)])
        .map(|(k, minor)| {
            let profile = if minor { MINOR } else { MAJOR };
            let rotated: [f64; 12] = std::array::from_fn(|i| profile[(i + 12 - k) % 12]);
            (pearson(&chroma, &rotated), k, minor)
        })
        .collect();
    cands.sort_by(|p, q| q.0.total_cmp(&p.0));
    (a.key, a.minor) = (cands[0].1, cands[0].2);
    a.key_confidence = ((cands[0].0 - cands[1].0) * 8.0 + cands[0].0 * 0.5).clamp(0.0, 1.0);
}

fn pearson(x: &[f64], y: &[f64]) -> f64 {
    let (mx, my) = (mean(x), mean(y));
    let (mut num, mut dx, mut dy) = (0.0, 0.0, 0.0);
    for (p, q) in x.iter().zip(y) {
        num += (p - mx) * (q - my);
        dx += (p - mx).powi(2);
        dy += (q - my).powi(2);
    }
    if dx == 0.0 || dy == 0.0 { 0.0 } else { num / (dx * dy).sqrt() }
}

/// Dove comincia e finisce il corpo del brano, dalla curva di energia.
fn sections(a: &mut Analysis) {
    a.intro_end = a.first_sound;
    a.outro_start = a.last_sound;
    let e = &a.energy;
    if e.len() < 30 {
        return;
    }
    let smooth: Vec<f64> = (0..e.len())
        .map(|i| {
            let w = &e[i.saturating_sub(2)..(i + 3).min(e.len())];
            w.iter().map(|&v| f64::from(v)).sum::<f64>() / w.len() as f64
        })
        .collect();
    let mut sorted = smooth.clone();
    sorted.sort_by(f64::total_cmp);
    let threshold = sorted[sorted.len() / 2] * 0.82;
    let first = (a.first_sound as usize).min(smooth.len() - 1);
    let last = (a.last_sound as usize).min(smooth.len() - 1);
    if let Some(i) = (first..smooth.len()).find(|&i| smooth[i] >= threshold) {
        a.intro_end = (i as f64).max(a.first_sound);
    }
    if let Some(i) = (first + 1..=last).rev().find(|&i| smooth[i] >= threshold) {
        a.outro_start = (i + 1) as f64;
    }
    // Un finale sotto i 6 secondi, o più lungo di metà brano, non è un outro.
    if a.last_sound - a.outro_start < 6.0 || a.outro_start < a.last_sound / 2.0 {
        a.outro_start = a.last_sound;
    }
    if a.intro_end - a.first_sound > a.duration / 2.0 {
        a.intro_end = a.first_sound;
    }
}

fn hann(n: usize) -> Vec<f64> {
    (0..n).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / (n - 1) as f64).cos()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cassa su ogni battito, più forte sul battito forte, piatti in mezzo e un accordo tenuto.
    fn synth(bpm: f64, seconds: f64, offset: f64, downbeat: i64, chord: &[i32]) -> Vec<f32> {
        let n = (seconds * RATE) as usize;
        let mut x = vec![0.0f32; n];
        let beat = 60.0 / bpm;
        let mut k = 0i64;
        while offset + k as f64 * beat < seconds {
            let t = offset + k as f64 * beat;
            let amp = if (k - downbeat) % 4 == 0 { 0.9 } else { 0.45 };
            let start = (t * RATE) as usize;
            for i in 0..(ANALYSIS_RATE / 8).min(n - start) {
                let tt = i as f64 / RATE;
                let f = 50.0 + 100.0 * (-tt * 40.0).exp();
                x[start + i] += (amp * (-tt * 25.0).exp() * (2.0 * PI * f * tt).sin()) as f32;
            }
            let hat = ((t + beat / 2.0) * RATE) as usize;
            let mut seed = (k * 7919 + 1) as u32;
            for i in 0..(ANALYSIS_RATE / 40).min(n.saturating_sub(hat)) {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = f64::from(seed >> 8) / f64::from(1 << 24) - 0.5;
                x[hat + i] += (0.08 * noise * (-(i as f64) / 80.0).exp()) as f32;
            }
            k += 1;
        }
        for (i, v) in x.iter_mut().enumerate() {
            let t = i as f64 / RATE;
            let s: f64 = chord
                .iter()
                .map(|&pc| {
                    let w = 2.0 * PI * 261.63 * 2f64.powf(f64::from(pc) / 12.0) * t;
                    w.sin() + 0.5 * (2.0 * w).sin()
                })
                .sum();
            *v += (0.05 * s) as f32;
        }
        x
    }

    #[test]
    fn trova_tempo_battiti_e_tonalita() {
        for (bpm, offset, downbeat, chord, key, minor) in [
            (124.0, 0.31, 0, [0, 4, 7], 0, false),
            (132.0, 0.12, 2, [9, 12, 16], 9, true),
            (92.0, 0.5, 1, [7, 11, 14], 7, false),
        ] {
            let a = analyze(&synth(bpm, 60.0, offset, downbeat, &chord));
            assert!((a.bpm - bpm).abs() <= 0.3, "bpm {} invece di {bpm}", a.bpm);
            let beats = (a.first_beat - offset) * bpm / 60.0;
            let off = (beats - beats.round()) * 60.0 / bpm;
            assert!(off.abs() <= 0.03, "griglia fuori di {off} s");
            assert!(a.is_downbeat(downbeat - beats.round() as i64), "battito forte sbagliato a {bpm}");
            assert_eq!((a.key, a.minor), (key, minor), "tonalità {}", a.key_name());
            assert!(a.beat_confidence >= 0.3, "sicurezza {}", a.beat_confidence);
        }
    }

    #[test]
    fn trova_i_drop() {
        let mut a = Analysis { duration: 120.0, bpm: 120.0, last_sound: 119.0, ..Default::default() };
        // Bassi pieni tranne che da 0 a 32 e da 64 a 80 secondi.
        let full = |t: usize| !(t < 32 || (64..80).contains(&t));
        a.wave = (0..120 * WAVE_RATE).map(|i| [if full(i / WAVE_RATE) { 200 } else { 10 }, 100, 50]).collect();
        assert_eq!(drops(&a), [32.0, 80.0]);
        a.wave.iter_mut().for_each(|w| w[0] = 200);
        assert!(drops(&a).is_empty());
    }

    #[test]
    fn l_onda_separa_bassi_medi_e_alti() {
        for (band, hz) in [(0, 60.0), (1, 700.0), (2, 4500.0)] {
            let x: Vec<f32> = (0..ANALYSIS_RATE).map(|i| (2.0 * PI * hz * i as f64 / RATE).sin() as f32).collect();
            let w = wave(&x);
            assert!(w.len().abs_diff(WAVE_RATE) <= 1);
            let middle = w[w.len() / 2];
            assert!((0..3).all(|i| i == band || middle[i] < middle[band]), "{hz} Hz: {middle:?}");
        }
    }

    #[test]
    fn ruota_camelot() {
        let k = |key, minor| Analysis { key, minor, key_confidence: 1.0, ..Default::default() };
        for (key, minor, want) in [
            (0, false, "8B"), (9, true, "8A"), (7, false, "9B"), (4, true, "9A"),
            (5, false, "7B"), (2, true, "7A"), (6, false, "2B"), (4, false, "12B"),
        ] {
            assert_eq!(k(key, minor).camelot().as_deref(), Some(want));
        }
        let c = k(0, false);
        assert_eq!(camelot_distance(&c, &c), 0);
        assert_eq!(camelot_distance(&c, &k(9, true)), 1);
        assert_eq!(camelot_distance(&c, &k(7, false)), 1);
        assert!(camelot_distance(&c, &k(6, false)) >= 3);
    }

    #[test]
    fn silenzio_e_audio_corto_non_rompono() {
        assert_eq!(analyze(&[0.0; 100]).bpm, 0.0);
        let a = analyze(&vec![0.0; ANALYSIS_RATE * 40]);
        assert_eq!((a.key_confidence, a.last_sound), (0.0, 0.0));
    }
}
