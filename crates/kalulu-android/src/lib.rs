//! Il punto da cui Android fa partire Kalulu.

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    if let Err(e) = kalulu_app::phone::run(app) {
        eprintln!("Kalulu non parte: {e}");
    }
}

/// Skia già compilata usa una funzione della libreria C++ più nuova di quella dell'NDK 28: l'impronta di
/// un pezzo di memoria. Conta solo che sia sempre la stessa per gli stessi byte (qui FNV-1a).
#[cfg(target_os = "android")]
#[unsafe(export_name = "_ZNSt6__ndk113__hash_memoryEPKvm")]
unsafe extern "C" fn hash_memory(data: *const u8, length: usize) -> usize {
    // SAFETY: Skia passa un pezzo valido di `length` byte; se è vuoto il puntatore può essere nullo.
    let bytes = if length == 0 { &[] } else { unsafe { std::slice::from_raw_parts(data, length) } };
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ *byte as usize).wrapping_mul(0x100_0000_01b3))
}
