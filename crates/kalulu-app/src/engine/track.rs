//! Quali righe del testo sono accese e quale sta al centro: le regole di Meld (`LyricsRetiming.kt`).
//! Le righe si accendono in anticipo, perché arrivino al centro quando si cominciano a cantare.

/// Dalla riga senza parole a tempo all'arrivo al centro.
const LEAD_MS: u64 = 660;
/// Con le parole a tempo l'anticipo dipende dalla pausa prima della riga dopo.
const SHORT_GAP: u64 = 200;
const SHORT_LEAD: u64 = 150;
const LONG_GAP: u64 = 750;
const STAGGER_LEAD: u64 = 160;
/// Quanto resta accesa una riga finita se la prossima è lontana, e l'ultima di tutte.
const HOLD_MS: u64 = 1_000;
const LAST_HOLD_MS: u64 = 800;
/// Salti più grandi di così sono spostamenti di chi ascolta.
const BACK_MS: u64 = 80;
const FORWARD_MS: u64 = 1_000;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Slot {
    pub start: u64,
    pub end: u64,
    /// Una pausa senza parole.
    pub gap: bool,
    /// C'è un coro sotto.
    pub echo: bool,
}

#[derive(Default)]
pub(super) struct Track {
    slots: Vec<Slot>,
    /// Le parole hanno i loro tempi.
    words: bool,
    lit: Vec<usize>,
    before: Vec<usize>,
    /// La riga al centro.
    row: usize,
    lead: u64,
    last: Option<u64>,
}

impl Track {
    pub fn new(slots: Vec<Slot>, words: bool) -> Self {
        Self { slots, words, lead: LEAD_MS, ..Self::default() }
    }

    pub fn start(&self, row: usize) -> Option<u64> {
        self.slots.get(row).map(|s| s.start)
    }

    pub fn lit(&self) -> &[usize] {
        &self.lit
    }

    /// La riga al centro; `None` senza righe.
    pub fn row(&self) -> Option<usize> {
        (!self.slots.is_empty()).then_some(self.row)
    }

    /// Porta le righe al punto `at`. `real` le accende solo mentre si cantano.
    pub fn update(&mut self, at: u64, real: bool) {
        if self.slots.is_empty() {
            return;
        }
        let jumped = self.last.is_none_or(|l| at + BACK_MS < l || at > l + FORWARD_MS);
        self.last = Some(at);
        if jumped {
            self.lead = LEAD_MS;
            self.lit.clear();
        }
        let raw = if real { self.singing(at) } else { self.predicted(at, jumped) };
        self.pace(&raw);
        // Se delle righe accese qualcuna finisce, le altre restano com'erano finché non si va avanti.
        let part = !real
            && !raw.is_empty()
            && raw.len() <= self.lit.len()
            && raw.iter().all(|r| self.lit.contains(r))
            && self.lit.iter().all(|l| raw.contains(l) || raw[raw.len() - 1] < l + 2);
        if !part {
            self.before = std::mem::replace(&mut self.lit, raw);
        }
        self.center(at, jumped, real);
    }

    /// L'ultima riga cominciata.
    fn reached(&self, at: u64, ahead: u64) -> Option<usize> {
        self.slots.partition_point(|s| s.start <= if s.gap { at } else { ahead }).checked_sub(1)
    }

    fn singing(&self, at: u64) -> Vec<usize> {
        (0..self.slots.len()).filter(|i| (self.slots[*i].start..self.slots[*i].end).contains(&at)).collect()
    }

    fn predicted(&self, at: u64, jumped: bool) -> Vec<usize> {
        let slots = &self.slots;
        let ahead = at + self.lead;
        // Una riga che si sovrappone a quella prima aspetta un po' di più.
        let overlap = at + self.lead.saturating_sub(if self.words { 150 } else { 250 }).max(250);
        let mut raw: Vec<usize> = Vec::new();
        let mut latest = 0;
        for (i, slot) in slots.iter().enumerate() {
            let begins = if slot.gap {
                at
            } else if !raw.is_empty() && slot.start < latest && !self.lit.contains(&i) {
                overlap
            } else {
                ahead
            };
            if slot.start > ahead {
                break;
            }
            let next = slots.get(i + 1).filter(|n| !n.gap);
            let ends = match next {
                _ if slot.gap => ahead,
                Some(next) if next.start < slot.end => overlap,
                Some(next) if ahead >= next.start => ahead,
                _ => at,
            };
            if begins >= slot.start && ends < slot.end {
                raw.push(i);
                latest = latest.max(slot.end);
            }
        }
        if !jumped && let Some(first) = self.lit.first() {
            // Non si torna indietro da soli.
            raw.retain(|r| r >= first);
        }
        if let [.., prev, last] = raw[..]
            && raw.iter().any(|r| slots[*r].echo)
        {
            let keep = last - prev == 1 && !(slots[prev].echo && slots[last].echo && at < slots[prev].end);
            raw = if keep { vec![prev, last] } else { vec![last] };
        }
        if raw.is_empty() {
            raw = self.held(at, ahead, jumped);
        }
        raw
    }

