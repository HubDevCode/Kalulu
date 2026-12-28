//! Il pilota automatico: le mosse che un DJ farebbe da solo, dove la forma del brano le chiede.
//!
//! Le regole vengono da chi mixa di mestiere (vedi `docs/DJ-MIXER.md`): una mossa alla volta, sempre dentro alla
//! frase, che finisce sul primo battito di quella nuova; mai lo stesso trucco due volte di fila; e spesso niente,
//! perché un effetto stupisce solo se prima non ce n'erano. La rullata è un trucco tra tanti: di solito a due
//! velocità, a volte a una, a tre solo per la salita più grande di un brano.

use crate::analysis::Analysis;
use crate::console::{Cue, Grid, Move, When};
use crate::cues::{Kind, sections};
use crate::knobs::Knob;
use crate::plan::{Accent, Style, Transition};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trick {
    /// Il brano si assottiglia salendo e al colpo torna pieno.
    FilterRise,
    /// Riparte ovattato e si apre piano.
    FilterOpen,
    /// La stessa ripetizione, a una sola velocità.
    RollOne,
    /// Due velocità: la seconda è il doppio.
    RollTwo,
    /// Tre velocità, in due battute.
    RollThree,
    /// Acceso e spento a tempo.
    Gate,
    /// Un vuoto prima del colpo.
    Cut,
    /// L'ultimo battito resta nell'eco.
    EchoOut,
    /// Il brano si allontana nella stanza.
    Wash,
    Flanger,
    Phaser,
    /// Via i bassi, che poi rientrano.
    BassOut,
    /// Via la batteria: vuole le parti separate.
    DrumsOut,
    /// Resta solo la voce: vuole le parti separate.
    Acapella,
    Reverse,
    Spinback,
    Brake,
}

#[derive(PartialEq, Clone, Copy)]
enum Family {
    Filter,
    Chop,
    Stop,
    Space,
    Motion,
    Drop,
}

impl Trick {
    fn family(self) -> Family {
        match self {
            Trick::FilterRise | Trick::FilterOpen => Family::Filter,
            Trick::RollOne | Trick::RollTwo | Trick::RollThree | Trick::Gate => Family::Chop,
            Trick::Cut | Trick::Reverse | Trick::Spinback | Trick::Brake => Family::Stop,
            Trick::EchoOut | Trick::Wash => Family::Space,
            Trick::Flanger | Trick::Phaser => Family::Motion,
            Trick::BassOut | Trick::DrumsOut | Trick::Acapella => Family::Drop,
        }
    }

    /// Quelli che si notano di più: una volta sola per brano.
    fn rare(self) -> bool {
        matches!(self, Trick::RollThree | Trick::Reverse | Trick::Spinback | Trick::Brake | Trick::Gate | Trick::Acapella)
    }

    /// Senza battiti sicuri si sentirebbe fuori tempo.
    fn sharp(self) -> bool {
        matches!(self.family(), Family::Chop | Family::Stop)
    }
}

/// Che cosa sa il pilota quando decide.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flight {
    /// Da 0, quasi niente, a 1.
    pub energy: f64,
    /// Si possono separare batteria, basso, strumenti e voce.
    pub stems: bool,
    /// Il pezzo di brano che si sentirà da solo, in secondi: fuori comanda il passaggio.
    pub from: f64,
    pub to: f64,
}

/// Una mossa intera, dalla prima manopola toccata a quando tutto torna a posto. In battute.
#[derive(Debug, Clone, PartialEq)]
pub struct Moment {
    pub trick: Trick,
    pub from: f64,
    pub to: f64,
    pub cues: Vec<Cue>,
}

/// Che cosa succede nel brano in quel punto.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Scene {
    /// Da una pausa al momento forte: il drop vero.
    Build,
    /// Da una strofa al ritornello.
    Lift,
    /// Da una pausa a una strofa: riparte il ritmo.
    Groove,
    /// Il momento forte si spegne in una pausa.
    Fall,
    /// Il momento forte scende a una strofa.
    Ease,
    /// Dentro a una parte lunga, a inizio frase.
    Inside(Kind),
}

impl Scene {
    fn weight(self) -> u32 {
        match self {
            Scene::Build => 5,
            Scene::Lift => 4,
            Scene::Fall => 3,
            Scene::Ease | Scene::Groove => 2,
            Scene::Inside(_) => 1,
        }
    }

