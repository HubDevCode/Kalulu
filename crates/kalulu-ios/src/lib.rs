//! Il ponte tra Rust e l'app per iPhone. Per ora ci passano i colori e i disegni di Kalulu, che così restano gli
//! stessi di Android e computer; il motore passerà da qui. L'elenco per Swift è in `include/kalulu_ios.h`.

// Gli stessi file dell'app, non una copia: se cambia il coniglio, cambia dappertutto.
#[allow(dead_code)]
#[path = "../../kalulu-app/src/bunny.rs"]
mod bunny;
#[path = "../../kalulu-app/src/stave.rs"]
mod stave;
mod forms;
mod palette;

use std::ffi::{CStr, CString, c_char};

fn hand(text: String) -> *mut c_char {
    CString::new(text).unwrap_or_default().into_raw()
}

/// # Safety
/// `out` deve avere posto per [`palette::ROLES`] numeri.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kalulu_palette(seed: u32, light: bool, black: bool, style: i32, out: *mut u32) {
    let colors = palette::palette(seed, light, black, style);
    unsafe { std::ptr::copy_nonoverlapping(colors.as_ptr(), out, colors.len()) };
}

/// # Safety
/// `rgba` deve contenere `pixels` punti da quattro byte.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kalulu_main_color(rgba: *const u8, pixels: usize) -> u32 {
    palette::main_color(unsafe { std::slice::from_raw_parts(rgba, pixels * 4) })
}

/// # Safety
/// `id` deve essere un testo C.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kalulu_outline(id: *const c_char) -> *mut c_char {
    hand(forms::outline(&unsafe { CStr::from_ptr(id) }.to_string_lossy()))
}

#[unsafe(no_mangle)]
pub extern "C" fn kalulu_melting(ms: f32, much: f32) -> *mut c_char {
    hand(forms::melting(ms, much))
}

#[unsafe(no_mangle)]
pub extern "C" fn kalulu_bunny(solid: bool, time: f32, search: f32, loud: f32, dance: f32, joy: f32) -> *mut c_char {
    hand(bunny::acting(solid, time, bunny::Act { search, loud, dance, joy }))
}

#[unsafe(no_mangle)]
pub extern "C" fn kalulu_intro(solid: bool, time: f32, leave: f32) -> *mut c_char {
    hand(bunny::intro(solid, time, leave))
}

#[unsafe(no_mangle)]
pub extern "C" fn kalulu_stave(width: f32, height: f32, time: f32, flow: f32, loud: f32) -> *mut c_char {
    hand(stave::lines(width, height, time, flow, loud))
}

#[unsafe(no_mangle)]
pub extern "C" fn kalulu_stave_at(x: f32, time: f32, flow: f32, loud: f32) -> f32 {
    stave::height(x, time, flow, loud)
}

/// # Safety
/// `text` deve venire da una di queste funzioni, e una volta sola.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kalulu_free(text: *mut c_char) {
    drop(unsafe { CString::from_raw(text) });
}
