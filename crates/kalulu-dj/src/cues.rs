//! La forma di un brano e i punti in cui un DJ lo lascerebbe o ci entrerebbe.
//!
//! Le regole sono quelle dei mix e dei mashup che funzionano: si cambia solo a inizio frase, il ritornello
//! del primo si è già sentito, i bassi non sono mai due, e il momento forte del secondo cade dove
//! l'orecchio se lo aspetta.

use crate::analysis::{Analysis, WAVE_RATE, camelot_distance};
use crate::plan::{Preset, Settings, Style, mixable, tempo_ratio};

/// Quanto è piena una parte del brano.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Senza cassa e bassi: intro, pause, salite.
    Empty,
    /// Una strofa.
    Body,
    /// Ritornello o drop.
    Peak,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Section {
    pub start: f64,
    pub end: f64,
    pub kind: Kind,
    /// Forza rispetto alle parti più forti, circa da 0 a 1.
    pub level: f64,
}

/// Divide il brano in parti di almeno quattro battute, dove cambiano bassi, medi e alti.
pub fn sections(a: &Analysis) -> Vec<Section> {
    const SPAN: usize = 4;
    if a.bpm <= 0.0 || a.beat_confidence < 0.25 || a.wave.is_empty() {
        return Vec::new();
    }
    let bar = 4.0 * a.beat_period();
    let mut first = a.beat_at(a.downbeat_phase);
    first += ((a.first_sound - first) / bar - 0.1).ceil().max(0.0) * bar;
    let count = ((a.last_sound - first) / bar) as usize;
    if count < 4 * SPAN {
        return Vec::new();
    }
    let at = |t: f64| ((t.max(0.0) * WAVE_RATE as f64) as usize).min(a.wave.len());
    let mut bars: Vec<[f64; 3]> = (0..count)
        .map(|k| {
            let from = first + k as f64 * bar;
            let part = &a.wave[at(from)..at(from + bar)];
            std::array::from_fn(|c| (part.iter().map(|w| (f64::from(w[c]) / 255.0).powi(2)).sum::<f64>() / part.len().max(1) as f64).sqrt())
        })
        .collect();
    for c in 0..3 {
        let mut sorted: Vec<f64> = bars.iter().map(|b| b[c]).collect();
        sorted.sort_by(f64::total_cmp);
        let top = sorted[count * 9 / 10].max(1e-6);
        bars.iter_mut().for_each(|b| b[c] = (b[c] / top).min(1.2));
    }
    let mean = |from: usize, to: usize| -> [f64; 3] {
        std::array::from_fn(|c| bars[from..to].iter().map(|b| b[c]).sum::<f64>() / (to - from).max(1) as f64)
    };
    // Quanto cambia il suono a ogni battuta, tra le quattro prima e le quattro dopo.
    let change = |k: usize| {
        let (x, y) = (mean(k - SPAN, k), mean(k, (k + SPAN).min(count)));
        (0..3).map(|c| (x[c] - y[c]).powi(2)).sum::<f64>().sqrt()
    };
    let changes: Vec<f64> = (0..count).map(|k| if k < SPAN || k + SPAN > count { 0.0 } else { change(k) }).collect();
    // Le frasi durano quattro, otto o sedici battute: quasi tutti i cambi cadono sulla stessa delle quattro.
    let phase = (0..SPAN)
        .max_by(|x, y| {
            let sum = |p: &usize| changes.iter().skip(*p).step_by(SPAN).map(|v| v * v).sum::<f64>();
            sum(x).total_cmp(&sum(y))
        })
        .unwrap_or(0);
    let weight = |k: usize| changes[k] * if k % SPAN == phase { 1.3 } else { 1.0 };
    let mut order: Vec<usize> = (SPAN..count).filter(|&k| weight(k) > 0.24).collect();
    order.sort_by(|x, y| weight(*y).total_cmp(&weight(*x)));
    let mut cuts = vec![0, count];
    for k in order {
        if cuts.iter().all(|c| c.abs_diff(k) >= SPAN) {
            cuts.push(k);
        }
    }
    cuts.sort_unstable();
    cuts.windows(2)
        .map(|w| {
            let [low, mid, high] = mean(w[0], w[1]);
            let level = 0.5 * low + 0.3 * mid + 0.2 * high;
            let kind = if low < 0.45 { Kind::Empty } else if level > 0.8 && low > 0.75 { Kind::Peak } else { Kind::Body };
            Section { start: first + w[0] as f64 * bar, end: first + w[1] as f64 * bar, kind, level }
        })
        .collect()
}

