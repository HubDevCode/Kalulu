//! Kalulu vero, comandato da righe di testo, per misurare memoria e processore senza toccarlo a mano.
//! `echo "cerca 1 daft punk" | cargo run --example consumi`; lo guida `strumenti/consumi.py`.

use kalulu_app::*;
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, LogicalSize, Model, RenderingState};
use std::io::BufRead;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

static FRAMES: AtomicU64 = AtomicU64::new(0);

/// Un campionatore minuscolo: ogni due millesimi di secondo di processore scrive chi sta lavorando.
mod sampler {
    use super::*;
    use std::ffi::{c_int, c_void};
    pub const DEPTH: usize = 48;
    const ROOM: usize = 40_000;
    #[repr(C)]
    struct Action {
        handler: extern "C" fn(c_int),
        mask: [u64; 16],
        flags: c_int,
        restorer: usize,
    }
    #[repr(C)]
    struct Info([usize; 10]);
    unsafe extern "C" {
        fn backtrace(out: *mut *mut c_void, size: c_int) -> c_int;
        fn sigaction(signal: c_int, new: *const Action, old: *mut Action) -> c_int;
        fn setitimer(which: c_int, new: *const [i64; 4], old: *mut [i64; 4]) -> c_int;
        fn gettid() -> c_int;
        pub fn malloc_trim(pad: usize) -> c_int;
        fn mallinfo2() -> Info;
    }
    type Sample = [usize; DEPTH + 1];
    static BUFFER: std::sync::atomic::AtomicPtr<Sample> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());
    static COUNT: AtomicUsize = AtomicUsize::new(0);

    extern "C" fn tick(_: c_int) {
        let at = COUNT.fetch_add(1, Relaxed);
        let buffer = BUFFER.load(Relaxed);
        if at < ROOM && !buffer.is_null() {
            // Ogni segnale ha il suo posto: nessuno scrive in quello di un altro.
            unsafe {
                let sample = buffer.add(at).cast::<usize>();
                *sample = gettid() as usize;
                backtrace(sample.add(1).cast(), DEPTH as c_int);
            }
        }
    }

    pub fn start() {
        if BUFFER.load(Relaxed).is_null() {
            let room: &'static mut [Sample] = vec![[0; DEPTH + 1]; ROOM].leak();
            BUFFER.store(room.as_mut_ptr(), Relaxed);
            let mut warm = [std::ptr::null_mut(); 4];
            let action = Action { handler: tick, mask: [0; 16], flags: 0x1000_0000, restorer: 0 };
            unsafe {
                backtrace(warm.as_mut_ptr(), 4);
                sigaction(27, &action, std::ptr::null_mut());
            }
        }
        COUNT.store(0, Relaxed);
        unsafe { setitimer(2, &[0, 2000, 0, 2000], std::ptr::null_mut()) };
    }

    /// Scrive `mappe` e un campione per riga: il thread e gli indirizzi, dal più interno.
    pub fn stop(file: &str) {
        unsafe { setitimer(2, &[0; 4], std::ptr::null_mut()) };
        std::thread::sleep(std::time::Duration::from_millis(20));
        let mut text = std::fs::read_to_string("/proc/self/maps").unwrap() + "---\n";
        let samples = unsafe { std::slice::from_raw_parts(BUFFER.load(Relaxed), COUNT.load(Relaxed).min(ROOM)) };
        for sample in samples {
            text += &sample.iter().take_while(|a| **a != 0).map(|a| format!("{a:x}")).collect::<Vec<_>>().join(" ");
            text += "\n";
        }
        std::fs::write(file, text).unwrap();
    }

    /// MB: chiesti dal programma, tenuti liberi da glibc, in blocchi grandi a parte.
    pub fn heap() -> [usize; 3] {
        let Info(m) = unsafe { mallinfo2() };
        [(m[7] + m[4]) >> 20, m[8] >> 20, m[4] >> 20]
    }
}

