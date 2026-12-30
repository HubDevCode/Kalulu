//! Il controllo di un passaggio: si suona in silenzio e si misura quello che un orecchio noterebbe.

use crate::analysis::{Analysis, camelot_distance};
use crate::mix::{Frame, automation};
use crate::parts::{Parts, VOICE};
use crate::plan::{Style, Transition};
use serde::Serialize;
use std::sync::Arc;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Review {
    /// Da 0 a 100: quanto il passaggio regge.
    pub score: u32,
    pub notes: Vec<String>,
    /// Quanto cala al massimo il volume rispetto a prima e dopo, in dB.
    pub dip_db: f64,
    /// Quanto salgono i bassi rispetto al più forte dei due brani, in dB.
    pub bass_db: f64,
}

/// `audio` è il passaggio suonato, con `before` secondi del primo brano e altrettanti del secondo attorno.
pub fn review(plan: &Transition, a: &Analysis, b: &Analysis, audio: &[Frame], rate: u32, before: f64, parts: Option<&[Arc<Parts>; 2]>) -> Review {
    let sr = f64::from(rate);
    let mut notes = Vec::new();
    let mut score = 100.0f64;
    let mut lose = |points: f64, note: String| {
        score -= points;
        notes.push(note);
    };
    let period = if plan.beat > 0.0 { plan.beat } else { 0.5 };
    // Volume e bassi, un battito alla volta. I bassi si ottengono con un filtro semplice, sotto ai 150 Hz.
    let k = 1.0 - (-2.0 * std::f64::consts::PI * 150.0 / sr).exp();
    let (mut low, mut lower) = (0.0f64, 0.0f64);
    let step = ((period * sr) as usize).max(1);
    let beats: Vec<(f64, f64)> = audio
        .chunks(step)
        .map(|c| {
            let (mut all, mut bass) = (0.0, 0.0);
            for f in c {
                let v = f64::from(f[0] + f[1]) / 2.0;
                low += k * (v - low);
                lower += k * (low - lower);
                all += v * v;
                bass += lower * lower;
            }
            let db = |v: f64| 10.0 * (v / c.len() as f64).max(1e-9).log10();
            (db(all), db(bass))
        })
        .collect();
    let lead = ((before / period) as usize).min(beats.len() / 3).max(1);
    let median = |v: &[(f64, f64)], which: fn(&(f64, f64)) -> f64| {
        let mut all: Vec<f64> = v.iter().map(which).collect();
        all.sort_by(f64::total_cmp);
        all.get(all.len() / 2).copied().unwrap_or(-90.0)
    };
    let (first, last) = (&beats[..lead], &beats[beats.len() - lead..]);
    let middle = &beats[lead..beats.len() - lead];
    let (level, bass) = (median(first, |b| b.0).min(median(last, |b| b.0)), median(first, |b| b.1).max(median(last, |b| b.1)));
    let mut dip = 0.0f64;
    for pair in middle.windows(4) {
        dip = dip.max(level - pair.iter().map(|b| b.0).fold(f64::MIN, f64::max));
    }
    let swell = middle.windows(4).map(|w| w.iter().map(|b| b.1).sum::<f64>() / 4.0 - bass).fold(0.0, f64::max);
    if dip > 9.0 && plan.style != Style::Drop {
        lose(((dip - 9.0) * 3.0).min(35.0), format!("the volume drops by {dip:.0} dB for a whole bar: overlap more or shorten the mix"));
    }
    if swell > 4.0 {
        lose(((swell - 3.0) * 5.0).min(30.0), format!("the basses add up (+{swell:.0} dB): swap the lows earlier"));
    }
    let together = !matches!(plan.style, Style::Drop) && plan.length > 6.0;
    let ratio = crate::plan::tempo_ratio(a, b);
    if a.beat_confidence < 0.25 || b.beat_confidence < 0.25 {
        lose(15.0, "the beat of one song is not clear: keep the mix short".into());
    } else if together && (ratio - plan.in_rate).abs() > 0.004 {
        lose(35.0, format!("the beats are not aligned ({:.0} and {:.0} bpm): use a drop or an echo out", a.bpm, b.bpm));
    } else if (plan.in_rate - 1.0).abs() > 0.08 {
        lose(8.0, format!("the second song is played {:+.0}% faster", (plan.in_rate - 1.0) * 100.0));
    }
    let distance = camelot_distance(a, b);
    if together && distance > 2 && a.key_confidence > 0.3 && b.key_confidence > 0.3 && !plan.clash {
        lose(12.0, format!("the keys clash ({} and {}): mix drums only, or keep it short", a.key_name(), b.key_name()));
    }
    if let Some(parts) = parts {
        // Quanto si sente cantare tutti e due, contando dove stanno le linee.
        let rows = 16;
        let both = (0..rows).filter(|i| {
            let t = (f64::from(*i) + 0.5) / f64::from(rows);
            let lanes = automation(plan, t);
            (0..2).all(|d| {
                let at = if d == 0 { t * plan.length } else { (t * plan.length - plan.in_delay).max(0.0) * plan.in_rate };
                let span = plan.length / f64::from(rows);
                let (from, to) = (((at - span / 2.0).max(0.0) * sr) as usize, ((at + span / 2.0) * sr) as usize);
                lanes[d].volume > 0.35 && lanes[d].voice > 0.35 && parts[d].loudness(from, to)[VOICE] > -34.0
            })
        });
        let both = both.count();
        if both >= 3 {
            lose((both as f64 * 3.0).min(25.0), format!("two voices together for {:.0} s: move the entry or mute one voice", plan.length * both as f64 / f64::from(rows)));
        }
    }
    Review { score: score.clamp(0.0, 100.0).round() as u32, notes, dip_db: (dip * 10.0).round() / 10.0, bass_db: (swell * 10.0).round() / 10.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Mode, Settings, plan};

    fn song(bpm: f64) -> Analysis {
        Analysis { duration: 200.0, bpm, beat_confidence: 0.9, loudness_db: -12.0, last_sound: 199.0, outro_start: 180.0, ..Default::default() }
    }

    #[test]
    fn a_hole_and_a_wrong_tempo_cost_points() {
        let settings = Settings { mode: Mode::Dj, ..Default::default() };
        let (a, b) = (song(120.0), song(122.0));
        let good = plan(Some(&a), Some(&b), &settings).unwrap();
        let rate = 8000u32;
        let audio = |hole: bool| -> Vec<Frame> {
            let n = ((good.length + 16.0) * f64::from(rate)) as usize;
            (0..n).map(|i| {
                let t = i as f64 / f64::from(rate);
                let quiet = hole && (12.0..16.0).contains(&t);
                [(t * 2000.0).sin() as f32 * if quiet { 0.001 } else { 0.3 }; 2]
            }).collect()
        };
        let fine = review(&good, &a, &b, &audio(false), rate, 8.0, None);
        assert!(fine.score >= 90, "{fine:?}");
        let hole = review(&good, &a, &b, &audio(true), rate, 8.0, None);
        assert!(hole.score < fine.score && hole.notes.iter().any(|n| n.contains("volume drops")), "{hole:?}");
        let loose = Transition { in_rate: 1.0, style: Style::Blend, length: 16.0, ..good };
        let off = review(&loose, &a, &song(137.0), &audio(false), rate, 8.0, None);
        assert!(off.notes.iter().any(|n| n.contains("not aligned")), "{off:?}");
    }
}
