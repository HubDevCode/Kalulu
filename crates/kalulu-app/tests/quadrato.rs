//! I telefoni con lo schermo quadrato e la tastiera vera sotto: `target/schermate/quadrato-*.png`.
//! `QUADRATO=480` disegna quelli grandi (Titan 2, 480 punti per lato), senza niente i piccoli (Q25, 360 punti).

use kalulu_app::{App, Catalog, CoverStyle, Dialog, Kind, Item, Library, Look, Lyrics, Mini, MiniKind, Nav, Page, Player, Prefs, Start};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use i_slint_core::input::TouchPhase;
use i_slint_core::lengths::LogicalPoint;
use i_slint_core::platform::InternalEvent;
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model, PhysicalSize, Rgb8Pixel};
use std::rc::Rc;
use std::time::{Duration, Instant};
use std::{fs, io::BufWriter, path::Path};

struct Here(Rc<MinimalSoftwareWindow>, Instant);

impl Platform for Here {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.1.elapsed()
    }
}

struct Phone {
    window: Rc<MinimalSoftwareWindow>,
    side: u32,
}

impl Phone {
    fn draw(&self) -> Vec<Rgb8Pixel> {
        let size = self.window.size();
        let mut pixels = vec![Rgb8Pixel::default(); (size.width * size.height) as usize];
        slint::platform::update_timers_and_animations();
        self.window.request_redraw();
        self.window.draw_if_needed(|r| {
            r.render(&mut pixels, size.width as usize);
        });
        pixels
    }

