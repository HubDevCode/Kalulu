//! L'orologio: il nostro, in microsecondi, e quanto è lontano da quello del server.
//! Portato da Meld 1.1.0, `cast/sendspin/SendspinClock.kt` (GPL-3.0).

use std::sync::LazyLock;
use std::time::{Duration, Instant};

static START: LazyLock<Instant> = LazyLock::new(Instant::now);

/// Microsecondi da quando Kalulu è aperto. Va solo avanti.
pub fn now_us() -> i64 {
    START.elapsed().as_micros() as i64
}

/// Dorme fino a quell'istante, o niente se è già passato.
pub fn sleep_until(at: i64) {
    std::thread::sleep(Duration::from_micros((at - now_us()).max(0) as u64));
}

const DRIFT_NOISE: f64 = 1e-11;
const FORGET: f64 = 2.0;
const CUTOFF: f64 = 3.0;
const MIN_SAMPLES: u32 = 100;
const SIGNIFICANT: f64 = 2.0;
const ERROR_SCALE: f64 = 0.5;

/// Il filtro di Kalman della sezione 9.1 del protocollo: distanza fra i due orologi e quanto cambia nel tempo.
#[derive(Default)]
pub struct TimeFilter {
    offset: f64,
    drift: f64,
    offset_variance: f64,
    covariance: f64,
    drift_variance: f64,
    last: i64,
    count: u32,
    uses_drift: bool,
}

impl TimeFilter {
    pub fn is_ready(&self) -> bool {
        self.count > 0
    }

    pub fn update(&mut self, measured: i64, max_error: i64, at: i64) {
        if (self.count > 0 && at <= self.last) || max_error <= 0 {
            return;
        }
        let dt = (at - self.last) as f64;
        self.last = at;
        let measured = measured as f64;
        let noise = (ERROR_SCALE * max_error as f64).powi(2);
        if self.count < 2 {
            if self.count == 1 {
                self.drift = (measured - self.offset) / dt;
                self.drift_variance = (self.offset_variance + noise) / (dt * dt);
            }
            self.offset = measured;
            self.offset_variance = noise;
            self.count += 1;
            return;
        }
        let predicted = self.offset + self.drift * dt;
        let mut oo = self.offset_variance + 2.0 * self.covariance * dt + self.drift_variance * dt * dt;
        let mut od = self.covariance + self.drift_variance * dt;
        let mut dd = self.drift_variance + DRIFT_NOISE * DRIFT_NOISE * dt;
        let residual = measured - predicted;
        if self.count < MIN_SAMPLES {
            self.count += 1;
        } else if residual.abs() > CUTOFF * max_error as f64 {
            // L'orologio ha fatto un salto: si dimentica in fretta quello di prima.
            oo *= FORGET * FORGET;
            od *= FORGET * FORGET;
            dd *= FORGET * FORGET;
        }
        let (offset_gain, drift_gain) = (oo / (oo + noise), od / (oo + noise));
        self.offset = predicted + offset_gain * residual;
        self.drift += drift_gain * residual;
        self.offset_variance = oo - offset_gain * oo;
        self.covariance = od - drift_gain * oo;
        self.drift_variance = dd - drift_gain * od;
        self.uses_drift = self.drift.powi(2) > SIGNIFICANT * SIGNIFICANT * self.drift_variance;
    }

    /// Un istante nostro con l'orologio del server.
    pub fn server_time(&self, ours: i64) -> i64 {
        let drift = if self.uses_drift { self.drift * (ours - self.last) as f64 } else { 0.0 };
        ours + (self.offset + drift).round() as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segue_un_orologio_che_corre() {
        let mut filter = TimeFilter::default();
        assert!(!filter.is_ready());
        // Avanti di un'ora, e più veloce di 50 milionesimi.
        let there = |t: i64| t + 3_600_000_000 + t / 20_000;
        for n in 1..200i64 {
            let at = n * 1_000_000;
            let wrong = if n % 2 == 0 { 150 } else { -150 };
            filter.update(there(at) - at + wrong, 400, at);
        }
        let at = 201_000_000;
        assert!((filter.server_time(at) - there(at)).abs() < 200, "{}", filter.server_time(at) - there(at));
    }
}
