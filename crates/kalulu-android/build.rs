//! Un simbolo che manca si scopre qui, non quando il telefono apre l'app.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "android") {
        println!("cargo::rustc-link-arg-cdylib=-Wl,-z,defs");
    }
    println!("cargo::rerun-if-changed=build.rs");
}
