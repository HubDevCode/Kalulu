//! Il sito vero per accedere, disegnato fuori dallo schermo: le immagini vanno a Kalulu, che le mostra
//! dentro di sé e rimanda clic e tasti. Appena si è entrati si leggono i cookie.
//! Non tiene niente sul disco: chiusa la pagina, resta solo ciò che si è chiesto.

use crate::page::{NO_WEBKIT, Pointer, function};
use libloading::Library;
use serde_json::Value;
use std::io::{BufRead, Write};
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_ulong};
use std::ptr;

/// Un sito, dove si è quando l'accesso è fatto e il cookie che lo prova.
struct Site {
    start: &'static CStr,
    /// Google controlla da che browser si arriva; Spotify vuole invece quello vero.
    agent: Option<&'static CStr>,
    home: &'static CStr,
    proof: &'static [&'static str],
}

const GOOGLE: Site = Site {
    start: c"https://accounts.google.com/ServiceLogin?continue=https%3A%2F%2Fmusic.youtube.com",
    agent: Some(c"Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36"),
    home: c"https://music.youtube.com/",
    proof: &["SAPISID", "__Secure-3PAPISID"],
};
const SPOTIFY: Site = Site {
    start: c"https://accounts.spotify.com/login?continue=https%3A%2F%2Fopen.spotify.com%2F",
    agent: None,
    home: c"https://open.spotify.com/",
    proof: &["sp_dc"],
};

/// Le finestre che il sito vorrebbe aprire restano in questa, e ciò che si copia arriva a Kalulu:
/// senza finestra gli appunti non funzionano.
const SAME_WINDOW: &CStr = c"window.open = function(url) { if (typeof url === 'string' && url) window.location.assign(url); return window; };
document.addEventListener('click', function(e) { var a = e.target.closest && e.target.closest('a[target=_blank]'); if (a && a.href) { e.preventDefault(); window.location.assign(a.href); } }, true);
(function() {
  var tell = function(text) { if (text) window.webkit.messageHandlers.kalulu.postMessage(String(text)); };
  if (navigator.clipboard) navigator.clipboard.writeText = function(text) { tell(text); return Promise.resolve(); };
  document.addEventListener('copy', function() {
    var field = document.activeElement, chosen = String(window.getSelection());
    if (field && field.type !== 'password' && typeof field.selectionStart === 'number') chosen = field.value.slice(field.selectionStart, field.selectionEnd) || chosen;
    tell(chosen);
  }, true);
})();";

thread_local! {
    static LIBRARY: RefCell<Option<Library>> = const { RefCell::new(None) };
    static SITE: Cell<Option<&'static Site>> = const { Cell::new(None) };
    static VIEW: Cell<Pointer> = const { Cell::new(ptr::null_mut()) };
    static WINDOW: Cell<Pointer> = const { Cell::new(ptr::null_mut()) };
    /// È cambiato qualcosa da quando si è mandata l'ultima immagine.
    static DIRTY: Cell<bool> = const { Cell::new(false) };
    static PLACE: RefCell<String> = const { RefCell::new(String::new()) };
    static ASKING: Cell<bool> = const { Cell::new(false) };
}

type GetUri = unsafe extern "C" fn(Pointer) -> *const c_char;

/// Chiede i cookie se si è arrivati alla pagina di casa.
extern "C" fn look(_: Pointer) -> c_int {
    let Some(site) = SITE.get() else { return 1 };
    LIBRARY.with_borrow(|library| {
        let library = library.as_ref().expect("creata all'avvio");
        // SAFETY: firme di WebKitGTK 4.1; la vista vive quanto il processo.
        unsafe {
            let uri = function::<GetUri>(library, "webkit_web_view_get_uri")(VIEW.get());
            let home = site.home.to_str().unwrap_or_default();
            if site.proof.is_empty() || uri.is_null() || !CStr::from_ptr(uri).to_string_lossy().starts_with(home) || ASKING.replace(true) {
                return;
            }
            let context = function::<unsafe extern "C" fn(Pointer) -> Pointer>(library, "webkit_web_view_get_context")(VIEW.get());
            let manager = function::<unsafe extern "C" fn(Pointer) -> Pointer>(library, "webkit_web_context_get_cookie_manager")(context);
            type Ask = unsafe extern "C" fn(Pointer, *const c_char, Pointer, extern "C" fn(Pointer, Pointer, Pointer), Pointer);
            function::<Ask>(library, "webkit_cookie_manager_get_cookies")(manager, site.home.as_ptr(), ptr::null_mut(), on_cookies, ptr::null_mut());
        }
    });
    1
}

