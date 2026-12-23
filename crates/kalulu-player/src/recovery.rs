//! Quando riprovare e quando arrendersi, con le regole di Meld. Il tempo arriva da fuori, così si può provare.

use std::collections::HashSet;
use std::time::{Duration, Instant};

const ATTEMPTS: u32 = 3;
const WINDOW: Duration = Duration::from_secs(30);
/// Ascolto senza problemi dopo cui i tentativi tornano da capo.
const HEALTHY_MS: u64 = 30_000;
const MAX_SKIPS: u32 = 3;
const NETWORK_LIMIT: Duration = Duration::from_secs(120);

#[derive(Default)]
pub struct Recovery {
    attempts: u32,
    first: Option<Instant>,
    /// Profili che per questo brano non hanno funzionato.
    pub excluded: HashSet<String>,
    skips: u32,
    /// Da dove si conta l'ascolto senza problemi.
    healthy_from: Option<u64>,
    network: Option<Network>,
}

struct Network {
    since: Instant,
    delay: Duration,
    next: Instant,
}

impl Recovery {
    /// Un brano nuovo: si riparte da capo, ma i salti di fila restano contati.
    pub fn new_song(&mut self) {
        *self = Self {
            skips: self.skips,
            ..Default::default()
        };
    }

    /// Vero se si può riaprire il brano dallo stesso punto.
    pub fn may_retry(&mut self, now: Instant) -> bool {
        if *self.first.get_or_insert(now) + WINDOW < now || self.attempts >= ATTEMPTS {
            return false;
        }
        self.attempts += 1;
        self.healthy_from = None;
        true
    }

    /// Vero se si può passare al prossimo invece di fermarsi.
    pub fn may_skip(&mut self) -> bool {
        self.skips += 1;
        self.skips <= MAX_SKIPS
    }

    pub fn progress(&mut self, position_ms: u64) {
        let from = *self.healthy_from.get_or_insert(position_ms);
        if position_ms < from {
            self.healthy_from = Some(position_ms);
        } else if position_ms - from >= HEALTHY_MS {
            let excluded = std::mem::take(&mut self.excluded);
            *self = Self {
                excluded,
                healthy_from: Some(position_ms),
                ..Default::default()
            };
        }
        self.network = None;
    }

    /// La rete è caduta. Dà quando riprovare, o `None` se è passato troppo tempo.
    pub fn network_retry(&mut self, now: Instant) -> Option<Instant> {
        let state = self.network.get_or_insert(Network {
            since: now,
            delay: Duration::from_secs(1),
            next: now,
        });
        if now - state.since >= NETWORK_LIMIT {
            self.network = None;
            return None;
        }
        state.next = now + state.delay;
        state.delay = (state.delay * 2).min(Duration::from_secs(10));
        Some(state.next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn tre_tentativi_e_poi_basta() {
        let (mut r, t) = (Recovery::default(), Instant::now());
        assert!(r.may_retry(t) && r.may_retry(t + secs(5)) && r.may_retry(t + secs(10)));
        assert!(!r.may_retry(t + secs(11)));
        // Trenta secondi di ascolto danno di nuovo fiducia.
        r.progress(10_000);
        r.progress(39_000);
        assert!(!r.may_retry(t + secs(11)));
        r.progress(5000);
        r.progress(35_000);
        assert!(r.may_retry(t + secs(80)));
        // Passata la finestra non si riprova.
        assert!(!r.may_retry(t + secs(120)));
    }

    #[test]
    fn salta_al_massimo_tre_brani_di_fila() {
        let mut r = Recovery::default();
        for _ in 0..3 {
            assert!(r.may_skip());
            r.new_song();
        }
        assert!(!r.may_skip());
        r.progress(0);
        r.progress(30_000);
        assert!(r.may_skip());
    }

    #[test]
    fn la_rete_si_riprova_sempre_piu_piano() {
        let (mut r, t) = (Recovery::default(), Instant::now());
        let mut now = t;
        let mut waits = Vec::new();
        while let Some(next) = r.network_retry(now) {
            waits.push((next - now).as_secs());
            now = next;
        }
        assert_eq!(waits[..6], [1, 2, 4, 8, 10, 10]);
        assert!(now - t >= secs(120) && now - t < secs(131));
    }
}
