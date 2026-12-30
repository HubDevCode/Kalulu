//! Lo spartito di un remix: tanti brani, tagliati, messi a tempo e disegnati battito per battito, suonati in un file solo.
//!
//! I tempi dello spartito sono in battiti del remix; i punti dei brani in battiti del brano, dal suo primo battito forte.
//! L'intonazione non cambia quando si porta un brano a un altro tempo.

use crate::analysis::{Analysis, camelot_distance};
use crate::console::Grid;
use crate::knobs::{Channel, Knob, Levels, Line, along};
use crate::limit::Limiter;
use crate::mix::{BLOCK, Frame, VecSource};
use crate::parts::{PARTS, Parts};
use crate::stretch::Stretch;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Oltre questa durata un remix chiede troppa memoria.
const LONGEST: f64 = 15.0 * 60.0;
const MAX_CLIPS: usize = 400;
/// Il volume a cui si pareggiano i brani, in dBFS.
const LEVEL: f64 = -15.0;
/// Istanti in cui un taglio sfuma.
const SEAM: usize = 240;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Score {
    pub name: String,
    /// Battiti al minuto del remix.
    pub bpm: f64,
    /// Un nome corto per ogni brano, e il suo codice.
    pub songs: BTreeMap<String, String>,
    pub clips: Vec<Clip>,
    /// Curve su tutto il remix, in battiti dall'inizio.
    pub master: BTreeMap<Knob, Line>,
}

/// Un pezzo di brano messo nel remix.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Clip {
    /// Il nome corto in [`Score::songs`].
    pub song: String,
    /// Battito del remix in cui comincia, e quanti ne dura.
    pub at: f64,
    pub beats: f64,
    /// Da che battito del brano; 0 è il primo battito forte.
    pub from: f64,
    /// Ripete questi primi battiti finché dura il pezzo; 0 mai.
    pub repeat: f64,
    /// Solo queste parti: drums, bass, other, voice. Vuoto: il brano intero.
    pub parts: Vec<Knob>,
    /// In dB.
    pub gain: f64,
    /// Curve, in battiti dall'inizio del pezzo.
    pub lines: BTreeMap<Knob, Line>,
    pub moves: Vec<Trick>,
}

/// Una mossa dentro a un pezzo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trick {
    #[serde(rename = "do")]
    pub kind: TrickKind,
    /// Battiti dall'inizio del pezzo, e per quanti.
    pub at: f64,
    pub beats: f64,
    /// Lunghezza del pezzetto per `roll` e `gate`.
    #[serde(default = "quarter")]
    pub slice: f64,
}