/// Un anello di `GList`.
#[repr(C)]
struct Link {
    data: Pointer,
    next: *mut Link,
    prev: *mut Link,
}

extern "C" fn on_cookies(manager: Pointer, result: Pointer, _: Pointer) {
    ASKING.set(false);
    let Some(site) = SITE.get() else { return };
    LIBRARY.with_borrow(|library| {
        let library = library.as_ref().expect("creata all'avvio");
        let mut found: Vec<(String, String)> = Vec::new();
        // SAFETY: firme di WebKitGTK 4.1 e libsoup 3. La lista è nostra; il processo sta per finire o ne chiederà un'altra.
        unsafe {
            let finish = function::<unsafe extern "C" fn(Pointer, Pointer, *mut Pointer) -> *mut Link>(library, "webkit_cookie_manager_get_cookies_finish");
            let name = function::<GetUri>(library, "soup_cookie_get_name");
            let value = function::<GetUri>(library, "soup_cookie_get_value");
            let text = |p: *const c_char| if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() };
            let first = finish(manager, result, ptr::null_mut());
            let mut link = first;
            while let Some(one) = link.as_ref() {
                found.push((text(name(one.data)), text(value(one.data))));
                link = one.next;
            }
            let free = function::<unsafe extern "C" fn(Pointer)>(library, "soup_cookie_free");
            type FreeList = unsafe extern "C" fn(*mut Link, unsafe extern "C" fn(Pointer));
            function::<FreeList>(library, "g_list_free_full")(first, *free);
        }
        if let Some(cookie) = proven(&found, site.proof) {
            tell(COOKIE, &[cookie.as_bytes()]);
            std::process::exit(0);
        }
    });
}

/// La riga dei cookie, se tra loro c'è quello che prova l'accesso.
fn proven(found: &[(String, String)], proof: &[&str]) -> Option<String> {
    let entered = found.iter().any(|(name, value)| proof.contains(&name.as_str()) && !value.is_empty());
    entered.then(|| found.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join("; "))
}

pub(crate) const FRAME: u8 = b'F';
pub(crate) const PLACE_AT: u8 = b'P';
pub(crate) const COOKIE: u8 = b'C';
pub(crate) const COPIED: u8 = b'T';
pub(crate) const RETURNED: u8 = b'R';
/// L'indirizzo a cui Discord rimanda: nessun sito lo apre, è un messaggio per Kalulu.
const RETURN: &str = "kalulu-auth://";

/// Un messaggio per Kalulu: che cos'è, quanto è lungo, i suoi pezzi.
fn tell(kind: u8, parts: &[&[u8]]) {
    let length = parts.iter().map(|p| p.len()).sum::<usize>() as u32;
    let mut out = std::io::stdout().lock();
    let sent = out.write_all(&[kind]).and_then(|()| out.write_all(&length.to_le_bytes()));
    if sent.and_then(|()| parts.iter().try_for_each(|p| out.write_all(p))).and_then(|()| out.flush()).is_err() {
        std::process::exit(0);
    }
}

/// Prima di andare a un indirizzo WebKit chiede: quello del ritorno non si apre, si consegna.
extern "C" fn on_way(_: Pointer, decision: Pointer, kind: c_int, _: Pointer) -> c_int {
    // Solo le navigazioni e le finestre nuove hanno un'azione.
    if kind > 1 {
        return 0;
    }
    LIBRARY.with_borrow(|library| {
        let Some(library) = library.as_ref() else { return 0 };
        // SAFETY: firme di WebKitGTK 4.1; gli oggetti restano di WebKit.
        unsafe {
            let get = |name: &str, from: Pointer| function::<unsafe extern "C" fn(Pointer) -> Pointer>(library, name)(from);
            let action = get("webkit_navigation_policy_decision_get_navigation_action", decision);
            let address = get("webkit_uri_request_get_uri", get("webkit_navigation_action_get_request", action)).cast::<c_char>();
            if address.is_null() || !CStr::from_ptr(address).to_bytes().starts_with(RETURN.as_bytes()) {
                return 0;
            }
            tell(RETURNED, &[CStr::from_ptr(address).to_bytes()]);
            function::<unsafe extern "C" fn(Pointer)>(library, "webkit_policy_decision_ignore")(decision);
        }
        1
    })
}

