//! Il coniglio nella ricerca, fotogramma per fotogramma: `target/schermate/ricerca-*.png`. Ascolta, cerca, e
//! poi trova il brano oppure no; alla fine tutto torna al suo posto.

use kalulu_app::{Accounts, App, Bench, Catalog, Dialog, ImportRow, ImportStep, Imports, Item, Kind, Look, Lyrics, Match, Nav, Page, Player, Scan, Singers, Song, Verse};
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
    testi_al_passo(&app, &film);
    tasti(&app, &film, &song);
    artisti(&app, &film, &song);
    nav.set_expanded(false);

    look.set_over(24.0);
    for (name, width, height, phone) in [("telefono", 412, 850, true), ("quadrato", 360, 360, true), ("computer", 1200, 800, false)] {
        look.set_phone(phone);
        window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });
        window.set_size(PhysicalSize::new(width, height));
        nav.invoke_go(Page::Home);
        film.wait(400);
        importa(&app, &film, name);
        avviso(&app, &film, name);
        nav.invoke_go(Page::Search);
        film.wait(600);
        film.strip(&format!("{name}-1-fermo"), &[20]);
        // Il coniglio diventa la fotocamera e torna coniglio.
        let scan = app.global::<Scan>();
        scan.set_picture(song.cover.clone());
        scan.set_live(true);
        scan.set_open(true);
        film.strip(&format!("{name}-apre-fotocamera"), &[40, 60, 60, 60, 80, 120, 300]);
        let open = film.draw();
        scan.set_open(false);
        film.strip(&format!("{name}-chiude-fotocamera"), &[40, 60, 60, 60, 80, 120, 300]);
        let back = film.draw();
        assert!(open.2 != back.2, "la fotocamera non se n'è andata");
        // Trovato il codice si passa dal riquadro al brano.
        scan.set_open(true);
        film.wait(900);
        found.set_song(song.clone());
        found.set_sure("".into());
        found.set_playable(true);
        found.set_scanned(true);
        scan.set_open(false);
        found.set_state(1);
        film.strip(&format!("{name}-codice-trovato"), &[60, 120, 160, 200, 200, 200, 700]);
        found.invoke_leave();
        film.wait(1200);
        assert_eq!(found.get_state(), 0, "trovato un codice la pagina non si chiude");
        scan.set_live(false);
        found.set_scanned(false);
        // Nessuno è sicuro: si sceglie.
        let songs = catalog.get_songs();
        let guesses: Vec<_> = (0..4).filter_map(|i| songs.row_data(i)).enumerate().map(|(i, s)| Song { length: format!("{}%", 16 - i * 3).into(), ..s }).collect();
        found.set_others(slint::ModelRc::from(guesses.as_slice()));
        found.set_unsure(true);
        found.set_state(1);
        film.strip(&format!("{name}-forse"), &[1900]);
        found.invoke_leave();
        film.wait(1200);
        assert_eq!(found.get_state(), 0, "la seconda volta di fila la pagina non si chiude");
        found.set_unsure(false);
        found.set_others(Default::default());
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

