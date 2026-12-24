//! Disegna la transizione tra due brani e traduce le scelte fatte a mano.

use crate::{DeckInfo, Mixing, SectionInfo};
use kalulu_dj::{Analysis, Curves, Edit, Effect, EqCurve, Look, Style, Transition, VolumeCurve, WAVE_RATE, automation};
use slint::{Color, ModelRc, VecModel};
use std::fmt::Write;
use std::sync::Arc;

/// Parte del riquadro occupata dalla transizione; la stessa di `Mixing.span`.
const SPAN: f64 = 0.6;
/// Margine sopra e sotto alle linee, per non toccare il bordo.
const INSET: f32 = 5.0;
/// Quanto prima della transizione comincia l'ascolto di prova.
const LEAD: f64 = 4.0;

// Nell'ordine dei pulsanti.
const VOLUMES: [VolumeCurve; 6] = [
    VolumeCurve::Smooth,
    VolumeCurve::Linear,
    VolumeCurve::InThenOut,
    VolumeCurve::Overlap,
    VolumeCurve::Cut,
    VolumeCurve::EndCut,
];
const EQS: [EqCurve; 6] = [
    EqCurve::None,
    EqCurve::CenterSwap,
    EqCurve::StartSwap,
    EqCurve::EndSwap,
    EqCurve::GradualSwap,
    EqCurve::AllBands,
];
const EFFECTS: [Effect; 6] =
    [Effect::None, Effect::HighPassOut, Effect::LowPassIn, Effect::Sweep, Effect::LowPassOut, Effect::Echo];

/// La transizione che si vede, con quello che serve a disegnarla.
#[derive(Clone, PartialEq)]
pub struct View {
    plan: Transition,
    a: Arc<Analysis>,
    b: Arc<Analysis>,
}

impl View {
    pub fn new(plan: Transition, a: Arc<Analysis>, b: Arc<Analysis>) -> Self {
        Self { plan, a, b }
    }

    fn start(&self) -> f64 {
        self.plan.out_start.unwrap_or(self.a.duration - self.plan.length)
    }

    fn bars(&self) -> u32 {
        let beat = self.a.beat_period();
        let beats = if beat > 0.0 { self.plan.length / beat } else { 16.0 };
        ((beats / 4.0).round() as u32).clamp(1, 32)
    }

    /// Da dove far sentire la transizione.
    pub fn before(&self) -> f64 {
        (self.start() - LEAD).max(0.0)
    }

    /// Dove cade nel riquadro il secondo `at` del brano che esce.
    pub fn playhead(&self, at: f64) -> f32 {
        ((at - self.start()) / self.plan.length.max(0.1) * SPAN + (1.0 - SPAN) / 2.0) as f32
    }

    /// Come `playhead`, dal punto della transizione in corso; con l'eco dura otto battiti di più.
    pub fn mixing(&self, progress: f64) -> f32 {
        self.playhead(self.start() + progress * (self.plan.length + self.plan.tail()))
    }

    /// Punto di partenza per le modifiche: stesso momento e linee simili a quelle del DJ.
    pub fn as_edit(&self) -> Edit {
        Edit {
            bars: self.bars(),
            curves: self.plan.curves.unwrap_or(Look::Blend.curves()),
            start: Some(self.start()),
            entry: Some(self.plan.in_offset),
            technique: Some(self.plan.style).filter(|s| matches!(s, Style::Drop | Style::Mashup | Style::Swap)),
        }
    }

    /// Sposta un brano di qualche battito, tenendolo agganciato ai suoi battiti.
    pub fn nudge(&self, edit: &mut Edit, deck: usize, beats: i32) {
        let (song, from) = if deck == 0 { (&self.a, self.start()) } else { (&self.b, self.plan.in_offset) };
        let beat = song.beat_period();
        if beat <= 0.0 {
            return;
        }
        let nearest = ((from - song.first_beat) / beat).round() as i64;
        let limit = (song.duration - self.plan.length).max(0.0);
        let to = Some(song.beat_at(nearest + i64::from(beats)).clamp(0.0, limit));
        if deck == 0 { edit.start = to } else { edit.entry = to }
    }

    /// Bande da 0 a 2, linee da 3 a 9: vedi `Mixing.shape`.
    pub fn shape(&self, deck: usize, lane: i32, w: f32, h: f32) -> String {
        if w < 1.0 || h < 1.0 {
            return String::new();
        }
        match lane {
            0..=2 => self.band(deck, lane as usize, w, h),
            _ => self.line(deck, lane, w, h),
        }
    }

