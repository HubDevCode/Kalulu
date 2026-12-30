//! Il mouse sul computer: ciò che sul telefono si fa col dito. Senza finestra né rete.

use kalulu_app::{App, Dialog, Catalog, Cinema, CoverStyle, Fresh, Library, Look, Lyrics, Mini, MiniKind, Nav, Page, Player, Verse};
use i_slint_core::accessibility::AccessibleStringProperty;
use i_slint_core::item_tree::ItemRc;
use i_slint_core::lengths::LogicalPoint;
use i_slint_core::window::WindowInner;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model, PhysicalSize, Rgb8Pixel};
use std::cell::{Cell, RefCell};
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

struct Mouse {
    window: Rc<MinimalSoftwareWindow>,
    at: Cell<(f32, f32)>,
}

impl Mouse {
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
            slint::platform::update_timers_and_animations();
            self.window.draw_if_needed(|r| {
                let size = self.window.size();
                r.render(&mut vec![Rgb8Pixel::default(); (size.width * size.height) as usize], size.width as usize);
            });
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    fn to(&self, x: f32, y: f32) {
        let from = self.at.get();
        for i in 1..=8 {
            let part = i as f32 / 8.0;
            let position = LogicalPosition::new(from.0 + (x - from.0) * part, from.1 + (y - from.1) * part);
            self.window.dispatch_event(WindowEvent::PointerMoved { position });
            slint::platform::update_timers_and_animations();
            std::thread::sleep(Duration::from_millis(8));
        }
        self.at.set((x, y));
        self.rest(60);
    }

    fn press(&self) {
        self.window.dispatch_event(WindowEvent::PointerPressed { position: self.here(), button: PointerEventButton::Left });
    }

    fn release(&self) {
        self.window.dispatch_event(WindowEvent::PointerReleased { position: self.here(), button: PointerEventButton::Left });
        self.rest(60);
    }

    fn here(&self) -> LogicalPosition {
        LogicalPosition::new(self.at.get().0, self.at.get().1)
    }

    fn click(&self, x: f32, y: f32) {
        self.to(x, y);
        self.press();
        self.release();
    }

    fn drag(&self, from: (f32, f32), to: (f32, f32)) {
        self.to(from.0, from.1);
        self.press();
        self.to(to.0, to.1);
        self.release();
    }

    fn shot(&self, name: &str) {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/schermate");
        fs::create_dir_all(&dir).unwrap();
        let (size, pixels) = (self.window.size(), self.draw());
        let file = BufWriter::new(fs::File::create(dir.join(format!("mouse-{name}.png"))).unwrap());
        let mut png = png::Encoder::new(file, size.width, size.height);
        png.set_color(png::ColorType::Rgb);
        let bytes: Vec<u8> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        png.write_header().unwrap().write_image_data(&bytes).unwrap();
    }
}

/// Dove stanno nella finestra, in ordine, le frasi del testo piccolo: inizio e altezza.
fn sung(app: &App, count: usize) -> Vec<(f32, f32)> {
    fn walk(item: ItemRc, found: &mut Vec<(usize, f32, f32)>) {
        let label = item.accessible_string_property(AccessibleStringProperty::Label);
        if let Some(n) = label.and_then(|l| l.strip_prefix("frase ")?.split(' ').next()?.parse().ok()) {
            let place = item.geometry();
            found.push((n, item.map_to_window(LogicalPoint::new(place.origin.x, place.origin.y)).y, place.size.height));
        }
        let mut next = item.first_child();
        while let Some(one) = next {
            next = one.next_sibling();
            walk(one, found);
        }
    }
    let mut found = Vec::new();
    walk(ItemRc::new_root(WindowInner::from_pub(app.window()).component()), &mut found);
    found.sort_by_key(|f| f.0);
    // Il testo dentro la frase ha lo stesso nome: vale la frase, che viene prima.
    found.dedup_by_key(|f| f.0);
    assert_eq!(found.iter().map(|f| f.0).collect::<Vec<_>>(), (0..count).collect::<Vec<_>>());
    found.into_iter().map(|(_, y, h)| (y, h)).collect()
}