/// Comunque si apra la scheda, il testo sta già dov'è la musica.
fn testi_al_passo(app: &App, film: &Film) {
    let (nav, lyrics) = (app.global::<Nav>(), app.global::<Lyrics>());
    let sing = |line: i32| {
        lyrics.set_lit(ModelRc::from((0..24).map(|i| i == line).collect::<Vec<_>>().as_slice()));
        lyrics.set_line(line);
        lyrics.set_last_lit(line);
    };
    let play = |ms: u64| {
        for _ in 0..ms / 20 {
            film.wait(20);
            film.draw();
        }
    };
    let different = |a: &[Rgb8Pixel], b: &[Rgb8Pixel]| a.iter().zip(b).filter(|(a, b)| a.r.abs_diff(b.r).max(a.g.abs_diff(b.g)) > 24).count();
    // La riga cambia a scheda chiusa: aprendola le altre non devono arrivare in ritardo.
    sing(3);
    nav.set_lyrics(true);
    play(1600);
    nav.set_lyrics(false);
    play(600);
    sing(16);
    play(1200);
    nav.set_lyrics(true);
    play(400);
    let early = film.draw();
    play(2000);
    let late = film.draw();
    film.save("testi-apertura", &[early.clone(), late.clone()]);
    let moved = different(&early.2, &late.2);
    // Scorso col dito e richiuso: riaprendo segue di nuovo la musica.
    let at = |y: f32| LogicalPosition::new(200.0, y);
    film.window.dispatch_event(WindowEvent::PointerPressed { position: at(300.0), button: PointerEventButton::Left });
    for step in 1..=20 {
        film.window.dispatch_event(WindowEvent::PointerMoved { position: at(300.0 + step as f32 * 15.0) });
        film.wait(20);
    }
    film.window.dispatch_event(WindowEvent::PointerReleased { position: at(600.0), button: PointerEventButton::Left });
    play(1200);
    let scrolled = film.draw();
    nav.set_lyrics(false);
    play(900);
    nav.set_lyrics(true);
    play(2400);
    let again = film.draw();
    film.save("testi-riaperti", &[scrolled.clone(), again.clone()]);
    let (away, back) = (different(&scrolled.2, &late.2), different(&again.2, &late.2));
    println!("versi: in ritardo {moved}, spostati {away}, riaperti {back}");
    assert!(away > 2000, "il dito non ha spostato il testo");
    assert!(back < 200, "riaperta, la scheda non segue la musica: {back}");
    assert!(moved < 1200, "i versi arrivano dopo la scheda: {moved}");
    nav.set_lyrics(false);
    play(800);
}

/// I tasti di album e playlist, sugli schermi stretti: nessuno esce dal bordo.
fn tasti(app: &App, film: &Film, song: &Song) {
    let (nav, catalog) = (app.global::<Nav>(), app.global::<Catalog>());
    let (page, can, size) = (nav.get_page(), catalog.get_can_save(), film.window.size());
    nav.set_expanded(false);
    nav.set_item(Item { kind: Kind::Album, song: Song { title: "Un album dal titolo lungo (Deluxe Edition)".into(), ..song.clone() } });
    nav.set_page(Page::Collection);
    for save in [true, false] {
        catalog.set_can_save(save);
        for width in [320, 341, 360, 393, 412, 480] {
            film.window.set_size(PhysicalSize::new(width, 850));
            film.wait(1200);
            film.draw();
            film.save(&format!("tasti-{width}-{save}"), &[film.draw()]);
            // Toccando vicino al bordo si apre il menu, e il suo tasto comincia abbastanza a sinistra da starci tutto.
            nav.set_menu(false);
            for y in (200..700).step_by(12) {
                let position = LogicalPosition::new(width as f32 - 36.0, y as f32);
                film.window.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
                film.window.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
                film.wait(20);
                if nav.get_menu() {
                    break;
                }
            }
            assert!(nav.get_menu(), "a {width} il tasto del menu non si trova");
            assert!(nav.get_menu_x() + 44.0 <= width as f32 - 8.0, "a {width} il tasto comincia a {}", nav.get_menu_x());
            nav.set_menu(false);
            film.wait(600);
        }
    }
    catalog.set_can_save(can);
    nav.set_page(page);
    film.window.set_size(size);
    nav.set_expanded(true);
    film.wait(1200);
}