fn quarter() -> f64 {
    0.25
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrickKind {
    Roll,
    Gate,
    Brake,
    Reverse,
    Cut,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ScoreError {
    /// Lo spartito è scritto male: chi l'ha scritto può correggerlo.
    #[error("{0}")]
    Wrong(String),
    #[error("{0}")]
    Song(String),
    #[error("cancelled")]
    Cancelled,
}

fn wrong(text: impl Into<String>) -> ScoreError {
    ScoreError::Wrong(text.into())
}

/// L'audio di un pezzo di brano.
pub struct Material {
    pub mix: Vec<Frame>,
    pub parts: Option<Arc<Parts>>,
}

/// Da dove arrivano i brani.
pub trait Shelf {
    fn analysis(&self, id: &str) -> Result<Arc<Analysis>, ScoreError>;
    /// Da `from` secondi, lungo `length`; con `parts` anche le parti separate.
    fn material(&self, id: &str, from: f64, length: f64, parts: bool) -> Result<Material, ScoreError>;
    /// Da 0 a 1; falso se si deve smettere.
    fn progress(&self, done: f64) -> bool;
}

/// Che cosa è uscito, da rileggere prima di ascoltare.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Report {
    pub seconds: f64,
    pub peak_db: f64,
    /// Quello che forse non torna, in ordine di battuta.
    pub notes: Vec<String>,
}

impl Clip {
    fn uses_parts(&self) -> bool {
        !self.parts.is_empty() || self.lines.keys().any(|k| k.is_part())
    }

    fn end(&self) -> f64 {
        self.at + self.beats
    }

    /// Dove stanno le manopole a un battito del pezzo.
    fn levels(&self, beat: f64) -> Levels {
        let mut levels = Levels::default();
        if !self.parts.is_empty() {
            for part in Knob::ALL.into_iter().filter(|k| k.is_part() && !self.parts.contains(k)) {
                levels.set(part, 0.0);
            }
        }
        for (knob, line) in &self.lines {
            if let Some(v) = along(line, beat) {
                levels.set(*knob, v);
            }
        }
        levels
    }
}

impl Score {
    pub fn beats(&self) -> f64 {
        self.clips.iter().map(Clip::end).fold(0.0, f64::max)
    }

    pub fn seconds(&self) -> f64 {
        self.beats() * 60.0 / self.bpm.max(1.0)
    }

    pub fn uses_parts(&self) -> bool {
        self.clips.iter().any(Clip::uses_parts)
    }

    /// Controlla che si possa suonare, e lo dice in un modo che chi l'ha scritto sappia che cosa cambiare.
    pub fn check(&self) -> Result<(), ScoreError> {
        let fine = |v: f64| v.is_finite();
        if !(fine(self.bpm) && (50.0..=220.0).contains(&self.bpm)) {
            return Err(wrong("bpm must be between 50 and 220"));
        }
        if self.clips.is_empty() || self.clips.len() > MAX_CLIPS {
            return Err(wrong(format!("a score needs 1 to {MAX_CLIPS} clips")));
        }
        let line_ok = |lines: &BTreeMap<Knob, Line>| {
            lines.values().all(|l| !l.is_empty() && l.len() <= 512 && l.iter().flatten().all(|v| v.is_finite()) && l.windows(2).all(|w| w[0][0] <= w[1][0]))
        };
        for (i, c) in self.clips.iter().enumerate() {
            let bad = |why: &str| Err(wrong(format!("clip {i}: {why}")));
            if !self.songs.contains_key(&c.song) {
                return bad(&format!("song \"{}\" is not in songs", c.song));
            }
            if ![c.at, c.beats, c.from, c.repeat, c.gain].into_iter().all(fine) || c.at < 0.0 || c.repeat < 0.0 {
                return bad("at, beats, from, repeat and gain must be valid numbers");
            }
            if !(0.25..=2048.0).contains(&c.beats) {
                return bad("beats must be between 0.25 and 2048");
            }
            if c.repeat > 0.0 && c.repeat < 0.0625 {
                return bad("repeat must be 0 or at least 0.0625");
            }
            if c.parts.iter().any(|p| !p.is_part()) {
                return bad("parts can only be drums, bass, other, voice");
            }
            if !line_ok(&c.lines) {
                return bad("each line needs points in beat order, like [[0,0],[8,1]]");
            }
            if c.moves.len() > 64 || c.moves.iter().any(|m| ![m.at, m.beats, m.slice].into_iter().all(fine) || m.at < 0.0 || m.beats <= 0.0 || m.slice < 0.015) {
                return bad("moves need at, beats and slice in beats");
            }
        }
        if !line_ok(&self.master) || self.master.keys().any(|k| k.is_part()) {
            return Err(wrong("master lines: points in beat order, and no parts"));
        }
        if self.seconds() > LONGEST {
            return Err(wrong(format!("the remix is longer than {} minutes", LONGEST / 60.0)));
        }
        Ok(())
    }
}

/// Velocità che porta un brano al tempo del remix, provando anche il doppio e la metà.
fn rate_for(bpm: f64, song: f64) -> f64 {
    [1.0, 2.0, 0.5].map(|f| bpm / (song * f)).into_iter().min_by(|a, b| a.ln().abs().total_cmp(&b.ln().abs())).unwrap_or(1.0)
}

/// Suona lo spartito. Il risultato è già limitato e pronto da salvare.
pub fn render(score: &Score, shelf: &dyn Shelf, sample_rate: u32) -> Result<(Vec<Frame>, Report), ScoreError> {
    score.check()?;
    let sr = f64::from(sample_rate);
    let beat = 60.0 / score.bpm;
    // In fondo resta spazio per l'ultima eco.
    let total = ((score.seconds() + 8.0 * beat) * sr) as usize;
    let mut out: Vec<Frame> = vec![[0.0; 2]; total];
    let mut notes = Vec::new();
    let bar = |b: f64| (b / 4.0).floor() as i64 + 1;
    let mut heard: Vec<(f64, f64, usize, [f64; PARTS], bool)> = Vec::new();
    let mut analyses: BTreeMap<&str, Arc<Analysis>> = BTreeMap::new();
    for (i, clip) in score.clips.iter().enumerate() {
        if !shelf.progress(i as f64 / score.clips.len() as f64) {
            return Err(ScoreError::Cancelled);
        }
        let id = &score.songs[&clip.song];
        let analysis = match analyses.get(id.as_str()) {
            Some(a) => a.clone(),
            None => shelf.analysis(id)?,
        };
        analyses.insert(id, analysis.clone());
        let grid = Grid::of(&analysis).ok_or_else(|| ScoreError::Song(format!("song \"{}\" has no clear beat", clip.song)))?;
        let rate = rate_for(score.bpm, analysis.bpm);
        // Un brano a tempo doppio o dimezzato conta i suoi battiti come il remix.
        let song_beat = beat * rate;
        if (rate - 1.0).abs() > 0.12 {
            notes.push((clip.at, format!("bar {}: \"{}\" changes speed by {:+.0}% ({:.0} to {:.0} bpm), it may sound unnatural", bar(clip.at), clip.song, (rate - 1.0) * 100.0, analysis.bpm, score.bpm)));
        }
        if analysis.beat_confidence < 0.25 {
            notes.push((clip.at, format!("bar {}: the beat of \"{}\" is not clear, it may drift", bar(clip.at), clip.song)));
        }
        let start = grid.first + clip.from * song_beat;
        if start < -0.05 {
            return Err(wrong(format!("clip {i}: from {} is before the start of the song", clip.from)));
        }
        let start = start.max(0.0);
        let unique = if clip.repeat > 0.0 { clip.repeat.min(clip.beats) } else { clip.beats };
        let length = unique * song_beat;
        if start >= analysis.duration {
            return Err(wrong(format!("clip {i}: from {} is after the end of the song ({:.0} beats long)", clip.from, (analysis.duration - grid.first) / song_beat)));
        }
        if start + length > analysis.duration + 0.5 {
            notes.push((clip.at, format!("bar {}: \"{}\" ends {:.0} beats before the clip does", bar(clip.at), clip.song, (start + length - analysis.duration) / song_beat)));
        }
        let material = shelf.material(id, start, length + 0.05, clip.uses_parts())?;
        if clip.uses_parts() && material.parts.is_none() {
            return Err(ScoreError::Song(format!("clip {i}: separate parts are not available")));
        }
        let loudness = material.parts.as_ref().map(|p| p.loudness(0, p.len()));
        if let Some(loudness) = loudness {
            for part in &clip.parts {
                let at = *part as usize - Knob::Drums as usize;
                if loudness[at] < -45.0 {
                    notes.push((clip.at, format!("bar {}: \"{}\" has almost no {} here", bar(clip.at), clip.song, format!("{part:?}").to_lowercase())));
                }
            }
        }
        heard.push((clip.at, clip.end(), i, loudness.unwrap_or([0.0; PARTS]), loudness.is_some()));
        let matched = if analysis.loudness_db < 0.0 { (LEVEL - analysis.loudness_db).clamp(-9.0, 9.0) } else { 0.0 };
        let gain = 10f64.powf((matched + clip.gain.clamp(-40.0, 12.0)) / 20.0) as f32;
        let audio = cut(clip, &material, rate, beat, song_beat, sample_rate);
        lay(&mut out, clip, audio, gain, beat, sr);
    }
    // Voci e bassi che si pestano i piedi: le due cose che rovinano un mix.
    for (n, a) in heard.iter().enumerate() {
        for b in &heard[n + 1..] {
            let (from, to) = (a.0.max(b.0), a.1.min(b.1));
            if to - from < 2.0 {
                continue;
            }
            let (x, y) = (&score.clips[a.2], &score.clips[b.2]);
            let middle = (from + to) / 2.0;
            let sounds = |c: &Clip, h: &([f64; PARTS], bool), knob: Knob| {
                let levels = c.levels(middle - c.at);
                let at = knob as usize - Knob::Drums as usize;
                let shelf = if knob == Knob::Bass { levels.get(Knob::Low) > -10.0 && levels.get(Knob::Filter) < 0.35 } else { true };
                levels.get(knob) > 0.4 && levels.get(Knob::Volume) > 0.4 && shelf && (!h.1 || h.0[at] > -38.0)
            };
            let (hx, hy) = ((a.3, a.4), (b.3, b.4));
            let known = a.4 && b.4;
            if sounds(x, &hx, Knob::Bass) && sounds(y, &hy, Knob::Bass) {
                notes.push((from, format!("bars {}-{}: two basses together, \"{}\" and \"{}\"", bar(from), bar(to - 0.01), x.song, y.song)));
            }
            if x.song != y.song && known && sounds(x, &hx, Knob::Voice) && sounds(y, &hy, Knob::Voice) {
                notes.push((from, format!("bars {}-{}: two voices together, \"{}\" and \"{}\"", bar(from), bar(to - 0.01), x.song, y.song)));
            }
            if let (Some(p), Some(q)) = (analyses.get(score.songs[&x.song].as_str()), analyses.get(score.songs[&y.song].as_str()))
                && x.song != y.song
                && p.key_confidence > 0.3
                && q.key_confidence > 0.3
                && camelot_distance(p, q) > 2
                && [Knob::Other, Knob::Voice, Knob::Bass].iter().any(|k| sounds(x, &hx, *k))
                && [Knob::Other, Knob::Voice, Knob::Bass].iter().any(|k| sounds(y, &hy, *k))
            {
                notes.push((from, format!("bars {}-{}: keys may clash, \"{}\" {} and \"{}\" {}", bar(from), bar(to - 0.01), x.song, p.key_name(), y.song, q.key_name())));
            }
        }
    }
    let peak = master(&mut out, score, beat, sample_rate);
    // I vuoti che nessuno ha scritto.
    let step = (4.0 * beat * sr) as usize;
    let whole = (score.beats() / 4.0) as usize;
    for b in 0..whole {
        let part = &out[(b * step).min(total)..((b + 1) * step).min(total)];
        let power = part.iter().step_by(8).flatten().map(|v| f64::from(*v).powi(2)).sum::<f64>() / (part.len() / 4).max(1) as f64;
        if power < 1e-6 {
            notes.push((b as f64 * 4.0, format!("bar {}: silence", b + 1)));
        }
    }
    notes.sort_by(|a, b| a.0.total_cmp(&b.0));
    notes.dedup_by(|a, b| a.1 == b.1);
    notes.truncate(40);
    // Via il silenzio in fondo.
    let written = (score.seconds() * sr) as usize;
    let last = out.iter().rposition(|f| f[0].abs().max(f[1].abs()) > 1e-4).map_or(written, |i| i + 1);
    out.truncate(last.max(written).min(total));
    shelf.progress(1.0);
    let seconds = (out.len() as f64 / sr * 10.0).round() / 10.0;
    Ok((out, Report { seconds, peak_db: (20.0 * f64::from(peak).max(1e-6).log10() * 10.0).round() / 10.0, notes: notes.into_iter().map(|n| n.1).collect() }))
}

/// Il pezzo com'è nel remix: ripetuto, con le parti ai loro volumi, portato a tempo e con le mosse.
fn cut(clip: &Clip, material: &Material, rate: f64, beat: f64, song_beat: f64, sample_rate: u32) -> Vec<Frame> {
    let sr = f64::from(sample_rate);
    let wanted = (clip.beats * beat * sr).round() as usize;
    let source = (clip.beats * song_beat * sr).round() as usize;
    let round = if clip.repeat > 0.0 { ((clip.repeat * song_beat * sr).round() as usize).max(1) } else { usize::MAX };
    let split = material.parts.as_ref().filter(|_| clip.uses_parts());
    let mut levels = clip.levels(0.0).parts();
    let mut dry: Vec<Frame> = Vec::with_capacity(source + sample_rate as usize / 10);
    for i in 0..source + sample_rate as usize / 20 {
        if i % BLOCK == 0 {
            levels = clip.levels(i as f64 / sr / song_beat).parts();
        }
        let at = i % round;
        let read = |at: usize| match split {
            Some(parts) => parts.blend(at, &levels).unwrap_or_default(),
            None => material.mix.get(at).copied().unwrap_or_default(),
        };
        let mut f = read(at);
        // Ogni giro comincia sfumando da come continuerebbe quello prima.
        if i >= round && at < SEAM.min(round / 2) {
            let k = (at + 1) as f32 / SEAM as f32;
            let before = read(round + at);
            f = std::array::from_fn(|c| before[c] * (1.0 - k.min(1.0)) + f[c] * k.min(1.0));
        }
        dry.push(f);
    }
    let mut wet = vec![[0.0; 2]; wanted];
    if (rate - 1.0).abs() < 1e-4 {
        let n = wanted.min(dry.len());
        wet[..n].copy_from_slice(&dry[..n]);
    } else {
        Stretch::new(VecSource::new(dry), rate, sample_rate).read(&mut wet);
    }
    for t in &clip.moves {
        trick(&mut wet, t, beat, sr);
    }
    wet
}

fn trick(audio: &mut [Frame], t: &Trick, beat: f64, sr: f64) {
    let frames = |beats: f64| (beats * beat * sr).round() as usize;
    let from = frames(t.at).min(audio.len());
    let to = (from + frames(t.beats)).min(audio.len());
    let slice = frames(t.slice).max(32);
    let original = audio[from..to].to_vec();
    let n = original.len();
    let part = &mut audio[from..to];
    for (i, f) in part.iter_mut().enumerate() {
        *f = match t.kind {
            TrickKind::Roll => {
                let at = i % slice;
                let edge = if i < slice { 1.0 } else { (at.min(slice - at) as f32 / 96.0).min(1.0) };
                original[at.min(n - 1)].map(|v| v * edge)
            }
            TrickKind::Gate => {
                let (at, half) = (i % slice, slice / 2);
                let edge = if at < half { (at.min(half - at) as f32 / 64.0).min(1.0) } else { 0.0 };
                original[i].map(|v| v * edge)
            }
            TrickKind::Reverse => {
                let edge = (i.min(n - 1 - i) as f32 / 128.0).min(1.0);
                original[n - 1 - i].map(|v| v * edge)
            }
            TrickKind::Brake => {
                let k = i as f64 / n as f64;
                let at = i as f64 - k * i as f64 / 2.0;
                let (j, r) = (at as usize, at.fract() as f32);
                let next = original[(j + 1).min(n - 1)];
                let fade = ((1.0 - k) * 6.0).min(1.0) as f32;
                std::array::from_fn(|c| (original[j][c] * (1.0 - r) + next[c] * r) * fade)
            }
            TrickKind::Cut => [0.0; 2],
        };
    }
}

/// Mette il pezzo al suo posto, passando dal suo canale.
fn lay(out: &mut [Frame], clip: &Clip, mut audio: Vec<Frame>, gain: f32, beat: f64, sr: f64) {
    let n = audio.len();
    for (i, f) in audio.iter_mut().enumerate() {
        let edge = (i.min(n - 1 - i) as f32 / SEAM as f32).min(1.0);
        *f = f.map(|v| v * gain * edge);
    }
    let start = (clip.at * beat * sr).round() as usize;
    let mut channel = Channel::new(sr, beat);
    let mut at = 0;
    let mut block = [[0.0; 2]; BLOCK];
    while start + at < out.len() && (at < n || channel.ringing() > 0) {
        for (i, f) in block.iter_mut().enumerate() {
            *f = audio.get(at + i).copied().unwrap_or_default();
        }
        let mut levels = clip.levels(at.min(n) as f64 / sr / beat);
        if at >= n {
            // Finito il pezzo resta solo la sua eco.
            levels.set(Knob::Echo, 0.0);
        }
        channel.process(&mut block, &levels);
        for (to, f) in out[start + at..].iter_mut().zip(&block) {
            *to = [to[0] + f[0], to[1] + f[1]];
        }
        at += BLOCK;
    }
}

/// Le curve generali e il limitatore. Restituisce il picco di prima.
fn master(out: &mut [Frame], score: &Score, beat: f64, sample_rate: u32) -> f32 {
    let sr = f64::from(sample_rate);
    let mut channel = Channel::new(sr, beat);
    for (i, block) in out.chunks_mut(BLOCK).enumerate() {
        let mut levels = Levels::default();
        for (knob, line) in &score.master {
            if let Some(v) = along(line, (i * BLOCK) as f64 / sr / beat) {
                levels.set(*knob, v);
            }
        }
        channel.process(block, &levels);
    }
    let peak = out.iter().flatten().fold(0.0f32, |m, v| m.max(v.abs()));
    let mut limiter = Limiter::new(sample_rate);
    let (mut read, mut write) = (0, 0);
    while write < out.len() {
        while limiter.hungry() && read < out.len() {
            limiter.push(out[read], true);
            read += 1;
        }
        let Some(f) = limiter.pop() else { break };
        out[write] = f;
        write += 1;
    }
    peak
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const SR: u32 = 8000;

    /// Un brano finto: un colpo a ogni battito, il primo di ogni battuta più forte.
    struct Fake(f64, RefCell<Vec<bool>>);

    impl Shelf for Fake {
        fn analysis(&self, _: &str) -> Result<Arc<Analysis>, ScoreError> {
            Ok(Arc::new(Analysis { duration: 60.0, bpm: self.0, beat_confidence: 0.9, loudness_db: LEVEL, last_sound: 60.0, ..Default::default() }))
        }
        fn material(&self, _: &str, from: f64, length: f64, parts: bool) -> Result<Material, ScoreError> {
            self.1.borrow_mut().push(parts);
            let beat = 60.0 / self.0;
            let mix: Vec<Frame> = (0..(length * f64::from(SR)) as usize)
                .map(|i| {
                    let t = from + i as f64 / f64::from(SR) + 1e-9;
                    let k = (t / beat).floor();
                    let since = t - k * beat;
                    let loud = if k as i64 % 4 == 0 { 0.8 } else { 0.4 };
                    [(if since < 0.02 { loud * (since * 3000.0).sin() } else { 0.0 }) as f32; 2]
                })
                .collect();
            let quiet = || vec![[0.0f32; 2]; mix.len()];
            let parts = parts.then(|| Arc::new(Parts::new(&mix, [mix.clone(), quiet(), quiet()])));
            Ok(Material { mix, parts })
        }
        fn progress(&self, _: f64) -> bool {
            true
        }
    }

    fn score(bpm: f64, clips: Vec<Clip>) -> Score {
        Score { name: "prova".into(), bpm, songs: BTreeMap::from([("a".into(), "x".into())]), clips, ..Default::default() }
    }

    fn clip(at: f64, beats: f64) -> Clip {
        Clip { song: "a".into(), at, beats, ..Default::default() }
    }

    fn loud(out: &[Frame], from: f64, to: f64) -> f32 {
        let i = |t: f64| ((t * f64::from(SR)) as usize).min(out.len());
        out[i(from)..i(to)].iter().fold(0.0, |m, f| m.max(f[0].abs()))
    }

    #[test]
    fn beats_land_on_the_beats_of_the_remix() {
        // Un brano a 100 dentro a un remix a 110.
        let shelf = Fake(100.0, RefCell::default());
        let (out, report) = render(&score(110.0, vec![clip(0.0, 32.0)]), &shelf, SR).unwrap();
        let beat = 60.0 / 110.0;
        for k in 1..30 {
            let t = f64::from(k) * beat;
            assert!(loud(&out, t - 0.012, t + 0.035) > 0.2, "manca il colpo {k}");
            assert!(loud(&out, t + 0.12, t + beat - 0.06) < 0.1, "colpo fuori posto dopo {k}");
        }
        assert!((report.seconds - 32.0 * beat).abs() < 0.2, "{report:?}");
        assert!(!shelf.1.borrow()[0]);
    }

    #[test]
    fn repeats_cuts_and_parts() {
        let mut c = clip(0.0, 16.0);
        c.repeat = 1.0;
        c.moves = vec![Trick { kind: TrickKind::Cut, at: 8.0, beats: 2.0, slice: 0.25 }];
        c.parts = vec![Knob::Drums];
        let shelf = Fake(120.0, RefCell::default());
        let (out, _) = render(&score(120.0, vec![c.clone()]), &shelf, SR).unwrap();
        // Si ripete sempre il primo colpo, quello forte.
        assert!(loud(&out, 1.49, 1.55) > 0.5 && loud(&out, 4.01, 4.95) < 0.01);
        assert!(shelf.1.borrow()[0]);
        c.parts = vec![Knob::Voice];
        let (out, report) = render(&score(120.0, vec![c, clip(16.0, 4.0)]), &shelf, SR).unwrap();
        assert!(loud(&out, 0.0, 7.9) < 0.01);
        assert!(report.notes.iter().any(|n| n.contains("almost no voice")) && report.notes.iter().any(|n| n.contains("silence")), "{report:?}");
    }

    #[test]
    fn mistakes_are_explained() {
        let error = |s: Score| s.check().unwrap_err().to_string();
        assert!(error(score(20.0, vec![clip(0.0, 4.0)])).contains("bpm"));
        assert!(error(score(120.0, vec![Clip { song: "b".into(), ..clip(0.0, 4.0) }])).contains("\"b\" is not in songs"));
        assert!(error(score(120.0, vec![clip(0.0, 2000.0)])).contains("longer"));
        let mut c = clip(0.0, 4.0);
        c.lines = BTreeMap::from([(Knob::Volume, vec![[4.0, 1.0], [0.0, 0.0]])]);
        assert!(error(score(120.0, vec![c])).contains("beat order"));
        let late = render(&score(120.0, vec![Clip { from: 900.0, ..clip(0.0, 4.0) }]), &Fake(120.0, RefCell::default()), SR);
        assert!(late.unwrap_err().to_string().contains("after the end"));
    }

    #[test]
    fn two_basses_are_noticed_and_loud_sums_stay_under_the_ceiling() {
        let shelf = Fake(120.0, RefCell::default());
        let twice = vec![Clip { gain: 12.0, ..clip(0.0, 16.0) }, Clip { gain: 12.0, ..clip(0.0, 16.0) }];
        let (out, report) = render(&score(120.0, twice), &shelf, SR).unwrap();
        assert!(report.notes.iter().any(|n| n.contains("two basses")), "{report:?}");
        assert!(loud(&out, 0.0, 8.0) <= 0.9 && report.peak_db > 0.0);
    }
}
