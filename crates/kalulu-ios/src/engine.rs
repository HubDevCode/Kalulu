//! Il motore visto da Swift: ogni cosa che si vede arriva con `told`, ogni gesto parte con `kalulu_call`.

use kalulu_app::glass::{self, Picture};
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

type Told = extern "C" fn(name: *const c_char, json: *const c_char);
type Reply = extern "C" fn(context: *mut c_void, json: *const c_char);

static TOLD: OnceLock<Told> = OnceLock::new();

/// # Safety
/// `text` è un testo C che vive finché dura la chiamata.
unsafe fn text(text: *const c_char) -> String {
    unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
}

fn told(name: &'static str, json: &str) {
    if let (Some(told), Ok(name), Ok(json)) = (TOLD.get(), CString::new(name), CString::new(json)) {
        told(name.as_ptr(), json.as_ptr());
    }
}

/// # Safety
/// I testi sono testi C, e le due funzioni restano valide per sempre.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kalulu_start(home: *const c_char, cache: *const c_char, dark: bool, answer: kalulu_phone::Answer, say: Told) {
    let (home, cache) = unsafe { (PathBuf::from(text(home)), PathBuf::from(text(cache))) };
    if TOLD.set(say).is_err() {
        return;
    }
    kalulu_phone::start(answer);
    let run = move || {
        if let Err(e) = glass::run(&home, &cache, dark, told) {
            eprintln!("Kalulu won't start: {e}");
            told("failed", &format!("{:?}", e.to_string()));
        }
    };
    // Gli altri thread nascono da questo: i 512 KB che iOS dà ai suoi non basterebbero.
    if let Err(e) = std::thread::Builder::new().name("kalulu".into()).stack_size(8 << 20).spawn(run) {
        eprintln!("Kalulu won't start: {e}");
    }
}

/// # Safety
/// Sono testi C.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kalulu_set(name: *const c_char, json: *const c_char) {
    unsafe { glass::change(&text(name), &text(json)) };
}

struct Waiting(Option<Reply>, *mut c_void);
// SAFETY: `context` si restituisce soltanto, e chi lo dà sa che la risposta arriva da un altro thread.
unsafe impl Send for Waiting {}

/// # Safety
/// `name` e `json` sono testi C; `reply` riceve `context` una volta sola.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kalulu_call(name: *const c_char, json: *const c_char, context: *mut c_void, reply: Option<Reply>) {
    let waiting = Waiting(reply, context);
    let done = move |json: &str| {
        let waiting = waiting;
        if let Waiting(Some(reply), context) = waiting {
            reply(context, CString::new(json).unwrap_or_default().as_ptr());
        }
    };
    unsafe { glass::order(&text(name), &text(json), done) };
}

/// # Safety
/// Sono testi C.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kalulu_tell(what: *const c_char, news: *const c_char) {
    unsafe { kalulu_phone::tell(&text(what), &text(news)) };
}

#[unsafe(no_mangle)]
pub extern "C" fn kalulu_seen(now: bool) {
    glass::seen(now);
}

#[unsafe(no_mangle)]
pub extern "C" fn kalulu_dark(on: bool) {
    glass::dark(on);
}

#[unsafe(no_mangle)]
pub extern "C" fn kalulu_save() {
    glass::save();
}

/// # Safety
/// `sound` contiene `count` campioni.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kalulu_heard(sound: *const f32, count: usize) {
    kalulu_phone::heard(unsafe { std::slice::from_raw_parts(sound, count) });
}

/// # Safety
/// I due piani hanno i byte che dicono, almeno finché dura la chiamata.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn kalulu_frame(y: *const u8, y_bytes: usize, row: usize, uv: *const u8, uv_bytes: usize, uv_row: usize, width: usize, height: usize, turn: i32) {
    let (y, uv) = unsafe { (std::slice::from_raw_parts(y, y_bytes), std::slice::from_raw_parts(uv, uv_bytes)) };
    if uv.is_empty() {
        return;
    }
    kalulu_phone::frame(kalulu_phone::Frame { y, u: uv, v: &uv[1..], width, height, row, chroma_row: uv_row, chroma_step: 2, turn, mirror: false });
}

#[repr(C)]
pub struct Shown {
    bytes: *const u8,
    length: usize,
    width: u32,
    height: u32,
    channels: u32,
    owner: *mut c_void,
}

fn show(picture: Option<Arc<Picture>>) -> Shown {
    let Some(p) = picture else {
        return Shown { bytes: std::ptr::null(), length: 0, width: 0, height: 0, channels: 0, owner: std::ptr::null_mut() };
    };
    Shown { bytes: p.bytes.as_ptr(), length: p.bytes.len(), width: p.width, height: p.height, channels: p.channels, owner: Arc::into_raw(p).cast_mut().cast() }
}

#[unsafe(no_mangle)]
pub extern "C" fn kalulu_picture_get(number: u64) -> Shown {
    show(glass::picture(number))
}

/// # Safety
/// `url` è un testo C.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kalulu_cover(url: *const c_char, side: u32) -> Shown {
    show(glass::cover(&unsafe { text(url) }, side).map(Arc::new))
}

/// # Safety
/// `owner` viene da un'immagine di qui, e una volta sola.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kalulu_picture_free(owner: *mut c_void) {
    if !owner.is_null() {
        drop(unsafe { Arc::from_raw(owner.cast::<Picture>()) });
    }
}