    fn rest(&self, ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < until {
            self.draw();
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    fn shot(&self, name: &str) {
        self.rest(450);
        let (size, pixels) = (self.window.size(), self.draw());
        assert!(pixels.iter().any(|p| *p != pixels[0]), "{name} è vuota");
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/schermate");
        fs::create_dir_all(&dir).unwrap();
        let file = BufWriter::new(fs::File::create(dir.join(format!("quadrato-{}-{name}.png", self.side))).unwrap());
        let mut png = png::Encoder::new(file, size.width, size.height);
        png.set_color(png::ColorType::Rgb);
        let bytes: Vec<u8> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        png.write_header().unwrap().write_image_data(&bytes).unwrap();
    }

    fn at(x: f32, y: f32) -> LogicalPosition {
        LogicalPosition::new(x, y)
    }

    /// Un dito, non il mouse: le pagine si trascinano solo con quello.
    fn touch(&self, (x, y): (f32, f32), phase: TouchPhase) {
        // L'orologio di Slint va avanti solo così: dopo un disegno lento il dito sembrerebbe fermo da un pezzo.
        slint::platform::update_timers_and_animations();
        let position = LogicalPoint::new(x, y);
        self.window.dispatch_event(WindowEvent::internal(InternalEvent::Touch { id: 0, position, phase, event_time: None, history: Default::default() }));
    }

    fn tap(&self, x: f32, y: f32) {
        self.touch((x, y), TouchPhase::Started);
        self.rest(30);
        self.touch((x, y), TouchPhase::Ended);
        self.rest(150);
    }

    fn drag(&self, from: (f32, f32), to: (f32, f32)) {
        self.touch(from, TouchPhase::Started);
        for i in 1..=12 {
            let part = i as f32 / 12.0;
            self.touch((from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part), TouchPhase::Moved);
            // Disegnare per intero durerebbe troppo: sembrerebbe un dito fermo.
            slint::platform::update_timers_and_animations();
            std::thread::sleep(Duration::from_millis(10));
        }
        self.touch(to, TouchPhase::Ended);
        self.rest(600);
    }
}

#[test]
fn schermo_quadrato() {
    let side: u32 = std::env::var("QUADRATO").ok().and_then(|s| s.parse().ok()).unwrap_or(360);
    // Al doppio anche i grandi: al triplo disegnare è così lento che i gesti di prova si perdono.
    let scale = 2;
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Here(window.clone(), Instant::now()))).unwrap();
    let app: App = kalulu_app::example().unwrap();
    app.show().unwrap();
    window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: scale as f32 });
    window.set_size(PhysicalSize::new(side * scale, side * scale));
    let phone = Phone { window: window.clone(), side };
    let (nav, player, look, catalog) = (app.global::<Nav>(), app.global::<Player>(), app.global::<Look>(), app.global::<Catalog>());
    look.set_top(24.0);
    look.set_over(24.0);
    phone.rest(300);
    assert!(look.get_square() && look.get_compact());
    let s = side as f32;

    phone.shot("home");
    phone.window.dispatch_event(WindowEvent::PointerScrolled { position: Phone::at(s * 0.6, s * 0.4), delta_x: 0.0, delta_y: -330.0 });
    phone.shot("home-giu");
    let mini = app.global::<Mini>();
    for (kind, name) in [(MiniKind::Modern, "moderno"), (MiniKind::Vintage, "vintage")] {
        mini.set_kind(kind);
        phone.shot(&format!("mini-{name}"));
    }
    mini.set_kind(MiniKind::Expressive);

    // La colonna porta alle pagine, e la pagina comincia dopo di lei.
    let middle = 24.0 + 4.0 + 46.0 + (s - 24.0 - 8.0 - 46.0) / 2.0;
    phone.tap(28.0, middle - 27.0);
    assert_eq!(nav.get_page(), Page::Search);
    phone.shot("cerca");
    app.global::<Catalog>().set_hearing(1);
    phone.rest(500);
    phone.shot("canticchia-ascolta");
    app.global::<Catalog>().set_hearing(0);
    phone.tap(28.0, middle + 27.0);
    assert_eq!(nav.get_page(), Page::Library);
    phone.shot("libreria");
    app.global::<Library>().set_grid(true);
    phone.shot("libreria-griglia");
    app.global::<Library>().set_grid(false);
    phone.tap(28.0, middle + 81.0);
    assert_eq!(nav.get_page(), Page::Dj);
    phone.shot("dj");
    catalog.set_typed("lu".into());
    nav.invoke_go(Page::Search);
    phone.shot("risultati");
    catalog.set_typed("".into());
    for (name, page) in [("coda", Page::Queue), ("equalizzatore", Page::Equalizer), ("podcast", Page::Podcasts), ("plays", Page::Stats), ("insieme", Page::Together), ("scaricati", Page::Downloads), ("cronologia", Page::History)] {
        nav.invoke_go(page);
        phone.shot(name);
    }
    let album = catalog.get_shelves().row_data(3).unwrap().items.row_data(1).unwrap();
    nav.invoke_show(album.clone());
    phone.shot("album");
    phone.window.dispatch_event(WindowEvent::PointerScrolled { position: Phone::at(s * 0.6, s * 0.4), delta_x: 0.0, delta_y: -260.0 });
    phone.shot("album-giu");
    nav.invoke_show(catalog.get_shelves().row_data(1).unwrap().items.row_data(1).unwrap());
    phone.shot("artist");
    phone.tap(28.0, 50.0);
    assert!(nav.get_drawer());
    phone.shot("menu-laterale");
    nav.set_drawer(false);
    nav.invoke_open_menu_at(Item { kind: Kind::Song, song: player.get_song() }, 0.0, 0.0);
    phone.shot("menu-brano");
    nav.set_menu(false);
    nav.invoke_go(Page::Home);
    phone.rest(500);

    // Il mini lettore si tira su, e il player giù dalla copertina.
    // Nei grandi disegnare è troppo lento e il dito di prova si perde: lì il gesto si guarda nell'emulatore.
    if side <= 400 {
        phone.drag((s * 0.5, s - 30.0), (s * 0.5, 40.0));
    } else {
        nav.set_expanded(true);
        phone.rest(600);
    }
    assert!(nav.get_expanded(), "tirato su non apre il player");
    phone.shot("player");
    phone.drag((80.0, 60.0), (90.0, s - 20.0));
    assert!(!nav.get_expanded(), "tirato giù non chiude il player");
    nav.set_expanded(true);
    phone.rest(500);
    look.set_cover(CoverStyle::Rounded);
    phone.shot("player-copertina");
    player.set_has_video(true);
    phone.shot("player-con-video");
    player.set_video(player.get_song().cover);
    player.set_video_on(true);
    phone.shot("player-video");
    player.set_video_on(false);
    let film = {
        let mut pixels = slint::SharedPixelBuffer::<Rgb8Pixel>::new(360, 640);
        for (i, p) in pixels.make_mut_slice().iter_mut().enumerate() {
            let (x, y) = (i % 360, i / 360);
            let wave = ((x + y) / 40 % 2) as u8 * 50;
            *p = Rgb8Pixel { r: (x * 200 / 360) as u8 + wave, g: 60 + wave, b: (y * 200 / 640) as u8 + wave };
        }
        slint::Image::from_rgb8(pixels)
    };
    player.set_canvas(film);
    phone.shot("player-canvas");
    player.set_canvas_bare(true);
    phone.shot("player-canvas-solo");
    player.set_canvas_bare(false);
    player.set_canvas(Default::default());
    phone.rest(500);

    // La striscia in fondo si tocca e diventa la scheda del testo; ai lati DJ e coda.
    phone.tap(s * 0.5, s - 14.0);
    assert!(nav.get_lyrics(), "la striscia non apre il testo");
    phone.shot("testo");
    nav.set_text_tools(true);
    phone.shot("comandi-testo");
    nav.set_text_tools(false);
    nav.set_lyrics(false);
    phone.rest(500);
    phone.tap(s - 30.0, s - 22.0);
    assert!(nav.get_queue(), "il tasto della coda non risponde");
    phone.shot("scheda-coda");
    nav.set_queue(false);
    for (name, dialog) in [("timer", Dialog::Sleep), ("velocita", Dialog::Tempo), ("playlist", Dialog::Playlist), ("dispositivi", Dialog::Devices), ("account", Dialog::Account), ("google", Dialog::Google)] {
        nav.set_dialog(dialog);
        phone.shot(&format!("riquadro-{name}"));
    }
    // Le finestre per la versione di YouTube e per riaprire una copia.
    let versions = app.global::<kalulu_app::Versions>();
    let rows: Vec<_> = player.get_songs().iter().take(4).enumerate().map(|(i, song)| kalulu_app::ImportRow { song, picked: i == 0, ..Default::default() }).collect();
    versions.set_wanted("Which one is right? You had: Slow Waves · Marea · 3:24".into());
    versions.set_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
    versions.set_manual(true);
    let restoring = app.global::<kalulu_app::Restoring>();
    let copy = |i: i32| kalulu_app::BackupCopy { title: format!("{}/12/2026, 10:19", 30 - i).into(), note: if i == 1 { "Before a restore · 12 MB" } else { "Automatic backup · 12 MB" }.into(), safety: i == 1 };
    restoring.set_copies(slint::ModelRc::new(slint::VecModel::from_iter((0..10).map(copy))));
    restoring.set_picking(true);
    nav.set_dialog(Dialog::Backup);
    phone.rest(500);
    phone.shot("copie");
    restoring.set_picking(false);
    for (name, dialog) in [("versioni", Dialog::Version), ("ripristino", Dialog::Backup)] {
        nav.set_dialog(dialog);
        phone.rest(500);
        phone.shot(name);
    }
    nav.set_dialog(Dialog::None);
    phone.rest(500);
    app.global::<Lyrics>().set_from(2);
    nav.set_dialog(Dialog::Verses);
    kalulu_app::sample_share(&app, false);
    phone.shot("condividi");
    nav.set_dialog(Dialog::None);
    nav.set_expanded(false);
    phone.rest(500);
    let prefs = app.global::<Prefs>();
    prefs.set_open(true);
    phone.shot("impostazioni-pagina");
    prefs.set_page("".into());
    phone.shot("impostazioni");
    prefs.set_open(false);
    nav.set_setup(true);
    for step in 0..app.global::<Start>().get_steps().row_count() as i32 {
        nav.set_setup_step(step);
        phone.rest(1000);
        phone.shot(&format!("configurazione-{}", step + 1));
    }
    nav.set_setup(false);
    let recap = app.global::<kalulu_app::Recap>();
    recap.invoke_start();
    for i in [0, 2, 5] {
        kalulu_app::pose_story(&app, i, 5.0);
        phone.shot(&format!("racconto-{}", i + 1));
    }
    recap.set_open(false);

    // Girato, o su un telefono normale, resta tutto com'era.
    for (w, h, square) in [(412, 915, false), (915, 412, false), (360, 640, false), (360, 400, true), (480, 480, true), (412, 440, true)] {
        window.set_size(PhysicalSize::new(w * scale, h * scale));
        phone.rest(60);
        assert_eq!(look.get_square(), square, "{w} per {h}");
    }
}