/// L'avviso in basso: il tasto si legge intero e il pulsante della libreria si alza.
fn avviso(app: &App, film: &Film, name: &str) {
    let nav = app.global::<Nav>();
    let (toast, action) = (nav.get_toast(), nav.get_toast_action());
    nav.invoke_go(Page::Library);
    let mut shots = Vec::new();
    for (text, key) in [("", ""), ("Playlist deleted", "Undo"), ("Non consiglierò più un artista dal nome lunghissimo che va a capo", "Annulla"), ("Copiato", "")] {
        nav.set_toast_action(key.into());
        nav.set_toast(text.into());
        nav.set_toasts(nav.get_toasts() + 1);
        for _ in 0..20 {
            film.wait(40);
            film.draw();
        }
        let up = nav.get_lifted();
        assert!(if text.is_empty() { up == 0.0 } else { up >= 62.0 }, "«{text}» alza di {up}");
        shots.push(film.draw());
    }
    film.save(&format!("avviso-{name}"), &shots);
    nav.set_toast(toast);
    nav.set_toast_action(action);
    film.wait(600);
}

/// L'importazione, un passo dopo l'altro.
fn importa(app: &App, film: &Film, name: &str) {
    let (nav, imports, accounts) = (app.global::<Nav>(), app.global::<Imports>(), app.global::<Accounts>());
    let covers = app.global::<Catalog>().get_songs();
    let row = |i: usize, title: &str, note: &str, picked: bool, state: i32, progress: f32| ImportRow {
        song: Song { title: title.into(), artist: note.into(), ..covers.row_data(i % covers.row_count()).unwrap() },
        picked,
        state,
        progress,
    };
    let mut shots = Vec::new();
    let mut shot = || {
        for _ in 0..30 {
            film.wait(40);
            film.draw();
        }
        shots.push(film.draw());
    };
    let google = accounts.get_google();
    accounts.set_google("Vera".into());
    nav.invoke_go(Page::Imports);
    imports.set_last("Serate and 2 more".into());
    imports.set_last_note("To check: 7".into());
    imports.set_step(ImportStep::From);
    shot();
    imports.set_step(ImportStep::Link);
    shot();
    let picks: Vec<_> = [("Serate", "48 songs"), ("Viaggio", "112 songs"), ("Studio tranquillo", "35 songs"), ("Palestra", "64 songs"), ("Domenica", "21 songs"), ("Un nome di playlist lunghissimo che non ci sta", "9 songs"), ("Estate", "80 songs")]
        .iter()
        .enumerate()
        .map(|(i, (t, n))| row(i, t, n, i % 3 != 2, 0, 0.0))
        .collect();
    imports.set_rows(ModelRc::from(picks.as_slice()));
    imports.set_linked(false);
    imports.set_picked(5);
    imports.set_step(ImportStep::Pick);
    shot();
    let going = [row(0, "Serate", "48 songs", false, 3, 1.0), row(1, "Viaggio", "40 of 112", false, 2, 0.36), row(2, "Studio tranquillo", "Waiting", false, 1, 0.0), row(3, "Palestra", "Stopped", false, 4, 0.0)];
    imports.set_rows(ModelRc::from(going.as_slice()));
    imports.set_step(ImportStep::Run);
    shot();
    imports.set_found("153".into());
    imports.set_total("of 160 songs imported".into());
    let songs = |n: usize, note: &str| ModelRc::from((0..n).map(|i| Song { artist: note.into(), ..covers.row_data(i % covers.row_count()).unwrap() }).collect::<Vec<_>>().as_slice());
    imports.set_doubtful(songs(3, "Maybe it's a live version · Marea"));
    imports.set_missing(songs(2, "Vera Nova"));
    imports.set_step(ImportStep::Done);
    shot();
    imports.set_choosing("Notte sul mare".into());
    imports.set_wanted("Which one is right? You had: Marea · 3:42".into());
    imports.set_choices(ModelRc::from([row(0, "Notte sul mare (Live)", "Marea · 4:10", true, 0, 0.0), row(1, "Notte sul mare", "Marea · 3:42", false, 0, 0.0), row(2, "Notte sul mare", "I Satelliti · 3:39", false, 0, 0.0)].as_slice()));
    nav.set_dialog(Dialog::Choice);
    shot();
    nav.set_dialog(Dialog::None);
    film.wait(600);
    accounts.set_google(google);
    film.save(&format!("importa-{name}"), &shots);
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
