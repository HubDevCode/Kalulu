//! La finestra per accedere: mostra il sito vero e, appena si è entrati, ne legge i cookie.
//! Non tiene niente sul disco: chiusa la finestra, resta solo ciò che si è chiesto.

use crate::page::{NO_WEBKIT, Pointer, function};
use libloading::Library;
use serde_json::json;
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_char, c_int, c_uint, c_ulong};
use std::ptr;

/// Un sito, dove si è quando l'accesso è fatto e il cookie che lo prova.
struct Site {
    title: &'static CStr,
    start: &'static CStr,
    /// Google controlla da che browser si arriva; Spotify vuole invece quello vero.
    agent: Option<&'static CStr>,
    home: &'static CStr,
    proof: &'static [&'static str],
}

const GOOGLE: Site = Site {
    title: c"Accedi a YouTube Music",
    start: c"https://accounts.google.com/ServiceLogin?continue=https%3A%2F%2Fmusic.youtube.com",
    agent: Some(c"Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36"),
    home: c"https://music.youtube.com/",
    proof: &["SAPISID", "__Secure-3PAPISID"],
};
const SPOTIFY: Site = Site {
    title: c"Accedi a Spotify",
    start: c"https://accounts.spotify.com/login?continue=https%3A%2F%2Fopen.spotify.com%2F",
    agent: None,
    home: c"https://open.spotify.com/",
    proof: &["sp_dc"],
};

/// Le finestre che il sito vorrebbe aprire restano in questa.
const SAME_WINDOW: &CStr = c"window.open = function(url) { if (typeof url === 'string' && url) window.location.assign(url); return window; };
document.addEventListener('click', function(e) { var a = e.target.closest && e.target.closest('a[target=_blank]'); if (a && a.href) { e.preventDefault(); window.location.assign(a.href); } }, true);";

thread_local! {
    static LIBRARY: RefCell<Option<Library>> = const { RefCell::new(None) };
    static SITE: Cell<Option<&'static Site>> = const { Cell::new(None) };
    static VIEW: Cell<Pointer> = const { Cell::new(ptr::null_mut()) };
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
            if uri.is_null() || !CStr::from_ptr(uri).to_string_lossy().starts_with(home) || ASKING.replace(true) {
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
            println!("{}", json!({ "cookie": cookie }));
            std::process::exit(0);
        }
    });
}

/// La riga dei cookie, se tra loro c'è quello che prova l'accesso.
fn proven(found: &[(String, String)], proof: &[&str]) -> Option<String> {
    let entered = found.iter().any(|(name, value)| proof.contains(&name.as_str()) && !value.is_empty());
    entered.then(|| found.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join("; "))
}

extern "C" fn on_close(_: Pointer, _: Pointer) {
    // Chiusa senza entrare: nessuna riga.
    std::process::exit(0);
}

