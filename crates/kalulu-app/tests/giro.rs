//! Il giro iniziale col motore vero: si apre finita la configurazione, i filmati si muovono, si va avanti e indietro.
//! Va lanciato con `HOME` e le cartelle XDG in un posto di prova.

use kalulu_app::{Look, Nav, Tour};
use palco::open;
use slint::{ComponentHandle, Model};

mod palco;

fn saved() -> serde_json::Value {
    let folder = std::path::PathBuf::from(std::env::var_os("XDG_CONFIG_HOME").unwrap()).join("kalulu");
    serde_json::from_slice(&std::fs::read(folder.join("impostazioni.json")).unwrap()).unwrap()
}

#[test]
#[ignore = "usa la rete e l'audio"]
fn the_tour_follows_the_setup() {
    let (app, stage) = open();
    stage.window.set_size(slint::PhysicalSize::new(1280, 800));
    let (nav, tour, look) = (app.global::<Nav>(), app.global::<Tour>(), app.global::<Look>());
    assert!(nav.get_setup() && !tour.get_open(), "il giro non aspetta la configurazione");
    // La configurazione: le copertine vere arrivano, e ogni pagina si vede.
    nav.set_starting(false);
    let start = app.global::<kalulu_app::Start>();
    let ready = || start.get_covers().iter().filter(|s| s.cover.size().width > 0).count();
    stage.wait("le copertine dei dischi", 40, || ready() == start.get_covers().row_count());
    assert_eq!(start.get_covers().row_count(), 30);
    for step in 0..start.get_steps().row_count() as i32 {
        nav.set_setup_step(step);
        stage.rest(1000);
        stage.shot(&format!("giro-configurazione-{}", step + 1));
    }
    // Un colore toccato vale subito, anche se prima veniva da altro.
    assert_eq!(start.get_seed(), -1);
    start.invoke_paint(3);
    stage.rest(1200);
    assert_eq!((start.get_seed(), saved()["choices"]["material_you"].clone()), (3, false.into()));
    nav.set_setup(false);
    nav.invoke_setup_done();
    assert_eq!(start.get_covers().row_count(), 0, "finita, le copertine restano in memoria");
    assert!(tour.get_open() && tour.get_steps().row_count() == 5);
    assert_eq!(saved()["tour_seen"], false, "chi chiude adesso non lo ritrova");

    // La schermata nasce al primo disegno.
    stage.shot("giro");
    let picture = || if tour.get_side() == 0.0 { tour.get_even() } else { tour.get_odd() };
    let arrives = |what: &str| {
        stage.rest(100);
        stage.wait(what, 10, || !tour.get_awaited() && picture().size().width > 0);
        let first = picture().to_rgb8().unwrap();
        stage.wait(what, 10, || picture().to_rgb8().unwrap().as_bytes() != first.as_bytes());
        stage.rest(500);
    };
    arrives("primo filmato");
    // Indietro dal primo non fa niente, e il tasto di sistema esce dall'app come sempre.
    tour.invoke_go(-1);
    assert_eq!(tour.get_step(), 0);
    let computer = tour.get_steps().row_data(0).unwrap();

    tour.invoke_go(1);
    arrives("secondo filmato");
    look.set_compact(true);
    arrives("filmato da telefono");
    let size = picture().size();
    assert!(size.height > size.width);
    let phone = tour.get_steps().row_data(0).unwrap();
    assert!(phone.title == computer.title && phone.text != computer.text);
    stage.window.set_size(slint::PhysicalSize::new(412, 915));
    stage.shot("giro-telefono");
    stage.rest(500);
    stage.shot("giro-telefono");
    tour.invoke_go(-1);
    assert_eq!(tour.get_step(), 0);

    // A schermo spento sta fermo.
    look.set_asleep(true);
    stage.rest(400);
    let still = picture().to_rgb8().unwrap();
    stage.rest(500);
    assert!(picture().to_rgb8().unwrap().as_bytes() == still.as_bytes(), "gira anche a schermo spento");
    look.set_asleep(false);
    arrives("ripresa");

    for _ in 0..4 {
        tour.invoke_go(1);
    }
    assert!(tour.get_open() && tour.get_step() == 4);
    tour.invoke_go(1);
    assert!(!tour.get_open());
    assert_eq!(saved()["tour_seen"], true);
}
