// Le versioni finite non aprono la finestra nera della riga di comando.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(target_os = "android")]
fn main() {}

#[cfg(not(target_os = "android"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Le finestre di accesso e la pagina nascosta sono questo stesso programma, rilanciato.
    kalulu_token::serve_if_asked();
    kalulu_app::run()
}
