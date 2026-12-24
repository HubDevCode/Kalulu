//! Una pagina di YouTube senza finestra. Legge uno script per riga e risponde con una riga.
//! È un processo a parte: se WebKit cade o manca, la musica va avanti lo stesso.

mod login;

use libloading::{Library, Symbol};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::io::{BufRead, Write};
use std::ptr;

type Pointer = *mut c_void;
type Done = extern "C" fn(Pointer, Pointer, Pointer);

const PAGE: &CStr = c"https://www.youtube.com/robots.txt";
const SCRIPT: &str = include_str!("pagina.js");
/// WebKit non c'è: chi ci ha lanciato non ci deve riprovare.
const NO_WEBKIT: i32 = 3;
const LOAD_FINISHED: c_int = 3;

struct WebKit {
    library: Library,
    view: Pointer,
}

thread_local! {
    static WEBKIT: RefCell<Option<WebKit>> = const { RefCell::new(None) };
    static LOADED: Cell<bool> = const { Cell::new(false) };
    static WAITING: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Una funzione di WebKit, GTK o GLib. Il tipo deve essere quello della sua dichiarazione in C.
unsafe fn function<'a, T>(library: &'a Library, name: &str) -> Symbol<'a, T> {
    // SAFETY: garantito da chi chiama.
    unsafe { library.get(name.as_bytes()) }.unwrap_or_else(|_| std::process::exit(NO_WEBKIT))
}

fn answer(value: &Value) {
    let mut out = std::io::stdout().lock();
    if writeln!(out, "{value}").and_then(|()| out.flush()).is_err() {
        std::process::exit(0);
    }
}

fn evaluate(script: &str, done: Done) {
    WEBKIT.with_borrow(|webkit| {
        let webkit = webkit.as_ref().expect("creato all'avvio");
        let Ok(script) = CString::new(script) else {
            return answer(&json!({ "error": "script non valido" }));
        };
        type Evaluate = unsafe extern "C" fn(
            Pointer,
            *const c_char,
            isize,
            *const c_char,
            *const c_char,
            Pointer,
            Done,
            Pointer,
        );
        // SAFETY: firma di webkit_web_view_evaluate_javascript; WebKit copia lo script.
        unsafe {
            let run: Symbol<Evaluate> =
                function(&webkit.library, "webkit_web_view_evaluate_javascript");
            run(
                webkit.view,
                script.as_ptr(),
                -1,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                done,
                ptr::null_mut(),
            );
        }
    });
}

extern "C" fn on_ready(_: Pointer, _: Pointer, _: Pointer) {
    LOADED.set(true);
    WAITING
        .take()
        .iter()
        .for_each(|script| evaluate(script, on_result));
}

extern "C" fn on_result(view: Pointer, result: Pointer, _: Pointer) {
    WEBKIT.with_borrow(|webkit| {
        let library = &webkit.as_ref().expect("creato all'avvio").library;
        // SAFETY: firme di WebKit, JavaScriptCore e GLib; quello che restituiscono è nostro e si libera qui.
        unsafe {
            let finish: Symbol<unsafe extern "C" fn(Pointer, Pointer, *mut Pointer) -> Pointer> =
                function(library, "webkit_web_view_evaluate_javascript_finish");
            let value = finish(view, result, ptr::null_mut());
            if value.is_null() {
                return answer(&json!({ "error": "script fallito" }));
            }
            let to_string: Symbol<unsafe extern "C" fn(Pointer) -> *mut c_char> =
                function(library, "jsc_value_to_string");
            let text = to_string(value);
            answer(&json!({ "value": CStr::from_ptr(text).to_string_lossy() }));
            function::<unsafe extern "C" fn(*mut c_char)>(library, "g_free")(text);
            function::<unsafe extern "C" fn(Pointer)>(library, "g_object_unref")(value);
        }
    });
}

extern "C" fn on_load(_: Pointer, event: c_int, _: Pointer) {
    if event == LOAD_FINISHED {
        evaluate(SCRIPT, on_ready);
    }
}

extern "C" fn on_script(script: Pointer) -> c_int {
    // SAFETY: è il `Box` creato in `main`, passato una volta sola.
    let script = *unsafe { Box::from_raw(script.cast::<String>()) };
    if LOADED.get() {
        evaluate(&script, on_result);
    } else {
        WAITING.with_borrow_mut(|w| w.push(script));
    }
    0
}

fn main() {
    let mut wishes = std::env::args().skip(1);
    if wishes.next().as_deref() == Some("--accedi") {
        login::open(&wishes.next().unwrap_or_default());
    }
    let Some(agent) = std::env::args().nth(1).and_then(|a| CString::new(a).ok()) else {
        eprintln!("Serve a Kalulu, non si lancia a mano");
        std::process::exit(2);
    };
    // SAFETY: le firme sono quelle delle intestazioni di WebKitGTK 4.1 e GTK 3.
    unsafe {
        let Ok(library) = Library::new("libwebkit2gtk-4.1.so.0") else {
            std::process::exit(NO_WEBKIT)
        };
        let init: Symbol<unsafe extern "C" fn(*mut c_int, *mut Pointer) -> c_int> =
            function(&library, "gtk_init_check");
        if init(ptr::null_mut(), ptr::null_mut()) == 0 {
            std::process::exit(NO_WEBKIT);
        }
        let make = |name| function::<unsafe extern "C" fn() -> Pointer>(&library, name)();
        let context = make("webkit_web_context_new_ephemeral");
        let view = function::<unsafe extern "C" fn(Pointer) -> Pointer>(
            &library,
            "webkit_web_view_new_with_context",
        )(context);
        function::<unsafe extern "C" fn(Pointer) -> Pointer>(&library, "g_object_ref_sink")(view);
        let settings = function::<unsafe extern "C" fn(Pointer) -> Pointer>(
            &library,
            "webkit_web_view_get_settings",
        )(view);
        function::<unsafe extern "C" fn(Pointer, *const c_char)>(
            &library,
            "webkit_settings_set_user_agent",
        )(settings, agent.as_ptr());
        // Non si disegna niente: la scheda video può dormire.
        function::<unsafe extern "C" fn(Pointer, c_int)>(
            &library,
            "webkit_settings_set_hardware_acceleration_policy",
        )(settings, 2);
        type Connect = unsafe extern "C" fn(
            Pointer,
            *const c_char,
            extern "C" fn(Pointer, c_int, Pointer),
            Pointer,
            Pointer,
            c_int,
        ) -> std::ffi::c_ulong;
        let connect: Symbol<Connect> = function(&library, "g_signal_connect_data");
        connect(
            view,
            c"load-changed".as_ptr(),
            on_load,
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );
        function::<unsafe extern "C" fn(Pointer, *const c_char)>(
            &library,
            "webkit_web_view_load_uri",
        )(view, PAGE.as_ptr());
        type Idle = unsafe extern "C" fn(extern "C" fn(Pointer) -> c_int, Pointer) -> c_uint;
        let idle = *function::<Idle>(&library, "g_idle_add");
        let run = *function::<unsafe extern "C" fn()>(&library, "gtk_main");
        WEBKIT.set(Some(WebKit { library, view }));
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                match serde_json::from_str::<String>(&line) {
                    Ok(script) => drop(idle(on_script, Box::into_raw(Box::new(script)).cast())),
                    Err(_) => answer(&json!({ "error": "riga non valida" })),
                }
            }
            // Kalulu si è chiuso.
            std::process::exit(0);
        });
        run();
    }
}