    /// Una banda dell'onda, piena e specchiata sopra e sotto.
    fn band(&self, deck: usize, band: usize, w: f32, h: f32) -> String {
        const STEP: f32 = 2.0;
        let (song, start, rate) =
            if deck == 0 { (&self.a, self.start(), 1.0) } else { (&self.b, self.plan.in_offset, self.plan.in_rate) };
        let window = self.plan.length / SPAN * rate;
        // Il brano che entra può cominciare dopo l'inizio della transizione.
        let start = if deck == 0 { start } else { start - self.plan.in_delay * rate };
        let from = start - window * (1.0 - SPAN) / 2.0;
        let columns = (w / STEP) as usize + 1;
        let index = |i: usize| (from + window * i as f64 / (columns - 1).max(1) as f64) * WAVE_RATE as f64;
        // Il picco tra una colonna e la prossima, così i colpi non spariscono.
        let peak = |i: usize| {
            let (a, b) = (index(i), index(i + 1));
            if b <= 0.0 {
                return 0;
            }
            let a = (a.max(0.0) as usize).min(song.wave.len());
            let b = (b.ceil() as usize).clamp(a, song.wave.len());
            song.wave[a..b].iter().map(|c| c[band]).max().unwrap_or(0)
        };
        let reach = |i: usize| f32::from(peak(i)) / 255.0 * h * 0.48;
        let levels: Vec<f32> = (0..columns).map(reach).collect();
        let mut path = format!("M 0 {:.1}", h / 2.0);
        for (i, level) in levels.iter().enumerate() {
            let _ = write!(path, " L {:.0} {:.1}", (i as f32 * STEP).min(w), h / 2.0 - level);
        }
        for (i, level) in levels.iter().enumerate().rev() {
            let _ = write!(path, " L {:.0} {:.1}", (i as f32 * STEP).min(w), h / 2.0 + level);
        }
        path + " Z"
    }

    /// Una linea, presa dagli stessi conti che fa il mixer mentre suona.
    fn line(&self, deck: usize, lane: i32, w: f32, h: f32) -> String {
        const POINTS: usize = 160;
        let value = |i: usize| {
            let l = automation(&self.plan, i as f64 / POINTS as f64)[deck];
            match lane {
                3 => l.volume,
                4 => l.bass,
                5 => l.mid,
                6 => l.treble,
                8 => l.voice,
                9 => l.base,
                // Spento sta a metà altezza.
                _ => 0.5 + l.effect / 2.0,
            }
        };
        let values: Vec<f64> = (0..=POINTS).map(value).collect();
        // Le linee che non fanno niente non si disegnano; il volume c'è sempre.
        let still = |deck: usize| {
            let first = automation(&self.plan, 0.0)[deck];
            (0..=POINTS).all(|i| {
                let l = automation(&self.plan, i as f64 / POINTS as f64)[deck];
                match lane {
                    4 => l.bass == first.bass,
                    5 => l.mid == first.mid,
                    6 => l.treble == first.treble,
                    7 => l.effect == first.effect,
                    8 => l.voice == first.voice,
                    9 => l.base == first.base,
                    _ => false,
                }
            })
        };
        if still(deck) {
            return String::new();
        }
        let mut path = String::new();
        for (i, v) in values.iter().enumerate() {
            let command = if i == 0 { 'M' } else { 'L' };
            let y = INSET + (1.0 - *v as f32) * (h - 2.0 * INSET);
            let _ = write!(path, "{command} {:.1} {y:.1} ", w * i as f32 / POINTS as f32);
        }
        path
    }
}

pub fn choose(curves: &mut Curves, lane: i32, at: usize) {
    match lane {
        0 => curves.volume = VOLUMES.get(at).copied().unwrap_or_default(),
        1 => curves.eq = EQS.get(at).copied().unwrap_or_default(),
        _ => curves.effect = EFFECTS.get(at).copied().unwrap_or_default(),
    }
}

/// Mette nell'interfaccia la transizione; `edit` c'è se è stata scelta a mano.
pub fn show(ui: &Mixing, view: Option<&View>, edit: Option<&Edit>) {
    ui.set_ready(view.is_some());
    let Some(view) = view else { return };
    let bars = view.bars();
    ui.set_bars(bars as i32);
    let grid: Vec<f32> = (1..bars).map(|i| i as f32 / bars as f32).collect();
    ui.set_grid(ModelRc::new(VecModel::from(grid)));
    let look = edit.map_or(Some(0), |e| match e.technique {
        Some(Style::Drop) => Some(Look::ALL.len() as i32 + 1),
        Some(Style::Mashup) => Some(Look::ALL.len() as i32 + 2),
        Some(_) => Some(Look::ALL.len() as i32 + 3),
        None => Look::ALL.iter().position(|l| l.curves() == e.curves).map(|i| i as i32 + 1),
    });
    ui.set_look(look.unwrap_or(-1));
    let curves = edit.map(|e| e.curves).unwrap_or_default();
    let at = |i: Option<usize>| i.unwrap_or(0) as i32;
    ui.set_volume(at(VOLUMES.iter().position(|v| *v == curves.volume)));
    ui.set_eq(at(EQS.iter().position(|v| *v == curves.eq)));
    ui.set_effect(at(EFFECTS.iter().position(|v| *v == curves.effect)));
}

