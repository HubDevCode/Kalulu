//! Kalulu senza la sua finestra: il motore gira in un thread suo e chi disegna sta fuori, in un'altra lingua. Verso
//! fuori vanno le proprietà che cambiano, in JSON (`Player.playing` → `true`); da fuori arrivano proprietà e comandi.
//! Le immagini viaggiano a parte: nel JSON c'è un numero, con cui le si chiede a [`picture`]; 0 se non c'è.

use crate::App;
use serde_json::Value;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{EventLoopProxy, Platform, WindowAdapter};
use slint::private_unstable_api::re_exports::ChangeTracker;
use slint::{Color, ComponentHandle, EventLoopError, Image, Model, ModelRc, PlatformError, SharedString, StyledText, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// Come una cosa di Slint diventa JSON, e come ne torna. Ciò che manca o non si capisce vale quanto da vuoto.
trait Speak: Sized {
    fn speak(&self) -> Value;
    fn hear(v: &Value) -> Self;
}

impl Speak for bool {
    fn speak(&self) -> Value {
        (*self).into()
    }
    fn hear(v: &Value) -> Self {
        v.as_bool().unwrap_or_else(|| v.as_f64().is_some_and(|n| n != 0.0))
    }
}

impl Speak for i32 {
    fn speak(&self) -> Value {
        (*self).into()
    }
    fn hear(v: &Value) -> Self {
        v.as_i64().map(|n| n as i32).or_else(|| v.as_f64().map(|n| n as i32)).unwrap_or_default()
    }
}

impl Speak for f32 {
    fn speak(&self) -> Value {
        // Da `f32` a `f64` verrebbero fuori cifre che non dicono niente.
        serde_json::Number::from_f64((f64::from(*self) * 1e5).round() / 1e5).map_or(0.into(), Value::Number)
    }
    fn hear(v: &Value) -> Self {
        v.as_f64().unwrap_or_default() as f32
    }
}

impl Speak for SharedString {
    fn speak(&self) -> Value {
        self.as_str().into()
    }
    fn hear(v: &Value) -> Self {
        v.as_str().unwrap_or_default().into()
    }
}

impl Speak for StyledText {
    fn speak(&self) -> Value {
        i_slint_core::styled_text::get_raw_text(self).as_ref().into()
    }
    fn hear(v: &Value) -> Self {
        Self::from_plain_text(v.as_str().unwrap_or_default())
    }
}

/// `0xAARRGGBB`.
impl Speak for Color {
    fn speak(&self) -> Value {
        self.as_argb_encoded().into()
    }
    fn hear(v: &Value) -> Self {
        Self::from_argb_encoded(v.as_u64().unwrap_or_default() as u32)
    }
}

impl<T: Speak + Clone + 'static> Speak for ModelRc<T> {
    fn speak(&self) -> Value {
        // Così si viene richiamati anche quando cambia una riga sola.
        let tracker = self.model_tracker();
        tracker.track_row_count_changes();
        let all = (0..self.row_count()).filter_map(|i| {
            tracker.track_row_data_changes(i);
            Some(self.row_data(i)?.speak())
        });
        Value::Array(all.collect())
    }
    fn hear(v: &Value) -> Self {
        Self::new(VecModel::from(v.as_array().map(|all| all.iter().map(T::hear).collect::<Vec<_>>()).unwrap_or_default()))
    }
}

/// Un'immagine fuori da Slint: tre o quattro byte per punto.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub channels: u32,
    pub bytes: Vec<u8>,
}

static NUMBER: AtomicU64 = AtomicU64::new(1);
/// Le immagini che si vedono adesso, col loro numero.
static PICTURES: Mutex<Option<HashMap<u64, std::sync::Arc<Picture>>>> = Mutex::new(None);
thread_local!(static FRESH: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) });