extern "C" fn on_copy(_: Pointer, result: Pointer, _: Pointer) {
    LIBRARY.with_borrow(|library| {
        let Some(library) = library.as_ref() else { return };
        // SAFETY: firme di WebKitGTK 4.1 e JavaScriptCore; il testo è nostro e si libera qui.
        unsafe {
            let value = function::<unsafe extern "C" fn(Pointer) -> Pointer>(library, "webkit_javascript_result_get_js_value")(result);
            let text = function::<unsafe extern "C" fn(Pointer) -> *mut c_char>(library, "jsc_value_to_string")(value);
            if !text.is_null() {
                tell(COPIED, &[CStr::from_ptr(text).to_bytes()]);
                function::<unsafe extern "C" fn(Pointer)>(library, "g_free")(text.cast());
            }
        }
    });
}

extern "C" fn on_damage(_: Pointer, _: Pointer, _: Pointer) -> c_int {
    DIRTY.set(true);
    0
}

/// Niente menu col tasto destro: aprirebbe una finestra sua.
extern "C" fn no_menu(_: Pointer, _: Pointer, _: Pointer, _: Pointer, _: Pointer) -> c_int {
    1
}

/// Manda l'immagine se è cambiata, e l'indirizzo quando è un altro.
extern "C" fn paint(_: Pointer) -> c_int {
    LIBRARY.with_borrow(|library| {
        let library = library.as_ref().expect("creata all'avvio");
        // SAFETY: firme di GTK 3, GdkPixbuf e WebKitGTK 4.1. L'immagine è nostra e si libera qui.
        unsafe {
            let uri = function::<GetUri>(library, "webkit_web_view_get_uri")(VIEW.get());
            if !uri.is_null() {
                let now = CStr::from_ptr(uri).to_string_lossy().into_owned();
                if PLACE.with_borrow(|p| *p != now) {
                    tell(PLACE_AT, &[now.as_bytes()]);
                    PLACE.set(now);
                }
            }
            if !DIRTY.replace(false) {
                return;
            }
            let picture = function::<unsafe extern "C" fn(Pointer) -> Pointer>(library, "gtk_offscreen_window_get_pixbuf")(WINDOW.get());
            if picture.is_null() {
                return;
            }
            let number = |name| function::<unsafe extern "C" fn(Pointer) -> c_int>(library, name)(picture).max(0) as usize;
            let (width, height) = (number("gdk_pixbuf_get_width"), number("gdk_pixbuf_get_height"));
            let (stride, channels) = (number("gdk_pixbuf_get_rowstride"), number("gdk_pixbuf_get_n_channels"));
            let pixels = function::<unsafe extern "C" fn(Pointer) -> *const u8>(library, "gdk_pixbuf_get_pixels")(picture);
            if !pixels.is_null() && channels >= 3 {
                let mut colours = Vec::with_capacity(width * height * 3);
                for y in 0..height {
                    let row = std::slice::from_raw_parts(pixels.add(y * stride), width * channels);
                    colours.extend(row.chunks_exact(channels).flat_map(|p| [p[0], p[1], p[2]]));
                }
                tell(FRAME, &[&(width as u32).to_le_bytes(), &(height as u32).to_le_bytes(), &colours]);
            }
            function::<unsafe extern "C" fn(Pointer)>(library, "g_object_unref")(picture);
        }
    });
    1
}

/// L'inizio di tutti gli eventi di GDK 3. Gli altri lo ripetono: annidato cambierebbe gli spazi.
#[repr(C)]
struct Head {
    kind: c_int,
    window: Pointer,
    sent: i8,
}

#[repr(C)]
#[allow(dead_code)]
struct Focus {
    kind: c_int,
    window: Pointer,
    sent: i8,
    inside: i16,
}