/// Quanto due brani stanno bene uno dopo l'altro, da 0 a 1: tempo, tonalità e carica.
pub fn affinity(a: &Analysis, b: &Analysis, s: &Settings) -> f64 {
    if a.bpm <= 0.0 || b.bpm <= 0.0 {
        return 0.0;
    }
    let off = (tempo_ratio(a, b) - 1.0).abs();
    let tempo = if mixable(a, b, s) { 1.0 - 0.4 * off / s.max_tempo_change.max(0.01) } else { (0.35 - off).max(0.0) };
    0.45 * tempo + 0.35 * harmony(a, b) + 0.2 * (1.0 - (a.mean_energy - b.mean_energy).abs() * 2.5).max(0.0)
}

fn harmony(a: &Analysis, b: &Analysis) -> f64 {
    [1.0, 0.9, 0.5, 0.25].get(camelot_distance(a, b) as usize).copied().unwrap_or(0.1)
}

/// Un modo di passare dal primo al secondo brano, col suo voto.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cue {
    pub style: Style,
    /// Dove comincia nel primo e da dove parte il secondo.
    pub start: f64,
    pub entry: f64,
    /// Battiti del primo brano.
    pub beats: u32,
    pub score: f64,
}

/// Il primo momento forte di un brano che arriva dopo una parte più vuota, con quanto è netto lo stacco.
fn hits(b: &Analysis, parts: &[Section]) -> Vec<(f64, f64)> {
    let limit = (b.duration * 0.5).min(100.0);
    let mut found: Vec<(f64, f64)> = parts
        .windows(2)
        .filter(|w| w[1].kind == Kind::Peak && w[0].kind != Kind::Peak && w[1].start <= limit)
        .map(|w| (w[1].start, (w[1].level - w[0].level).clamp(0.0, 1.0)))
        .collect();
    for &d in b.drops.iter().filter(|&&d| d <= limit) {
        if found.iter().all(|f| (f.0 - d).abs() > 4.0) {
            found.push((d, 0.7));
        }
    }
    found.sort_by(|x, y| x.0.total_cmp(&y.0));
    found
}

/// Il voto più basso accettato: dal vivo si osa di più.
fn bar_to_pass(s: &Settings) -> f64 {
    if s.preset == Preset::Club { 0.62 } else { 0.76 }
}