    /// I trucchi che ci stanno: quanto spesso, e da che energia in su.
    fn tricks(self) -> &'static [(Trick, f64, f64)] {
        use Trick::*;
        match self {
            Scene::Build => &[
                (FilterRise, 2.6, 0.0), (Wash, 2.2, 0.0), (RollTwo, 2.4, 0.35), (Cut, 1.8, 0.2), (RollOne, 1.0, 0.3), (EchoOut, 1.0, 0.2),
                (RollThree, 0.8, 0.65), (Reverse, 0.7, 0.5), (Gate, 0.7, 0.55), (Brake, 0.4, 0.75),
            ],
            Scene::Lift => &[
                (FilterRise, 2.0, 0.0), (BassOut, 2.0, 0.2), (RollTwo, 1.9, 0.4), (Cut, 1.8, 0.2), (RollOne, 1.1, 0.3), (EchoOut, 1.4, 0.2),
                (DrumsOut, 1.4, 0.3), (Reverse, 0.6, 0.5), (Gate, 0.5, 0.6),
            ],
            Scene::Groove => &[(FilterOpen, 2.4, 0.0), (Wash, 1.4, 0.1), (Cut, 1.2, 0.3), (EchoOut, 1.2, 0.2), (RollOne, 0.7, 0.4)],
            Scene::Fall => &[(EchoOut, 3.0, 0.0), (Wash, 2.2, 0.0), (Brake, 0.6, 0.6), (Spinback, 0.5, 0.75), (Reverse, 0.5, 0.5)],
            Scene::Ease => &[(FilterOpen, 2.4, 0.0), (EchoOut, 2.2, 0.0), (Wash, 1.2, 0.1), (Cut, 0.8, 0.4)],
            Scene::Inside(Kind::Peak) => &[
                (BassOut, 2.0, 0.3), (DrumsOut, 2.0, 0.3), (Flanger, 1.6, 0.25), (Acapella, 1.2, 0.45), (RollOne, 0.8, 0.45),
                (RollTwo, 0.7, 0.6), (Cut, 1.0, 0.35), (Gate, 0.5, 0.65),
            ],
            Scene::Inside(Kind::Body) => &[(Phaser, 2.0, 0.15), (Flanger, 1.6, 0.25), (BassOut, 1.6, 0.3), (EchoOut, 1.0, 0.3), (FilterRise, 0.8, 0.3), (Cut, 0.6, 0.5)],
            Scene::Inside(Kind::Empty) => &[(Phaser, 2.0, 0.2), (Flanger, 1.4, 0.3), (Wash, 0.6, 0.3)],
        }
    }
}

/// Un caso sempre uguale per lo stesso punto dello stesso brano: rifare il piano non cambia le mosse.
struct Dice(u64);

impl Dice {
    fn of(values: &[f64]) -> Self {
        Self(values.iter().fold(0x9E37_79B9_7F4A_7C15, |h, v| (h ^ v.to_bits()).wrapping_mul(0x100_0000_01B3).rotate_left(29)))
    }

    /// Da 0 a 1.
    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn pick<T: Copy>(&mut self, all: &[(T, f64)]) -> Option<T> {
        let mut left = self.roll() * all.iter().map(|x| x.1).sum::<f64>();
        all.iter().find(|x| {
            left -= x.1;
            left < 0.0
        }).map(|x| x.0)
    }
}

fn at(bar: f64, action: Move) -> Cue {
    Cue { when: When::At(bar), action }
}

fn turn(bar: f64, knob: Knob, to: f64, beats: f64) -> Cue {
    at(bar, Move::Turn { knob, to, beats })
}

