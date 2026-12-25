fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Gli stessi file di traduzione li legge `kalulu-lang` per i testi che nascono da Rust.
    let config = slint_build::CompilerConfiguration::new().with_bundled_translations("../../lang").with_default_translation_context(slint_build::DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/app.slint", config)?;
    if std::env::var("CARGO_CFG_TARGET_OS")? == "windows" {
        windows_resources()?;
    }
    Ok(())
}

/// Icona, versione e manifesto dentro a `kalulu.exe`.
fn windows_resources() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR")?);
    let folder = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR")?).join("windows");
    let version = std::env::var("CARGO_PKG_VERSION")?;
    let number = |name: &str| std::env::var(format!("CARGO_PKG_VERSION_{name}"));
    let numbers = format!("{},{},{},0", number("MAJOR")?, number("MINOR")?, number("PATCH")?);
    let text = std::fs::read_to_string(folder.join("kalulu.rc"))?.replace("NUMERI", &numbers).replace("VERSIONE", &version);
    let (source, object) = (out.join("kalulu.rc"), out.join("risorse.o"));
    std::fs::write(&source, text)?;
    let tool = std::env::var("WINDRES").unwrap_or_else(|_| "x86_64-w64-mingw32-windres".into());
    let done = std::process::Command::new(&tool).arg("-I").arg(&folder).arg(&source).arg(&object).status().map_err(|e| format!("{tool}: {e}"))?;
    if !done.success() {
        return Err(format!("{tool}: {done}").into());
    }
    println!("cargo:rustc-link-arg-bins={}", object.display());
    println!("cargo:rerun-if-changed={}", folder.display());
    Ok(())
}
