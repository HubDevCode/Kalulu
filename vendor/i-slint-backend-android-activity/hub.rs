// Kalulu: added to Slint's backend. SPDX-License-Identifier: GPL-3.0-only

//! Keeps the interface alive when Android closes its window.
//!
//! `android_main` runs once per activity and Android's UI thread waits for it to return, so an event loop
//! living there dies with the activity. Here the loop has a thread of its own: each `android_main` only
//! hands over what its activity says, one event at a time, and waits until it has been dealt with, which is
//! what Android expects when it takes a window away.

use crate::android_activity::{AndroidApp, MainEvent, PollEvent};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

pub(crate) enum Order {
    Attach(AndroidApp),
    Event(*const PollEvent<'static>, AndroidApp),
}

// SAFETY: the pointer is only read while its owner waits in `hand`.
unsafe impl Send for Order {}

struct State {
    order: Option<Order>,
    /// The order was taken and dealt with.
    served: bool,
    woken: bool,
    refreshed: bool,
    /// The loop runs.
    listening: bool,
}

static STATE: Mutex<State> =
    Mutex::new(State { order: None, served: false, woken: false, refreshed: false, listening: false });
static FOR_LOOP: Condvar = Condvar::new();
static FOR_ACTIVITY: Condvar = Condvar::new();
/// One activity at a time: a new one can start before the old one has finished.
static TURN: Mutex<()> = Mutex::new(());

/// What `android_main` has to do. The first time `start` runs on a thread of its own, where it opens the
/// interface; afterwards the new activity shows the one already there. Returns when the activity is gone.
pub fn host(app: AndroidApp, start: impl FnOnce(AndroidApp) + Send + 'static) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::AcqRel) {
        hand(Order::Attach(app.clone()));
    } else {
        let app = app.clone();
        std::thread::Builder::new()
            .name("interfaccia".into())
            .stack_size(8 << 20)
            .spawn(move || {
                // Without the interface the activities would wait forever.
                struct Last;
                impl Drop for Last {
                    fn drop(&mut self) {
                        std::process::exit(1);
                    }
                }
                let _last = Last;
                start(app);
            })
            .expect("no thread for the interface");
    }
    // Until the loop runs Android's UI thread stays where it is, as it does when the interface opens in
    // `android_main`.
    let mut state = STATE.lock().unwrap();
    while !state.listening {
        state = FOR_ACTIVITY.wait(state).unwrap();
    }
    drop(state);
    let mut gone = false;
    while !gone {
        app.poll_events(None, |event| {
            gone |= matches!(event, PollEvent::Main(MainEvent::Destroy));
            hand(Order::Event((&raw const event).cast(), app.clone()));
        });
    }
}

fn hand(order: Order) {
    let _turn = TURN.lock().unwrap();
    let mut state = STATE.lock().unwrap();
    state.order = Some(order);
    state.served = false;
    FOR_LOOP.notify_one();
    while !state.served {
        state = FOR_ACTIVITY.wait(state).unwrap();
    }
}

/// The next thing to do, and whether the display has refreshed since the last time.
pub(crate) fn next(timeout: Option<Duration>) -> (Option<Order>, bool) {
    let until = timeout.and_then(|t| Instant::now().checked_add(t));
    let mut state = STATE.lock().unwrap();
    if !state.listening {
        state.listening = true;
        FOR_ACTIVITY.notify_all();
    }
    while state.order.is_none() && !state.woken && !state.refreshed {
        match until {
            None => state = FOR_LOOP.wait(state).unwrap(),
            Some(until) => {
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                state = FOR_LOOP.wait_timeout(state, left).unwrap().0;
            }
        }
    }
    state.woken = false;
    (state.order.take(), core::mem::take(&mut state.refreshed))
}

pub(crate) fn served() {
    STATE.lock().unwrap().served = true;
    FOR_ACTIVITY.notify_all();
}

pub(crate) fn wake() {
    STATE.lock().unwrap().woken = true;
    FOR_LOOP.notify_one();
}

pub(crate) fn refresh() {
    STATE.lock().unwrap().refreshed = true;
    FOR_LOOP.notify_one();
}