/// `GdkEventButton` e `GdkEventMotion`: cambia solo il significato di `button`.
#[repr(C)]
#[allow(dead_code)]
struct Mouse {
    kind: c_int,
    window: Pointer,
    sent: i8,
    time: u32,
    x: f64,
    y: f64,
    axes: Pointer,
    state: c_uint,
    button: c_uint,
    device: Pointer,
    x_root: f64,
    y_root: f64,
}

#[repr(C)]
#[allow(dead_code)]
struct Wheel {
    kind: c_int,
    window: Pointer,
    sent: i8,
    time: u32,
    x: f64,
    y: f64,
    state: c_uint,
    direction: c_int,
    device: Pointer,
    x_root: f64,
    y_root: f64,
    delta_x: f64,
    delta_y: f64,
}

#[repr(C)]
#[allow(dead_code)]
struct Key {
    kind: c_int,
    window: Pointer,
    sent: i8,
    time: u32,
    state: c_uint,
    value: c_uint,
    length: c_int,
    text: Pointer,
    code: u16,
    group: u8,
}

/// Fa arrivare alla pagina un evento, come se fosse in una finestra vera.
unsafe fn send<T>(library: &Library, kind: c_int, fill: impl FnOnce(&mut T)) {
    // SAFETY: GDK 3 alloca l'unione intera, grande almeno quanto ogni `T` qui sopra; la finestra la lascia `gdk_event_free`.
    unsafe {
        let get = |name: &str, from: Pointer| function::<unsafe extern "C" fn(Pointer) -> Pointer>(library, name)(from);
        let window = get("gtk_widget_get_window", if kind == FOCUS { WINDOW.get() } else { VIEW.get() });
        if window.is_null() {
            return;
        }
        let event = function::<unsafe extern "C" fn(c_int) -> Pointer>(library, "gdk_event_new")(kind);
        let head = event.cast::<Head>();
        (*head).window = get("g_object_ref", window);
        (*head).sent = 1;
        fill(&mut *event.cast::<T>());
        let seat = get("gdk_display_get_default_seat", function::<unsafe extern "C" fn() -> Pointer>(library, "gdk_display_get_default")());
        let device = get(if kind == KEY_DOWN || kind == KEY_UP { "gdk_seat_get_keyboard" } else { "gdk_seat_get_pointer" }, seat);
        if !device.is_null() {
            function::<unsafe extern "C" fn(Pointer, Pointer)>(library, "gdk_event_set_device")(event, device);
        }
        function::<unsafe extern "C" fn(Pointer)>(library, "gtk_main_do_event")(event);
        function::<unsafe extern "C" fn(Pointer)>(library, "gdk_event_free")(event);
    }
}

/// `GdkKeymapKey`.
#[repr(C)]
struct Place {
    code: c_uint,
    group: c_int,
    level: c_int,
}

/// Dove sta un tasto sulla tastiera di adesso: Cancella, frecce e scorciatoie GTK le riconosce da qui
/// e non dal valore. Zero per i caratteri che la tastiera non ha.
unsafe fn place_of(library: &Library, value: c_uint) -> (u16, u8) {
    // SAFETY: firme di GDK 3; l'elenco è nostro e si libera qui.
    unsafe {
        let display = function::<unsafe extern "C" fn() -> Pointer>(library, "gdk_display_get_default")();
        let keymap = function::<unsafe extern "C" fn(Pointer) -> Pointer>(library, "gdk_keymap_get_for_display")(display);
        let (mut places, mut count): (*mut Place, c_int) = (ptr::null_mut(), 0);
        type Entries = unsafe extern "C" fn(Pointer, c_uint, *mut *mut Place, *mut c_int) -> c_int;
        if function::<Entries>(library, "gdk_keymap_get_entries_for_keyval")(keymap, value, &mut places, &mut count) == 0 || places.is_null() {
            return (0, 0);
        }
        let found = std::slice::from_raw_parts(places, count.max(0) as usize).iter().min_by_key(|p| (p.group, p.level));
        let place = found.map_or((0, 0), |p| (p.code as u16, p.group as u8));
        function::<unsafe extern "C" fn(Pointer)>(library, "g_free")(places.cast());
        place
    }
}

