fn main() {
    kalulu_token::serve_if_asked();
    eprintln!("Kalulu uses this, it isn't meant to be run by hand");
    std::process::exit(2);
}
