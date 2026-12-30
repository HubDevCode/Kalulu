//! Prova dal vivo, senza account: `cargo run -p kalulu-spotify --example codice -- 26560102031 …`
//! dal numero di un codice a barre al brano di YouTube Music, o ai brani della lista.

use kalulu_spotify::{Library, Resolver, Spotify, Target};
use kalulu_youtube::{Locale, YouTube};
use std::sync::Arc;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let data = kalulu_data::Data::in_memory()?;
    let resolver = Resolver::new(Arc::new(YouTube::new(Locale::system(), None)), data.clone());
    // Come nell'app di chi non ha collegato Spotify.
    let signed_out = Spotify::new(Default::default(), Box::new(|_| {}), None, Box::new(|_| {}));
    let library = Library::new(signed_out, data, resolver.clone());
    for number in std::env::args().skip(1) {
        match library.scanned(number.parse()?)? {
            Some(Target::Track(id)) => {
                let track = library.track(&id)?;
                let found = resolver.resolve(&track);
                println!("{number}: «{}» di {} → {:?}", track.name, track.artists[0].name, found.song().map(|s| (&s.id, &s.title, s.artist_names())));
            }
            Some(Target::List(source)) => {
                let open = library.open(&source);
                open.tracks.load_more()?;
                println!("{number}: {source} «{}», {} brani letti", open.info().unwrap_or_default().title, open.tracks.state().items.len());
            }
            other => println!("{number}: {other:?}"),
        }
    }
    Ok(())
}