const MOVE: c_int = 3;
const DOWN: c_int = 4;
const UP: c_int = 7;
const KEY_DOWN: c_int = 8;
const KEY_UP: c_int = 9;
const FOCUS: c_int = 12;
const SCROLL: c_int = 31;
/// Il tasto sinistro è giù.
const HELD: c_uint = 0x100;

/// Un ordine di Kalulu: una riga con un solo nome e i suoi numeri.
extern "C" fn on_order(order: Pointer) -> c_int {
    // SAFETY: l'ha messo lì chi legge gli ordini, con `Box::into_raw`.
    let order = unsafe { Box::from_raw(order.cast::<Value>()) };
    let Some((name, value)) = order.as_object().and_then(|o| o.iter().next()) else { return 0 };
    let n = |i: usize| value[i].as_f64().unwrap_or_default();
    LIBRARY.with_borrow(|library| {
        let library = library.as_ref().expect("creata all'avvio");
        let (window, view) = (WINDOW.get(), VIEW.get());
        // SAFETY: firme di GTK 3 e WebKitGTK 4.1; finestra e vista vivono quanto il processo.
        unsafe {
            let time = function::<unsafe extern "C" fn() -> i64>(library, "g_get_monotonic_time")() / 1000;
            let mouse = |kind: c_int, state: c_uint| {
                send::<Mouse>(library, kind, |e| {
                    (e.time, e.x, e.y, e.x_root, e.y_root) = (time as u32, n(0), n(1), n(0), n(1));
                    e.state = state;
                    e.button = u32::from(kind != MOVE);
                });
            };
            match name.as_str() {
                "size" => {
                    let side = |i| (n(i) as c_int).clamp(100, 4000);
                    function::<unsafe extern "C" fn(Pointer, f64)>(library, "webkit_web_view_set_zoom_level")(view, n(2).clamp(0.5, 4.0));
                    function::<unsafe extern "C" fn(Pointer, c_int, c_int)>(library, "gtk_widget_set_size_request")(view, side(0), side(1));
                    function::<unsafe extern "C" fn(Pointer, c_int, c_int)>(library, "gtk_window_resize")(window, side(0), side(1));
                }
                "focus" => {
                    send::<Focus>(library, FOCUS, |e| e.inside = 1);
                    function::<unsafe extern "C" fn(Pointer)>(library, "gtk_widget_grab_focus")(view);
                }
                "move" => mouse(MOVE, if n(2) > 0.0 { HELD } else { 0 }),
                "down" => mouse(DOWN, 0),
                "up" => mouse(UP, HELD),
                "wheel" => send::<Wheel>(library, SCROLL, |e| {
                    (e.time, e.x, e.y, e.x_root, e.y_root) = (time as u32, n(0), n(1), n(0), n(1));
                    (e.direction, e.delta_x, e.delta_y) = (4, n(2), n(3));
                }),
                "key" => {
                    let (code, group) = place_of(library, n(0) as c_uint);
                    send::<Key>(library, if n(2) > 0.0 { KEY_DOWN } else { KEY_UP }, |e| {
                        (e.time, e.value, e.state) = (time as u32, n(0) as c_uint, n(1) as c_uint);
                        (e.code, e.group) = (code, group);
                    });
                }
                "paste" => {
                    if let Ok(text) = CString::new(value.as_str().unwrap_or_default()) {
                        type Edit = unsafe extern "C" fn(Pointer, *const c_char, *const c_char);
                        function::<Edit>(library, "webkit_web_view_execute_editing_command_with_argument")(view, c"InsertText".as_ptr(), text.as_ptr());
                    }
                }
                "back" => function::<unsafe extern "C" fn(Pointer)>(library, "webkit_web_view_go_back")(view),
                "reload" => function::<unsafe extern "C" fn(Pointer)>(library, "webkit_web_view_reload")(view),
                _ => {}
            }
        }
    });
    0
}

