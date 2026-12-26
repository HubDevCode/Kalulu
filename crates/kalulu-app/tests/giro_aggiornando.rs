//! Chi aveva già Kalulu: al primo avvio dopo l'aggiornamento c'è il giro, e le novità aspettano che finisca.
//! `PASSO=1` parte dalle impostazioni di una versione senza giro; `PASSO=2`, nella stessa cartella, è l'avvio
//! dopo un altro aggiornamento: solo le novità. Va lanciato con `HOME` e le cartelle XDG in un posto di prova.

use kalulu_app::{Dialog, Nav, Tour};
use palco::open;
use serde_json::json;
use slint::ComponentHandle;

mod palco;

#[test]
#[ignore = "usa la rete e l'audio"]
fn the_tour_comes_once_for_who_updates() {
    let first = std::env::var("PASSO").unwrap() == "1";
    let folder = |name: &str| std::path::PathBuf::from(std::env::var_os(name).unwrap()).join("kalulu");
    let (config, data) = (folder("XDG_CONFIG_HOME"), folder("XDG_DATA_HOME"));
    let file = config.join("impostazioni.json");
    let read = || serde_json::from_slice::<serde_json::Value>(&std::fs::read(&file).unwrap()).unwrap();
    std::fs::create_dir_all(&config).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    if first {
        std::fs::write(&file, r#"{"setup_done":true}"#).unwrap();
    }
    // Tutte e due le volte la versione è appena cambiata.
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as i64;
    let release = json!({ "tag_name": concat!("v", env!("CARGO_PKG_VERSION")), "body": "- Nuovo", "published_at": "2026-12-24T10:00:00Z", "html_url": "https://example.org", "assets": [] });
    let memory = json!({ "tried_at": now, "checked_at": now, "ran": "2.9.0", "releases": [release] });
    kalulu_data::Data::open(&data.join("kalulu.db")).unwrap().put("aggiornamenti", "HubDevCode/Kalulu", &memory).unwrap();

    let (app, stage) = open();
    stage.window.set_size(slint::PhysicalSize::new(1280, 800));
    let (nav, tour) = (app.global::<Nav>(), app.global::<Tour>());
    assert_eq!(tour.get_open(), first);
    stage.wait("novità", 10, || nav.get_dialog() == Dialog::News);
    stage.rest(700);
    stage.shot(if first { "aggiornando-giro" } else { "aggiornando-dopo" });
    if first {
        assert!(tour.get_open() && read()["tour_seen"] != true);
        for _ in 0..4 {
            tour.invoke_go(1);
        }
        assert!(!tour.get_open() && nav.get_dialog() == Dialog::News);
        stage.rest(700);
        stage.shot("aggiornando-novita");
    }
    assert_eq!(read()["tour_seen"], true);
}
