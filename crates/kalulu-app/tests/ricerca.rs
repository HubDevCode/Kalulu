//! Il coniglio nella ricerca, fotogramma per fotogramma: `target/schermate/ricerca-*.png`. Ascolta, cerca, e
//! poi trova il brano oppure no; alla fine tutto torna al suo posto.

use kalulu_app::{App, Bench, Catalog, Dialog, Look, Lyrics, Match, Nav, Page, Player, Singers, Song, Verse};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model, ModelRc, PhysicalSize, Rgb8Pixel};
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
        self.save(name, &shots);
    }

    fn save(&self, name: &str, shots: &[(u32, u32, Vec<Rgb8Pixel>)]) {
        let (width, height) = (shots[0].0, shots[0].1);
        let mut bytes = Vec::new();
        for y in 0..height as usize {
            for (w, _, pixels) in shots {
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
    look.set_rise_fade(true);
    nav.set_expanded(true);
    film.strip("player-sale-sfumato", &[40, 40, 60, 80, 100, 160, 1400]);
    look.set_rise_fade(false);
    player.set_songs(slint::ModelRc::from([song.clone()]));
    testi(&app, &film);
    artisti(&app, &film, &song);
    nav.set_expanded(false);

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

/// La scheda dei testi: si tira su col dito, comincia dall'alto e finisce in fondo.
fn testi(app: &App, film: &Film) {
    let (nav, look, lyrics) = (app.global::<Nav>(), app.global::<Look>(), app.global::<Lyrics>());
    let words = ["La città si accende piano", "sopra i tetti e le antenne", "conto i passi lungo la strada", "e la notte mi risponde", "Resta ancora per un giro solo", "finché il disco smette di girare"];
    let verses: Vec<Verse> = (0..24).map(|i| Verse { text: words[i % 6].into(), start: i as i32 * 3000, end: i as i32 * 3000 + 2900, ..Default::default() }).collect();
    lyrics.set_verses(ModelRc::from(verses.as_slice()));
    lyrics.set_synced(true);
    lyrics.set_source("LRCLIB".into());
    lyrics.set_writers("Vera Nova, Leo Brando".into());
    let sing = |line: i32| {
        lyrics.set_lit(ModelRc::from((0..24).map(|i| i == line).collect::<Vec<_>>().as_slice()));
        lyrics.set_line(line);
        lyrics.set_last_lit(line);
    };
    for (name, label) in [("con", true), ("senza", false)] {
        look.set_lyrics_label(label);
        sing(4);
        film.wait(1500);
        film.strip(&format!("scritta-{name}"), &[20]);
    }
    for (name, line) in [("inizio", 0), ("meta", 12)] {
        sing(line);
        film.wait(1500);
        // Il dito tira su la striscia, piano: un disegno ogni tanto.
        let at = |y: f32| LogicalPosition::new(200.0, y);
        let mut shots = Vec::new();
        film.window.dispatch_event(WindowEvent::PointerPressed { position: at(800.0), button: PointerEventButton::Left });
        for step in 1..=60 {
            film.window.dispatch_event(WindowEvent::PointerMoved { position: at(800.0 - step as f32 * 12.0) });
            film.wait(20);
            if [3, 8, 14, 22, 32, 44, 60].contains(&step) {
                shots.push(film.draw());
            }
        }
        film.save(&format!("testi-salgono-{name}"), &shots);
        film.window.dispatch_event(WindowEvent::PointerReleased { position: at(80.0), button: PointerEventButton::Left });
        film.wait(1200);
        assert!(nav.get_lyrics(), "tirata su, la scheda resta aperta");
        nav.set_lyrics(false);
        film.wait(800);
    }
    nav.set_lyrics(true);
    let mut shots = Vec::new();
    for line in [-1, 0, 2, 4, 6, 12, 20, 23] {
        sing(line);
        film.wait(2400);
        shots.push(film.draw());
    }
    film.save("testi-canzone", &shots);
    nav.set_lyrics(false);
    film.wait(800);
}

/// Gli artisti da scegliere, da due a nove.
fn artisti(app: &App, film: &Film, song: &Song) {
    let singers = app.global::<Singers>();
    let mut shots = Vec::new();
    let names = ["Vera Nova", "Marea", "Quartiere 9 e gli amici del sabato", "Alba Conti", "I Satelliti", "Leo Brando", "Nadir", "Lucio", "Zeta"];
    let rows: [&[usize]; 8] = [&[2], &[2, 1], &[2, 2], &[2, 3], &[3, 3], &[2, 3, 2], &[3, 2, 3], &[3, 3, 3]];
    for row in rows {
        let mut all = names.iter().enumerate().map(|(i, name)| Song { id: format!("a{i}").into(), title: (*name).into(), cover: if i % 4 == 3 { Default::default() } else { song.cover.clone() }, ..song.clone() });
        let benches: Vec<Bench> = row.iter().map(|n| Bench { people: ModelRc::from(all.by_ref().take(*n).collect::<Vec<_>>().as_slice()) }).collect();
        singers.set_benches(ModelRc::from(benches.as_slice()));
        singers.set_widest(*row.iter().max().unwrap() as i32);
        app.global::<Nav>().set_dialog(Dialog::Artists);
        // I ritratti compaiono solo se qualcuno li disegna davvero.
        for _ in 0..16 {
            film.wait(100);
            film.draw();
        }
        shots.push(film.draw());
        app.global::<Nav>().set_dialog(Dialog::None);
        film.wait(600);
    }
    film.save("artisti", &shots);
    // Toccare il nome li chiede al motore.
    let asked = Rc::new(Cell::new(0));
    let seen = asked.clone();
    singers.on_ask(move || seen.set(seen.get() + 1));
    for y in (400..760).step_by(6) {
        let position = LogicalPosition::new(60.0, y as f32);
        if asked.get() > 0 {
            break;
        }
        film.window.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
        film.window.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
        film.wait(40);
    }
    assert_eq!(asked.get(), 1, "il nome dell'artista si tocca");
    film.wait(800);
}