pub fn open(name: &str) -> ! {
    let site: &'static Site = match name {
        "google" => &GOOGLE,
        "spotify" => &SPOTIFY,
        // Una pagina da guardare e basta, per esempio dove si crea una password per le app.
        _ => match CString::new(name) {
            // Senza cifratura solo da questo computer, per le prove.
            Ok(address) if name.starts_with("https://") || name.starts_with("http://127.0.0.1:") => {
                let address: &'static CStr = Box::leak(address.into_boxed_c_str());
                Box::leak(Box::new(Site { start: address, agent: None, home: address, proof: &[] }))
            }
            _ => std::process::exit(2),
        },
    };
    // SAFETY: le firme sono quelle delle intestazioni di WebKitGTK 4.1 e GTK 3.
    unsafe {
        let Ok(library) = Library::new("libwebkit2gtk-4.1.so.0") else { std::process::exit(NO_WEBKIT) };
        if function::<unsafe extern "C" fn(*mut c_int, *mut Pointer) -> c_int>(&library, "gtk_init_check")(ptr::null_mut(), ptr::null_mut()) == 0 {
            std::process::exit(NO_WEBKIT);
        }
        let window = function::<unsafe extern "C" fn() -> Pointer>(&library, "gtk_offscreen_window_new")();
        let context = function::<unsafe extern "C" fn() -> Pointer>(&library, "webkit_web_context_new_ephemeral")();
        let view = function::<unsafe extern "C" fn(Pointer) -> Pointer>(&library, "webkit_web_view_new_with_context")(context);
        let settings = function::<unsafe extern "C" fn(Pointer) -> Pointer>(&library, "webkit_web_view_get_settings")(view);
        if let Some(agent) = site.agent {
            function::<unsafe extern "C" fn(Pointer, *const c_char)>(&library, "webkit_settings_set_user_agent")(settings, agent.as_ptr());
        }
        // Fuori dallo schermo si legge solo quello che disegna il processore.
        function::<unsafe extern "C" fn(Pointer, c_int)>(&library, "webkit_settings_set_hardware_acceleration_policy")(settings, 2);
        let content = function::<unsafe extern "C" fn(Pointer) -> Pointer>(&library, "webkit_web_view_get_user_content_manager")(view);
        type NewScript = unsafe extern "C" fn(*const c_char, c_int, c_int, Pointer, Pointer) -> Pointer;
        let script = function::<NewScript>(&library, "webkit_user_script_new")(SAME_WINDOW.as_ptr(), 0, 0, ptr::null_mut(), ptr::null_mut());
        function::<unsafe extern "C" fn(Pointer, Pointer)>(&library, "webkit_user_content_manager_add_script")(content, script);
        function::<unsafe extern "C" fn(Pointer, c_int, c_int)>(&library, "gtk_widget_set_size_request")(view, 480, 720);
        function::<unsafe extern "C" fn(Pointer, Pointer)>(&library, "gtk_container_add")(window, view);
        type Connect = unsafe extern "C" fn(Pointer, *const c_char, Pointer, Pointer, Pointer, c_int) -> c_ulong;
        let connect = function::<Connect>(&library, "g_signal_connect_data");
        connect(window, c"damage-event".as_ptr(), on_damage as *const () as Pointer, ptr::null_mut(), ptr::null_mut(), 0);
        connect(view, c"decide-policy".as_ptr(), on_way as *const () as Pointer, ptr::null_mut(), ptr::null_mut(), 0);
        connect(view, c"context-menu".as_ptr(), no_menu as *const () as Pointer, ptr::null_mut(), ptr::null_mut(), 0);
        connect(content, c"script-message-received::kalulu".as_ptr(), on_copy as *const () as Pointer, ptr::null_mut(), ptr::null_mut(), 0);
        function::<unsafe extern "C" fn(Pointer, *const c_char) -> c_int>(&library, "webkit_user_content_manager_register_script_message_handler")(content, c"kalulu".as_ptr());
        function::<GetLoad>(&library, "webkit_web_view_load_uri")(view, site.start.as_ptr());
        function::<unsafe extern "C" fn(Pointer)>(&library, "gtk_widget_show_all")(window);
        type Every = unsafe extern "C" fn(c_uint, extern "C" fn(Pointer) -> c_int, Pointer) -> c_uint;
        let every = function::<Every>(&library, "g_timeout_add");
        every(700, look, ptr::null_mut());
        every(33, paint, ptr::null_mut());
        let idle = *function::<unsafe extern "C" fn(extern "C" fn(Pointer) -> c_int, Pointer) -> c_uint>(&library, "g_idle_add");
        let run = *function::<unsafe extern "C" fn()>(&library, "gtk_main");
        WINDOW.set(window);
        VIEW.set(view);
        SITE.set(Some(site));
        LIBRARY.set(Some(library));
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                if let Ok(order) = serde_json::from_str::<Value>(&line) {
                    idle(on_order, Box::into_raw(Box::new(order)).cast());
                }
            }
            // Kalulu si è chiuso, o ha chiuso la pagina.
            std::process::exit(0);
        });
        run();
    }
    std::process::exit(0)
}

