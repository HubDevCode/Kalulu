//! Il mouse sul computer: ciò che sul telefono si fa col dito. Senza finestra né rete.

use kalulu_app::{App, Catalog, Cinema, CoverStyle, Fresh, Library, Look, Mini, MiniKind, Nav, Page, Player};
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
