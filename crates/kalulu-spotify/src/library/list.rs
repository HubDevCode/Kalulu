//! Una lista che arriva a pagine e che si può cambiare mentre si aspetta la conferma di Spotify.

use crate::model::{Page, Result};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

#[derive(Debug, Clone, PartialEq)]
pub struct ListState<T> {
    pub items: Vec<T>,
    pub total: Option<u32>,
    pub loading: bool,
    pub complete: bool,
    pub error: Option<crate::model::Error>,
}

impl<T> Default for ListState<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            total: None,
            loading: false,
            complete: false,
            error: None,
        }
    }
}

struct Gate {
    busy: bool,
    /// Modifiche non ancora confermate: finché ce ne sono, rileggere darebbe la lista vecchia.
    held: u32,
    next: Option<u32>,
}

type Fetch<T> = Box<dyn Fn(u32) -> Result<Page<T>> + Send + Sync>;
pub type Notify = Arc<dyn Fn() + Send + Sync>;

pub struct List<T> {
    fetch: Fetch<T>,
    state: Mutex<Arc<ListState<T>>>,
    gate: Mutex<Gate>,
    free: Condvar,
    changed: Notify,
}

impl<T: Clone> List<T> {
    pub(crate) fn new(changed: Notify, fetch: Fetch<T>) -> Self {
        let gate = Mutex::new(Gate {
            busy: false,
            held: 0,
            next: Some(0),
        });
        Self {
            fetch,
            state: Mutex::default(),
            gate,
            free: Condvar::new(),
            changed,
        }
    }

    pub fn state(&self) -> Arc<ListState<T>> {
        self.state.lock().unwrap().clone()
    }

    fn set(&self, change: impl FnOnce(&mut ListState<T>)) {
        change(Arc::make_mut(&mut self.state.lock().unwrap()));
        (self.changed)();
    }

    fn enter(&self) -> MutexGuard<'_, Gate> {
        let mut gate = self
            .free
            .wait_while(self.gate.lock().unwrap(), |g| g.busy || g.held > 0)
            .unwrap();
        gate.busy = true;
        gate
    }

    fn leave(&self, next: Option<Option<u32>>) {
        let mut gate = self.gate.lock().unwrap();
        gate.busy = false;
        if let Some(next) = next {
            gate.next = next;
        }
        self.free.notify_all();
    }

    /// Carica la pagina dopo e aspetta che arrivi. Falso se non ce n'erano.
    pub fn load_more(&self) -> Result<bool> {
        let gate = self.enter();
        let offset = gate.next;
        drop(gate);
        let Some(offset) = offset else {
            self.leave(None);
            return Ok(false);
        };
        self.set(|s| (s.loading, s.error) = (true, None));
        match (self.fetch)(offset) {
            Ok(page) => {
                self.leave(Some(page.next));
                self.set(|s| {
                    s.items.extend(page.items);
                    s.total = page.total.or(s.total);
                    (s.loading, s.complete) = (false, page.next.is_none());
                });
                Ok(true)
            }
            Err(error) => {
                self.leave(None);
                self.set(|s| (s.loading, s.error) = (false, Some(error.clone())));
                Err(error)
            }
        }
    }

    pub fn load_all(&self) -> Result<Vec<T>> {
        while self.load_more()? {}
        Ok(self.state().items.clone())
    }

    /// Rilegge da capo; con `all` tutte le pagine, sennò solo la prima.
    pub fn refresh(&self, all: bool) -> Result<()> {
        drop(self.enter());
        self.set(|s| (s.loading, s.error) = (true, None));
        let read = || -> Result<(Vec<T>, Page<T>)> {
            let mut page = (self.fetch)(0)?;
            let mut items = std::mem::take(&mut page.items);
            while let Some(next) = page.next.filter(|_| all) {
                page = (self.fetch)(next)?;
                items.append(&mut page.items);
            }
            Ok((items, page))
        };
        match read() {
            Ok((items, page)) => {
                self.leave(Some(page.next));
                let complete = page.next.is_none();
                self.set(|s| {
                    *s = ListState {
                        items,
                        total: page.total,
                        complete,
                        ..Default::default()
                    }
                });
                Ok(())
            }
            Err(error) => {
                self.leave(None);
                self.set(|s| (s.loading, s.error) = (false, Some(error.clone())));
                Err(error)
            }
        }
    }

    /// Cambia i brani già letti. `appended` conta quelli aggiunti in fondo, oltre la parte letta.
    pub(crate) fn edit(&self, appended: i64, change: impl FnOnce(&mut Vec<T>)) {
        let mut gate = self
            .free
            .wait_while(self.gate.lock().unwrap(), |g| g.busy)
            .unwrap();
        let state = self.state();
        if state.items.is_empty() && !state.complete {
            return;
        }
        let shift = |n: u32, by: i64| (i64::from(n) + by).max(0) as u32;
        self.set(|s| {
            let before = s.items.len();
            change(&mut s.items);
            let added = s.items.len() as i64 - before as i64;
            gate.next = gate.next.map(|n| shift(n, added));
            s.total = s.total.map(|t| shift(t, added + appended));
        });
    }

    pub(crate) fn hold(&self) {
        self.gate.lock().unwrap().held += 1;
    }

    pub(crate) fn release(&self) {
        self.gate.lock().unwrap().held -= 1;
        self.free.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Error;

    #[test]
    fn carica_cambia_e_rilegge() {
        let fail = Arc::new(Mutex::new(false));
        let failing = fail.clone();
        let list = List::new(
            Arc::new(|| {}),
            Box::new(move |at| {
                if *failing.lock().unwrap() {
                    return Err(Error::Unavailable(503));
                }
                let end = (at + 3).min(7);
                Ok(Page {
                    items: (at..end).collect(),
                    total: Some(7),
                    next: (end < 7).then_some(end),
                })
            }),
        );
        assert!(list.load_more().unwrap());
        *fail.lock().unwrap() = true;
        assert!(list.load_more().is_err());
        assert_eq!(
            (list.state().items.len(), list.state().error.is_some()),
            (3, true)
        );
        *fail.lock().unwrap() = false;
        // Tolto un brano, la pagina dopo comincia un posto prima.
        list.edit(0, |items| items.retain(|i| *i != 0));
        assert_eq!(list.state().total, Some(6));
        assert_eq!(list.load_all().unwrap(), [1, 2, 2, 3, 4, 5, 6]);
        assert!(!list.load_more().unwrap());
        list.refresh(true).unwrap();
        assert_eq!(list.state().items, (0..7).collect::<Vec<_>>());
    }
}