/// Le mosse di un trucco che finisce, o per i filtri che si aprono comincia, all'inizio della battuta `hit`.
/// `room` sono le battute libere prima, `after` quelle dopo. `None` se non ci sta.
fn play(trick: Trick, hit: f64, room: f64, after: f64, energy: f64) -> Option<Moment> {
    let beat = |n: f64| n / 4.0;
    let reset = |bar: f64| at(bar, Move::Reset { beats: 0.0 });
    let long = |most: f64| [8.0, 4.0, 2.0].into_iter().find(|b| *b <= most && *b <= room);
    let (before, end, mut cues) = match trick {
        Trick::FilterRise => {
            let bars = long(if energy > 0.6 { 8.0 } else { 4.0 })?;
            (bars, 0.0, vec![turn(hit - bars, Knob::Filter, 0.25 + 0.25 * energy, bars * 4.0 - 0.5)])
        }
        Trick::FilterOpen => {
            (0.0, 4.0, vec![turn(hit, Knob::Filter, -0.3 - 0.2 * energy, 0.25), turn(hit + beat(1.0), Knob::Filter, 0.0, 14.0)])
        }
        Trick::RollOne => {
            // Poca energia: due colpi soli. Tanta: una battuta intera a mezzo battito.
            let beats = if energy > 0.6 { 4.0 } else { 2.0 };
            (beat(beats), 0.0, vec![at(hit - beat(beats), Move::Roll { beats, slice: 0.5 })])
        }
        Trick::RollTwo => {
            (1.0, 0.0, vec![at(hit - 1.0, Move::Roll { beats: 2.0, slice: 0.5 }), at(hit - 0.5, Move::Roll { beats: 2.0, slice: 0.25 })])
        }
        Trick::RollThree => (2.0, 0.0, vec![
            turn(hit - 2.0, Knob::Filter, 0.35, 7.5),
            at(hit - 2.0, Move::Roll { beats: 4.0, slice: 1.0 }),
            at(hit - 1.0, Move::Roll { beats: 2.0, slice: 0.5 }),
            at(hit - 0.5, Move::Roll { beats: 2.0, slice: 0.25 }),
        ]),
        Trick::Gate => (1.0, 0.0, vec![at(hit - 1.0, Move::Gate { beats: 4.0, slice: 0.5 })]),
        Trick::Cut => {
            let beats = if energy > 0.6 { 1.0 } else { 0.5 };
            (beat(beats), 0.0, vec![at(hit - beat(beats), Move::Cut { beats })])
        }
        Trick::EchoOut => (0.75, 0.0, vec![
            turn(hit - beat(3.0), Knob::Echo, 0.5 + 0.35 * energy, 1.5),
            turn(hit - beat(1.0), Knob::Volume, 0.0, 0.0),
        ]),
        Trick::Wash => {
            // Prima si tolgono i bassi, poi la stanza cresce; al colpo resta solo la coda.
            let bars = long(4.0)?;
            (bars, 0.0, vec![
                turn(hit - bars, Knob::Low, -18.0, 4.0),
                turn(hit - bars, Knob::Reverb, 0.45 + 0.35 * energy, bars * 4.0 - 0.5),
            ])
        }
        Trick::Flanger | Trick::Phaser => {
            let knob = if trick == Trick::Flanger { Knob::Flanger } else { Knob::Phaser };
            let bars = if after >= 8.0 { 8.0 } else { 4.0 };
            (0.0, bars, vec![turn(hit, knob, 0.4 + 0.35 * energy, bars * 2.0), turn(hit + bars / 2.0, knob, 0.0, bars * 2.0 - 0.5)])
        }
        Trick::BassOut => {
            let bars = long(if energy > 0.7 { 4.0 } else { 2.0 })?;
            (bars, 0.0, vec![turn(hit - bars, Knob::Low, -30.0, 1.0)])
        }
        Trick::DrumsOut => (2.0, 0.0, vec![turn(hit - 2.0, Knob::Drums, 0.0, 0.0), turn(hit - 2.0, Knob::Echo, 0.3, 4.0)]),
        Trick::Acapella => {
            let bars = if energy > 0.7 { 2.0 } else { 1.0 };
            (bars, 0.0, [Knob::Drums, Knob::Bass, Knob::Other].map(|k| turn(hit - bars, k, 0.0, 0.0)).to_vec())
        }
        Trick::Reverse => (0.5, 0.0, vec![at(hit - 0.5, Move::Reverse { beats: 2.0 })]),
        Trick::Spinback => (0.5, 0.0, vec![at(hit - 0.5, Move::Spinback { beats: 2.0 })]),
        Trick::Brake => (0.5, 0.0, vec![at(hit - 0.5, Move::Brake { beats: 2.0 })]),
    };
    if before > room || end > after {
        return None;
    }
    cues.push(reset(hit + end));
    Some(Moment { trick, from: hit - before, to: hit + end, cues })
}

