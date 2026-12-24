//! Disegna le schermate in PNG senza aprire finestre: `target/schermate/*.png`.

use kalulu_app::{Catalog, CoverStyle, Dialog, Item, Kind, Look, Nav, Page, Player, Prefs, Show};
use slint::{
    ComponentHandle, Model, PhysicalSize, PlatformError, Rgb8Pixel,
    platform::{
        Platform, WindowAdapter,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::{fs, io::BufWriter, path::Path, rc::Rc, time::Duration};

const SIZE: (u32, u32) = (1440, 900);

struct Headless(Rc<MinimalSoftwareWindow>);

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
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
    let turn = std::cell::Cell::new(0);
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
        for wait in [0, 450] {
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
    let (player, nav, look) = (app.global::<Player>(), app.global::<Nav>(), app.global::<Look>());
    let album = app.global::<Catalog>().get_shelves().row_data(3).unwrap().items.row_data(1).unwrap();
    let artist = app.global::<Catalog>().get_shelves().row_data(1).unwrap().items.row_data(1).unwrap();

    shot("home");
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
        ("ascolti", Page::Stats),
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
    found.set_album("Mappe".into());
    found.set_playable(true);
    found.set_state(1);
    shot("cerca-trovato");
    found.set_state(2);
    found.set_message("Impossibile identificare questo brano.".into());
    shot("cerca-non-trovato");
    found.set_state(0);
    for (name, phase, loud) in [("ascolta", 1, 0.7), ("riconosce", 2, 0.0)] {
        app.global::<Catalog>().set_hearing(phase);
        app.global::<Catalog>().set_loudness(loud);
        shot(&format!("cerca-{name}"));
    }
    app.global::<Catalog>().set_hearing(0);
    app.global::<Catalog>().set_loudness(0.0);
    nav.invoke_show(album.clone());
    shot("album");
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
        ("importa", Dialog::Import),
        ("spotify", Dialog::Spotify),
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
    nav.set_toast_action("Annulla".into());
    shot("avviso");
    nav.set_toast("".into());
    let recap = app.global::<kalulu_app::Recap>();
    recap.set_open(true);
    for i in 0..3 {
        recap.set_at(i);
        shot(&format!("riepilogo-{}", i + 1));
    }
    recap.set_open(false);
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
    for step in 0..5 {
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
        ("ascolti", Page::Stats),
        ("insieme", Page::Together),
        ("scaricati", Page::Downloads),
        ("cronologia", Page::History),
    ] {
        nav.invoke_go(page);
        shot(&format!("mobile-{name}"));
    }
    nav.invoke_go(Page::Home);
    window.set_size(PhysicalSize::new(412, 2000));
    shot("mobile-home-intera");
    window.set_size(PhysicalSize::new(412, 915));
    nav.invoke_show(album);
    shot("mobile-album");
    nav.invoke_show(artist);
    shot("mobile-artista");
    nav.set_drawer(true);
    shot("mobile-menu-laterale");
    nav.set_drawer(false);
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
    nav.set_dialog(Dialog::Account);
    shot("mobile-account");
    nav.set_dialog(Dialog::Sleep);
    shot("mobile-timer");
    nav.set_dialog(Dialog::Verses);
    shot("mobile-condividi");
    nav.set_dialog(Dialog::None);
    player.set_video_on(true);
    player.set_video(player.get_song().cover);
    shot("mobile-player-video");
    player.set_video_on(false);
    nav.set_lyrics(true);
    shot("mobile-testi");
    nav.set_lyrics(false);
    nav.set_setup(true);
    nav.set_setup_step(2);
    shot("mobile-configurazione");
    nav.set_setup(false);
    // Lo schermo più piccolo da reggere.
    window.set_size(PhysicalSize::new(360, 640));
    shot("mobile-player-piccolo");
}