fn pictures<T>(job: impl FnOnce(&mut HashMap<u64, std::sync::Arc<Picture>>) -> T) -> T {
    job(PICTURES.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

/// L'immagine con quel numero, se si vede ancora. Va bene da ogni thread.
pub fn picture(number: u64) -> Option<std::sync::Arc<Picture>> {
    pictures(|all| all.get(&number).cloned())
}

impl Speak for Image {
    fn speak(&self) -> Value {
        let size = self.size();
        if size.width == 0 || size.height == 0 {
            return 0.into();
        }
        let picture = if let Some(p) = self.to_rgb8() {
            Picture { width: p.width(), height: p.height(), channels: 3, bytes: p.as_bytes().to_vec() }
        } else if let Some(p) = self.to_rgba8_premultiplied() {
            Picture { width: p.width(), height: p.height(), channels: 4, bytes: p.as_bytes().to_vec() }
        } else {
            return 0.into();
        };
        let number = NUMBER.fetch_add(1, Relaxed);
        pictures(|all| all.insert(number, std::sync::Arc::new(picture)));
        FRESH.with_borrow_mut(|all| all.push(number));
        number.into()
    }
    fn hear(_: &Value) -> Self {
        Self::default()
    }
}

/// Una copertina alla misura chiesta, dal disco o dalla rete. Aspetta: mai dal thread della grafica.
pub fn cover(url: &str, side: u32) -> Option<Picture> {
    let pixels = crate::covers::pixels(&crate::engine::cover_folder(), url, side)?;
    Some(Picture { width: pixels.width(), height: pixels.height(), channels: 3, bytes: pixels.as_bytes().to_vec() })
}

fn part<T: Speak>(all: &[Value], at: usize) -> T {
    T::hear(all.get(at).unwrap_or(&Value::Null))
}

/// Racconta il valore di adesso, e poi ogni volta che cambia.
fn follow(app: &App, name: &'static str, told: fn(&'static str, &str), read: fn(&App) -> Value) -> ChangeTracker {
    let (tracker, held) = (ChangeTracker::default(), RefCell::new(Vec::new()));
    tracker.init_delayed(
        app.as_weak(),
        move |app| {
            let Some(app) = app.upgrade() else { return String::new() };
            FRESH.take();
            let text = read(&app).to_string();
            // Quelle di prima non si vedono più. Chi le sta ancora disegnando ne ha una copia.
            let old = held.replace(FRESH.take());
            if !old.is_empty() {
                pictures(|all| old.iter().for_each(|number| drop(all.remove(number))));
            }
            text
        },
        move |_, text: &String| told(name, text),
    );
    tracker
}

include!(concat!(env!("OUT_DIR"), "/ponte.rs"));

type Job = Box<dyn FnOnce() + Send>;

struct Windowless {
    window: Rc<MinimalSoftwareWindow>,
    jobs: Sender<Job>,
}

struct Proxy(Sender<Job>);

static OVER: AtomicBool = AtomicBool::new(false);
static JOBS: Mutex<Option<Sender<Job>>> = Mutex::new(None);
thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

impl EventLoopProxy for Proxy {
    fn quit_event_loop(&self) -> Result<(), EventLoopError> {
        OVER.store(true, Relaxed);
        self.0.send(Box::new(|| {})).map_err(|_| EventLoopError::EventLoopTerminated)
    }
    fn invoke_from_event_loop(&self, job: Job) -> Result<(), EventLoopError> {
        self.0.send(job).map_err(|_| EventLoopError::EventLoopTerminated)
    }
}

impl Platform for Windowless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.window.clone())
    }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(Proxy(self.jobs.clone())))
    }
}

/// Il motore fa qualcosa appena può.
fn post(job: impl FnOnce(&App) + Send + 'static) {
    let jobs = JOBS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(jobs) = jobs.as_ref() {
        jobs.send(Box::new(move || {
            // Fuori dal prestito: un comando può farne partire un altro.
            if let Some(app) = APP.with_borrow(|app| app.as_ref().map(App::clone_strong)) {
                job(&app);
            }
        }))
        .ok();
    }
}