/// Il centro del pulsante con questo nome, se c'è.
fn button(app: &App, name: &str) -> Option<(f32, f32)> {
    fn look(item: ItemRc, name: &str) -> Option<(f32, f32)> {
        if item.accessible_string_property(AccessibleStringProperty::Label).is_some_and(|l| l == name) {
            let place = item.geometry();
            let at = item.map_to_window(LogicalPoint::new(place.origin.x + place.size.width / 2.0, place.origin.y + place.size.height / 2.0));
            return Some((at.x, at.y));
        }
        let mut next = item.first_child();
        while let Some(one) = next {
            next = one.next_sibling();
            if let Some(found) = look(one, name) {
                return Some(found);
            }
        }
        None
    }
    look(ItemRc::new_root(WindowInner::from_pub(app.window()).component()), name)
}

/// Il testo piccolo a destra: le frasi non si accavallano mai, si scorrono, e poi si torna a quella cantata.
fn small_lyrics(app: &App, mouse: &Mouse) {
    const COUNT: usize = 14;
    let lyrics = app.global::<Lyrics>();
    let verse = |i: usize| Verse {
        // Corte, lunghe su due o tre righe, e una pausa senza parole.
        text: format!("frase {i} {}", "la la canto ancora ".repeat([0, 1, 4, 0, 2][i % 5])).into(),
        start: i as i32 * 1000,
        end: i as i32 * 1000 + 900,
        gap: i == 6,
        ..Default::default()
    };
    let list = |rows: Vec<bool>| slint::ModelRc::new(slint::VecModel::from(rows));
    let line = |at: usize| {
        lyrics.set_lit(list((0..COUNT).map(|i| i == at).collect()));
        lyrics.set_last_lit(at as i32);
        lyrics.set_line(at as i32);
    };
    let before = (lyrics.get_verses(), lyrics.get_lit(), lyrics.get_line(), lyrics.get_last_lit());
    lyrics.set_verses(slint::ModelRc::new(slint::VecModel::from((0..COUNT).map(verse).collect::<Vec<_>>())));
    line(0);
    mouse.rest(700);
    let apart = |what: &str| {
        for (i, two) in sung(app, COUNT).windows(2).enumerate() {
            assert!(two[0].0 + two[0].1 <= two[1].0 + 0.6, "{what}: la frase {i} copre la successiva, {two:?}");
        }
    };
    // Prima piano, poi più svelte dello scorrimento, poi un salto indietro.
    for (at, wait) in (1..8).map(|i| (i, 600)).chain((8..COUNT).map(|i| (i, 120))).chain([(2, 700), (3, 700)]) {
        line(at);
        for _ in 0..wait / 40 {
            mouse.rest(30);
            apart(&format!("alla frase {at}"));
        }
        if [2, 3, 7].contains(&at) {
            mouse.shot(&format!("testo-piccolo-{at}"));
        }
    }
    let middle = |at: usize| { let (y, h) = sung(app, COUNT)[at]; y + h / 2.0 };
    let home = middle(3);
    line(4);
    mouse.rest(700);
    assert!((middle(4) - home).abs() < 1.0, "la frase cantata non sta sempre in mezzo: {} e {home}", middle(4));
    // La rotella porta altrove, e chi canta non lo riporta indietro subito.
    mouse.to(1240.0, home);
    let wheel = |by: f32| mouse.window.dispatch_event(WindowEvent::PointerScrolled { position: mouse.here(), delta_x: 0.0, delta_y: by });
    wheel(-150.0);
    mouse.rest(500);
    let moved = home - middle(4);
    assert!(moved > 100.0, "non si scorre: {moved}");
    mouse.shot("testo-piccolo-scorso");
    line(5);
    mouse.rest(600);
    assert!((home - middle(4) - moved).abs() < 1.0, "riportato indietro mentre si guarda");
    apart("scorso a mano");
    mouse.rest(4200);
    assert!((middle(5) - home).abs() < 1.0, "non torna alla frase cantata: {} e {home}", middle(5));
    // Senza aspettare: l'icona riporta subito alla frase cantata, poi sparisce.
    assert!(button(app, "Auto-scroll").is_none(), "l'icona resta anche quando non serve");
    mouse.to(1240.0, home);
    wheel(-150.0);
    mouse.rest(300);
    mouse.shot("testo-piccolo-icona");
    let (x, y) = button(app, "Auto-scroll").expect("scorso a mano manca l'icona per tornare");
    mouse.click(x, y);
    mouse.rest(700);
    assert!((middle(5) - home).abs() < 1.0, "l'icona non riporta alla frase cantata");
    assert!(button(app, "Auto-scroll").is_none() && !app.global::<Nav>().get_expanded());
    // Trascinare scorre, un clic apre il player.
    mouse.drag((1240.0, home + 20.0), (1240.0, home - 40.0));
    assert!(!app.global::<Nav>().get_expanded(), "trascinare apre il player");
    assert!(home - middle(5) > 20.0, "trascinando non si scorre");
    mouse.rest(5000);
    mouse.click(1240.0, home);
    assert!(app.global::<Nav>().get_expanded(), "il clic non apre il player");
    app.global::<Nav>().set_expanded(false);
    lyrics.set_verses(before.0);
    lyrics.set_lit(before.1);
    lyrics.set_last_lit(before.3);
    lyrics.set_line(before.2);
    mouse.rest(900);
}

