//! Memoria di quali client stanno sbagliando (`ClientHealthTracker.kt`).

use crate::catalog::Hints;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// La richiesta al player non è andata.
    Request,
    /// YouTube dice che il brano non si può riprodurre.
    Playability,
    Token,
    /// 403 sull'audio.
    Forbidden,
    /// L'audio si è interrotto.
    Media,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Normal,
    Explicit,
    Kids,
    AgeRestricted,
    Live,
    Upload,
}

/// Un client può fallire su un tipo di brano e andare bene sugli altri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Scope {
    pub kind: Kind,
    pub authenticated: bool,
}

impl Scope {
    pub fn of(hints: &Hints, authenticated: bool) -> Self {
        let kind = match () {
            _ if hints.uploaded => Kind::Upload,
            _ if hints.live => Kind::Live,
            _ if hints.age_restricted => Kind::AgeRestricted,
            _ if hints.kids => Kind::Kids,
            _ if hints.explicit => Kind::Explicit,
            _ => Kind::Normal,
        };
        Self {
            kind,
            authenticated,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    failures: i32,
    cooldown_until: Option<Instant>,
    last: Instant,
}

const MEMORY: Duration = Duration::from_secs(10 * 60);
const FORBIDDEN_COOLDOWN: Duration = Duration::from_secs(10 * 60);
const COOLDOWN: Duration = Duration::from_secs(2 * 60);

#[derive(Debug, Default)]
pub struct Health(Mutex<HashMap<(&'static str, Option<Scope>), Entry>>);

impl Health {
    /// Quanto togliere al punteggio: 18 per errore di fila (fino a 5), 1000 se è a riposo.
    pub fn adjustment(&self, id: &'static str, scope: Scope) -> i32 {
        self.adjustment_at(id, scope, Instant::now())
    }

    fn adjustment_at(&self, id: &'static str, scope: Scope, now: Instant) -> i32 {
        let map = self.0.lock().unwrap();
        [None, Some(scope)]
            .iter()
            .filter_map(|s| map.get(&(id, *s)))
            .filter(|e| now.duration_since(e.last) < MEMORY)
            .map(|e| {
                let resting = e.cooldown_until.is_some_and(|until| until > now);
                -e.failures.min(5) * 18 - if resting { 1000 } else { 0 }
            })
            .sum()
    }

    pub fn success(&self, id: &'static str, scope: Option<Scope>) {
        self.0.lock().unwrap().remove(&(id, scope));
    }

    pub fn failure(&self, id: &'static str, why: Failure, scope: Option<Scope>) {
        self.failure_at(id, why, scope, Instant::now());
    }

    fn failure_at(&self, id: &'static str, why: Failure, scope: Option<Scope>, now: Instant) {
        let mut map = self.0.lock().unwrap();
        let before = map
            .get(&(id, scope))
            .filter(|e| now.duration_since(e.last) < MEMORY);
        let failures = before.map_or(0, |e| e.failures) + 1;
        let rest = match why {
            Failure::Forbidden => Some(FORBIDDEN_COOLDOWN),
            _ if failures >= 2 => Some(COOLDOWN),
            _ => None,
        };
        map.insert(
            (id, scope),
            Entry {
                failures,
                cooldown_until: rest.map(|d| now + d),
                last: now,
            },
        );
    }

    /// Da chiamare quando cambia la rete: gli errori di prima non contano più.
    pub fn clear(&self) {
        self.0.lock().unwrap().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCOPE: Scope = Scope {
        kind: Kind::Normal,
        authenticated: false,
    };

    #[test]
    fn il_riposo_comincia_al_secondo_errore_o_subito_con_403() {
        let health = Health::default();
        let now = Instant::now();
        health.failure_at("A", Failure::Media, Some(SCOPE), now);
        assert_eq!(health.adjustment_at("A", SCOPE, now), -18);
        health.failure_at("A", Failure::Media, Some(SCOPE), now);
        assert_eq!(health.adjustment_at("A", SCOPE, now), -1036);
        assert_eq!(health.adjustment_at("A", SCOPE, now + COOLDOWN), -36);
        health.failure_at("B", Failure::Forbidden, None, now);
        assert_eq!(health.adjustment_at("B", SCOPE, now), -1018);
        assert_eq!(health.adjustment_at("B", SCOPE, now + MEMORY), 0);
    }

    #[test]
    fn gli_errori_valgono_solo_per_quel_tipo_di_brano() {
        let health = Health::default();
        health.failure(
            "A",
            Failure::Media,
            Some(Scope {
                kind: Kind::Kids,
                authenticated: false,
            }),
        );
        assert_eq!(health.adjustment("A", SCOPE), 0);
        health.failure("A", Failure::Media, Some(SCOPE));
        health.success("A", Some(SCOPE));
        assert_eq!(health.adjustment("A", SCOPE), 0);
    }
}
