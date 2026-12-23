use crate::edit::{Curves, Edit, Effect};
use crate::analysis::{Analysis, camelot_distance};
use serde::{Deserialize, Serialize};

/// Come un brano passa al successivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Mode {
    /// Nessuna transizione: i brani si susseguono senza pause.
    #[default]
    Off,
    /// Dissolvenza di durata fissa.
    Crossfade,
    /// Mix da DJ, deciso dall'analisi dei due brani.
    Dj,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Preset {
    Smooth,
    BeatMatch,
    LongMix,
    QuickMix,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: Mode,
    pub preset: Preset,
    /// Durata della dissolvenza, in secondi.
    pub crossfade: f64,
    /// Tecnica scelta a mano; `None` la decide il DJ. Se i brani non la reggono decide lui lo stesso.
    pub technique: Option<Style>,
    /// Durata voluta del mix da DJ, arrotondata poi a battute intere.
    pub mix_length: f64,
    pub beat_match: bool,
    /// Massima variazione di tempo, per esempio 0.08 per ±8 %.
    pub max_tempo_change: f64,
    pub harmonic: bool,
    /// Permette filtri ed eco.
    pub effects: bool,
    pub skip_silence: bool,
    pub mix_outros: bool,
    pub loudness_match: bool,
    /// Forza di bassi, filtri ed eco, 0..1.
    pub intensity: f64,
}

impl Default for Settings {
    fn default() -> Self {
        let mut s = Settings {
            mode: Mode::Off,
            preset: Preset::LongMix,
            crossfade: 8.0,
            technique: None,
            mix_length: 34.0,
            beat_match: true,
            max_tempo_change: 0.10,
            harmonic: true,
            effects: true,
            skip_silence: true,
            mix_outros: true,
            loudness_match: true,
            intensity: 0.9,
        };
        s.apply_preset(Preset::LongMix);
        s
    }
}

impl Settings {
    /// Imposta i valori di uno stile pronto; `Manual` tiene quelli attuali.
    pub fn apply_preset(&mut self, preset: Preset) {
        self.preset = preset;
        let (length, tempo, effects, harmonic, intensity) = match preset {
            Preset::Smooth => (16.0, 0.06, false, true, 0.55),
            Preset::BeatMatch => (22.0, 0.08, true, true, 0.85),
            Preset::LongMix => (34.0, 0.10, true, true, 0.9),
            Preset::QuickMix => (6.0, 0.08, true, false, 1.0),
            Preset::Manual => return,
        };
        self.technique = None;
        self.mix_length = length;
        self.max_tempo_change = tempo;
        self.effects = effects;
        self.harmonic = harmonic;
        self.intensity = intensity;
        self.beat_match = true;
    }

