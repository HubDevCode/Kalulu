//! Il coniglio che riconosce la musica attorno, o quella che suona il computer.

use super::*;
use kalulu_player::capture::{Source, record};
use kalulu_services::recognize::{LISTEN, RATE};

pub(super) fn connect(app: &App) {
    app.global::<Catalog>().on_recognize(|| with(|e| e.recognize()));
}

impl Engine {
    /// Toccandolo di nuovo mentre ascolta smette.
    fn recognize(&self) {
        if let Some(stop) = self.hearing.take() {
            stop.store(true, Relaxed);
            return self.show_hearing(0, "");
        }
        let Some(app) = self.app.upgrade() else { return };
        let source = if app.global::<Catalog>().get_hear_computer() { Source::System } else { Source::Microphone };
        let stop = Arc::new(AtomicBool::new(false));
        self.hearing.replace(Some(stop.clone()));
        self.show_hearing(1, "");
        let recognizer = self.recognizer.clone();
        std::thread::spawn(move || {
            let still = || !stop.load(Relaxed);
            let audio = record(&source, RATE, LISTEN, |level| {
                on_screen(move |e| e.ui(|app| app.global::<Catalog>().set_loudness(level.clamp(0.0, 1.0))));
                still()
            });
            let failed = |text: &'static str| on_screen(move |e| {
                e.hearing.take();
                e.show_hearing(0, text);
            });
            let audio = match audio {
                Ok(Some(audio)) => audio,
                Ok(None) => return,
                Err(error) => {
                    eprintln!("ascolto: {error}");
                    return failed("Non riesco ad ascoltare: controlla il microfono");
                }
            };
            on_screen(|e| e.show_hearing(2, ""));
            let found = recognizer.recognize(&audio);
            if !still() {
                return;
            }
            match found {
                Ok(Some(found)) => on_screen(move |e| {
                    e.hearing.take();
                    e.show_hearing(0, &format!("{} · {}", found.title, found.artist));
                    e.recognized(found);
                }),
                Ok(None) => failed("Non lo conosco: avvicinati alla musica e riprova"),
                Err(error) => {
                    eprintln!("riconoscimento: {error}");
                    failed("Non riesco a cercarlo adesso")
                }
            }
        });
    }

    fn show_hearing(&self, phase: i32, text: &str) {
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_hearing(phase);
            catalog.set_heard(text.into());
            catalog.set_loudness(0.0);
        });
    }

    fn recognized(&self, found: kalulu_services::Recognized) {
        let Some(id) = found.video_id.clone() else {
            return self.toast("Trovato, ma su YouTube Music non c'è");
        };
        let song = yt::Song {
            id,
            title: found.title,
            artists: vec![yt::ArtistRef { id: None, name: found.artist }],
            thumbnail: found.cover,
            ..Default::default()
        };
        self.toast_with(&format!("È {}", song.title), "Ascolta", move |e| e.player.play_radio(song));
    }
}