/// Con `CONSUMI_MEMORIA=1` tiene un campione ogni quarto di MB chiesto, per dire di chi è la memoria ancora occupata.
mod keeper {
    use super::*;
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;
    use std::collections::HashMap;
    use std::ffi::{c_int, c_void};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU32};
    const EVERY: usize = 256 << 10;
    const SLOTS: usize = 1 << 16;
    const DEPTH: usize = 40;
    pub static ON: AtomicBool = AtomicBool::new(false);
    /// Quanti campioni vivi cadono in ogni casella: quasi tutte le liberazioni si fermano qui.
    static SEEN: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];
    static ALIVE: Mutex<Option<HashMap<usize, (usize, [usize; DEPTH])>>> = Mutex::new(None);
    thread_local! {
        static LEFT: Cell<usize> = const { Cell::new(EVERY) };
        static INSIDE: Cell<bool> = const { Cell::new(false) };
    }
    unsafe extern "C" {
        fn backtrace(out: *mut *mut c_void, size: c_int) -> c_int;
    }
    pub struct Keeper;

    fn slot(at: *mut u8) -> &'static AtomicU32 {
        &SEEN[(at as usize >> 4).wrapping_mul(0x9E37_79B9) >> 8 & (SLOTS - 1)]
    }

    fn born(at: *mut u8, size: usize) {
        if !ON.load(Relaxed) || at.is_null() || INSIDE.get() {
            return;
        }
        let left = LEFT.get();
        if size < left {
            return LEFT.set(left - size);
        }
        LEFT.set(EVERY);
        INSIDE.set(true);
        let mut pile = [0; DEPTH];
        // SAFETY: il posto è grande quanto dichiarato.
        unsafe { backtrace(pile.as_mut_ptr().cast(), DEPTH as c_int) };
        ALIVE.lock().unwrap().get_or_insert_default().insert(at as usize, (size.max(EVERY), pile));
        slot(at).fetch_add(1, Relaxed);
        INSIDE.set(false);
    }

    fn dead(at: *mut u8) {
        if slot(at).load(Relaxed) == 0 || INSIDE.get() {
            return;
        }
        INSIDE.set(true);
        if ALIVE.lock().unwrap().as_mut().is_some_and(|a| a.remove(&(at as usize)).is_some()) {
            slot(at).fetch_sub(1, Relaxed);
        }
        INSIDE.set(false);
    }

    // SAFETY: fa tutto `System`; qui si prende solo nota.
    unsafe impl GlobalAlloc for Keeper {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            let at = unsafe { System.alloc(l) };
            born(at, l.size());
            at
        }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            let at = unsafe { System.alloc_zeroed(l) };
            born(at, l.size());
            at
        }
        unsafe fn dealloc(&self, at: *mut u8, l: Layout) {
            dead(at);
            unsafe { System.dealloc(at, l) }
        }
        unsafe fn realloc(&self, at: *mut u8, l: Layout, size: usize) -> *mut u8 {
            dead(at);
            let new = unsafe { System.realloc(at, l, size) };
            born(new, size);
            new
        }
    }

    /// Come i campioni del processore, ma il primo numero sono i KB ancora occupati.
    pub fn write(file: &str) {
        INSIDE.set(true);
        let mut text = std::fs::read_to_string("/proc/self/maps").unwrap() + "---\n";
        for (size, pile) in ALIVE.lock().unwrap().iter().flatten().map(|a| a.1) {
            text += &format!("{:x}", size >> 10);
            pile.iter().take_while(|a| **a != 0).for_each(|a| text += &format!(" {a:x}"));
            text += "\n";
        }
        std::fs::write(file, text).unwrap();
        INSIDE.set(false);
    }
}

#[global_allocator]
static KEEPER: keeper::Keeper = keeper::Keeper;