    fn normalized(&self) -> Settings {
        Settings {
            crossfade: self.crossfade.clamp(1.0, 20.0),
            mix_length: self.mix_length.clamp(3.0, 64.0),
            max_tempo_change: self.max_tempo_change.clamp(0.0, 0.16),
            intensity: self.intensity.clamp(0.0, 1.0),
            ..self.clone()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    /// Dissolvenza a potenza costante.
    Fade,
    /// Mix a tempo con scambio dei bassi.
    Blend,
    /// Il brano che esce si assottiglia, quello che entra si apre.
    Filter,
    /// Il brano che esce si spegne in un'eco a tempo.
    Echo,
}

/// Una transizione pronta da eseguire. I tempi sono in secondi.
#[derive(Debug, Clone, PartialEq)]
pub struct Transition {
    pub style: Style,
    /// Punto del brano che esce in cui comincia il mix; `None` = `length` prima della fine.
    pub out_start: Option<f64>,
    pub length: f64,
    /// Parte iniziale saltata del brano che entra.
    pub in_offset: f64,
    /// Velocità del brano che entra durante il mix (1 = normale).
    pub in_rate: f64,
    /// Tempo per tornare a velocità e volume normali dopo il mix.
    pub ramp: f64,
    /// Battito del brano che esce, 0 se non è chiaro.
    pub beat: f64,
    pub beats: u32,
    pub in_gain_db: f64,
    pub intensity: f64,
    /// Linee scelte a mano; `None` segue `style`.
    pub curves: Option<Curves>,
}

/// Secondi arrotondati a gruppi di 8 battiti.
fn beats_for(seconds: f64, bpm: f64) -> u32 {
    ((seconds * bpm / 60.0 / 8.0).round() as u32 * 8).clamp(8, 128)
}

/// Prepara il passaggio da `a` a `b`. `None` vuol dire attacco diretto senza pause.
/// Se manca l'analisi di uno dei due, il mix da DJ diventa una dissolvenza.
pub fn plan(a: Option<&Analysis>, b: Option<&Analysis>, settings: &Settings) -> Option<Transition> {
    let s = settings.normalized();
    match (s.mode, a, b) {
        (Mode::Off, ..) => None,
        (Mode::Dj, Some(a), Some(b)) if a.bpm > 0.0 && b.bpm > 0.0 => Some(dj(a, b, &s)),
        _ => Some(crossfade(a, b, &s)),
    }
}

/// Come [`plan`], ma con la transizione voluta da chi ascolta. Senza analisi decide il DJ.
pub fn plan_edited(a: Option<&Analysis>, b: Option<&Analysis>, settings: &Settings, edit: &Edit) -> Option<Transition> {
    let s = settings.normalized();
    let (Mode::Dj, Some(a), Some(b)) = (s.mode, a, b) else { return plan(a, b, settings) };
    if a.bpm <= 0.0 || b.bpm <= 0.0 {
        return plan(Some(a), Some(b), settings);
    }
    let beat = a.beat_period();
    let ratio = tempo_ratio(a, b);
    let clear = a.beat_confidence >= 0.25 && b.beat_confidence >= 0.25;
    let beats = edit.bars.clamp(1, 32) * 4;
    let length = (f64::from(beats) * beat).min(a.duration / 2.0).min(b.duration / 2.0);
    let in_rate = if clear && (ratio - 1.0).abs() <= s.max_tempo_change + 1e-9 { ratio } else { 1.0 };
    let start = edit.start.unwrap_or_else(|| exit(a, length, true, &s));
    let entry = edit.entry.unwrap_or_else(|| first_downbeat(b, if s.skip_silence { b.first_sound } else { 0.0 }));
    Some(Transition {
        style: if edit.curves.effect == Effect::Echo { Style::Echo } else { Style::Blend },
        out_start: Some(start.clamp(0.0, (a.duration - length).max(0.0))),
        length,
        in_offset: entry.clamp(0.0, (b.duration - length * in_rate).max(0.0)),
        in_rate,
        ramp: (16.0 * b.beat_period()).max(6.0),
        beat,
        beats,
        in_gain_db: if s.loudness_match { loudness_gain(a, b) } else { 0.0 },
        intensity: s.intensity,
        curves: Some(edit.curves),
    })
}

fn crossfade(a: Option<&Analysis>, b: Option<&Analysis>, s: &Settings) -> Transition {
    let mut t = Transition {
        style: Style::Fade,
        out_start: None,
        length: s.crossfade,
        in_offset: 0.0,
        in_rate: 1.0,
        ramp: 4.0,
        beat: 0.0,
        beats: 0,
        in_gain_db: 0.0,
        intensity: 1.0,
        curves: None,
    };
    if s.skip_silence {
        t.out_start = a.map(|a| a.last_sound - s.crossfade).filter(|&start| start > 1.0);
        t.in_offset =
            b.map(|b| b.first_sound).filter(|f| (0.05..20.0).contains(f)).unwrap_or(0.0);
    }
    if let (true, Some(a), Some(b)) = (s.loudness_match, a, b) {
        t.in_gain_db = loudness_gain(a, b);
    }
    t
}

fn loudness_gain(a: &Analysis, b: &Analysis) -> f64 {
    if a.loudness_db == 0.0 || b.loudness_db == 0.0 {
        return 0.0;
    }
    (a.loudness_db - b.loudness_db).clamp(-6.0, 6.0)
}

/// Velocità che porta `b` al tempo di `a`, provando anche il doppio e la metà.
fn tempo_ratio(a: &Analysis, b: &Analysis) -> f64 {
    [1.0, 2.0, 0.5]
        .map(|f| a.bpm / (b.bpm * f))
        .into_iter()
        .min_by(|x, y| (x - 1.0).abs().total_cmp(&(y - 1.0).abs()))
        .unwrap_or(1.0)
}

fn energy_at(a: &Analysis, from: f64, to: f64) -> f64 {
    let hi = (to.max(0.0) as usize).min(a.energy.len());
    let lo = from.max(0.0) as usize;
    if hi <= lo {
        return a.mean_energy;
    }
    a.energy[lo..hi].iter().map(|&e| f64::from(e)).sum::<f64>() / (hi - lo) as f64
}

/// Ultimo inizio di frase (16 battiti) prima di `t`, o almeno l'ultimo battito forte.
fn phrase_before(a: &Analysis, t: f64) -> f64 {
    let k = ((t - a.first_beat) / a.beat_period()).floor() as i64;
    (0.max(k - 32)..=k)
        .rev()
        .find(|&i| (i - a.downbeat_phase).rem_euclid(16) == 0)
        .or_else(|| (0.max(k - 8)..=k).rev().find(|&i| a.is_downbeat(i)))
        .map_or_else(|| a.beat_at(k.max(0)), |i| a.beat_at(i))
}

fn first_downbeat(b: &Analysis, t: f64) -> f64 {
    let k = (((t - b.first_beat) / b.beat_period() - 0.05).ceil() as i64).max(0);
    b.beat_at((k..k + 4).find(|&i| b.is_downbeat(i)).unwrap_or(k))
}

/// Dove comincia il mix: dall'outro, se c'è, altrimenti in modo da finire con l'audio. A inizio frase se `aligned`.
fn exit(a: &Analysis, length: f64, aligned: bool, s: &Settings) -> f64 {
    let beat = a.beat_period();
    let end = if a.last_sound > 0.0 { a.last_sound } else { a.duration };
    let mut start = end - length;
    if s.mix_outros && a.outro_start < end - 6.0 && a.outro_start + length <= end + beat {
        start = a.outro_start;
    }
    if aligned {
        let phrase = phrase_before(a, start);
        if start - phrase <= 16.0 * beat {
            start = phrase;
        }
    }
    if start < a.first_sound + 20.0 {
        start = (end - length).max(a.first_sound);
    }
    start
}

fn dj(a: &Analysis, b: &Analysis, s: &Settings) -> Transition {
    let beat = a.beat_period();
    let ratio = tempo_ratio(a, b);
    let reachable = (ratio - 1.0).abs() <= s.max_tempo_change + 1e-9;
    let clear = a.beat_confidence >= 0.25 && b.beat_confidence >= 0.25;
    let key_distance = camelot_distance(a, b);
    let end = if a.last_sound > 0.0 { a.last_sound } else { a.duration };
    let out_energy = energy_at(a, end - 30.0, end);

    // La tecnica voluta, se questi due brani la reggono.
    let wanted = s.technique.filter(|t| match t {
        Style::Blend => reachable && clear,
        Style::Filter => clear,
        Style::Echo => a.beat_confidence >= 0.25,
        Style::Fade => true,
    });
    let use_it = |style, otherwise| wanted.map_or(otherwise, |w| w == style);

    let mut in_rate = 1.0;
    let (style, beats) = if use_it(Style::Blend, s.beat_match && reachable && clear) {
        in_rate = ratio;
        let mut beats = beats_for(s.mix_length, a.bpm);
        if s.harmonic && key_distance > 1 {
            // Tonalità che stonano: metà sovrapposizione, il resto lo fa lo scambio dei bassi.
            beats = (beats / 16 * 8).max(8);
        }
        // Un'intro lunga e tranquilla regge un mix fino a una volta e mezza.
        let intro = (b.intro_end - b.first_sound) / b.beat_period();
        if intro >= f64::from(beats) * 1.5 && key_distance <= 1 {
            beats = (beats * 3 / 2).min(intro as u32 / 8 * 8);
        }
        (Style::Blend, beats)
    } else if use_it(Style::Filter, s.effects && clear && out_energy > 0.5 && (ratio - 1.0).abs() <= 0.2) {
        (Style::Filter, beats_for(s.mix_length * 0.6, a.bpm))
    } else if use_it(Style::Echo, s.effects && a.beat_confidence >= 0.25 && out_energy > 0.45) {
        (Style::Echo, 8)
    } else if a.beat_confidence >= 0.2 {
        (Style::Fade, beats_for(s.mix_length * 0.6, a.bpm))
    } else {
        // Senza un ritmo chiaro la durata è in secondi, non in battute.
        (Style::Fade, 0)
    };
    let wanted = if beats > 0 { f64::from(beats) * beat } else { s.mix_length * 0.6 };
    let length = wanted.min((end - a.first_sound) / 3.0);

    let start = exit(a, length, style != Style::Fade || a.beat_confidence >= 0.2, s);

    // Il brano nuovo entra sul suo primo battito forte dopo il silenzio.
    let mut entry = if s.skip_silence { b.first_sound } else { 0.0 };
    if clear {
        entry = first_downbeat(b, (entry - 0.02).max(0.0));
    }
    if style == Style::Echo {
        // Il battito forte cade a metà dell'eco.
        entry -= length / 2.0;
    }

    Transition {
        style,
        out_start: Some(start),
        length,
        in_offset: entry.max(0.0),
        in_rate,
        ramp: (16.0 * b.beat_period()).max(6.0),
        beat,
        beats,
        in_gain_db: if s.loudness_match { loudness_gain(a, b) } else { 0.0 },
        intensity: s.intensity,
        curves: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(bpm: f64, conf: f64, first_beat: f64, phase: i64, dur: f64, key: usize, minor: bool) -> Analysis {
        Analysis {
            duration: dur, bpm, beat_confidence: conf, first_beat, downbeat_phase: phase, key, minor,
            key_confidence: 0.8, loudness_db: -12.0, first_sound: 0.2, last_sound: dur - 1.0,
            intro_end: 8.0, outro_start: dur - 1.0, energy: vec![0.8; dur as usize], mean_energy: 0.8, wave: Vec::new(),
        }
    }

    fn dj_settings() -> Settings {
        Settings { mode: Mode::Dj, ..Default::default() }
    }

    fn on_downbeat(a: &Analysis, t: f64) -> bool {
        let k = ((t - a.first_beat) / a.beat_period()).round() as i64;
        (a.beat_at(k) - t).abs() < 0.002 && a.is_downbeat(k)
    }

    #[test]
    fn sceglie_la_tecnica() {
        for (a, b, style) in [
            (track(124.0, 0.8, 0.3, 1, 240.0, 0, false), track(126.0, 0.8, 0.5, 2, 240.0, 7, false), Style::Blend),
            (track(140.0, 0.8, 0.3, 0, 240.0, 9, true), track(71.0, 0.8, 0.1, 0, 240.0, 9, true), Style::Blend),
            (track(124.0, 0.8, 0.3, 0, 240.0, 0, false), track(110.0, 0.8, 0.2, 0, 240.0, 0, false), Style::Filter),
            (track(128.0, 0.8, 0.3, 0, 240.0, 0, false), track(90.0, 0.8, 0.2, 0, 240.0, 0, false), Style::Echo),
            (track(100.0, 0.05, 0.0, 0, 240.0, 0, false), track(120.0, 0.05, 0.0, 0, 240.0, 0, false), Style::Fade),
        ] {
            let t = plan(Some(&a), Some(&b), &dj_settings()).unwrap();
            assert_eq!(t.style, style);
            assert_eq!(t.in_rate != 1.0, style == Style::Blend);
            let start = t.out_start.unwrap();
            assert!(start > 0.0 && t.length > 0.0);
            assert!(start + t.length <= a.last_sound + a.beat_period());
            if style != Style::Fade {
                assert!(on_downbeat(&a, start), "{style:?} esce fuori tempo");
            }
            if matches!(style, Style::Blend | Style::Filter) {
                assert!(on_downbeat(&b, t.in_offset), "{style:?} entra fuori tempo");
            }
        }
    }

    #[test]
    fn la_tecnica_scelta_a_mano_vale_se_i_brani_la_reggono() {
        let (a, b) = (track(124.0, 0.8, 0.3, 1, 240.0, 0, false), track(126.0, 0.8, 0.5, 2, 240.0, 7, false));
        let with = |a, b, technique| {
            let s = Settings { technique: Some(technique), preset: Preset::Manual, ..dj_settings() };
            plan(Some(a), Some(b), &s).unwrap().style
        };
        for style in [Style::Fade, Style::Blend, Style::Filter, Style::Echo] {
            assert_eq!(with(&a, &b, style), style);
        }
        // Tempi troppo lontani: niente mix a tempo, decide il DJ.
        assert_eq!(with(&a, &track(90.0, 0.8, 0.2, 0, 240.0, 0, false), Style::Blend), Style::Echo);
        let mut s = Settings { technique: Some(Style::Echo), ..dj_settings() };
        s.apply_preset(Preset::Manual);
        assert_eq!(s.technique, Some(Style::Echo));
        s.apply_preset(Preset::Smooth);
        assert_eq!(s.technique, None);
    }

    #[test]
    fn la_transizione_a_mano_comanda() {
        let (a, b) = (track(120.0, 0.8, 0.0, 0, 240.0, 0, false), track(124.0, 0.8, 0.5, 2, 200.0, 0, false));
        let edit = Edit { bars: 4, start: Some(100.0), entry: Some(30.0), ..Default::default() };
        let t = plan_edited(Some(&a), Some(&b), &dj_settings(), &edit).unwrap();
        assert_eq!((t.out_start, t.in_offset, t.beats, t.length), (Some(100.0), 30.0, 16, 8.0));
        assert_eq!(t.curves, Some(edit.curves));
        // Fuori dal brano si torna dentro; senza punti scelti decide il DJ, a tempo.
        let far = Edit { start: Some(900.0), entry: Some(-5.0), ..edit.clone() };
        let t = plan_edited(Some(&a), Some(&b), &dj_settings(), &far).unwrap();
        assert_eq!((t.out_start, t.in_offset), (Some(232.0), 0.0));
        let auto = Edit { start: None, entry: None, ..edit.clone() };
        let t = plan_edited(Some(&a), Some(&b), &dj_settings(), &auto).unwrap();
        assert!(on_downbeat(&a, t.out_start.unwrap()) && on_downbeat(&b, t.in_offset));
        assert_eq!(plan_edited(None, None, &dj_settings(), &edit), plan(None, None, &dj_settings()));
    }

    #[test]
    fn il_mix_a_tempo_dura_battute_intere() {
        let (a, b) = (track(124.0, 0.8, 0.3, 1, 240.0, 0, false), track(128.0, 0.8, 0.5, 2, 240.0, 0, false));
        let t = plan(Some(&a), Some(&b), &dj_settings()).unwrap();
        assert!((128.0 * t.in_rate - 124.0).abs() < 0.01);
        assert_eq!(t.beats % 8, 0);
        assert!((t.length / a.beat_period() - f64::from(t.beats)).abs() < 0.01);
        assert!((t.length - 34.0).abs() <= 4.0 * a.beat_period());
    }

    #[test]
    fn nessuna_e_dissolvenza() {
        assert_eq!(plan(None, None, &Settings::default()), None);
        let s = Settings { mode: Mode::Crossfade, crossfade: 5.0, ..Default::default() };
        let a = track(120.0, 0.9, 0.0, 0, 200.0, 0, false);
        let t = plan(Some(&a), Some(&a), &s).unwrap();
        assert_eq!((t.style, t.length, t.out_start), (Style::Fade, 5.0, Some(194.0)));
    }

    #[test]
    fn senza_analisi_il_dj_ripiega_sulla_dissolvenza() {
        let t = plan(None, None, &dj_settings()).unwrap();
        assert_eq!((t.style, t.out_start), (Style::Fade, None));
    }

    #[test]
    fn gli_stili_vanno_dal_corto_al_lungo() {
        let (a, b) = (track(124.0, 0.8, 0.3, 1, 300.0, 0, false), track(126.0, 0.8, 0.5, 2, 300.0, 0, false));
        let lengths = [Preset::QuickMix, Preset::Smooth, Preset::BeatMatch, Preset::LongMix].map(|p| {
            let mut s = dj_settings();
            s.apply_preset(p);
            plan(Some(&a), Some(&b), &s).unwrap().length
        });
        assert!(lengths.is_sorted_by(|x, y| x < y), "{lengths:?}");
    }
}
