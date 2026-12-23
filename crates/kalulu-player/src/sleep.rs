//! Timer di spegnimento.

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

const FADE: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Until {
    /// Dopo tanti millisecondi; `finish_song` lascia finire il brano.
    Time {
        ms: u64,
        finish_song: bool,
    },
    EndOfSong,
    /// Fine dei brani scelti: i consigli aggiunti dopo non contano.
    EndOfQueue,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SleepTimer {
    pub until: Until,
    pub fade: bool,
    started: Instant,
}

/// Cosa deve fare il player adesso.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Action {
    pub gain: f32,
    pub pause: bool,
    /// Fermarsi alla fine di questo brano.
    pub stop_at_end: bool,
    /// Quanto manca, se si sa.
    pub remaining: Option<Duration>,
}

impl SleepTimer {
    pub fn new(until: Until, fade: bool, now: Instant) -> Self {
        Self {
            until,
            fade,
            started: now,
        }
    }

    /// `song_left` è quanto manca al brano, `last` se è l'ultimo della coda.
    pub fn check(&self, now: Instant, song_left: Option<Duration>, last: bool) -> Action {
        let at_song_end = |total: Duration| Action {
            gain: self.gain(song_left, total),
            pause: false,
            stop_at_end: true,
            remaining: song_left,
        };
        match self.until {
            Until::Time { ms, finish_song } => {
                let total = Duration::from_millis(ms);
                let left = total.saturating_sub(now - self.started);
                match (left.is_zero(), finish_song) {
                    (true, true) => at_song_end(FADE),
                    (true, false) => Action {
                        gain: 0.0,
                        pause: true,
                        stop_at_end: false,
                        remaining: Some(left),
                    },
                    (false, _) => Action {
                        gain: if finish_song {
                            1.0
                        } else {
                            self.gain(Some(left), total)
                        },
                        pause: false,
                        stop_at_end: false,
                        remaining: Some(left),
                    },
                }
            }
            Until::EndOfSong => at_song_end(FADE),
            Until::EndOfQueue if last => at_song_end(FADE),
            Until::EndOfQueue => Action {
                gain: 1.0,
                pause: false,
                stop_at_end: false,
                remaining: None,
            },
        }
    }

    fn gain(&self, left: Option<Duration>, total: Duration) -> f32 {
        let Some(left) = left.filter(|_| self.fade) else {
            return 1.0;
        };
        (left.as_secs_f32() / FADE.min(total).as_secs_f32().max(0.001)).min(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn a_tempo_con_sfumatura() {
        let t = Instant::now();
        let timer = SleepTimer::new(
            Until::Time {
                ms: 600_000,
                finish_song: false,
            },
            true,
            t,
        );
        assert_eq!(timer.check(t + secs(100), None, false).gain, 1.0);
        assert!((timer.check(t + secs(570), None, false).gain - 0.5).abs() < 1e-3);
        assert!(timer.check(t + secs(600), None, false).pause);
        let finish = SleepTimer::new(
            Until::Time {
                ms: 600_000,
                finish_song: true,
            },
            true,
            t,
        );
        assert_eq!(
            finish.check(t + secs(599), Some(secs(200)), false).gain,
            1.0
        );
        let end = finish.check(t + secs(700), Some(secs(15)), false);
        assert!(end.stop_at_end && !end.pause && (end.gain - 0.25).abs() < 1e-3);
    }

    #[test]
    fn a_fine_brano_e_a_fine_coda() {
        let t = Instant::now();
        assert!(
            SleepTimer::new(Until::EndOfSong, false, t)
                .check(t, Some(secs(9)), false)
                .stop_at_end
        );
        let queue = SleepTimer::new(Until::EndOfQueue, false, t);
        assert!(!queue.check(t, Some(secs(9)), false).stop_at_end);
        assert!(queue.check(t, Some(secs(9)), true).stop_at_end);
    }
}
