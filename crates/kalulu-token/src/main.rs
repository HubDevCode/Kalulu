fn main() {
    kalulu_token::serve_if_asked();
    eprintln!("Serve a Kalulu, non si lancia a mano");
    std::process::exit(2);
}
