//! Il coniglio nella ricerca, fotogramma per fotogramma: `target/schermate/ricerca-*.png`. Ascolta, cerca, e
//! poi trova il brano oppure no; alla fine tutto torna al suo posto.

use kalulu_app::{App, Catalog, Look, Match, Nav, Page, Player, Song};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, Model, PhysicalSize, Rgb8Pixel};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use std::{fs, io::BufWriter, path::Path};

/// L'orologio lo sposta la prova: così i fotogrammi sono sempre gli stessi, per quanto sia lento disegnarli.
struct Here(Rc<MinimalSoftwareWindow>, Rc<Cell<u64>>);

impl Platform for Here {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }

    fn duration_since_start(&self) -> Duration {
        Duration::from_millis(self.1.get())
    }
}

struct Film {
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<u64>>,
}

impl Film {
    fn wait(&self, ms: u64) {
        for _ in 0..ms.div_ceil(20) {
            self.clock.set(self.clock.get() + 20);
            slint::platform::update_timers_and_animations();
            // Chi si muove guarda i valori quando si disegna: basta un disegno finto.
            self.window.request_redraw();
            self.window.draw_if_needed(|_| {});
        }
    }

    fn draw(&self) -> (u32, u32, Vec<Rgb8Pixel>) {
        let size = self.window.size();
        let mut pixels = vec![Rgb8Pixel::default(); (size.width * size.height) as usize];
        self.window.request_redraw();
        self.window.draw_if_needed(|r| {
            r.render(&mut pixels, size.width as usize);
        });
        (size.width, size.height, pixels)
    }

    /// Una striscia di disegni, uno ogni tanti millesimi quanti dice `steps`.
    fn strip(&self, name: &str, steps: &[u64]) {
        let mut shots = Vec::new();
        for step in steps {
            self.wait(*step);
            shots.push(self.draw());
        }
        let (width, height) = (shots[0].0, shots[0].1);
        let mut bytes = Vec::new();
        for y in 0..height as usize {
            for (w, _, pixels) in &shots {
                let from = y * *w as usize;
                bytes.extend(pixels[from..from + *w as usize].iter().flat_map(|p| [p.r, p.g, p.b]));
            }
        }
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/schermate");
        fs::create_dir_all(&dir).unwrap();
        let file = BufWriter::new(fs::File::create(dir.join(format!("ricerca-{name}.png"))).unwrap());
        let mut png = png::Encoder::new(file, width * shots.len() as u32, height);
        png.set_color(png::ColorType::Rgb);
        png.write_header().unwrap().write_image_data(&bytes).unwrap();
    }
}

#[test]
fn il_coniglio_nella_ricerca() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let clock = Rc::new(Cell::new(0));
    slint::platform::set_platform(Box::new(Here(window.clone(), clock.clone()))).unwrap();
    let app: App = kalulu_app::example().unwrap();
    app.show().unwrap();
    let film = Film { window: window.clone(), clock };
    let (nav, look, catalog, found) = (app.global::<Nav>(), app.global::<Look>(), app.global::<Catalog>(), app.global::<Match>());
    let song = catalog.get_songs().row_data(0).unwrap();
    // Come fa il motore quando la pagina ha finito di abbassarsi.
    let weak = app.as_weak();
    found.on_close(move || {
        let app = weak.unwrap();
        app.global::<Match>().set_state(0);
        app.global::<Match>().set_leaving(false);
    });
    // Il player che sale dalla pastiglia: il colore sfuma, non cambia di colpo.
    let player = app.global::<Player>();
    let named = |title: &str| Song { title: title.into(), artist: "Artisti con un nome molto lungo, tanti e tutti insieme".into(), ..song.clone() };
    look.set_phone(true);
    window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });
    window.set_size(PhysicalSize::new(412, 850));
    for (i, title) in ["Corto", "Un titolo giusto giusto", "Un titolo che è davvero lungo tanto e non ci sta"].into_iter().enumerate() {
        player.set_songs(slint::ModelRc::from([named(title)]));
        player.set_current(0);
        film.wait(400);
        film.strip(&format!("titolo-{i}"), &[20, 2600, 1400]);
    }
    nav.set_expanded(true);
    film.strip("player-sale", &[40, 40, 60, 80, 100, 160, 1400]);
    nav.set_expanded(false);
    film.strip("player-scende", &[40, 40, 60, 80, 100, 160]);
    player.set_songs(slint::ModelRc::from([song.clone()]));

    look.set_over(24.0);
    catalog.set_humming(true);
    for (name, width, height, phone) in [("telefono", 412, 850, true), ("quadrato", 360, 360, true), ("computer", 1200, 800, false)] {
        look.set_phone(phone);
        window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });
        window.set_size(PhysicalSize::new(width, height));
        nav.invoke_go(Page::Home);
        film.wait(400);
        nav.invoke_go(Page::Search);
        film.wait(600);
        film.strip(&format!("{name}-1-fermo"), &[20]);
        catalog.set_seeking(true);
        catalog.set_suggestions(slint::ModelRc::from(["lucio dalla".into(), "marea".into()]));
        catalog.set_hearing(1);
        catalog.set_loudness(0.6);
        film.strip(&format!("{name}-2-ascolta"), &[100, 160, 200, 500, 400, 260]);
        assert!(!catalog.get_seeking(), "ascoltando si lascia il campo");
        catalog.set_hearing(2);
        catalog.set_loudness(0.0);
        film.strip(&format!("{name}-3-cerca"), &[140, 300, 600]);
        found.set_song(song.clone());
        found.set_sure("34%".into());
        found.set_playable(true);
        catalog.set_hearing(0);
        found.set_state(1);
        film.strip(&format!("{name}-4-trovato"), &[60, 240, 200, 160, 160, 160, 200, 600]);
        found.invoke_leave();
        film.strip(&format!("{name}-5-chiude"), &[120, 120, 120, 160, 700]);
        assert_eq!(found.get_state(), 0, "la pagina se n'è andata da sola");
        catalog.set_hearing(2);
        film.wait(900);
        found.set_message("I don't know this tune. Hum the best known part, close to the microphone.".into());
        catalog.set_hearing(0);
        found.set_state(2);
        film.strip(&format!("{name}-6-non-trovato"), &[60, 300, 200, 200, 300, 1000, 1300, 3300]);
        found.invoke_leave();
        film.wait(1200);
        assert_eq!(found.get_state(), 0);
    }
}
