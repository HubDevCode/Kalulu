//! L'app minimale col motore vero: si accende dalle impostazioni e dalla configurazione, spegne ciò che pesa
//! e spenta ridà le scelte di prima. Va lanciato con `HOME` e le cartelle XDG in un posto di prova.

use kalulu_app::{Catalog, CoverStyle, Kind, Look, Lyrics, Mix, Nav, Prefs, Scan, Show, Sound, Start, Transition};
use palco::open;
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model};

mod palco;

#[test]
#[ignore = "usa la rete e l'audio"]
fn it_turns_off_and_gives_back() {
    let (app, stage) = open();
    let (look, nav, prefs, start) = (app.global::<Look>(), app.global::<Nav>(), app.global::<Prefs>(), app.global::<Start>());
    let (mix, sound, lyrics) = (app.global::<Mix>(), app.global::<Sound>(), app.global::<Lyrics>());
    let saved = || {
        let folder = std::path::PathBuf::from(std::env::var_os("XDG_CONFIG_HOME").unwrap());
        let text = std::fs::read_to_string(folder.join("kalulu/impostazioni.json")).unwrap();
        let mut all: serde_json::Value = serde_json::from_str(&text).unwrap();
        let on = all["choices"].as_object_mut().unwrap().remove("minimal").unwrap();
        (on == true, all)
    };
    let kinds = || start.get_steps().iter().map(|s| s.kind.to_string()).collect::<Vec<_>>();
    nav.set_starting(false);
    nav.set_setup(true);
    prefs.invoke_toggled("autoplay".into(), true);
    stage.rest(800);
    let before = saved();
    let all = kinds();
    nav.set_setup_step(all.iter().position(|k| k == "weight").unwrap() as i32);
    stage.rest(700);
    stage.shot("minimale-passo-completa");

    prefs.invoke_toggled("minimal".into(), true);
    stage.rest(900);
    stage.shot("minimale-passo-minimale");
    assert!(look.get_minimal() && look.get_cover() == CoverStyle::Rounded && !look.get_wavy() && look.get_backdrop() == 3);
    assert_eq!((sound.get_visualizer(), lyrics.get_effect(), mix.get_mode()), (2, 4, Transition::Crossfade));
    assert!(["player", "canvas", "visualizer", "mix"].iter().all(|k| !kinds().contains(&k.to_string())));
    let light = saved();
    assert!(light.0 && light.1 == before.1, "ha scritto sopra alle scelte");
    // Un'altra scelta salvata intanto non si porta dietro quelle spente per forza.
    mix.set_crossfade(0.9);
    nav.invoke_settings_changed();
    stage.rest(700);
    let mode = |v: &serde_json::Value| v["player"]["transition"]["mode"].clone();
    assert_eq!((saved().1["vinyl"].clone(), mode(&saved().1)), (true.into(), mode(&before.1)));

    nav.set_setup(false);
    stage.rest(300);
    stage.shot("minimale-home");
    // Le righe della home continuano da sole dopo il dito, e poi si fermano dove capita.
    let send = |event| stage.window.dispatch_event(event);
    let drag = |y: f32, by: f32| {
        let at = |x: f32| LogicalPosition::new(x, y);
        send(WindowEvent::PointerMoved { position: at(800.0) });
        send(WindowEvent::PointerPressed { position: at(800.0), button: PointerEventButton::Left });
        for i in 1..=8 {
            stage.rest(12);
            send(WindowEvent::PointerMoved { position: at(800.0 + by * i as f32 / 8.0) });
        }
        send(WindowEvent::PointerReleased { position: at(800.0 + by), button: PointerEventButton::Left });
    };
    stage.wait("home", 30, || app.global::<Catalog>().get_shelves().row_count() > 2);
    stage.rest(4000);
    let mut slid = 0;
    for y in [300.0, 450.0, 600.0, 720.0] {
        let before = stage.pixels();
        drag(y, -170.0);
        let mut seen = vec![stage.pixels()];
        for _ in 0..6 {
            stage.rest(60);
            seen.push(stage.pixels());
        }
        stage.shot(&format!("minimale-scorre-{y}"));
        let steps = seen.windows(2).filter(|w| w[0] != w[1]).count();
        println!("riga a {y}: {steps} disegni diversi dopo il dito");
        slid += (seen[0] != before && steps >= 4) as i32;
        stage.rest(900);
    }
    assert!(slid > 0, "nessuna riga della home continua da sola");
    // Ferma da un po' lascia le righe lontane con le loro copertine; tornando su è tutto dov'era, anche di lato.
    let scroll = |by: f32| {
        for _ in 0..12 {
            send(WindowEvent::PointerScrolled { position: LogicalPosition::new(800.0, 5.0), delta_x: 0.0, delta_y: by });
            stage.rest(60);
        }
    };
    let covers = |row: usize| {
        let row = app.global::<Catalog>().get_shelves().row_data(row).unwrap();
        row.items.iter().filter(|i| i.song.cover.size().width > 0).count()
    };
    send(WindowEvent::PointerMoved { position: LogicalPosition::new(800.0, 5.0) });
    stage.rest(3000);
    let (top, full) = (stage.pixels(), covers(1));
    stage.shot("minimale-prima-della-sosta");
    assert!(full > 0, "nessuna copertina nella seconda riga");
    scroll(-600.0);
    stage.rest(1500);
    assert_eq!(covers(1), full, "smontata mentre si scorreva");
    stage.shot("minimale-in-fondo");
    stage.wait("la sosta", 25, || covers(1) == 0);
    scroll(900.0);
    stage.wait("le copertine di nuovo", 10, || covers(1) == full);
    stage.rest(1500);
    stage.shot("minimale-dopo-la-sosta");
    // Tranne la barra di scorrimento: intanto sotto sono arrivate altre righe.
    let width = stage.window.size().width as usize;
    let moved = top.iter().zip(&stage.pixels()).enumerate().filter(|(i, (a, b))| a != b && !(1070..1092).contains(&(i % width))).count();
    assert_eq!(moved, 0, "tornando su la home non è quella di prima");
    prefs.invoke_show("appearance".into());
    stage.rest(300);
    stage.shot("minimale-aspetto");
    prefs.invoke_show("player-style".into());
    stage.rest(300);
    stage.shot("minimale-stile");
    let rows: Vec<_> = prefs.get_groups().iter().flat_map(|g| g.rows.iter().collect::<Vec<_>>()).collect();
    assert!(rows.iter().all(|r| r.id != "w:cover") && rows.iter().any(|r| r.id == "backdrop" && !r.enabled));
    prefs.invoke_close();
    app.global::<Show>().invoke_set_full(true);
    assert!(!app.global::<Show>().get_full(), "il visualizer si apre lo stesso");
    stage.rest(2000);
    nav.set_page(kalulu_app::Page::Search);
    stage.rest(500);
    stage.shot("minimale-cerca");
    // Solo il coniglio si muove, col suo respiro di sempre; ascoltando alza le orecchie senza ballare.
    let quiet = stage.pixels();
    stage.rest(400);
    assert!(quiet != stage.pixels(), "il coniglio è fermo");
    app.global::<Catalog>().set_hearing(1);
    app.global::<Catalog>().set_loudness(0.6);
    stage.rest(700);
    stage.shot("minimale-ascolta");
    app.global::<Catalog>().set_hearing(0);
    stage.rest(500);
    // Il lettore dei codici si apre di colpo e, a parte ciò che vede la fotocamera, sta fermo.
    let scan = app.global::<Scan>();
    // L'avviso di prima se ne andrebbe in mezzo.
    nav.set_toast("".into());
    scan.set_live(true);
    scan.set_open(true);
    stage.rest(700);
    stage.shot("minimale-codice");
    let quiet = stage.pixels();
    stage.rest(500);
    assert!(quiet == stage.pixels(), "nel lettore dei codici qualcosa si muove");
    scan.invoke_leave();
    stage.rest(300);
    assert!(!scan.get_open() && !scan.get_live() && quiet != stage.pixels(), "il lettore dei codici non si chiude");
    // Le testate non hanno la copia sfocata: sotto alla copertina resta il suo colore.
    let shelves = app.global::<Catalog>().get_shelves();
    let open = shelves.iter().flat_map(|s| s.items.iter().collect::<Vec<_>>()).find(|i| i.kind == Kind::Playlist);
    app.global::<Catalog>().invoke_open(open.expect("in home non c'è una playlist"));
    nav.set_page(kalulu_app::Page::Collection);
    stage.rest(4000);
    stage.shot("minimale-raccolta");
    // Ferma davvero: senza musica in mezzo secondo non chiede nessun disegno nuovo.
    stage.rest(3000);
    let calm = stage.pixels();
    stage.rest(1000);
    assert!(calm == stage.pixels(), "qualcosa si muove ancora");

    prefs.invoke_show("appearance".into());
    prefs.invoke_toggled("minimal".into(), false);
    stage.rest(900);
    assert!(!look.get_minimal() && look.get_cover() == CoverStyle::Vinyl && look.get_wavy() && look.get_backdrop() == 2);
    assert_eq!((sound.get_visualizer(), lyrics.get_effect(), mix.get_mode()), (0, 0, Transition::Dj));
    nav.set_setup(true);
    prefs.invoke_toggled("minimal".into(), false);
    assert_eq!(kinds(), all);
    kalulu_app::close();
}