    /// Le righe finite che restano accese ancora un momento.
    fn held(&self, at: u64, ahead: u64, jumped: bool) -> Vec<usize> {
        let rows = if jumped || self.lit.is_empty() { self.reached(at, ahead).into_iter().collect() } else { self.lit.clone() };
        let Some(end) = rows.iter().map(|r| self.slots[*r].end).max() else { return rows };
        let last = rows.contains(&(self.slots.len() - 1));
        let hold = if last { LAST_HOLD_MS } else { HOLD_MS };
        if ahead.saturating_sub(end) >= hold + self.lead {
            return Vec::new();
        }
        rows.into_iter().filter(|r| !self.slots[*r].gap).collect()
    }

    /// Quanto prima si accende la prossima riga.
    fn pace(&mut self, raw: &[usize]) {
        let Some(last) = raw.last().filter(|l| self.words && !self.slots[**l].gap) else {
            if !raw.is_empty() {
                self.lead = LEAD_MS;
            }
            return;
        };
        let end = raw.iter().map(|r| self.slots[*r].end).max().unwrap_or(0);
        let next = self.slots.get(last + 1).filter(|n| !n.gap);
        let gap = next.map_or(SHORT_GAP, |n| n.start.saturating_sub(end)).clamp(SHORT_GAP, LONG_GAP);
        let lead = SHORT_LEAD + (gap - SHORT_GAP) * (LONG_GAP - SHORT_LEAD) / (LONG_GAP - SHORT_GAP);
        self.lead = lead + STAGGER_LEAD;
    }

    fn center(&mut self, at: u64, jumped: bool, real: bool) {
        let ahead = at + self.lead;
        if real {
            // Al centro va già la prossima, con quelle che si cantano insieme a lei.
            if let Some(mut row) = self.reached(at, ahead) {
                let start = self.slots[row].start;
                while row > 0 && start > at && !self.slots[row - 1].gap && self.slots[row - 1].end > start {
                    row -= 1;
                }
                self.row = row;
            } else {
                self.row = 0;
            }
            return;
        }
        let (Some(first), Some(last)) = (self.lit.first().copied(), self.lit.last().copied()) else {
            if ahead < self.slots[0].start {
                self.row = 0;
            } else if jumped {
                self.row = self.reached(at, ahead).unwrap_or(0);
            }
            return;
        };
        let apart = self.lit.windows(2).any(|w| w[1] - w[0] != 1);
        let shared = self.lit.iter().any(|l| self.before.contains(l));
        let newer = self.before.last().is_none_or(|b| last > *b);
        self.row = if (jumped && at >= self.slots[last].start) || (shared && newer && apart) {
            last
        } else if self.lit.len() > 3 {
            first.max(last - 2)
        } else {
            first
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(times: &[(u64, u64)], words: bool) -> Track {
        Track::new(times.iter().map(|(start, end)| Slot { start: *start, end: *end, ..Slot::default() }).collect(), words)
    }

    /// Fa scorrere il brano a passi di un fotogramma.
    fn play(track: &mut Track, from: u64, to: u64) {
        (from..=to).step_by(16).for_each(|at| track.update(at, false));
    }

    #[test]
    fn lines_light_up_before_they_are_sung() {
        let mut t = track(&[(1_000, 3_000), (3_000, 5_000), (5_000, 7_000)], false);
        play(&mut t, 0, 320);
        assert!(t.lit().is_empty());
        play(&mut t, 320, 360);
        assert_eq!((t.lit(), t.row()), (&[0][..], Some(0)));
        play(&mut t, 360, 2_400);
        assert_eq!((t.lit(), t.row()), (&[1][..], Some(1)));
    }

    #[test]
    fn real_timing_waits_for_the_voice_but_scrolls_ahead() {
        let mut t = track(&[(1_000, 3_000), (3_000, 5_000)], false);
        t.update(2_600, true);
        assert_eq!((t.lit(), t.row()), (&[0][..], Some(1)));
        t.update(3_000, true);
        assert_eq!(t.lit(), [1]);
    }

    #[test]
    fn voices_that_overlap_stay_lit_together() {
        let mut t = track(&[(0, 4_000), (2_000, 6_000), (9_000, 10_000)], true);
        play(&mut t, 0, 3_000);
        assert_eq!((t.lit(), t.row()), (&[0, 1][..], Some(0)));
        // Finita la prima, restano com'erano: il testo non si muove finché non tocca alla terza.
        play(&mut t, 3_000, 5_500);
        assert_eq!((t.lit(), t.row()), (&[0, 1][..], Some(0)));
        play(&mut t, 5_500, 8_900);
        assert_eq!((t.lit(), t.row()), (&[2][..], Some(2)));
    }

    #[test]
    fn a_finished_line_holds_for_a_moment() {
        let mut t = track(&[(0, 2_000), (20_000, 22_000)], true);
        play(&mut t, 0, 2_800);
        assert_eq!(t.lit(), [0]);
        play(&mut t, 2_800, 3_300);
        assert!(t.lit().is_empty());
        assert_eq!(t.row(), Some(0));
    }

    #[test]
    fn jumping_moves_straight_to_the_line() {
        let mut t = track(&[(0, 2_000), (2_000, 4_000), (4_000, 6_000), (6_000, 8_000)], false);
        play(&mut t, 0, 500);
        t.update(6_500, false);
        assert_eq!((t.lit(), t.row()), (&[3][..], Some(3)));
        t.update(100, false);
        assert_eq!((t.lit(), t.row()), (&[0][..], Some(0)));
    }

    #[test]
    fn nothing_to_light_without_lines() {
        let mut t = Track::default();
        t.update(5_000, false);
        assert_eq!((t.lit().len(), t.row()), (0, None));
    }
}