type GetLoad = unsafe extern "C" fn(Pointer, *const c_char);

/// I nomi delle funzioni che servono: così una prova dice subito se ne manca una.
#[cfg(test)]
const NEEDED: [&str; 58] = [
    "gtk_init_check", "gtk_offscreen_window_new", "gtk_offscreen_window_get_pixbuf", "gtk_window_resize", "gtk_container_add", "gtk_widget_show_all",
    "gtk_widget_set_size_request", "gtk_widget_get_window", "gtk_widget_grab_focus", "gtk_main", "gtk_main_do_event", "gdk_event_new", "gdk_event_free",
    "gdk_event_set_device", "gdk_display_get_default", "gdk_display_get_default_seat", "gdk_seat_get_keyboard", "gdk_seat_get_pointer",
    "gdk_pixbuf_get_width", "gdk_pixbuf_get_height", "gdk_pixbuf_get_rowstride", "gdk_pixbuf_get_n_channels", "gdk_pixbuf_get_pixels",
    "g_signal_connect_data", "g_timeout_add", "g_idle_add", "g_object_ref", "g_object_unref", "g_get_monotonic_time", "g_list_free_full",
    "webkit_web_context_new_ephemeral", "webkit_web_view_new_with_context", "webkit_web_view_get_settings", "webkit_settings_set_user_agent",
    "webkit_settings_set_hardware_acceleration_policy", "webkit_web_view_get_user_content_manager", "webkit_user_script_new",
    "webkit_user_content_manager_add_script", "webkit_web_view_load_uri", "webkit_web_view_get_uri", "webkit_web_view_get_context",
    "webkit_web_view_set_zoom_level", "webkit_web_view_go_back", "webkit_web_view_reload", "webkit_web_view_execute_editing_command_with_argument",
    "webkit_web_context_get_cookie_manager", "webkit_cookie_manager_get_cookies", "webkit_cookie_manager_get_cookies_finish",
    "webkit_user_content_manager_register_script_message_handler", "webkit_javascript_result_get_js_value", "jsc_value_to_string", "g_free",
    "webkit_navigation_policy_decision_get_navigation_action", "webkit_navigation_action_get_request", "webkit_uri_request_get_uri",
    "webkit_policy_decision_ignore", "gdk_keymap_get_for_display", "gdk_keymap_get_entries_for_keyval",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_functions_exist() {
        // SAFETY: si guarda solo se i nomi ci sono.
        unsafe {
            let Ok(library) = Library::new("libwebkit2gtk-4.1.so.0") else { return };
            for name in NEEDED {
                assert!(library.get::<Pointer>(CString::new(name).unwrap().as_bytes_with_nul()).is_ok(), "manca {name}");
            }
        }
    }

    #[test]
    fn events_look_like_those_of_gdk() {
        use std::mem::offset_of;
        assert_eq!((offset_of!(Mouse, x), offset_of!(Mouse, button), offset_of!(Mouse, device), offset_of!(Mouse, y_root)), (24, 52, 56, 72));
        assert_eq!((offset_of!(Wheel, direction), offset_of!(Wheel, device), offset_of!(Wheel, delta_y)), (44, 48, 80));
        assert_eq!((offset_of!(Key, value), offset_of!(Key, text), offset_of!(Key, code), offset_of!(Focus, inside)), (28, 40, 48, 18));
    }

    #[test]
    fn only_a_proven_login_counts() {
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(proven(&[pair("VISITOR", "x")], GOOGLE.proof), None);
        assert_eq!(proven(&[pair("sp_t", "1"), pair("sp_dc", "")], SPOTIFY.proof), None);
        assert_eq!(proven(&[pair("sp_t", "1"), pair("sp_dc", "abc")], SPOTIFY.proof).unwrap(), "sp_t=1; sp_dc=abc");
    }
}