/// Il passaggio migliore a brano non finito, se ce n'è uno che vale davvero la pena.
pub fn middle(a: &Analysis, b: &Analysis, s: &Settings) -> Option<Cue> {
    let (parts, other) = (sections(a), sections(b));
    if parts.len() < 2 || other.is_empty() {
        return None;
    }
    let bar = 4.0 * a.beat_period();
    let ratio = tempo_ratio(a, b);
    let together = s.beat_match && mixable(a, b, s);
    let distance = if s.harmonic { camelot_distance(a, b) } else { 1 };
    let harmony = if s.harmonic { harmony(a, b) } else { 0.8 };
    let tempo = if together { 1.0 - (ratio - 1.0).abs() / s.max_tempo_change.max(0.01) } else { 0.0 };
    let hits = hits(b, &other);
    let end = if a.last_sound > 0.0 { a.last_sound } else { a.duration };
    // Il brano si deve riconoscere e godere: almeno un minuto, e una buona parte.
    let club = s.preset == Preset::Club;
    let (least, share) = if club { (45.0, 0.25) } else { (70.0, 0.42) };
    let from = (s.entered.max(a.first_sound) + least).max(s.entered + (end - s.entered) * share);
    let mut best: Option<Cue> = None;
    let mut offer = |style: Style, start: f64, entry: f64, bars: f64, score: f64| {
        let length = bars * bar;
        if start < s.after || start < from - length || entry < -0.05 || start + length > end - 4.0 {
            return;
        }
        // Si preferisce lasciarlo tra metà e tre quarti, e non buttare troppo dell'altro.
        let left = (start + length - s.entered) / (end - s.entered).max(1.0);
        let timing = 0.12 * (1.0 - ((left - 0.68).abs() / 0.35).min(1.0));
        let skipped = 0.004 * (entry - 35.0).max(0.0);
        let score = score + timing - skipped;
        if s.technique.is_none_or(|t| t == style) && best.is_none_or(|b| score > b.score) {
            best = Some(Cue { style, start, entry: entry.max(0.0), beats: (bars * 4.0) as u32, score });
        }
    };
    for w in parts.windows(2) {
        let (before, after, at) = (w[0], w[1], w[1].start);
        let long = |section: Section| (section.end - section.start) / bar;
        let rises = after.kind == Kind::Peak && before.kind != Kind::Peak;
        let falls = before.kind == Kind::Peak && after.kind != Kind::Peak;
        if at < from {
            continue;
        }
        if together {
            if rises && distance <= 2 {
                // Il primo sale verso il suo drop e al suo posto arriva quello del secondo.
                for &(hit, sharp) in &hits {
                    for bars in [16.0, 8.0, 4.0] {
                        if bars <= long(before) + 0.5 {
                            let score = 0.42 + 0.2 * harmony + 0.12 * tempo + 0.14 * sharp.min(0.6) / 0.6;
                            offer(Style::Swap, at - bars * bar, hit - bars * bar * ratio, bars, score - if bars < 8.0 { 0.05 } else { 0.0 });
                        }
                    }
                }
            }
            if s.parts && s.voice && distance <= 1 && after.kind != Kind::Empty && long(after) >= 8.0 {
                // La voce del primo sulla base del secondo, nel suo momento pieno.
                let bars = if long(after) >= 16.0 && s.mix_length >= 24.0 { 16.0 } else { 8.0 };
                for &(hit, _) in hits.iter().take(2) {
                    let bonus = if after.kind == Kind::Peak { 0.06 } else { 0.0 };
                    offer(Style::Mashup, at, hit - bars * bar * ratio / 4.0, bars, 0.44 + 0.2 * harmony + 0.14 * tempo + bonus);
                }
            }
            if falls {
                // Finito il ritornello il primo si svuota: il secondo cresce lì sotto e arriva al suo momento.
                for bars in [16.0, 8.0] {
                    if bars <= long(after) + 0.5 && bars * bar <= s.mix_length * 1.3 {
                        for &(hit, _) in hits.iter().take(2) {
                            offer(Style::Blend, at, hit - bars * bar * ratio, bars, 0.42 + 0.18 * harmony + 0.12 * tempo);
                        }
                    }
                }
            }
        } else if a.beat_confidence >= 0.25 && b.beat_confidence >= 0.25 {
            // Tempi diversi: niente ritmi sovrapposti, si stacca dove il primo sarebbe esploso o ha appena finito.
            for &(_, sharp) in hits.iter().take(1) {
                let score = 0.48 + 0.1 * harmony + 0.1 * sharp + if rises { 0.08 } else { 0.0 };
                if rises || falls {
                    offer(Style::Drop, at - bar, 0.0, 3.0, score);
                }
            }
        }
    }
    best.filter(|c| c.score >= bar_to_pass(s))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::plan::{Mode, plan};

    /// Un brano finto: ogni parte ha quante battute dura e quanto sono forti bassi, medi e alti.
    pub(crate) fn song(bpm: f64, key: usize, shape: &[(usize, [u8; 3])]) -> Analysis {
        let bar = 240.0 / bpm;
        let mut wave = Vec::new();
        let mut t = 0.0;
        for (bars, level) in shape {
            t += *bars as f64 * bar;
            wave.resize((t * WAVE_RATE as f64).round() as usize, *level);
        }
        Analysis {
            duration: t, bpm, beat_confidence: 0.9, first_beat: 0.0, key, key_confidence: 0.8, loudness_db: -10.0,
            last_sound: t, outro_start: t, energy: vec![0.8; t as usize], mean_energy: 0.8, wave, ..Default::default()
        }
    }

    const QUIET: [u8; 3] = [20, 120, 90];
    const VERSE: [u8; 3] = [150, 140, 100];
    const LOUD: [u8; 3] = [240, 220, 200];

    fn dance(bpm: f64, key: usize) -> Analysis {
        song(bpm, key, &[(8, QUIET), (16, VERSE), (8, QUIET), (16, LOUD), (16, VERSE), (8, QUIET), (16, LOUD), (8, QUIET)])
    }

    fn settings() -> Settings {
        Settings { mode: Mode::Dj, ..Default::default() }
    }

    #[test]
    fn trova_le_parti_e_i_loro_confini() {
        let parts = sections(&dance(120.0, 0));
        let kinds: Vec<Kind> = parts.iter().map(|p| p.kind).collect();
        use Kind::*;
        assert_eq!(kinds, [Empty, Body, Empty, Peak, Body, Empty, Peak, Empty]);
        assert!((parts[3].start - 64.0).abs() < 1e-6 && (parts[3].end - 96.0).abs() < 1e-6);
    }

    #[test]
    fn scambia_i_drop_se_i_brani_sono_affini() {
        let (a, b) = (dance(120.0, 0), dance(124.0, 7));
        let t = plan(Some(&a), Some(&b), &settings()).unwrap();
        assert_eq!(t.style, Style::Swap);
        // La fine del passaggio cade sul secondo drop del primo e sul primo drop del secondo.
        assert!((t.out_start.unwrap() + t.length - 144.0).abs() < 1e-6, "{t:?}");
        assert!((t.in_end() - 32.0 * 240.0 / 124.0).abs() < 1e-6, "{t:?}");
        // Senza il permesso si aspetta la fine.
        let late = plan(Some(&a), Some(&b), &Settings { mid: false, ..settings() }).unwrap();
        assert!(late.out_start.unwrap() > 144.0);
    }

    #[test]
    fn non_forza_chi_non_va_d_accordo() {
        // Tonalità lontane e tempi al limite: il brano si ascolta tutto.
        let (a, b) = (dance(120.0, 0), dance(131.0, 6));
        assert!(middle(&a, &b, &settings()).is_none());
        assert!(affinity(&a, &dance(121.0, 0), &settings()) > affinity(&a, &b, &settings()) + 0.2);
    }

    #[test]
    fn non_torna_indietro_e_non_lascia_subito_chi_e_appena_entrato() {
        let (a, b) = (dance(120.0, 0), dance(122.0, 0));
        assert!(middle(&a, &b, &Settings { after: 150.0, ..settings() }).is_none_or(|c| c.start >= 150.0));
        // Entrato sul drop a 64 s: a 96 è troppo presto.
        let cue = middle(&a, &b, &Settings { entered: 64.0, ..settings() });
        assert!(cue.is_none_or(|c| c.start + f64::from(c.beats) * a.beat_period() >= 134.0), "{cue:?}");
    }

    #[test]
    fn con_la_voce_separata_puo_fare_un_mashup_a_meta() {
        let (a, b) = (dance(120.0, 0), dance(121.0, 0));
        let s = Settings { parts: true, technique: Some(Style::Mashup), effects: false, ..settings() };
        let t = plan(Some(&a), Some(&b), &s).unwrap();
        assert!(t.style == Style::Mashup && t.parts && t.out_start.unwrap() < 150.0, "{t:?}");
    }

    /// `ANALISI=~/.cache/kalulu/audio cargo test -p kalulu-dj sui_brani_veri -- --ignored --nocapture`
    #[test]
    #[ignore = "vuole delle analisi vere"]
    fn sui_brani_veri() {
        let dir = std::env::var("ANALISI").unwrap();
        let songs: Vec<(String, Analysis)> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter(|f| f.path().extension().is_some_and(|e| e == "analisi"))
            .filter_map(|f| {
                let (_, a): (u32, Analysis) = serde_json::from_slice(&std::fs::read(f.path()).ok()?).ok()?;
                (a.duration < 600.0 && a.bpm > 0.0 && !a.wave.is_empty()).then(|| (f.file_name().to_string_lossy().into_owned(), a))
            })
            .collect();
        for (_, a) in songs.iter().take(14) {
            let line = sections(a).iter().map(|p| format!("{:.0}{}", p.start, ["_", "·", "█"][p.kind as usize])).collect::<Vec<_>>().join(" ");
            println!("{:.0} BPM {:?} {:.0}s: {line} | drop {:?}", a.bpm, a.camelot(), a.duration, a.drops.iter().map(|d| d.round()).collect::<Vec<_>>());
        }
        for (name, s) in [
            ("normale", settings()),
            ("con le parti", Settings { parts: true, ..settings() }),
            ("dal vivo", { let mut s = Settings { parts: true, ..settings() }; s.apply_preset(Preset::Club); s }),
        ] {
            let (mut all, mut mid, mut near, mut near_mid) = (0, 0, 0, 0);
            let mut styles = std::collections::BTreeMap::new();
            let mut left = Vec::new();
            for (i, (_, a)) in songs.iter().enumerate() {
                for (_, b) in songs.iter().enumerate().filter(|(j, _)| *j != i).map(|x| x.1) {
                    let t = plan(Some(a), Some(b), &s).unwrap();
                    let cue = middle(a, b, &s);
                    *styles.entry(format!("{:?}{}", t.style, if cue.is_some() { " a metà" } else { "" })).or_insert(0) += 1;
                    all += 1;
                    mid += usize::from(cue.is_some());
                    if affinity(a, b, &s) > 0.8 {
                        near += 1;
                        near_mid += usize::from(cue.is_some());
                    }
                    left.extend(cue.map(|c| (c.start + f64::from(c.beats) * a.beat_period()) / a.duration));
                }
            }
            left.sort_by(f64::total_cmp);
            println!("{name}: {all} coppie, a metà {mid}; affini {near}, a metà {near_mid}; esce al {:.0}% (mediana) {styles:?}", left.get(left.len() / 2).unwrap_or(&0.0) * 100.0);
        }
    }
}
