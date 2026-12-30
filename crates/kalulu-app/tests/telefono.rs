//! Il dito sul telefono: ciò che si trascina, si tiene premuto e scorre. Senza finestra né rete.

use kalulu_app::{App, Dialog, Fresh, Look, Lyrics, Nav, Page, Player, Prefs, Start, Tilt, CoverStyle, Cinema, Aside, Mini, MiniKind, MiniBack, Catalog};
use i_slint_core::input::TouchPhase;
use i_slint_core::lengths::LogicalPoint;
use i_slint_core::platform::InternalEvent;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, Model, PhysicalSize, Rgb8Pixel};
use std::cell::RefCell;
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
    at: RefCell<(f32, f32)>,
}

impl Phone {
    fn frame(&self) {
        slint::platform::update_timers_and_animations();
        // Si disegna davvero: chi non disegna non si accorge se la finestra smette di aggiornarsi.
        self.window.draw_if_needed(|r| {
            let size = self.window.size();
            r.render(&mut vec![Rgb8Pixel::default(); (size.width * size.height) as usize], size.width as usize);
        });
    }

    fn rest(&self, ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < until {
            self.frame();
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    /// Un dito, non il mouse: le pagine si trascinano solo con quello.
    fn touch(&self, phase: TouchPhase) {
        let (x, y) = *self.at.borrow();
        let position = LogicalPoint::new(x, y);
        self.window.dispatch_event(WindowEvent::internal(InternalEvent::Touch { id: 0, position, phase, event_time: None, history: Default::default() }));
    }

    fn down(&self, x: f32, y: f32) {
        self.at.replace((x, y));
        self.frame();
        self.touch(TouchPhase::Started);
    }

    /// Porta il dito in un punto, a passi, in `ms` millesimi.
    fn slide(&self, x: f32, y: f32, ms: u64) {
        let from = *self.at.borrow();
        for i in 1..=12 {
            let part = i as f32 / 12.0;
            self.at.replace((from.0 + (x - from.0) * part, from.1 + (y - from.1) * part));
            self.touch(TouchPhase::Moved);
            self.frame();
            std::thread::sleep(Duration::from_millis(ms / 12));
        }
    }

    fn up(&self) {
        self.touch(TouchPhase::Ended);
        self.frame();
    }

    fn tap(&self, x: f32, y: f32) {
        self.down(x, y);
        self.rest(30);
        self.up();
        self.rest(150);
    }

    fn pixels(&self) -> Vec<Rgb8Pixel> {
        let size = self.window.size();
        let mut pixels = vec![Rgb8Pixel::default(); (size.width * size.height) as usize];
        slint::platform::update_timers_and_animations();
        self.window.request_redraw();
        self.window.draw_if_needed(|r| {
            r.render(&mut pixels, size.width as usize);
        });
        pixels
    }

    fn shot(&self, name: &str) {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/schermate");
        fs::create_dir_all(&dir).unwrap();
        let (size, pixels) = (self.window.size(), self.pixels());
        let file = BufWriter::new(fs::File::create(dir.join(format!("dito-{name}.png"))).unwrap());
        let mut png = png::Encoder::new(file, size.width, size.height);
        png.set_color(png::ColorType::Rgb);
        let bytes: Vec<u8> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        png.write_header().unwrap().write_image_data(&bytes).unwrap();
    }
}

/// Le righe da `from` a `to` di due immagini sono uguali?
fn same(a: &[Rgb8Pixel], b: &[Rgb8Pixel], from: usize, to: usize) -> bool {
    a[from * 412..to * 412] == b[from * 412..to * 412]
}

#[test]
fn il_dito() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Here(window.clone(), Instant::now()))).unwrap();
    window.set_size(PhysicalSize::new(412, 915));
    let app: App = kalulu_app::example().unwrap();
    app.show().unwrap();
    let phone = Phone { window, at: RefCell::default() };
    let (nav, player, look, lyrics) = (app.global::<Nav>(), app.global::<Player>(), app.global::<Look>(), app.global::<Lyrics>());
    // Le barre di sistema di un telefono vero.
    look.set_top(32.0);
    look.set_over(32.0);
    look.set_bottom(24.0);
    phone.rest(300);
    assert!(look.get_compact() && look.get_under() > 150.0, "sotto: {}", look.get_under());
    phone.shot("home");

    // Di lato si muove solo la riga, anche se il dito poi va un po' in giù.
    nav.invoke_go(Page::Home);
    phone.rest(200);
    let before = phone.pixels();
    phone.down(330.0, 400.0);
    phone.slide(230.0, 406.0, 120);
    phone.slide(225.0, 520.0, 120);
    let during = phone.pixels();
    phone.up();
    assert!(before != during, "la riga non si è mossa");
    assert!(same(&before, &during, 100, 180), "la pagina si è mossa insieme alla riga");
    phone.rest(900);

    // L'accesso rapido: un lancio cambia pagina, quello opposto torna esattamente dov'era, un tratto corto pure.
    nav.invoke_go(Page::Search);
    phone.rest(200);
    nav.invoke_go(Page::Home);
    phone.rest(400);
    let first = phone.pixels();
    let swipe = |from: f32, to: f32, ms: u64| {
        phone.down(from, 400.0);
        phone.slide(to, 403.0, ms);
        phone.up();
        phone.rest(700);
        phone.pixels()
    };
    let second = swipe(330.0, 180.0, 90);
    phone.shot("rapido-pagina-2");
    assert!(!same(&first, &second, 320, 720), "il lancio non ha cambiato pagina");
    phone.rest(400);
    assert!(same(&second, &phone.pixels(), 320, 720), "la riga si muove ancora da sola");
    assert!(same(&first, &swipe(120.0, 270.0, 90), 320, 720), "tornando indietro non si ritrova la prima pagina");
    assert!(same(&first, &swipe(300.0, 270.0, 400), 320, 720), "un tratto corto non torna al suo posto");
    // Riprendendola al volo segue il dito da dove si trova.
    phone.down(330.0, 400.0);
    phone.slide(180.0, 403.0, 90);
    phone.up();
    phone.rest(60);
    assert!(same(&first, &swipe(150.0, 330.0, 90), 320, 720), "presa al volo non torna indietro");

    // Dall'alto si trascina giù e la pagina si ricarica; un tratto corto non basta, e più in basso si scorre.
    let fresh = app.global::<Fresh>();
    phone.down(200.0, 300.0);
    phone.slide(205.0, 380.0, 200);
    phone.up();
    assert!(!fresh.get_busy(), "ricarica con un tratto troppo corto");
    phone.rest(400);
    phone.down(200.0, 300.0);
    phone.slide(205.0, 520.0, 250);
    phone.shot("ricarica-tirata");
    phone.up();
    assert!(fresh.get_busy(), "trascinando giù non si ricarica");
    phone.rest(500);
    phone.shot("ricarica");
    fresh.set_busy(false);
    phone.rest(500);
    phone.down(200.0, 600.0);
    phone.slide(200.0, 300.0, 200);
    phone.rest(200);
    phone.up();
    phone.rest(900);
    phone.shot("ricarica-sotto");
    phone.down(200.0, 300.0);
    phone.slide(200.0, 500.0, 200);
    phone.up();
    assert!(!fresh.get_busy(), "ricarica anche a metà pagina");
    phone.rest(900);

    // Tenuto premuto un brano si apre il menu, e quello non parte.
    nav.invoke_go(Page::History);
    phone.rest(400);
    phone.shot("cronologia");
    let playing = player.get_song().id;
    phone.down(180.0, 510.0);
    phone.rest(700);
    assert!(nav.get_menu(), "la pressione lunga non apre il menu");
    phone.up();
    phone.rest(500);
    assert_eq!(player.get_song().id, playing, "tenendo premuto è partito il brano");
    phone.shot("menu");
    // Il menu si trascina giù e si chiude.
    phone.down(200.0, 300.0);
    phone.slide(200.0, 620.0, 150);
    phone.shot("menu-tirato");
    phone.up();
    phone.rest(500);
    assert!(!nav.get_menu(), "il menu non si chiude trascinandolo");

    // Buttato giù il mini player si chiude; un tratto piccolo, o cambiare idea, non basta.
    let closed = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = closed.clone();
    player.on_close(move || count.set(count.get() + 1));
    nav.invoke_go(Page::Home);
    phone.rest(300);
    phone.down(150.0, 780.0);
    phone.slide(150.0, 800.0, 200);
    phone.rest(150);
    phone.up();
    phone.rest(600);
    assert_eq!(closed.get(), 0, "il mini player si chiude con un tratto piccolo");
    phone.down(150.0, 780.0);
    phone.slide(150.0, 850.0, 200);
    phone.shot("mini-giu");
    phone.up();
    phone.rest(320);
    phone.shot("mini-chiuso");
    phone.rest(400);
    assert_eq!(closed.get(), 1, "il mini player non si chiude buttandolo giù");
    assert!(!nav.get_expanded(), "chiudendolo si apre il player");
    // La musica d'esempio non si ferma: torna su da solo.
    phone.rest(1500);
    // Fermata davvero, non resta niente a dire che non c'è musica.
    let songs = player.get_songs();
    player.set_songs(Default::default());
    phone.rest(500);
    phone.shot("mini-niente");
    assert!(look.get_under() < 100.0, "senza musica il mini player c'è ancora");
    player.set_songs(songs);
    phone.rest(500);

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

    // Il nome dell'artista nel player grande: si preme dalla prima all'ultima lettera, corto o lungo che sia.
    let asked = Rc::new(std::cell::Cell::new(0));
    app.global::<kalulu_app::Singers>().on_ask({ let asked = asked.clone(); move || asked.set(asked.get() + 1) });
    let playing = player.get_song();
    nav.set_expanded(true);
    phone.rest(900);
    for name in ["Ivy", "Marta Rovelli, The Night Swimmers", "Marta Rovelli, The Night Swimmers, Orchestra di Piazza Grande, Leo"] {
        let (row, all) = (player.get_current() as usize, player.get_songs());
        all.set_row_data(row, kalulu_app::Song { artist: name.into(), ..playing.clone() });
        phone.rest(200);
        phone.shot(&format!("artista-{}", name.len()));
        // Un dito vero si sposta di qualche pixel mentre preme.
        let hit = |x: f32, y: f32, slip: f32| {
            let was = asked.get();
            phone.down(x, y);
            phone.slide(x + slip, y + slip / 2.0, 40);
            phone.up();
            phone.rest(60);
            asked.get() > was
        };
        let end = (20.0 + name.len() as f32 * 7.4).clamp(110.0, 280.0);
        let mut missed = Vec::new();
        // Più giù di 661 comincia la barra del brano.
        for y in [622.0, 630.0, 640.0, 650.0, 657.0] {
            for part in 0..=5 {
                let x = 22.0 + (end - 24.0) * part as f32 / 5.0;
                for slip in [0.0, 6.0, -6.0] {
                    if !hit(x, y, slip) { missed.push((x as i32, y as i32, slip as i32)); }
                }
            }
        }
        assert!(missed.is_empty(), "{name}: tocchi persi {missed:?}");
        nav.set_expanded(true);
        phone.rest(300);
    }
    player.get_songs().set_row_data(player.get_current() as usize, playing);
    nav.set_expanded(false);
    phone.rest(500);

    // La libreria a riquadri: tre per riga.
    let page = nav.get_page();
    nav.invoke_go(kalulu_app::Page::Library);
    app.global::<kalulu_app::Library>().set_grid(true);
    phone.rest(700);
    phone.shot("libreria-tre");
    app.global::<kalulu_app::Library>().set_grid(false);

    // Trascinando una riga i tre puntini si dissolvono, dai due lati, e lasciandola tornano.
    let album = app.global::<kalulu_app::Catalog>().get_shelves().row_data(3).unwrap().items.row_data(1).unwrap();
    nav.invoke_show(album);
    phone.rest(900);
    phone.shot("riga-ferma");
    // Quanto si stacca dallo sfondo ciò che sta dove ci sono i puntini della seconda riga.
    let dots = || {
        let (pixels, wide) = (phone.pixels(), phone.window.size().width as usize);
        let ground = pixels[715 * wide + 365];
        let far = |p: &Rgb8Pixel| (p.r as i32 - ground.r as i32).abs() + (p.g as i32 - ground.g as i32).abs() + (p.b as i32 - ground.b as i32).abs();
        (694..712).flat_map(|y| (374..386).map(move |x| y * wide + x)).map(|i| far(&pixels[i])).max().unwrap()
    };
    assert!(dots() > 150, "i puntini non ci sono: {}", dots());
    for (name, to) in [("destra", 330.0), ("sinistra", 70.0)] {
        phone.down(200.0, 703.0);
        phone.slide(to, 703.0, 200);
        phone.shot(&format!("riga-{name}"));
        // A sinistra lì compare l'icona della coda, a destra non deve restare niente.
        if to > 200.0 { assert!(dots() < 30, "trascinando i puntini restano: {}", dots()); }
        phone.slide(200.0, 703.0, 200);
        phone.up();
        phone.rest(500);
        assert!(dots() > 150, "lasciata la riga i puntini non tornano");
    }
    phone.shot("riga-tornata");
    nav.invoke_go(page);
    phone.rest(500);

    // I pannelli dal basso: staccati di qualche pixel, o precisi al bordo.
    let at = |x: usize, y: usize| { let p = phone.pixels()[y * 412 + x]; (p.r, p.g, p.b) };
    for flush in [false, true] {
        look.set_flush(flush);
        nav.set_expanded(true);
        phone.rest(900);
        phone.shot(&format!("bordi-{flush}-player"));
        nav.set_queue(true);
        phone.rest(700);
        phone.shot(&format!("bordi-{flush}-coda"));
        assert_eq!(at(3, 700) == at(16, 700), flush, "la coda");
        nav.set_queue(false);
        nav.set_expanded(false);
        phone.rest(900);
        nav.set_dialog(kalulu_app::Dialog::Tempo);
        phone.rest(700);
        phone.shot(&format!("bordi-{flush}-finestra"));
        // Anche nella striscia sotto, quella della barra di Android.
        assert_eq!((at(3, 850) == at(16, 850), at(3, 905) == at(16, 905)), (flush, flush), "la finestra");
        nav.set_dialog(kalulu_app::Dialog::None);
        phone.rest(600);
        nav.set_toast("Aggiunto alla coda".into());
        nav.set_toasts(nav.get_toasts() + 1);
        phone.rest(500);
        phone.shot(&format!("bordi-{flush}-avviso"));
        nav.set_toast("".into());
        phone.rest(500);
        app.global::<Catalog>().set_picking(true);
        nav.set_page(Page::Collection);
        phone.rest(500);
        phone.shot(&format!("bordi-{flush}-scelta"));
        app.global::<Catalog>().set_picking(false);
        nav.set_page(Page::Home);
        phone.rest(400);
    }
    look.set_flush(false);

    // Il menu di lato: fascia e gruppi dal bordo sinistro alla stessa linea a destra.
    nav.set_drawer(true);
    phone.rest(800);
    phone.shot("menu-continuo");
    nav.set_drawer(false);
    phone.rest(600);

    // Il gesto Indietro lasciato a metà: il sistema si prende il dito, e i fogli dal basso restano dove sono.
    nav.set_expanded(true);
    phone.rest(600);
    let taken = |x: f32, y: f32, to: f32, wait: u64| {
        phone.down(x, y);
        phone.rest(wait);
        phone.slide(to, y + 4.0, 60);
        phone.touch(TouchPhase::Cancelled);
        phone.rest(600);
    };
    for (name, wait) in [("menu", 0), ("menu", 200), ("queue", 0), ("queue", 200), ("lyrics", 0), ("lyrics", 200)] {
        let set = |on: bool| match name {
            "menu" => nav.set_menu(on),
            "queue" => nav.set_queue(on),
            _ => nav.set_lyrics(on),
        };
        let open = || match name {
            "menu" => nav.get_menu(),
            "queue" => nav.get_queue(),
            _ => nav.get_lyrics(),
        };
        set(true);
        phone.rest(600);
        for (x, y, to) in [(2.0, 90.0, 40.0), (2.0, 600.0, 40.0), (410.0, 90.0, 370.0), (410.0, 600.0, 370.0), (4.0, 90.0, 6.0)] {
            taken(x, y, to, wait);
            assert!(open() && nav.get_expanded(), "{name}: il gesto lasciato a metà a {x},{y} lo chiude");
        }
        set(false);
        phone.rest(600);
    }
    // Toccando fuori invece si chiude ancora.
    nav.set_menu(true);
    phone.rest(600);
    phone.tap(200.0, 60.0);
    phone.rest(400);
    assert!(!nav.get_menu() && nav.get_expanded(), "toccando fuori il menu non si chiude da solo");
    nav.set_expanded(false);
    phone.rest(600);

    // Tre copertine in una riga stanno intere e ferme; con quattro il dito passa lo spazio dalle prime alle ultime.
    let catalog = app.global::<Catalog>();
    let shelves = catalog.get_shelves();
    let quick = shelves.iter().find(|s| s.style == 2).expect("mancano le scelte rapide");
    let fill = |count: usize| {
        let items: Vec<_> = quick.items.iter().take(count).collect();
        let shelf = kalulu_app::HomeShelf { style: 1, items: slint::ModelRc::new(slint::VecModel::from(items)), ..quick.clone() };
        catalog.set_shelves(slint::ModelRc::new(slint::VecModel::from(vec![shelf])));
    };
    let started = Rc::new(RefCell::new(String::new()));
    let last = started.clone();
    player.on_start(move |item| drop(last.replace(item.song.title.to_string())));
    let title = |i: usize| quick.items.row_data(i).unwrap().song.title.to_string();
    let touched = |x: f32, y: f32| {
        started.take();
        phone.tap(x, y);
        started.take()
    };
    nav.invoke_go(Page::Home);
    fill(3);
    phone.rest(400);
    phone.shot("tre-copertine");
    let y = 400.0;
    for (x, i) in [(20.0, 0), (134.0, 0), (146.0, 1), (260.0, 1), (275.0, 2), (390.0, 2)] {
        assert_eq!(touched(x, y), title(i), "tre copertine, a {x}");
    }
    let still = phone.pixels();
    phone.down(330.0, y);
    phone.slide(130.0, y, 120);
    phone.up();
    phone.rest(700);
    assert!(same(&still, &phone.pixels(), 260, 500), "tre copertine intere si spostano");
    fill(4);
    phone.rest(400);
    let start = phone.pixels();
    phone.shot("quattro-inizio");
    assert_eq!([touched(120.0, y), touched(240.0, y), touched(390.0, y)], [title(0), title(1), title(3)]);
    phone.down(330.0, y);
    phone.slide(262.0, y, 200);
    phone.rest(200);
    phone.shot("quattro-in-mezzo");
    phone.slide(190.0, y, 120);
    phone.up();
    phone.rest(900);
    phone.shot("quattro-fine");
    assert_eq!([touched(25.0, y), touched(80.0, y), touched(180.0, y), touched(300.0, y)], [title(0), title(1), title(2), title(3)]);
    phone.down(130.0, y);
    phone.slide(270.0, y, 200);
    phone.up();
    phone.rest(900);
    assert!(same(&start, &phone.pixels(), 260, 500), "tornando indietro la prima non è di nuovo grande");
    catalog.set_shelves(shelves);
    phone.rest(300);

    // Nel DJ i tre passaggi stanno in una riga; toccando una parte del brano ci si va, e così l'onda.
    nav.invoke_go(Page::Dj);
    phone.rest(400);
    phone.shot("dj");
    let sought = Rc::new(std::cell::Cell::new(-1.0));
    let at = sought.clone();
    player.on_seek(move |to| at.set(to));
    let parts: Vec<_> = player.get_deck().sections.iter().collect();
    let last = parts.last().expect("il brano d'esempio non ha parti").clone();
    let (left, wide) = (32.0, 412.0 - 64.0);
    let row = (300..520).step_by(4).find(|y| {
        sought.set(-1.0);
        phone.tap(left + wide * (last.from + last.to) / 2.0, *y as f32);
        (sought.get() - last.from).abs() < 0.001
    });
    let row = row.expect("toccando una parte non ci si va") as f32;
    phone.tap(left + wide * 0.4, row - 20.0);
    assert!((sought.get() - 0.4).abs() < 0.02, "toccando l'onda si va a {}", sought.get());
    player.set_progress(0.62);
    phone.rest(200);
    phone.shot("dj-toccato");
    nav.invoke_go(Page::Home);
    phone.rest(200);

    // I tre tipi di Meld, coi loro sfondi e tutti i tasti.
    let mini = app.global::<Mini>();
    mini.set_can_follow(true);
    phone.shot("mini-espressivo");
    let faces = [(MiniKind::Expressive, MiniBack::Themed, "espressivo-tutto"), (MiniKind::Modern, MiniBack::Themed, "moderno"), (MiniKind::Modern, MiniBack::Blurred, "moderno-sfocato"), (MiniKind::Modern, MiniBack::Gradient, "moderno-gradiente"), (MiniKind::Vintage, MiniBack::Themed, "vintage"), (MiniKind::Vintage, MiniBack::Black, "vintage-nero")];
    for (kind, back, name) in faces {
        let all = name.ends_with("tutto");
        mini.set_ring(all);
        mini.set_key_add(all);
        mini.set_key_like(all);
        mini.set_key_follow(all);
        mini.set_follow(true);
        mini.set_loaded(0.7);
        mini.set_kind(kind);
        mini.set_back(back);
        phone.rest(200);
        phone.shot(&format!("mini-{name}"));
    }
    // Il Moderno mette in pausa dalla copertina; ospiti in una stanza si toglie solo la voce.
    mini.set_back(MiniBack::Themed);
    mini.set_kind(MiniKind::Modern);
    phone.rest(200);
    let weak = app.as_weak();
    player.on_toggle(move || {
        let app = weak.unwrap();
        let player = app.global::<Player>();
        player.set_playing(!player.get_playing());
    });
    let was = player.get_playing();
    phone.tap(46.0, 788.0);
    assert!(player.get_playing() != was && !nav.get_expanded(), "la copertina non mette in pausa");
    phone.shot("mini-moderno-pausa");
    phone.tap(46.0, 788.0);
    mini.set_guest(true);
    let quiet = Rc::new(std::cell::Cell::new(-1.0));
    let heard = quiet.clone();
    player.on_set_volume(move |v| heard.set(v));
    phone.tap(46.0, 788.0);
    assert!(quiet.get() == 0.0 && player.get_playing() == was, "da ospiti il play non toglie la voce");
    mini.set_guest(false);
    mini.set_kind(MiniKind::Expressive);
    // Di lato conta la strada, secondo la sensibilità: 60 punti non bastano, con quella al massimo sono 73.
    let changed = Rc::new(std::cell::Cell::new(0));
    let count = changed.clone();
    player.on_change(move |by| count.set(count.get() + by));
    let aside = |far: f32| {
        phone.down(200.0, 788.0);
        phone.slide(200.0 - far, 790.0, 200);
        phone.shot("mini-di-lato");
        phone.up();
        phone.rest(600);
        changed.replace(0)
    };
    assert_eq!(aside(60.0), 0, "cambia brano con un tratto corto");
    assert_eq!(aside(85.0), 0, "cambia brano prima della soglia");
    assert_eq!(aside(140.0), 1, "scorrendo il mini player non cambia brano");
    mini.set_swipe(100.0);
    assert_eq!(aside(95.0), 1, "la sensibilità non conta");
    mini.set_swipe(73.0);

    // Il mini player sale col dito e finisce da solo.
    nav.invoke_go(Page::Home);
    phone.rest(200);
    phone.down(150.0, 780.0);
    phone.slide(150.0, 560.0, 300);
    assert!(!nav.get_expanded());
    phone.shot("sale");
    phone.slide(150.0, 300.0, 300);
    phone.up();
    phone.rest(700);
    assert!(nav.get_expanded() && nav.get_risen(), "il player non è salito");
    phone.shot("player");
    // E scende, ma un piccolo tratto non basta.
    phone.down(200.0, 300.0);
    phone.slide(200.0, 380.0, 300);
    phone.rest(150);
    phone.up();
    phone.rest(600);
    assert!(nav.get_expanded(), "è sceso con un tratto piccolo");
    phone.down(200.0, 300.0);
    phone.slide(200.0, 560.0, 100);
    phone.shot("scende");
    phone.up();
    phone.rest(700);
    assert!(!nav.get_expanded(), "il player non è sceso");

    // Il testo segue il dito e si richiude allo stesso modo.
    nav.set_expanded(true);
    phone.rest(600);
    phone.down(200.0, 880.0);
    phone.slide(200.0, 400.0, 200);
    phone.up();
    phone.rest(600);
    assert!(nav.get_lyrics(), "il testo non è salito");
    phone.down(200.0, 80.0);
    phone.slide(200.0, 500.0, 200);
    phone.up();
    phone.rest(600);
    assert!(!nav.get_lyrics() && nav.get_expanded(), "il testo non è sceso");

    // La copertina toccata si ingrandisce, segue il dito e si richiude con un tocco.
    let tilt = app.global::<Tilt>();
    phone.tap(200.0, 380.0);
    assert!(tilt.get_open(), "toccando la copertina non si ingrandisce");
    phone.shot("copertina-arriva");
    phone.rest(900);
    tilt.set_x(-8.0);
    tilt.set_y(11.0);
    phone.shot("copertina-grande");
    tilt.set_x(0.0);
    tilt.set_y(0.0);
    phone.down(200.0, 450.0);
    phone.slide(320.0, 470.0, 200);
    phone.shot("copertina-dito");
    phone.up();
    phone.rest(900);
    assert!(tilt.get_open(), "trascinandola si chiude");
    phone.tap(200.0, 450.0);
    phone.rest(600);
    assert!(!tilt.get_open() && nav.get_expanded(), "un tocco non la rimpicciolisce");
    // Spenta dalle impostazioni non fa niente; accesa anche nel player, si inclina lì.
    look.set_cover_zoom(false);
    phone.tap(200.0, 380.0);
    assert!(!tilt.get_open(), "si ingrandisce anche se è spenta");
    look.set_cover_zoom(true);
    look.set_cover_live(true);
    look.set_cover(CoverStyle::Rounded);
    tilt.set_x(-8.0);
    tilt.set_y(11.0);
    phone.rest(400);
    phone.shot("copertina-viva");
    look.set_cover(CoverStyle::Vinyl);
    phone.rest(200);
    phone.shot("vinile-vivo");
    look.set_cover_live(false);
    tilt.set_x(0.0);
    tilt.set_y(0.0);

    // Il videoclip ha il suo tasto in basso a destra, e a tutto schermo ci sono i comandi di Meld.
    let cinema = app.global::<Cinema>();
    let mut frame = slint::SharedPixelBuffer::<Rgb8Pixel>::new(320, 180);
    for (i, p) in frame.make_mut_slice().iter_mut().enumerate() {
        *p = Rgb8Pixel { r: (i % 320 / 2) as u8, g: 70, b: (i / 320) as u8 };
    }
    player.set_video_on(true);
    player.set_video(slint::Image::from_rgb8(frame));
    phone.rest(400);
    phone.shot("video");
    phone.tap(374.0, 441.0);
    assert!(cinema.get_open(), "il tasto del video non apre lo schermo intero");
    phone.window.set_size(PhysicalSize::new(800, 400));
    phone.rest(600);
    phone.shot("cinema");
    cinema.set_aside(Aside::Lyrics);
    phone.rest(600);
    phone.shot("cinema-testo");
    cinema.set_aside(Aside::None);
    cinema.set_subtitles(true);
    phone.rest(400);
    phone.tap(200.0, 130.0);
    phone.rest(500);
    assert!(!cinema.get_controls(), "un tocco non nasconde i comandi");
    phone.shot("cinema-sottotitoli");
    phone.tap(200.0, 130.0);
    phone.rest(500);
    assert!(cinema.get_controls(), "un tocco non li rimostra");
    phone.tap(48.0, 72.0);
    assert!(!cinema.get_open() && nav.get_expanded(), "non si esce dallo schermo intero");
    phone.window.set_size(PhysicalSize::new(412, 915));
    player.set_video_on(false);
    player.set_video(Default::default());
    phone.rest(600);

    // Fermi davanti al Canvas resta solo lui; un tocco e torna il player.
    let mut colors = slint::SharedPixelBuffer::<Rgb8Pixel>::new(90, 160);
    colors.make_mut_slice().fill(Rgb8Pixel { r: 90, g: 40, b: 120 });
    player.set_canvas(slint::Image::from_rgb8(colors));
    player.set_playing(true);
    let touch = || nav.set_touches(nav.get_touches() + 1);
    phone.rest(1500);
    touch();
    phone.rest(2000);
    assert!(!player.get_canvas_bare(), "il tocco non ha fatto ripartire i tre secondi");
    phone.rest(1600);
    assert!(player.get_canvas_bare(), "il Canvas non si è ingrandito da solo");
    if let Some(mut verse) = lyrics.get_verses().row_data(lyrics.get_line().max(0) as usize) {
        verse.text = "Una frase molto lunga che su un telefono non può stare tutta su una riga sola".into();
        lyrics.get_verses().set_row_data(lyrics.get_line().max(0) as usize, verse);
    }
    phone.rest(900);
    phone.shot("canvas-da-solo");
    touch();
    phone.tap(200.0, 400.0);
    phone.rest(500);
    assert!(!player.get_canvas_bare(), "toccando non è tornato il player");
    // Quello ingrandito apposta non se ne va al primo tocco qualunque.
    phone.tap(200.0, 400.0);
    phone.rest(500);
    assert!(player.get_canvas_bare(), "il tocco non ingrandisce più il Canvas");
    touch();
    phone.rest(300);
    assert!(player.get_canvas_bare(), "si è chiuso il Canvas scelto da chi ascolta");
    player.set_canvas_bare(false);
    player.set_canvas(Default::default());
    nav.set_expanded(false);

    // I generi stanno sopra al mini player e si aprono col dito.
    nav.invoke_go(Page::Search);
    phone.rest(700);
    phone.shot("cerca");
    phone.down(200.0, 600.0);
    phone.slide(200.0, 250.0, 200);
    phone.shot("generi-tirati");
    phone.up();
    phone.rest(600);
    phone.shot("generi-aperti");

    // Un avviso lungo si legge tutto.
    nav.set_toast("Non riesco a far partire il video di questo brano: YouTube chiede di accedere con il tuo account".into());
    phone.rest(500);
    phone.shot("avviso");
    nav.set_toast(Default::default());
    nav.set_drawer(true);
    phone.rest(600);
    phone.shot("cassetto");
    phone.down(200.0, 500.0);
    phone.slide(40.0, 505.0, 150);
    phone.up();
    phone.rest(500);
    assert!(!nav.get_drawer(), "il cassetto non si chiude trascinandolo");

    // Le impostazioni scorrono: a metà strada si vedono le due pagine, alla fine solo quella nuova.
    let prefs = app.global::<Prefs>();
    prefs.set_open(true);
    phone.rest(600);
    let before = phone.pixels();
    prefs.set_old_page(prefs.get_page());
    prefs.set_old_title(prefs.get_title());
    prefs.set_old_groups(prefs.get_groups());
    prefs.set_page("".into());
    prefs.set_way(-1);
    prefs.set_turns(prefs.get_turns() + 1);
    phone.rest(50);
    phone.shot("impostazioni-indietro");
    let during = phone.pixels();
    phone.rest(700);
    let after = phone.pixels();
    phone.shot("impostazioni-elenco");
    assert!(before != during && during != after, "il passaggio tra le impostazioni è un taglio");
    phone.rest(200);
    assert!(same(&after, &phone.pixels(), 100, 800), "le impostazioni si muovono ancora");
    prefs.set_open(false);
    phone.rest(500);

    // La configurazione iniziale, un passo alla volta col suo pulsante.
    // Come alla prima apertura: prima il saluto, poi i pulsanti devono rispondere.
    nav.set_setup_step(0);
    nav.set_setup(true);
    nav.set_drawn(true);
    nav.set_starting(true);
    phone.rest(8000);
    assert!(!nav.get_starting(), "il saluto non finisce");
    // Senza ridisegnare apposta: il saluto finito non deve prendersi i tocchi.
    phone.tap(340.0, 850.0);
    assert_eq!(nav.get_setup_step(), 1, "finito il saluto i pulsanti non rispondono");
    nav.set_setup_step(0);
    phone.rest(600);
    let steps = app.global::<Start>().get_steps().row_count() as i32;
    assert_eq!(steps, 10);
    for step in 0..steps {
        assert_eq!(nav.get_setup_step(), step);
        phone.shot(&format!("passo-{:02}", step + 1));
        phone.tap(340.0, 850.0);
        if step == 0 {
            phone.shot("passo-a-meta");
        }
        phone.rest(450);
    }
    assert!(!nav.get_setup(), "la configurazione non finisce");
}