fn obey(app: &App, line: &str) {
    let words: Vec<&str> = line.split_whitespace().collect();
    let Some((&order, rest)) = words.split_first() else { return };
    let number = |i: usize| rest.get(i).and_then(|w| w.parse::<f32>().ok()).unwrap_or(0.0);
    let on = number(0) > 0.0;
    let (player, catalog, nav) = (app.global::<Player>(), app.global::<Catalog>(), app.global::<Nav>());
    let (mix, sound, show, look) = (app.global::<Mix>(), app.global::<Sound>(), app.global::<Show>(), app.global::<Look>());
    let window = app.window();
    match order {
        "cerca" => {
            catalog.set_kind(number(0) as i32);
            catalog.invoke_search(rest[1..].join(" ").into());
        }
        "suona" => player.invoke_start(catalog.get_results().row_data(number(0) as usize).expect("nessun risultato")),
        "apri" => nav.invoke_show(catalog.get_results().row_data(number(0) as usize).expect("nessun risultato")),
        "genere" => nav.invoke_show(catalog.get_genres().row_data(number(0) as usize).expect("nessun genere")),
        "artista" => nav.invoke_show_artist(player.get_song()),
        "pagina" => {
            use Page::*;
            let all = [Home, Search, Library, Dj, Collection, Queue, Equalizer, Podcasts, Stats, Together, Downloads, History];
            nav.invoke_go(all[number(0) as usize]);
        }
        "riepilogo" => app.global::<Recap>().set_invited(on),
        "impostazioni" => app.global::<Prefs>().set_open(on),
        "podcast" => catalog.invoke_search_podcasts(rest.join(" ").into()),
        "grande" => nav.set_expanded(on),
        "testo" => nav.set_lyrics(on),
        "solo" => nav.set_alone(on),
        "minimale" => {
            let prefs = app.global::<Prefs>();
            prefs.invoke_show("appearance".into());
            prefs.invoke_toggled("minimal".into(), on);
            prefs.invoke_close();
        }
        "vinile" => look.set_cover(if on { CoverStyle::Vinyl } else { CoverStyle::Rounded }),
        "canvas" => {
            if player.get_canvas_wanted() != on {
                player.invoke_toggle_canvas();
            }
        }
        "video" => player.invoke_show_video(on),
        "scena" => {
            show.set_style(number(0) as i32);
            show.invoke_changed_look();
        }
        "scenapiena" => show.invoke_set_full(on),
        "scenaccesa" => sound.set_visualizer(if on { 0 } else { 1 }),
        "pausa" => player.invoke_toggle(),
        "salta" => player.invoke_seek(number(0)),
        "avanti" => player.invoke_skip(1),
        "volume" => player.invoke_set_volume(number(0)),
        "passaggio" => {
            mix.set_mode([Transition::None, Transition::Crossfade, Transition::Dj][number(0) as usize]);
            nav.invoke_settings_changed();
        }
        "silenzi" => {
            mix.set_skip_silence(on);
            nav.invoke_settings_changed();
        }
        "parti" => {
            mix.set_parts(on);
            mix.invoke_parts_changed();
        }
        "forma" => app.global::<Mixing>().invoke_choose_look(number(0) as i32),
        "equalizzatore" => {
            sound.invoke_choose_preset(2);
            sound.invoke_set_equalizer(on);
        }
        "velocita" => sound.invoke_set_speed(number(0)),
        "scarica" => {
            nav.set_subject(catalog.get_results().row_data(number(0) as usize).expect("nessun risultato"));
            nav.invoke_act(Action::Download);
        }
        "misura" => window.set_size(LogicalSize::new(number(0), number(1))),
        "massima" => window.set_maximized(on),
        "nascondi" => app.hide().unwrap(),
        "mostra" => app.show().unwrap(),
        "scorri" => {
            let position = LogicalPosition::new(number(0), number(1));
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerScrolled { position, delta_x: 0.0, delta_y: number(2) });
        }
        "tocca" => {
            let (position, button) = (LogicalPosition::new(number(0), number(1)), PointerEventButton::Left);
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerPressed { position, button });
            window.dispatch_event(WindowEvent::PointerReleased { position, button });
        }
        "campiona" => sampler::start(),
        "campionato" => sampler::stop(rest[0]),
        "memoria" => keeper::write(rest[0]),
        "libera" => drop(unsafe { sampler::malloc_trim(0) }),
        "esci" => slint::quit_event_loop().unwrap(),
        "stato" => {}
        _ => eprintln!("non capisco: {line}"),
    }
    let size = window.size();
    // Contarla costa: scorrendo falserebbe la misura.
    let [asked, spare, big] = if order == "scorri" { [0; 3] } else { sampler::heap() };
    println!(
        "{}",
        [
            ("ordine", order.to_string()),
            ("immagini", FRAMES.load(Relaxed).to_string()),
            ("finestra", format!("{}x{}@{}", size.width, size.height, window.scale_factor())),
            ("titolo", player.get_song().title.to_string()),
            ("suona", (player.get_playing() && !player.get_waiting()).to_string()),
            ("a", format!("{:.3}", player.get_progress())),
            ("secondi", player.get_seconds().to_string()),
            ("nota", player.get_note().to_string()),
            ("coda", player.get_songs().row_count().to_string()),
            ("mix", player.get_mix_title().to_string()),
            ("mescola", format!("{:.2}", app.global::<Mixing>().get_playhead())),
            ("risultati", catalog.get_results().row_count().to_string()),
            ("righe", catalog.get_shelves().row_count().to_string()),
            ("brani", catalog.get_songs().row_count().to_string()),
            ("testo", format!("{}/{}", app.global::<Lyrics>().get_synced(), app.global::<Lyrics>().get_verses().iter().any(|v| v.words.row_count() > 0))),
            ("canvas", player.get_canvas_on().to_string()),
            ("film", format!("{}/{}", player.get_film().size().width, player.get_video().size().width)),
            ("scena", show.get_watched().to_string()),
            ("heap", format!("{asked}/{spare}/{big}")),
        ]
        .map(|(k, v)| format!("{k}={}", v.replace(['\t', '\n'], " ")))
        .join("\t")
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    kalulu_token::serve_if_asked();
    keeper::ON.store(std::env::var_os("CONSUMI_MEMORIA").is_some(), Relaxed);
    for variable in ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"] {
        assert!(std::env::var_os(variable).is_some(), "{variable} deve puntare a una cartella di prova");
    }
    let app = open()?;
    slint::set_xdg_app_id("kalulu-consumi")?;
    app.global::<Nav>().set_setup(false);
    app.global::<Player>().invoke_set_volume(0.0);
    let counted = app.window().set_rendering_notifier(|state, graphics| {
        rest_between_frames(&state);
        if let (RenderingState::RenderingSetup, slint::GraphicsAPI::NativeOpenGL { get_proc_address }) = (&state, graphics) {
            let find = get_proc_address(c"glGetString");
            if !find.is_null() {
                // SAFETY: è glGetString, col contesto attivo; 0x1F01 è GL_RENDERER.
                let name = unsafe {
                    let ask: extern "C" fn(u32) -> *const std::ffi::c_char = std::mem::transmute(find);
                    std::ffi::CStr::from_ptr(ask(0x1F01)).to_string_lossy().into_owned()
                };
                println!("scheda\t{name}");
            }
        }
        if matches!(state, RenderingState::AfterRendering) {
            FRAMES.fetch_add(1, Relaxed);
        }
    });
    println!("contatore\t{counted:?}");
    let weak = app.as_weak();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            weak.upgrade_in_event_loop(move |app| obey(&app, &line)).ok();
        }
        slint::invoke_from_event_loop(|| slint::quit_event_loop().unwrap()).ok();
    });
    app.show()?;
    slint::run_event_loop_until_quit()?;
    close();
    Ok(())
}