#[test]
fn il_mouse() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Here(window.clone(), Instant::now()))).unwrap();
    window.set_size(PhysicalSize::new(1440, 900));
    let app: App = kalulu_app::example().unwrap();
    app.show().unwrap();
    let mouse = Mouse { window, at: Cell::new((720.0, 5.0)) };
    let (nav, player, look, mini) = (app.global::<Nav>(), app.global::<Player>(), app.global::<Look>(), app.global::<Mini>());
    mouse.rest(300);
    assert!(!look.get_compact());
    small_lyrics(&app, &mouse);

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
    mouse.rest(500);
    mouse.shot("copie");
    restoring.set_picking(false);
    for (name, dialog) in [("versioni", Dialog::Version), ("ripristino", Dialog::Backup)] {
        nav.set_dialog(dialog);
        mouse.rest(500);
        mouse.shot(name);
    }
    nav.set_dialog(Dialog::None);
    mouse.rest(500);

    // La pastiglia nella barra: di lato cambia brano, un tratto corto no; in su e col clic apre il player, in giù chiude.
    let heard = Rc::new(RefCell::new(Vec::new()));
    let hear = |what: &'static str| {
        let heard = heard.clone();
        move || heard.borrow_mut().push(what.to_owned())
    };
    let said = || heard.take();
    player.on_change({
        let heard = heard.clone();
        move |by| heard.borrow_mut().push(format!("change {by}"))
    });
    player.on_close(hear("close"));
    player.on_toggle(hear("toggle"));
    mouse.drag((250.0, 852.0), (90.0, 852.0));
    assert_eq!(said(), ["change 1"]);
    mouse.drag((250.0, 852.0), (225.0, 852.0));
    assert!(said().is_empty() && !nav.get_expanded(), "un tratto corto cambia brano");
    mouse.drag((200.0, 840.0), (200.0, 700.0));
    assert!(nav.get_expanded(), "in su non apre il player");
    nav.set_expanded(false);
    mouse.rest(100);
    mouse.drag((200.0, 822.0), (200.0, 898.0));
    assert!(said() == ["close"] && !nav.get_expanded(), "in giù non chiude");
    mouse.click(170.0, 852.0);
    assert!(nav.get_expanded(), "il clic non apre il player");
    nav.set_expanded(false);
    // In Moderno la copertina suona e mette in pausa.
    mini.set_kind(MiniKind::Modern);
    mouse.rest(100);
    mouse.click(52.0, 852.0);
    assert!(said() == ["toggle"] && !nav.get_expanded());
    mini.set_kind(MiniKind::Expressive);

    // Aggiorna: il tasto in fondo al menu, una volta sola finché non ha finito.
    let fresh = app.global::<Fresh>();
    fresh.on_again(hear("again"));
    mouse.click(164.0, 776.0);
    mouse.click(164.0, 776.0);
    assert!(fresh.get_busy() && said() == ["again"]);
    mouse.rest(400);
    mouse.shot("aggiorna");
    fresh.set_busy(false);

    // Il play sulle copertine: ci si va sopra e resta fermo lì, e il clic suona invece di aprire.
    player.on_start({ let heard = heard.clone(); move |item| heard.borrow_mut().push(format!("start {}", item.song.title)) });
    nav.set_page(Page::Library);
    app.global::<Library>().set_grid(true);
    mouse.rest(400);
    mouse.to(360.0, 230.0);
    mouse.rest(100);
    mouse.shot("play-copertina");
    for step in 0..12 {
        mouse.to(430.0 + (step % 3) as f32, 325.0);
        mouse.rest(30);
        mouse.shot(&format!("play-{step}"));
        mouse.press();
        mouse.release();
        let said = said();
        assert!(said.len() == 1 && said[0].starts_with("start "), "{step}: {said:?}");
    }
    assert_eq!(nav.get_page(), Page::Library);
    mouse.click(360.0, 230.0);
    assert!(said().is_empty() && nav.get_page() != Page::Library, "il clic sulla copertina non apre");

    // Sopra a un brano compaiono «Suona dopo» e «Metti in coda», e se ne vanno col mouse.
    let album = app.global::<Catalog>().get_shelves().row_data(3).unwrap().items.row_data(1).unwrap();
    nav.invoke_show(album);
    mouse.rest(400);
    player.on_play_next(move |_| {});
    let next = Rc::new(Cell::new(0));
    let last = Rc::new(Cell::new(0));
    player.on_play_next({ let n = next.clone(); move |_| n.set(n.get() + 1) });
    player.on_enqueue({ let n = last.clone(); move |_| n.set(n.get() + 1) });
    mouse.to(600.0, 678.0);
    mouse.shot("riga-prima");
    mouse.rest(100);
    mouse.shot("riga");
    // Le righe finiscono al bordo destro della pagina: i tre puntini, poi in coda, poi suona dopo.
    mouse.click(1014.0, 678.0);
    mouse.click(972.0, 678.0);
    assert_eq!((next.get(), last.get()), (1, 1), "i comandi sulla riga");
    mouse.to(600.0, 100.0);
    mouse.rest(400);

    // Il player: copertina lucida che segue il mouse.
    nav.invoke_go(Page::Home);
    nav.set_expanded(true);
    nav.set_alone(true);
    look.set_cover(CoverStyle::Rounded);
    look.set_cover_live(true);
    mouse.to(20.0, 860.0);
    mouse.rest(500);
    player.set_playing(false);
    mouse.rest(200);
    let flat = mouse.draw();
    mouse.shot("player");
    mouse.to(600.0, 300.0);
    mouse.rest(500);
    mouse.shot("player-inclinata");
    assert!(flat != mouse.draw(), "la copertina non si inclina");
    look.set_cover_live(false);

    // Fermi tre secondi, tasti e icone svaniscono e il resto scende al loro posto; il mouse li riporta.
    player.set_playing(true);
    mouse.to(700.0, 850.0);
    mouse.rest(2000);
    mouse.to(720.0, 860.0);
    mouse.rest(2000);
    assert!(!nav.get_resting(), "il conto non riparte");
    mouse.rest(1800);
    assert!(nav.get_resting(), "i tasti restano");
    mouse.rest(300);
    mouse.shot("player-scende");
    mouse.rest(900);
    mouse.shot("player-fermo");
    mouse.to(760.0, 830.0);
    mouse.rest(50);
    assert!(!nav.get_resting(), "il mouse non riporta i tasti");
    // Un clic senza muoversi li riporta soltanto, anche se sotto c'è un tasto; in pausa restano.
    let mut pixels = slint::SharedPixelBuffer::<Rgb8Pixel>::new(360, 640);
    pixels.make_mut_slice().fill(Rgb8Pixel { r: 40, g: 80, b: 160 });
    player.set_canvas(slint::Image::from_rgb8(pixels.clone()));
    nav.set_alone(false);
    mouse.to(30.0, 30.0);
    mouse.rest(3900);
    assert!(nav.get_resting(), "col testo aperto i tasti restano");
    mouse.shot("player-fermo-canvas");
    mouse.click(30.0, 30.0);
    assert!(nav.get_expanded() && !nav.get_resting(), "il clic ha premuto un tasto che non si vedeva");
    mouse.rest(3900);
    player.set_playing(false);
    mouse.rest(50);
    assert!(!nav.get_resting(), "in pausa i tasti non tornano");
    player.set_playing(true);
    nav.set_alone(true);
    player.set_canvas(Default::default());

    // Il videoclip a tutto schermo: fermi spariscono, muovendo il mouse tornano, due clic e si esce.
    player.set_video(slint::Image::from_rgb8(pixels));
    player.set_video_on(true);
    let cinema = app.global::<Cinema>();
    cinema.invoke_start();
    mouse.to(300.0, 300.0);
    mouse.rest(5400);
    assert!(!cinema.get_controls(), "i comandi del video restano");
    mouse.to(340.0, 320.0);
    assert!(cinema.get_controls(), "il mouse non riporta i comandi del video");
    mouse.shot("video");
    mouse.press();
    mouse.window.dispatch_event(WindowEvent::PointerReleased { position: mouse.here(), button: PointerEventButton::Left });
    mouse.press();
    mouse.release();
    assert!(!cinema.get_open(), "due clic non chiudono il video");
    player.set_video_on(false);
    nav.set_expanded(false);

    // Il nome dell'artista in una scheda della libreria e nella barra: apre l'artista, il resto fa quello di prima.
    let named = Rc::new(RefCell::new(Vec::new()));
    nav.on_show_artists({ let n = named.clone(); move |item| n.borrow_mut().push(item.song.artist.to_string()) });
    nav.invoke_go(Page::Library);
    app.global::<Library>().set_grid(false);
    mouse.rest(500);
    mouse.shot("artista-libreria");
    mouse.click(430.0, 661.0);
    assert_eq!(named.take(), ["Album · I Satelliti"], "nella libreria il nome non si preme");
    assert!(nav.get_page() == Page::Library, "premendo il nome si apre anche l'album");
    app.global::<kalulu_app::Devices>().set_elsewhere("".into());
    mouse.rest(300);
    mouse.click(110.0, 862.0);
    assert_eq!(named.take().len(), 1, "nella barra il nome non si preme");
    assert!(!nav.get_expanded(), "premendo il nome si apre anche il player");

    // Nel pannello di lato e nel player grande il nome risponde dall'inizio alla fine.
    let asked = Rc::new(Cell::new(0));
    app.global::<kalulu_app::Singers>().on_ask({ let a = asked.clone(); move || a.set(a.get() + 1) });
    let (row, songs) = (player.get_current() as usize, player.get_songs());
    let playing = songs.row_data(row).unwrap();
    for name in ["Ivy", "Marta Rovelli, The Night Swimmers"] {
        songs.set_row_data(row, kalulu_app::Song { artist: name.into(), ..playing.clone() });
        for (big, left, size) in [(false, 1116.0, 6.6), (true, 0.0, 8.4)] {
            nav.set_expanded(big);
            mouse.rest(1200);
            mouse.shot(&format!("nome-{}-{big}", name.len()));
            let hit = |x: f32, y: f32| { let was = asked.get(); mouse.click(x, y); asked.get() > was };
            let (x, y) = if big { (380.0, 643.0) } else { (left + 4.0, 294.0) };
            let wide = (name.len() as f32 * size).max(80.0);
            for part in 0..=8 {
                for off in [-6.0, 0.0, 6.0] {
                    let x = x + wide * part as f32 / 8.0;
                    assert!(hit(x, y + off), "{name}, player grande {big}: a {x},{} il nome non risponde", y + off);
                }
            }
        }
    }
    songs.set_row_data(row, playing);
    nav.set_expanded(false);
    mouse.rest(500);

    // La finestra piccola ha sempre precedente e successivo, qualunque sia lo stile.
    let steps = Rc::new(RefCell::new(Vec::new()));
    player.on_skip({ let s = steps.clone(); move |by| s.borrow_mut().push(by) });
    mouse.window.set_size(PhysicalSize::new(440, 140));
    mini.set_kind(MiniKind::Modern);
    mouse.rest(200);
    mouse.shot("piccola");
    mouse.click(32.0, 107.0);
    mouse.click(366.0, 107.0);
    assert_eq!(steps.take(), [-1, 1]);
}
