//! Il punto da cui Android fa partire Kalulu.

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    if let Err(e) = kalulu_app::phone::run(app) {
        eprintln!("Kalulu non parte: {e}");
    }
}