pub fn open(name: &str) -> ! {
    let site: &'static Site = match name {
        "google" => &GOOGLE,
        "spotify" => &SPOTIFY,
        _ => std::process::exit(2),
    };
    // SAFETY: le firme sono quelle delle intestazioni di WebKitGTK 4.1 e GTK 3.
    unsafe {
        let Ok(library) = Library::new("libwebkit2gtk-4.1.so.0") else { std::process::exit(NO_WEBKIT) };
        if function::<unsafe extern "C" fn(*mut c_int, *mut Pointer) -> c_int>(&library, "gtk_init_check")(ptr::null_mut(), ptr::null_mut()) == 0 {
            std::process::exit(NO_WEBKIT);
        }
        let window = function::<unsafe extern "C" fn(c_int) -> Pointer>(&library, "gtk_window_new")(0);
        function::<unsafe extern "C" fn(Pointer, *const c_char)>(&library, "gtk_window_set_title")(window, site.title.as_ptr());
        function::<unsafe extern "C" fn(Pointer, c_int, c_int)>(&library, "gtk_window_set_default_size")(window, 520, 760);
        let context = function::<unsafe extern "C" fn() -> Pointer>(&library, "webkit_web_context_new_ephemeral")();
        let view = function::<unsafe extern "C" fn(Pointer) -> Pointer>(&library, "webkit_web_view_new_with_context")(context);
        if let Some(agent) = site.agent {
            let settings = function::<unsafe extern "C" fn(Pointer) -> Pointer>(&library, "webkit_web_view_get_settings")(view);
            function::<unsafe extern "C" fn(Pointer, *const c_char)>(&library, "webkit_settings_set_user_agent")(settings, agent.as_ptr());
        }
        let content = function::<unsafe extern "C" fn(Pointer) -> Pointer>(&library, "webkit_web_view_get_user_content_manager")(view);
        type NewScript = unsafe extern "C" fn(*const c_char, c_int, c_int, Pointer, Pointer) -> Pointer;
        let script = function::<NewScript>(&library, "webkit_user_script_new")(SAME_WINDOW.as_ptr(), 0, 0, ptr::null_mut(), ptr::null_mut());
        function::<unsafe extern "C" fn(Pointer, Pointer)>(&library, "webkit_user_content_manager_add_script")(content, script);
        function::<unsafe extern "C" fn(Pointer, Pointer)>(&library, "gtk_container_add")(window, view);
        type Connect = unsafe extern "C" fn(Pointer, *const c_char, extern "C" fn(Pointer, Pointer), Pointer, Pointer, c_int) -> c_ulong;
        function::<Connect>(&library, "g_signal_connect_data")(window, c"destroy".as_ptr(), on_close, ptr::null_mut(), ptr::null_mut(), 0);
        function::<GetLoad>(&library, "webkit_web_view_load_uri")(view, site.start.as_ptr());
        function::<unsafe extern "C" fn(Pointer)>(&library, "gtk_widget_show_all")(window);
        function::<unsafe extern "C" fn(c_uint, extern "C" fn(Pointer) -> c_int, Pointer) -> c_uint>(&library, "g_timeout_add")(700, look, ptr::null_mut());
        let run = *function::<unsafe extern "C" fn()>(&library, "gtk_main");
        VIEW.set(view);
        SITE.set(Some(site));
        LIBRARY.set(Some(library));
        // Se Kalulu si chiude, si chiude anche la finestra.
        std::thread::spawn(|| {
            let mut rest = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut rest).ok();
            std::process::exit(0);
        });
        run();
    }
    std::process::exit(0)
}

type GetLoad = unsafe extern "C" fn(Pointer, *const c_char);

/// I nomi delle funzioni che servono: così una prova dice subito se ne manca una.
#[cfg(test)]
const NEEDED: [&str; 24] = [
    "gtk_init_check", "gtk_window_new", "gtk_window_set_title", "gtk_window_set_default_size", "gtk_container_add", "gtk_widget_show_all", "gtk_main",
    "g_signal_connect_data", "g_timeout_add", "g_list_free_full", "webkit_web_context_new_ephemeral", "webkit_web_view_new_with_context",
    "webkit_web_view_get_settings", "webkit_settings_set_user_agent", "webkit_web_view_get_user_content_manager", "webkit_user_script_new",
    "webkit_user_content_manager_add_script", "webkit_web_view_load_uri", "webkit_web_view_get_uri", "webkit_web_view_get_context",
    "webkit_web_context_get_cookie_manager", "webkit_cookie_manager_get_cookies", "webkit_cookie_manager_get_cookies_finish", "soup_cookie_get_name",
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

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
    fn only_a_proven_login_counts() {
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(proven(&[pair("VISITOR", "x")], GOOGLE.proof), None);
        assert_eq!(proven(&[pair("sp_t", "1"), pair("sp_dc", "")], SPOTIFY.proof), None);
        assert_eq!(proven(&[pair("sp_t", "1"), pair("sp_dc", "abc")], SPOTIFY.proof).unwrap(), "sp_t=1; sp_dc=abc");
    }
}
