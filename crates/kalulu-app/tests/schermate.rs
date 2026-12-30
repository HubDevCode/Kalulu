//! Disegna le schermate in PNG senza aprire finestre: `target/schermate/*.png`.

use kalulu_app::{Catalog, CoverStyle, Dialog, Item, Kind, Look, Mini, MiniBack, MiniKind, Nav, Page, Player, Poster, Prefs, Show};
use slint::{
    ComponentHandle, Model, PhysicalSize, PlatformError, Rgb8Pixel,
    platform::{
        Platform, WindowAdapter, WindowEvent,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::{cell::Cell, fs, io::BufWriter, path::Path, rc::Rc, time::Duration};

const SIZE: (u32, u32) = (1440, 900);

struct Headless(Rc<MinimalSoftwareWindow>);

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

/// Ciò che vedrebbe la fotocamera davanti a un codice di Spotify.
fn framed_code() -> slint::Image {
    let bars = kalulu_codes::heights(26560102031);
    let mut picture = slint::SharedPixelBuffer::<Rgb8Pixel>::new(720, 1280);
    for (i, pixel) in picture.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = ((i % 720) as f32 / 1.6 - 25.0, (i / 720) as f32 / 1.6 - 350.0);
        let bar = bars.iter().enumerate().any(|(i, h)| (x - 103.36 - 12.42 * i as f32).abs() < 3.36 && (y - 50.0).abs() < 5.5 + 3.5 * f32::from(*h));
        let inside = (0.0..400.0).contains(&x) && (0.0..100.0).contains(&y);
        *pixel = if bar || (inside && (x - 50.0).hypot(y - 50.0) < 30.0) { Rgb8Pixel::new(255, 255, 255) } else if inside { Rgb8Pixel::new(29, 120, 84) } else { Rgb8Pixel::new(90, 84, 110) };
    }
    slint::Image::from_rgb8(picture)
}

#[test]
fn schermate() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Headless(window.clone()))).unwrap();
    let app = kalulu_app::example().unwrap();
    app.show().unwrap();
    window.set_size(PhysicalSize::new(SIZE.0, SIZE.1));

    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/schermate");
    fs::create_dir_all(&dir).unwrap();
    // SCHERMATE="album,cerca" ne disegna solo alcune, SCHERMATE="2/4" la seconda parte su quattro:
    // così si dividono tra più processi.
    let wanted = std::env::var("SCHERMATE").unwrap_or_default();
    let part = wanted.split_once('/').and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)));
    let turn = Cell::new(0);
    let shot = |name: &str| {
        turn.set(turn.get() + 1);
        let skip = match part {
            Some((part, of)) => turn.get() % of != part % of,
            None => !wanted.is_empty() && !wanted.split(',').any(|w| name.contains(w)),
        };
        if skip {
            return;
        }
        let size = window.size();
        let mut pixels = vec![Rgb8Pixel::default(); (size.width * size.height) as usize];
        // Il primo giro fa partire le animazioni, il secondo le trova finite.
        for wait in [0, 500] {
            std::thread::sleep(Duration::from_millis(wait));
            slint::platform::update_timers_and_animations();
            window.request_redraw();
            assert!(window.draw_if_needed(|r| {
                r.render(&mut pixels, size.width as usize);
            }));
        }
        assert!(pixels.iter().any(|p| *p != pixels[0]), "{name} è vuota");
        let file = BufWriter::new(fs::File::create(dir.join(format!("{name}.png"))).unwrap());
        let mut png = png::Encoder::new(file, size.width, size.height);
        png.set_color(png::ColorType::Rgb);
        let bytes: Vec<u8> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        png.write_header().unwrap().write_image_data(&bytes).unwrap();
    };
    // Fino in fondo con la rotella.
    let scroll_down = || {
        let size = window.size();
        slint::platform::update_timers_and_animations();
        window.draw_if_needed(|_| {});
        let position = slint::LogicalPosition::new(size.width as f32 * 0.5, size.height as f32 * 0.5);
        window.dispatch_event(WindowEvent::PointerScrolled { position, delta_x: 0.0, delta_y: -50_000.0 });
        window.dispatch_event(WindowEvent::PointerExited);
    };
    // Un dito che trascina, senza lasciare e poi lasciando.
    let at = |(x, y): (f32, f32)| slint::LogicalPosition::new(x, y);
    let button = slint::platform::PointerEventButton::Left;
    let drag = |from: (f32, f32), to: (f32, f32)| {
        slint::platform::update_timers_and_animations();
        window.draw_if_needed(|_| {});
        window.dispatch_event(WindowEvent::PointerMoved { position: at(from) });
        window.dispatch_event(WindowEvent::PointerPressed { position: at(from), button });
        for i in 1..=10 {
            let part = i as f32 / 10.0;
            window.dispatch_event(WindowEvent::PointerMoved { position: at((from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part)) });
        }
    };
    let release = |to: (f32, f32)| {
        window.dispatch_event(WindowEvent::PointerMoved { position: at(to) });
        window.dispatch_event(WindowEvent::PointerReleased { position: at(to), button });
        window.dispatch_event(WindowEvent::PointerExited);
    };
    // Un Canvas finto: strisce di colore, così si vede com'è tagliato.
    let clip = |width: u32, height: u32| {
        let mut pixels = slint::SharedPixelBuffer::<Rgb8Pixel>::new(width, height);
        for (i, p) in pixels.make_mut_slice().iter_mut().enumerate() {
            let (x, y) = (i as u32 % width, i as u32 / width);
            let wave = ((x + y) / 40 % 2) as u8 * 50;
            *p = Rgb8Pixel { r: (x * 200 / width) as u8 + wave, g: 60 + wave, b: (y * 200 / height) as u8 + wave };
        }
        slint::Image::from_rgb8(pixels)
    };
    let (player, nav, look) = (app.global::<Player>(), app.global::<Nav>(), app.global::<Look>());
    let album = app.global::<Catalog>().get_shelves().row_data(3).unwrap().items.row_data(1).unwrap();
    let artist = app.global::<Catalog>().get_shelves().row_data(1).unwrap().items.row_data(1).unwrap();

    shot("home");
    // Ogni gruppo di scelte, per le immagini e per i video.
    let sharing = |name: &str| {
        // Disegnare tutti gli stili costa: non per chi guarda altro.
        if !wanted.is_empty() && part.is_none() && !wanted.contains("condividi") {
            return;
        }
        let poster = app.global::<Poster>();
        nav.set_dialog(Dialog::Verses);
        for (kind, moving) in [("", false), ("-video", true)] {
            kalulu_app::sample_share(&app, moving);
            for group in (0..8).filter(|g| moving || *g != 3) {
                poster.set_group(group);
                shot(&format!("{name}{kind}{group}"));
            }
        }
        poster.set_group(0);
        poster.set_making(true);
        poster.set_part(0.42);
        shot(&format!("{name}-si-fa"));
        poster.set_making(false);
        poster.set_moving(false);
        poster.set_sending(true);
        shot(&format!("{name}-manda"));
        poster.set_sending(false);
        poster.set_fixed(true);
        nav.set_dialog(Dialog::Share);
        shot(&format!("{name}-racconto"));
        poster.set_fixed(false);
        let present = app.global::<kalulu_app::Present>();
        present.set_film(true);
        present.set_from("192.168.1.20".into());
        present.set_busy(true);
        present.set_part(0.6);
        nav.set_dialog(Dialog::Gift);
        shot(&format!("{name}-dal-computer"));
        nav.set_dialog(Dialog::None);
    };
    sharing("condividi");
    // Il saluto all'avvio, in quattro momenti.
    nav.set_starting(true);
    for name in ["avvio-1", "avvio-2", "avvio-3", "avvio-4"] {
        for _ in 0..if wanted.is_empty() || wanted.contains("avvio") { 24 } else { 0 } {
            std::thread::sleep(Duration::from_millis(30));
            slint::platform::update_timers_and_animations();
        }
        shot(name);
    }
    if wanted.is_empty() || wanted.contains("avvio") {
        for i in 1..=9 {
            if wanted.contains("avvio") && nav.get_starting() {
                shot(&format!("avvio-uscita-{i:02}"));
            }
        }
        // La home è pronta: finita la storia se ne va da solo.
        for _ in 0..400 {
            if !nav.get_starting() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
            slint::platform::update_timers_and_animations();
        }
        assert!(!nav.get_starting(), "il saluto non finisce");
    }
    nav.set_starting(false);
    // Il mini lettore di Meld nella barra del computer e nella finestra piccola: ogni tipo, coi suoi sfondi.
    let mini = app.global::<Mini>();
    mini.set_key_like(true);
    for (kind, name) in [(MiniKind::Expressive, "espressivo"), (MiniKind::Modern, "moderno"), (MiniKind::Vintage, "vintage")] {
        mini.set_kind(kind);
        mini.set_back(if kind == MiniKind::Modern { MiniBack::Gradient } else { MiniBack::Themed });
        shot(&format!("barra-{name}"));
        window.set_size(PhysicalSize::new(440, 140));
        shot(&format!("finestra-piccola-{name}"));
        window.set_size(PhysicalSize::new(SIZE.0, SIZE.1));
    }
    mini.set_kind(MiniKind::Expressive);
    mini.set_back(MiniBack::Themed);
    // Più alta, per vedere anche le righe in basso.
    window.set_size(PhysicalSize::new(SIZE.0, 1240));
    shot("home-intera");
    window.set_size(PhysicalSize::new(SIZE.0, SIZE.1));
    for (name, page) in [("cerca", Page::Search), ("libreria", Page::Library)] {
        nav.set_page(page);
        shot(name);
    }
    for (name, page) in [
        ("coda", Page::Queue),
        ("equalizzatore", Page::Equalizer),
        ("podcast", Page::Podcasts),
        ("plays", Page::Stats),
        ("insieme", Page::Together),
        ("scaricati", Page::Downloads),
    ] {
        nav.set_page(page);
        shot(name);
    }
    let podcasts = app.global::<kalulu_app::Podcasts>();
    podcasts.set_inside(true);
    nav.set_item(podcasts.get_shows().row_data(0).unwrap());
    nav.set_page(Page::Collection);
    shot("podcast-aperto");
    podcasts.set_inside(false);
    app.global::<kalulu_app::Library>().set_grid(true);
    nav.set_page(Page::Library);
    shot("libreria-griglia");
    app.global::<kalulu_app::Library>().set_grid(false);
    app.global::<kalulu_app::Together>().set_joining(true);
    nav.set_page(Page::Together);
    shot("insieme-codice");
    app.global::<kalulu_app::Together>().set_phase(2);
    app.global::<kalulu_app::Together>().set_host(true);
    nav.set_page(Page::Together);
    shot("insieme-stanza");
    nav.set_page(Page::History);
    shot("cronologia");
    nav.set_page(Page::Search);
    let found = app.global::<kalulu_app::Match>();
    found.set_song(app.global::<Catalog>().get_songs().row_data(0).unwrap());
    found.set_album("Maps".into());
    found.set_playable(true);
    found.set_state(1);
    shot("cerca-trovato");
    found.set_state(2);
    found.set_message("Impossibile identificare questo brano.".into());
    shot("cerca-non-trovato");
    found.set_state(0);
    let scan = app.global::<kalulu_app::Scan>();
    scan.set_open(true);
    scan.set_live(true);
    scan.set_has_torch(true);
    scan.set_picture(framed_code());
    shot("cerca-codice");
    scan.set_live(false);
    scan.set_phase(2);
    scan.set_message("Spotify doesn't know this code. Try again with better light.".into());
    shot("cerca-codice-errore");
    scan.set_phase(0);
    scan.set_open(false);
    for (name, phase, loud) in [("ascolta", 1, 0.7), ("riconosce", 2, 0.0)] {
        app.global::<Catalog>().set_hearing(phase);
        app.global::<Catalog>().set_loudness(loud);
        shot(&format!("cerca-{name}"));
    }
    app.global::<Catalog>().set_hearing(0);
    app.global::<Catalog>().set_loudness(0.0);
    nav.invoke_show(album.clone());
    shot("album");
    scroll_down();
    shot("album-fondo");
    window.set_size(PhysicalSize::new(1900, 1000));
    shot("album-largo");
    window.set_size(PhysicalSize::new(SIZE.0, SIZE.1));
    nav.invoke_open_menu_at(album.clone(), 700.0, 200.0);
    shot("menu");
    let song = Item { kind: Kind::Song, song: player.get_song() };
    nav.invoke_open_menu_at(song, 700.0, 60.0);
    shot("menu-brano");
    nav.set_menu(false);
    let show = app.global::<Show>();
    show.set_full(true);
    for style in 0..show.get_styles().row_count() as i32 {
        show.set_style(style);
        show.set_palette(style % 5);
        show.invoke_room(1440.0, 900.0);
        shot(&format!("scena-{style}"));
    }
    show.set_full(false);
    show.set_style(0);
    show.set_palette(0);
    for (name, dialog) in [
        ("timer", Dialog::Sleep),
        ("velocita", Dialog::Tempo),
        ("playlist", Dialog::Playlist),
        ("spotify", Dialog::Spotify),
        ("netease", Dialog::Netease),
        ("qqmusic", Dialog::Qqmusic),
        ("lastfm", Dialog::Lastfm),
        ("google", Dialog::Google),
        ("account", Dialog::Account),
        ("token", Dialog::Token),
        ("canali", Dialog::Channels),
        ("dispositivi", Dialog::Devices),
        ("scorciatoie", Dialog::Help),
        ("errori", Dialog::Report),
    ] {
        nav.set_dialog(dialog);
        shot(&format!("riquadro-{name}"));
    }
    // I modi di abbinarsi a una cassa Sendspin o a Music Assistant.
    let devices = app.global::<kalulu_app::Devices>();
    let pair = |kind: &str| {
        let text = match kind {
            "show-token" => format!("SP:0{}", "A7K2".repeat(26)),
            "show-code" => "123-456".into(),
            _ => String::new(),
        };
        let rejected = kind == "code";
        devices.set_pairing(kalulu_app::Pairing { kind: kind.into(), name: "Cucina".into(), text: text.into(), digits: 6, rejected, ..Default::default() });
    };
    nav.set_dialog(Dialog::Devices);
    for kind in ["wait", "code", "token", "show-code", "show-token", "input"] {
        pair(kind);
        shot(&format!("abbinamento-{kind}"));
    }
    window.set_size(PhysicalSize::new(412, 915));
    for kind in ["code", "show-token"] {
        pair(kind);
        shot(&format!("abbinamento-telefono-{kind}"));
    }
    window.set_size(PhysicalSize::new(SIZE.0, SIZE.1));
    pair("");
    app.global::<kalulu_app::Lyrics>().set_from(2);
    nav.set_dialog(Dialog::Verses);
    shot("riquadro-parole");
    nav.set_dialog(Dialog::None);
    let catalog = app.global::<Catalog>();
    let chosen = [1, 2].map(|i| catalog.get_songs().row_data(i).unwrap().id);
    catalog.on_is_picked(move |id, _| chosen.contains(&id));
    catalog.set_picked(2);
    catalog.set_picking(true);
    shot("scelta-multipla");
    catalog.set_picking(false);
    let songs = catalog.get_songs();
    catalog.set_songs(Default::default());
    catalog.set_loading(true);
    shot("attesa");
    catalog.set_loading(false);
    catalog.set_songs(songs);
    window.set_size(PhysicalSize::new(440, 140));
    shot("finestra-piccola");
    window.set_size(PhysicalSize::new(SIZE.0, SIZE.1));
    nav.set_toast("Aggiunto a Corsa: 1 brano".into());
    nav.set_toast_action("Cancel".into());
    shot("avviso");
    nav.set_toast("".into());
    let recap = app.global::<kalulu_app::Recap>();
    recap.invoke_start();
    slint::platform::update_timers_and_animations();
    for i in 0..recap.get_count() {
        kalulu_app::pose_story(&app, i as usize, 5.0);
        shot(&format!("riepilogo-{:02}", i + 1));
    }
    recap.set_open(false);
    recap.invoke_turned();
    let library = app.global::<kalulu_app::Library>();
    library.set_grid(true);
    library.set_manual(true);
    nav.set_page(Page::Library);
    shot("libreria-a-mano");
    library.set_manual(false);
    library.set_filter(5);
    shot("libreria-brani");
    library.set_filter(-1);
    library.set_grid(false);
    nav.set_page(Page::Dj);
    shot("dj");
    let prefs = app.global::<Prefs>();
    prefs.set_open(true);
    prefs.set_opened("mode".into());
    prefs.set_asking("clear".into());
    shot("impostazioni");
    prefs.set_open(false);
    nav.set_setup(true);
    for step in 0..app.global::<kalulu_app::Start>().get_steps().row_count() as i32 {
        nav.set_setup_step(step);
        shot(&format!("configurazione-{}", step + 1));
    }
    nav.set_setup(false);
    nav.set_expanded(true);
    // Il braccio a inizio, metà e fine brano, poi in pausa.
    for (name, progress) in [("inizio", 0.0), ("meta", 0.5), ("fine", 0.98)] {
        player.set_progress(progress);
        shot(&format!("player-vinile-{name}"));
    }
    player.set_playing(false);
    shot("player-vinile-pausa");
    player.set_playing(true);
    player.set_progress(0.38);
    look.set_cover(CoverStyle::Rounded);
    player.invoke_play(1);
    shot("player-copertina");
    nav.set_text_tools(true);
    shot("player-comandi-testo");
    nav.set_text_tools(false);
    nav.set_queue(true);
    shot("player-coda");
    nav.set_queue(false);
    nav.set_alone(true);
    shot("player-da-solo");
    nav.set_alone(false);
    player.set_canvas_soft(clip(36, 64));
    player.set_canvas(clip(360, 640));
    shot("player-canvas-copertina");
    look.set_cover(CoverStyle::Vinyl);
    shot("player-canvas-vinile");
    look.set_canvas_only(true);
    shot("player-canvas-stretto");
    player.set_canvas_bare(true);
    shot("player-canvas-solo");
    player.set_canvas_bare(false);
    player.set_canvas(clip(854, 480));
    shot("player-canvas-largo");
    look.set_canvas_only(false);
    shot("player-canvas-largo-vinile");
    player.set_video(clip(854, 480));
    player.set_video_on(true);
    shot("player-canvas-video");
    player.set_video_on(false);
    look.set_cover(CoverStyle::Rounded);
    player.set_canvas(Default::default());
    window.set_size(PhysicalSize::new(860, 700));
    shot("player-piccolo");

    // La pagina del DJ per intero, che non sta in uno schermo.
    nav.invoke_go(Page::Dj);
    window.set_size(PhysicalSize::new(1440, 1750));
    shot("dj-intera");
    window.set_size(PhysicalSize::new(412, 2300));
    shot("mobile-dj-intera");

    // Telefono.
    look.set_cover(CoverStyle::Vinyl);
    player.set_progress(0.38);
    nav.invoke_go(Page::Home);
    window.set_size(PhysicalSize::new(412, 915));
    for (name, page) in [
        ("home", Page::Home),
        ("cerca", Page::Search),
        ("libreria", Page::Library),
        ("dj", Page::Dj),
        ("coda", Page::Queue),
        ("equalizzatore", Page::Equalizer),
        ("plays", Page::Stats),
        ("insieme", Page::Together),
        ("scaricati", Page::Downloads),
        ("cronologia", Page::History),
    ] {
        nav.invoke_go(page);
        shot(&format!("mobile-{name}"));
    }
    // Canticchiando un brano.
    nav.invoke_go(Page::Search);
    let catalog = app.global::<Catalog>();
    look.set_phone(true);
    catalog.set_hearing(1);
    catalog.set_loudness(0.7);
    shot("mobile-canticchia-ascolta");
    catalog.set_hearing(0);
    catalog.set_loudness(0.0);
    let songs: Vec<_> = catalog.get_songs().iter().take(5).collect();
    let near = |(i, s): (usize, &kalulu_app::Song)| kalulu_app::Song { length: format!("{}%", 31 - i * 4).into(), ..s.clone() };
    found.set_song(songs[0].clone());
    found.set_sure("34%".into());
    found.set_others(slint::ModelRc::new(slint::VecModel::from(songs[1..].iter().enumerate().map(near).collect::<Vec<_>>())));
    found.set_state(1);
    shot("mobile-canticchia-trovato");
    found.set_state(0);
    scan.set_open(true);
    scan.set_live(true);
    for (name, size) in [("mobile", (412, 915)), ("mobile-basso", (360, 640)), ("quadrato", (480, 480))] {
        window.set_size(PhysicalSize::new(size.0, size.1));
        shot(&format!("{name}-codice"));
        scan.set_live(false);
        scan.set_phase(2);
        shot(&format!("{name}-codice-errore"));
        scan.set_live(true);
        scan.set_phase(0);
    }
    scan.set_open(false);
    scan.set_live(false);
    window.set_size(PhysicalSize::new(1440, 900));
    look.set_phone(false);
    shot("canticchia-trovato");
    found.set_unsure(true);
    shot("canticchia-forse");
    found.set_unsure(false);
    found.set_state(0);
    shot("canticchia");
    nav.invoke_go(Page::Home);
    window.set_size(PhysicalSize::new(412, 2000));
    shot("mobile-home-intera");
    window.set_size(PhysicalSize::new(412, 915));
    nav.invoke_show(album);
    shot("mobile-album");
    scroll_down();
    shot("mobile-album-fondo");
    // Con i filtri che vanno a capo.
    let past = app.global::<kalulu_app::Past>();
    past.set_sort(1);
    for (name, page) in [("libreria", Page::Library), ("coda", Page::Queue), ("scaricati", Page::Downloads), ("cronologia", Page::History)] {
        nav.invoke_go(page);
        if page == Page::Library {
            app.global::<kalulu_app::Library>().set_filter(5);
        }
        shot("mobile-prima-di-scorrere");
        scroll_down();
        shot(&format!("mobile-{name}-fondo"));
        app.global::<kalulu_app::Library>().set_filter(-1);
    }
    nav.invoke_show(artist);
    shot("mobile-artista");
    nav.set_drawer(true);
    shot("mobile-menu-laterale");
    window.set_size(PhysicalSize::new(412, 1300));
    shot("mobile-menu-laterale-alto");
    window.set_size(PhysicalSize::new(412, 915));
    // Col tema chiaro il logo dev'essere scuro.
    kalulu_app::sample_light(&app, true);
    shot("mobile-menu-laterale-chiaro");
    nav.set_drawer(false);
    nav.invoke_go(kalulu_app::Page::Home);
    shot("mobile-home-chiara");
    kalulu_app::sample_light(&app, false);
    prefs.set_open(true);
    shot("mobile-impostazioni-pagina");
    prefs.set_page("".into());
    shot("mobile-impostazioni");
    prefs.set_open(false);
    nav.set_expanded(true);
    shot("mobile-player");
    player.set_waiting(true);
    shot("mobile-player-attesa");
    player.set_waiting(false);
    nav.invoke_open_player_menu(0.0, 0.0);
    shot("mobile-menu-player");
    nav.set_menu(false);
    let site = app.global::<kalulu_app::Site>();
    site.set_title("Sign in to YouTube Music".into());
    site.set_place("accounts.google.com".into());
    site.set_open(true);
    app.window().dispatch_event(slint::platform::WindowEvent::WindowActiveChanged(true));
    shot("mobile-sito-attesa");
    site.set_picture(player.get_song().cover);
    site.set_ready(true);
    shot("mobile-sito");
    site.set_open(false);
    nav.set_dialog(Dialog::Account);
    shot("mobile-account");
    nav.set_dialog(Dialog::Sleep);
    shot("mobile-timer");
    nav.set_dialog(Dialog::None);
    sharing("mobile-condividi");
    // Il dito sull'anteprima sposta il pezzo, non la scheda.
    let poster = app.global::<Poster>();
    let pulled = Rc::new(Cell::new((0.0, 0.0)));
    let (grabbed, seen) = (Rc::new(Cell::new((0.0, 0.0))), pulled.clone());
    let first = grabbed.clone();
    poster.on_grab(move |x, y| first.set((x, y)));
    poster.on_pull(move |x, y| seen.set((x, y)));
    nav.set_dialog(Dialog::Verses);
    kalulu_app::sample_share(&app, false);
    shot("mobile-condividi-dito");
    drag((210.0, 300.0), (240.0, 360.0));
    release((240.0, 360.0));
    assert!((0.3..0.7).contains(&grabbed.get().0) && (0.2..0.6).contains(&grabbed.get().1), "{:?}", grabbed.get());
    assert!(pulled.get().0 > 0.1 && pulled.get().1 > 0.1 && nav.get_dialog() == Dialog::Verses, "{:?}", pulled.get());
    nav.set_dialog(Dialog::None);
    player.set_video_on(true);
    player.set_video(player.get_song().cover);
    shot("mobile-player-video");
    player.set_video_on(false);
    nav.set_lyrics(true);
    shot("mobile-testi");
    nav.set_text_tools(true);
    shot("mobile-comandi-testo");
    nav.set_text_tools(false);
    nav.set_lyrics(false);
    nav.set_queue(true);
    shot("mobile-scheda-coda");
    nav.set_queue(false);
    player.set_canvas(clip(360, 640));
    shot("mobile-canvas");
    player.set_canvas_bare(true);
    shot("mobile-canvas-solo");
    drag((300.0, 400.0), (140.0, 405.0));
    shot("mobile-canvas-trascinato");
    release((300.0, 400.0));
    player.set_canvas_bare(false);
    shot("mobile-canvas-di-nuovo");
    drag((200.0, 870.0), (200.0, 450.0));
    shot("mobile-testi-tirati");
    release((200.0, 868.0));
    shot("mobile-testi-lasciati");
    nav.set_lyrics(false);
    player.set_canvas_bare(false);
    player.set_canvas(Default::default());
    nav.set_lyrics(false);
    nav.set_setup(true);
    nav.set_setup_step(4);
    shot("mobile-configurazione");
    nav.set_setup(false);
    // Lo schermo più piccolo da reggere.
    window.set_size(PhysicalSize::new(360, 640));
    shot("mobile-player-piccolo");
}