/// Cambia una proprietà: `Nav.expanded`, `true`.
pub fn change(name: &str, value: &str) {
    let (name, value) = (name.to_owned(), serde_json::from_str(value).unwrap_or(Value::Null));
    post(move |app| {
        if !set(app, &name, &value) {
            eprintln!("ponte: {name} non si può cambiare");
        }
    });
}

/// Esegue un comando: `Player.seek`, `[0.5]`. Ciò che restituisce arriva a `answer`, dal thread del motore.
pub fn order(name: &str, values: &str, answer: impl FnOnce(&str) + Send + 'static) {
    let (name, values) = (name.to_owned(), serde_json::from_str::<Vec<Value>>(values).unwrap_or_default());
    post(move |app| match call(app, &name, &values) {
        Some(value) => answer(&value.to_string()),
        None => {
            eprintln!("ponte: {name} non esiste");
            answer("null");
        }
    });
}

/// L'app si vede o no.
pub fn seen(now: bool) {
    post(move |_| crate::engine::seen(now));
}

/// Il sistema è allo scuro o no.
pub fn dark(on: bool) {
    post(move |app| app.global::<crate::Look>().invoke_system_changed(on));
}

/// Salva tutto: chi ospita Kalulu può chiuderlo senza avvisare.
pub fn save() {
    post(|_| crate::engine::keep());
}

fn wait(jobs: &Receiver<Job>) {
    let most = Duration::from_secs(1);
    let wait = slint::platform::duration_until_next_timer_update().unwrap_or(most).min(most);
    match jobs.recv_timeout(wait) {
        Ok(job) => {
            job();
            // Ciò che è già arrivato si fa insieme: chi disegna riceve un cambiamento solo.
            for _ in 0..64 {
                let Ok(job) = jobs.try_recv() else { break };
                job();
            }
        }
        Err(RecvTimeoutError::Timeout) => {}
        Err(RecvTimeoutError::Disconnected) => OVER.store(true, Relaxed),
    }
    slint::platform::update_timers_and_animations();
}

/// Accende il motore e resta finché non si chiude. `home` è dove tenere le cose, `cache` ciò che si può perdere: vanno
/// bene anche da dove ci si trova, perché su iPhone la cartella dell'app cambia nome a ogni aggiornamento.
/// `told` riceve ogni proprietà, la prima volta e quando cambia. Una volta sola per processo.
pub fn run(home: &Path, cache: &Path, dark: bool, told: fn(&'static str, &str)) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(home)?;
    std::fs::create_dir_all(cache)?;
    // SAFETY: è la prima cosa che si fa, non c'è ancora nessun altro thread di Kalulu.
    unsafe {
        for (name, folder) in [("HOME", home), ("XDG_CONFIG_HOME", home), ("XDG_DATA_HOME", home), ("XDG_CACHE_HOME", cache), ("TMPDIR", cache)] {
            std::env::set_var(name, folder);
        }
        std::env::set_var("HOSTNAME", kalulu_phone::ask("model", ""));
    }
    let (sender, jobs) = channel();
    JOBS.lock().unwrap_or_else(PoisonError::into_inner).replace(sender.clone());
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    slint::platform::set_platform(Box::new(Windowless { window, jobs: sender })).map_err(|e| e.to_string())?;
    crate::theme::set_system_dark(dark);
    let app = crate::open()?;
    app.on_copy_text(|text| {
        kalulu_phone::ask("copy", &text);
    });
    APP.set(Some(app.clone_strong()));
    slint::platform::update_timers_and_animations();
    let trackers = watch(&app, told);
    // Il primo giro racconta tutto.
    slint::platform::update_timers_and_animations();
    told("ready", "true");
    while !OVER.load(Relaxed) {
        wait(&jobs);
    }
    drop(trackers);
    crate::close();
    APP.set(None);
    Ok(())
}