/// I momenti di un brano, in ordine. Si scelgono sul brano intero e poi si tengono quelli che si sentiranno:
/// se cambia il passaggio, gli altri restano dove sono.
pub fn moments(a: &Analysis, f: &Flight) -> Vec<Moment> {
    let Some(grid) = Grid::of(a).filter(|_| a.beat_confidence >= 0.25) else { return Vec::new() };
    let energy = f.energy.clamp(0.0, 1.0);
    let all = sections(a);
    let bar = |s: f64| (grid.beat(s) / 4.0).round() + 1.0;
    // Tutti i posti buoni: punto, scena, battute libere prima e dopo.
    let mut spots: Vec<(f64, Scene, f64, f64)> = Vec::new();
    for (i, s) in all.iter().enumerate() {
        let (from, to) = (bar(s.start), bar(s.end));
        if let Some(old) = i.checked_sub(1).map(|i| all[i]) {
            let scene = match (old.kind, s.kind) {
                (Kind::Empty, Kind::Peak) => Some(Scene::Build),
                (Kind::Body, Kind::Peak) => Some(Scene::Lift),
                (Kind::Empty, Kind::Body) => Some(Scene::Groove),
                (Kind::Peak, Kind::Empty) => Some(Scene::Fall),
                (Kind::Peak, Kind::Body) => Some(Scene::Ease),
                _ => None,
            };
            spots.extend(scene.map(|scene| (from, scene, from - bar(old.start), to - from)));
        }
        let mut k = from + 8.0;
        while k + 8.0 <= to {
            spots.push((k, Scene::Inside(s.kind), k - from, to - k));
            k += 8.0;
        }
    }
    // Prima i punti che contano di più; gli altri solo dove resta spazio. Un trucco ogni 10-28 battute.
    let gap = 28.0 - 18.0 * energy;
    spots.sort_by(|x, y| y.1.weight().cmp(&x.1.weight()).then(x.0.total_cmp(&y.0)));
    let mut chosen: Vec<(f64, Scene, f64, f64)> = Vec::new();
    for spot in spots {
        if spot.0 > 8.0 && chosen.iter().all(|c| (c.0 - spot.0).abs() >= gap) {
            chosen.push(spot);
        }
    }
    chosen.sort_by(|x, y| x.0.total_cmp(&y.0));

    let mut out: Vec<Moment> = Vec::new();
    for (hit, scene, room, after) in chosen {
        let mut dice = Dice::of(&[a.duration, a.bpm, a.first_beat, hit]);
        // A volte la mossa giusta è nessuna.
        if dice.roll() < 0.08 + 0.4 * (1.0 - energy) * if scene.weight() >= 4 { 0.6 } else { 1.0 } {
            continue;
        }
        let room = room.min(hit - 1.0).min(hit - out.last().map_or(1.0, |m| m.to + 2.0));
        let options: Vec<(Trick, f64)> = scene
            .tricks()
            .iter()
            .filter(|(t, _, least)| energy >= *least && (f.stems || !matches!(t, Trick::DrumsOut | Trick::Acapella)))
            .filter(|(t, ..)| !t.sharp() || a.beat_confidence >= 0.4)
            .filter(|(t, ..)| out.last().is_none_or(|m| m.trick.family() != t.family()))
            .map(|&(t, weight, _)| {
                let used = out.iter().filter(|m| m.trick == t).count() as i32;
                (t, if used > 0 && t.rare() { 0.0 } else { weight * 0.3f64.powi(used) })
            })
            .filter(|(t, weight)| *weight > 0.0 && play(*t, hit, room, after, energy).is_some())
            .collect();
        out.extend(dice.pick(&options).and_then(|t| play(t, hit, room, after, energy)));
    }
    let (from, to) = (grid.beat(f.from) / 4.0 + 1.0, grid.beat(f.to) / 4.0 + 1.0);
    out.retain(|m| m.from >= from && m.to + 1.0 <= to);
    out
}

/// Le mosse del pilota automatico su un brano.
pub fn direct(a: &Analysis, f: &Flight) -> Vec<Cue> {
    moments(a, f).into_iter().flat_map(|m| m.cues).collect()
}