pub fn deck(analysis: Option<&Analysis>, mark: f64) -> DeckInfo {
    const BARS: usize = 120;
    let Some(a) = analysis else { return DeckInfo::default() };
    let level = |i: usize| a.energy.get(i * a.energy.len() / BARS).copied().unwrap_or(0.0);
    let levels: Vec<f32> = (0..BARS).map(|i| level(i).clamp(0.06, 1.0)).collect();
    let camelot = a.camelot();
    let number = camelot.as_deref().and_then(|c| c[..c.len() - 1].parse::<f32>().ok()).unwrap_or(1.0);
    let seconds = (mark.clamp(0.0, 1.0) * a.duration) as u32;
    DeckInfo {
        tempo: format!("{:.0} BPM", a.bpm).into(),
        key: camelot.map(|c| format!("{c} · {}", a.key_name())).unwrap_or_default().into(),
        wave: ModelRc::new(VecModel::from(levels)),
        mark: mark.clamp(0.0, 1.0) as f32,
        chip: Color::from_hsva((number - 1.0) * 30.0, if a.minor { 0.45 } else { 0.3 }, 0.95, 1.0),
        clock: format!("{}:{:02}", seconds / 60, seconds % 60).into(),
        sections: ModelRc::new(VecModel::from(
            kalulu_dj::sections(a)
                .iter()
                .map(|s| SectionInfo {
                    from: (s.start / a.duration.max(1.0)) as f32,
                    to: (s.end / a.duration.max(1.0)).min(1.0) as f32,
                    kind: s.kind as i32,
                })
                .collect::<Vec<_>>(),
        )),
    }
}

/// Due brani inventati a 120 BPM, per le immagini delle schermate.
pub fn example() -> View {
    let song = |seed: f64| {
        let wave = |i: usize| {
            let beat = (i as f64 / WAVE_RATE as f64 * 2.0).fract();
            let bar = (i as f64 / WAVE_RATE as f64 / 8.0 + seed).sin().abs();
            let band = |v: f64| (v * 255.0) as u8;
            [band(0.95 * (-4.0 * beat).exp() + 0.25), band(0.35 + 0.35 * bar), band(0.12 + 0.3 * (-18.0 * beat).exp())]
        };
        Arc::new(Analysis {
            duration: 200.0,
            bpm: 120.0,
            beat_confidence: 0.9,
            last_sound: 199.0,
            wave: (0..200 * WAVE_RATE).map(wave).collect(),
            ..Default::default()
        })
    };
    let (a, b) = (song(0.3), song(1.1));
    let edit = Edit { bars: 8, curves: Look::Rise.curves(), start: Some(170.0), entry: Some(12.0), technique: None };
    let settings = kalulu_dj::Settings { mode: kalulu_dj::Mode::Dj, ..Default::default() };
    let plan = kalulu_dj::plan_edited(Some(&a), Some(&b), &settings, &edit).expect("c'è l'analisi");
    View::new(plan, a, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_stay_inside_and_idle_lines_disappear() {
        let v = example();
        for deck in 0..2 {
            for lane in 0..10 {
                let path = v.shape(deck, lane, 300.0, 100.0);
                let numbers: Vec<f32> = path.split_whitespace().filter_map(|n| n.parse().ok()).collect();
                for p in numbers.as_chunks::<2>().0 {
                    assert!((0.0..=300.0).contains(&p[0]) && (0.0..=100.0).contains(&p[1]), "{deck} {lane}: {p:?}");
                }
            }
            assert!(v.shape(deck, 5, 300.0, 100.0).is_empty() && !v.shape(deck, 4, 300.0, 100.0).is_empty());
        }
        // Il filtro è solo sul brano che entra.
        assert!(v.shape(0, 7, 300.0, 100.0).is_empty() && !v.shape(1, 7, 300.0, 100.0).is_empty());
    }

    #[test]
    fn moving_a_song_follows_its_beats() {
        let v = example();
        let mut edit = v.as_edit();
        assert_eq!((edit.bars, edit.start, edit.entry), (8, Some(170.0), Some(12.0)));
        v.nudge(&mut edit, 0, -1);
        v.nudge(&mut edit, 1, 3);
        assert_eq!((edit.start, edit.entry), (Some(169.5), Some(13.5)));
        v.nudge(&mut edit, 1, -100);
        assert_eq!(edit.entry, Some(0.0));
        assert_eq!(v.before(), 166.0);
        assert!((v.mixing(0.5) - 0.5).abs() < 1e-6);
        assert!((v.playhead(170.0) - 0.2).abs() < 1e-6 && (v.playhead(186.0) - 0.8).abs() < 1e-6);
    }
}
