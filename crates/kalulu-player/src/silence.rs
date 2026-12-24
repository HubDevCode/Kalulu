//! Accorcia i silenzi dentro ai brani.

use crate::decoder::RATE;
use kalulu_dj::Frame;

/// Un silenzio si accorcia mezzo secondo alla volta, tenendone un quinto…
const CHUNK: usize = RATE as usize / 2;
/// …e mai più di due secondi in tutto.
const KEPT: usize = 2 * RATE as usize;
/// -50 dB.
const QUIET: f32 = 0.003_162;
/// Sotto questo volume conta per il salto in avanti.
const NEARLY_QUIET: f32 = 256.0 / 32768.0;
const JUMP_MS: u64 = 15_000;

#[derive(Default)]
pub struct Silence {
    pub enabled: bool,
    /// Dopo due secondi di silenzio salta avanti di quindici.
    pub instant: bool,
    pending: Vec<Frame>,
    kept: usize,
    long: usize,
}

impl Silence {
    /// Istanti letti e non ancora dati.
    pub fn pending(&self) -> u64 {
        self.pending.len() as u64
    }

    pub fn reset(&mut self) {
        (self.kept, self.long) = (0, 0);
        self.pending.clear();
    }

    /// Fa passare un pezzo; quello che ne resta va in `out`.
    pub fn push(&mut self, block: &[Frame], out: &mut Vec<Frame>) {
        if !self.enabled {
            self.finish(out);
            out.extend(block);
            return;
        }
        for frame in block {
            let peak = frame[0].abs().max(frame[1].abs());
            self.long = if self.instant && peak < NEARLY_QUIET {
                self.long + 1
            } else {
                0
            };
            if peak > QUIET {
                out.append(&mut self.pending);
                self.kept = 0;
                out.push(*frame);
                continue;
            }
            self.pending.push(*frame);
            if self.pending.len() == CHUNK {
                let keep = (CHUNK / 5).min(KEPT.saturating_sub(self.kept));
                out.extend(&self.pending[..keep]);
                self.kept += keep;
                self.pending.clear();
            }
        }
    }

    /// Dà tutto quello che era in attesa.
    pub fn finish(&mut self, out: &mut Vec<Frame>) {
        out.append(&mut self.pending);
        (self.kept, self.long) = (0, 0);
    }

    /// Dove saltare, se il silenzio dura da un po'.
    pub fn jump(&mut self, position_ms: u64, duration_ms: Option<u64>) -> Option<u64> {
        if self.long < KEPT {
            return None;
        }
        self.long = 0;
        jump_target(position_ms, duration_ms?)
    }
}

fn jump_target(position_ms: u64, duration_ms: u64) -> Option<u64> {
    if duration_ms <= JUMP_MS {
        return None;
    }
    Some((position_ms + JUMP_MS).min(duration_ms - 500)).filter(|t| *t > position_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(silence: &mut Silence, input: &[Frame]) -> Vec<Frame> {
        let mut out = Vec::new();
        for block in input.chunks(512) {
            silence.push(block, &mut out);
        }
        silence.finish(&mut out);
        out
    }

    #[test]
    fn accorcia_solo_i_silenzi_lunghi() {
        let second = RATE as usize;
        let mut s = Silence {
            enabled: true,
            ..Default::default()
        };
        // 0,4 secondi restano com'erano; tre secondi diventano 0,6; trenta si fermano a due.
        for (quiet, left) in [
            (second * 2 / 5, second * 2 / 5),
            (second * 3, second * 3 / 5),
            (second * 30, second * 2),
        ] {
            let mut input = vec![[0.5; 2]; 100];
            input.extend(vec![[0.0; 2]; quiet]);
            input.extend(vec![[0.5; 2]; 100]);
            let out = run(&mut s, &input);
            assert_eq!(out.len(), left + 200);
            assert_eq!(out[left + 199], [0.5; 2]);
            s.enabled = false;
            assert_eq!(run(&mut s, &input).len(), input.len());
            s.enabled = true;
        }
    }

    #[test]
    fn salta_avanti() {
        let mut s = Silence {
            enabled: true,
            instant: true,
            ..Default::default()
        };
        let mut out = Vec::new();
        s.push(&vec![[0.005; 2]; KEPT - 1], &mut out);
        assert_eq!(s.jump(0, Some(60_000)), None);
        s.push(&[[0.005; 2]], &mut out);
        assert_eq!(s.jump(10_000, Some(60_000)), Some(25_000));
        assert_eq!(s.jump(10_000, Some(60_000)), None);
        assert_eq!(jump_target(50_000, 60_000), Some(59_500));
        assert_eq!(
            (jump_target(0, 15_000), jump_target(59_800, 60_000)),
            (None, None)
        );
    }
}
