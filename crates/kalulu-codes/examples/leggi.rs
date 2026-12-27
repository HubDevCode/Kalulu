//! Prova a mano: `cargo run -p kalulu-codes --example leggi -- foto.jpg …` scrive il numero di ogni codice.

fn main() {
    for path in std::env::args().skip(1) {
        let picture = image::open(&path).expect("immagine illeggibile").into_luma8();
        let (width, height) = (picture.width() as usize, picture.height() as usize);
        let start = std::time::Instant::now();
        let code = kalulu_codes::find(kalulu_codes::Look { light: &picture, width, height });
        println!("{path}: {code:?} in {:?}", start.elapsed());
    }
}
