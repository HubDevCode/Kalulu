use crate::mix::Frame;
use std::collections::VecDeque;

/// Picco massimo mentre suonano due brani: -1 dB, così resta margine anche tra un campione e l'altro.
pub const CEILING: f32 = 0.891;

/// Limitatore che guarda avanti: abbassa il volume prima del picco, senza tagliare l'onda.
pub struct Limiter {
    ahead: usize,
    release: f64,
    /// Istanti in attesa di uscire.
    queue: VecDeque<Frame>,
    /// Minimi del guadagno richiesto nella finestra che comincia dal primo in coda.
    lows: VecDeque<(u64, f64)>,
    pushed: u64,
    popped: u64,
    level: f64,
    recent: VecDeque<f64>,
}

impl Limiter {
    pub fn new(sample_rate: u32) -> Self {
        let sr = f64::from(sample_rate);
        let ahead = (sr * 0.005) as usize;
        Self {
            ahead,
            release: 1.0 - (-1.0 / (sr * 0.12)).exp(),
            queue: VecDeque::new(),
            lows: VecDeque::new(),
            pushed: 0,
            popped: 0,
            level: 1.0,
            recent: VecDeque::from(vec![1.0; ahead + 1]),
        }
    }

    /// Vero se servono altri istanti prima di poterne togliere.
    pub fn hungry(&self) -> bool {
        self.queue.len() <= self.ahead
    }

    /// `limited` è falso quando suona un brano solo: quello non va toccato.
    pub fn push(&mut self, frame: Frame, limited: bool) {
        let peak = frame[0].abs().max(frame[1].abs());
        let gain = if limited && peak > CEILING { f64::from(CEILING / peak) } else { 1.0 };
        while self.lows.back().is_some_and(|l| l.1 >= gain) {
            self.lows.pop_back();
        }
        self.lows.push_back((self.pushed, gain));
        self.queue.push_back(frame);
        self.pushed += 1;
    }

    pub fn pop(&mut self) -> Option<Frame> {
        let frame = self.queue.pop_front()?;
        let low = self.lows.front().map_or(1.0, |l| l.1);
        if self.lows.front().is_some_and(|l| l.0 == self.popped) {
            self.lows.pop_front();
        }
        self.level = low.min(self.level + (1.0 - self.level) * self.release);
        if self.popped == 0 {
            // Se si parte già forte non c'è un prima in cui scendere piano.
            self.recent.iter_mut().for_each(|g| *g = self.level);
        }
        self.popped += 1;
        if self.level > 0.99999 {
            self.level = 1.0;
        }
        self.recent.pop_front();
        self.recent.push_back(self.level);
        if self.level == 1.0 && self.recent.iter().all(|&g| g == 1.0) {
            return Some(frame);
        }
        // La media rende dolce la discesa e arriva in fondo proprio sul picco.
        let gain = (self.recent.iter().sum::<f64>() / self.recent.len() as f64) as f32;
        Some(frame.map(|v| v * gain))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(input: &[f32], limited: bool) -> Vec<f32> {
        let mut limiter = Limiter::new(8000);
        let mut out = Vec::new();
        for &v in input {
            limiter.push([v; 2], limited);
            if !limiter.hungry() {
                out.extend(limiter.pop().map(|f| f[0]));
            }
        }
        out.extend(std::iter::from_fn(|| limiter.pop()).map(|f| f[0]));
        out
    }

    #[test]
    fn nessun_picco_supera_il_limite() {
        let input: Vec<f32> = (0..24_000).map(|i| (i as f32 * 0.3).sin() * if i % 12_000 < 300 { 1.9 } else { 0.5 }).collect();
        let out = run(&input, true);
        assert_eq!(out.len(), input.len());
        assert!(out.iter().all(|v| v.abs() <= CEILING + 1e-5));
        // Lontano dai picchi il suono non cambia.
        assert_eq!(out[11_800..11_900], input[11_800..11_900]);
    }

    #[test]
    fn un_brano_solo_passa_intatto() {
        let input: Vec<f32> = (0..2000).map(|i| (i as f32 * 0.3).sin()).collect();
        assert_eq!(run(&input, false), input);
    }
}