/// Il tocco da dare a un passaggio, se ci sta. Il punto e il modo di mixare restano quelli scelti: qui si aggiunge
/// al massimo un effetto, su un brano solo, che finisce dove i bassi o la voce si scambiano.
pub fn accents(plan: &Transition, a: &Analysis, b: &Analysis, energy: f64) -> Option<Accent> {
    use Trick::*;
    // Le linee fatte a mano non si toccano, e chi ha già il suo effetto ne ha abbastanza.
    if plan.curves.is_some() || plan.beat <= 0.0 || plan.out_start.is_none() || plan.intensity <= 0.0 || a.beat_confidence < 0.4 || b.beat_confidence < 0.4 {
        return None;
    }
    let energy = energy.clamp(0.0, 1.0);
    let beats = (plan.length / plan.beat).round();
    let mut dice = Dice::of(&[a.duration, b.duration, plan.length]);
    if dice.roll() > 0.3 + 0.55 * energy {
        return None;
    }
    // Trucco, piatto, battito in cui finisce, quanto spesso, energia minima.
    let options: Vec<(Trick, usize, f64, f64, f64)> = match plan.style {
        // I bassi si scambiano a metà: la rullata del vecchio ci porta lì, la stanza lo accompagna fuori.
        Style::Blend => vec![
            (Wash, 0, beats, 2.4, 0.0), (EchoOut, 0, beats * 0.75, 1.6, 0.1), (Phaser, 0, 0.0, 1.4, 0.2), (RollTwo, 0, beats / 2.0, 1.5, 0.45),
            (RollOne, 0, beats / 2.0, 1.0, 0.35), (Reverse, 0, beats / 2.0, 0.5, 0.6), (Gate, 0, beats * 0.75, 0.5, 0.6),
        ],
        // L'ultimo battito è già vuoto: tutto finisce lì.
        Style::Swap => vec![
            (Wash, 0, beats - 1.0, 1.8, 0.0), (RollTwo, 0, beats - 1.0, 2.0, 0.4), (RollOne, 0, beats - 1.0, 1.0, 0.3), (RollThree, 0, beats - 1.0, 0.6, 0.7),
            (Reverse, 0, beats - 1.0, 0.6, 0.5), (Phaser, 0, 0.0, 0.8, 0.2),
        ],
        // Un battito prima dello stacco il vecchio tace; se le parti sono separate resta la voce, che non si tocca.
        Style::Drop if !plan.parts => {
            let stop = (plan.in_delay / plan.beat).round() - 1.0;
            vec![(RollOne, 0, stop, 1.8, 0.3), (Spinback, 0, stop, 0.4, 0.55), (Brake, 0, stop, 0.8, 0.4), (Reverse, 0, stop, 0.8, 0.5)]
        }
        // La voce vecchia canta sulla base nuova: si gioca con la base, che rientra piena quando cambia la voce.
        Style::Mashup => vec![(BassOut, 1, beats * 0.75, 2.4, 0.1), (FilterRise, 1, beats * 0.75, 1.4, 0.2), (Phaser, 1, beats / 4.0, 1.4, 0.2), (Cut, 1, beats * 0.75, 1.0, 0.5)],
        _ => Vec::new(),
    };
    let made = |t: Trick, deck: usize, end: f64| {
        let hit = end / 4.0 + 1.0;
        // Quando il pezzo entra da poco non lo si copre.
        let start = if plan.style == Style::Mashup { beats / 4.0 } else { 0.0 };
        let mut moment = play(t, hit, (end - start) / 4.0, (beats - end) / 4.0, energy)?;
        // Il vecchio cala dalla metà in poi: la stanza cresce subito, finché lo si sente, e resta fino in fondo.
        if deck == 0 && t == Wash && plan.style == Style::Blend {
            let half = beats / 8.0 + 1.0;
            moment.cues = vec![turn(half, Knob::Reverb, 0.45 + 0.35 * energy, beats / 4.0), at(hit, Move::Reset { beats: 0.0 })];
        }
        // Chi sta uscendo non torna di colpo: la coda segue il volume del passaggio.
        if deck == 0 && t == EchoOut {
            moment.cues.retain(|c| !matches!(c.action, Move::Turn { knob: Knob::Volume, .. }));
            moment.cues.last_mut()?.action = Move::Reset { beats: 4.0 };
        }
        Some(moment)
    };
    let options: Vec<((Trick, usize, f64), f64)> = options
        .into_iter()
        .filter(|o| energy >= o.4 && made(o.0, o.1, o.2).is_some())
        .map(|o| ((o.0, o.1, o.2), o.3))
        .collect();
    let (trick, deck, end) = dice.pick(&options)?;
    Some(Accent { trick, deck, cues: made(trick, deck, end)?.cues })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cues::tests::song;
    use crate::mix::{Mixer, Source, VecSource};
    use crate::plan::{Mode, Settings, plan};
    use std::collections::BTreeMap;

    const QUIET: [u8; 3] = [20, 120, 90];
    const VERSE: [u8; 3] = [150, 140, 100];
    const LOUD: [u8; 3] = [240, 220, 200];

    fn dance(bpm: f64) -> Analysis {
        song(bpm, 0, &[(8, QUIET), (16, VERSE), (8, QUIET), (16, LOUD), (16, VERSE), (8, QUIET), (16, LOUD), (8, QUIET)])
    }

    fn flight(energy: f64) -> Flight {
        Flight { energy, stems: true, from: 0.0, to: f64::MAX }
    }

    fn many() -> Vec<Analysis> {
        (0..400).map(|i| dance(90.0 + f64::from(i) * 0.137)).collect()
    }

    #[test]
    fn every_moment_ends_with_everything_back_and_none_overlap() {
        for a in many() {
            for energy in [0.0, 0.3, 0.5, 0.8, 1.0] {
                let all = moments(&a, &flight(energy));
                for m in &all {
                    assert!(matches!(m.cues.last().unwrap().action, Move::Reset { .. }), "{m:?}");
                    for c in &m.cues {
                        let When::At(bar) = c.when else { panic!("{c:?}") };
                        assert!(bar >= m.from - 1e-9 && bar <= m.to + 1e-9 && bar >= 1.0, "{m:?}");
                        assert_eq!(c.clone().checked().unwrap(), *c);
                    }
                }
                for w in all.windows(2) {
                    assert!(w[1].from >= w[0].to + 2.0 - 1e-9, "{w:?}");
                    assert!(w[0].trick.family() != w[1].trick.family(), "{w:?}");
                }
            }
        }
    }

    #[test]
    fn rolls_are_one_trick_among_many_and_two_speeds_win() {
        let mut count = BTreeMap::new();
        for a in many() {
            for m in moments(&a, &flight(0.7)) {
                *count.entry(m.trick).or_insert(0usize) += 1;
            }
        }
        let n = |t: Trick| count.get(&t).copied().unwrap_or(0);
        let (one, two, three, all) = (n(Trick::RollOne), n(Trick::RollTwo), n(Trick::RollThree), count.values().sum::<usize>());
        assert!(two > one && one > three && three > 0, "{count:?}");
        assert!((one + two + three) * 10 < all * 3 && count.len() >= 10, "{count:?}");
    }

    #[test]
    fn the_plan_stays_put_and_leaves_the_mix_alone() {
        let a = dance(120.0);
        let whole = moments(&a, &flight(0.8));
        assert!(whole.len() >= 3 && whole == moments(&a, &flight(0.8)));
        let part = moments(&a, &Flight { from: 40.0, to: 120.0, ..flight(0.8) });
        assert!(part.len() < whole.len() && part.iter().all(|m| whole.contains(m) && m.from >= 21.0 && m.to <= 60.0), "{part:?}");
        assert!(many().iter().map(|a| moments(a, &flight(0.0)).len()).sum::<usize>() < many().iter().map(|a| moments(a, &flight(1.0)).len()).sum());
    }

    #[test]
    fn a_mix_gets_at_most_one_touch_inside_it_and_keeps_its_place() {
        let mut seen = BTreeMap::new();
        for (i, a) in many().iter().enumerate() {
            let b = dance(a.bpm * 1.01);
            for style in [Style::Blend, Style::Swap, Style::Drop, Style::Mashup, Style::Echo] {
                let s = Settings { mode: Mode::Dj, technique: Some(style), parts: style == Style::Mashup || i % 2 == 0, ..Default::default() };
                let t = plan(Some(a), Some(&b), &s).unwrap();
                let Some(accent) = accents(&t, a, &b, 0.8) else { continue };
                assert!(t.style != Style::Echo);
                for c in &accent.cues {
                    let When::At(bar) = c.when else { panic!() };
                    let beat = (bar - 1.0) * 4.0;
                    assert!(beat >= -1e-9 && beat <= t.length / t.beat + 0.5, "{accent:?} {t:?}");
                }
                *seen.entry((format!("{:?}", t.style), accent.trick)).or_insert(0) += 1;
            }
        }
        assert!(seen.len() >= 14, "{seen:?}");
    }

    #[test]
    fn the_touch_is_heard_and_the_mix_ends_the_same() {
        let (a, b) = (dance(120.0), dance(121.0));
        let s = Settings { mode: Mode::Dj, technique: Some(Style::Blend), mid: false, ..Default::default() };
        let mut t = plan(Some(&a), Some(&b), &s).unwrap();
        let rate = 8000u32;
        let run = |t: &Transition| {
            let n = ((t.length + 12.0) * f64::from(rate)) as usize;
            let tone = |hz: f64| VecSource::new((0..n * 2).map(|i| [(i as f64 * hz * 6.283 / f64::from(rate)).sin() as f32 * 0.3; 2]).collect());
            let mut out = vec![[0.0f32; 2]; n];
            Mixer::new(t.clone(), tone(440.0), tone(660.0), rate, 0).read(&mut out);
            out
        };
        let plain = run(&t);
        // Si provano tutti i tocchi che questo passaggio può avere.
        let mut heard = BTreeMap::new();
        for i in 0..200 {
            let a = Analysis { duration: a.duration + f64::from(i), ..a.clone() };
            heard.extend(accents(&t, &a, &b, 0.8).map(|x| (x.trick, x)));
        }
        assert!(heard.len() >= 5, "{:?}", heard.keys());
        for (trick, accent) in heard {
            t.accent = Some(accent);
            let touched = run(&t);
            let far = |from: f64, to: f64| {
                let at = |s: f64| (s * f64::from(rate)) as usize;
                plain[at(from)..at(to)].iter().zip(&touched[at(from)..at(to)]).map(|(x, y)| (x[0] - y[0]).abs()).fold(0.0, f32::max)
            };
            assert!(touched.iter().all(|f| f[0].is_finite() && f[0].abs() <= 1.0));
            assert!(far(0.0, t.length) > 0.02, "{trick:?} non si sente");
            assert!(far(t.length + 6.0, t.length + 11.0) < 1e-3, "{trick:?} resta dopo la fine");
        }
    }

    /// `ANALISI=~/.cache/kalulu/audio cargo test -p kalulu-dj pilota_sui_brani_veri -- --ignored --nocapture`
    #[test]
    #[ignore = "vuole delle analisi vere"]
    fn pilota_sui_brani_veri() {
        let songs: Vec<Analysis> = std::fs::read_dir(std::env::var("ANALISI").unwrap())
            .unwrap()
            .flatten()
            .filter(|f| f.path().extension().is_some_and(|e| e == "analisi"))
            .filter_map(|f| serde_json::from_slice::<(u32, Analysis)>(&std::fs::read(f.path()).ok()?).ok())
            .map(|x| x.1)
            .filter(|a| a.duration < 600.0 && a.bpm > 0.0 && !a.wave.is_empty())
            .collect();
        for energy in [0.2, 0.5, 0.8, 1.0] {
            let (mut count, mut per, mut every) = (BTreeMap::new(), BTreeMap::new(), Vec::new());
            for a in &songs {
                let all = moments(a, &flight(energy));
                *per.entry(all.len()).or_insert(0) += 1;
                if !all.is_empty() {
                    every.push(a.duration / all.len() as f64);
                }
                all.iter().for_each(|m| *count.entry(m.trick).or_insert(0) += 1);
            }
            every.sort_by(f64::total_cmp);
            println!("energia {energy}: {} brani, uno ogni {:.0} s (mediana); momenti per brano {per:?}\n  {count:?}", songs.len(), every.get(every.len() / 2).unwrap_or(&0.0));
        }
        let s = Settings { mode: Mode::Dj, ..Default::default() };
        let (mut touched, mut all, mut kinds) = (0, 0, BTreeMap::new());
        for w in songs.windows(2) {
            let t = plan(Some(&w[0]), Some(&w[1]), &s).unwrap();
            all += 1;
            if let Some(x) = accents(&t, &w[0], &w[1], 0.5) {
                touched += 1;
                *kinds.entry((format!("{:?}", t.style), x.trick)).or_insert(0) += 1;
            }
        }
        println!("passaggi con un tocco: {touched} su {all} {kinds:?}");
    }
}
