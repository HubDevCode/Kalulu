//! Gli aggiornamenti e la lingua col motore vero: le novità dopo un aggiornamento, la proposta, l'elenco delle
//! versioni. Le versioni sono finte e già in memoria. Va lanciato con `HOME` e le cartelle XDG in un posto di prova.

use kalulu_app::{Dialog, Look, Nav, Prefs, Update};
use palco::open;
use serde_json::json;
use slint::{ComponentHandle, Model};

mod palco;

fn release(version: &str, notes: &str) -> serde_json::Value {
    json!({ "tag_name": format!("v{version}"), "body": notes, "published_at": "2026-12-24T10:00:00Z", "html_url": "https://github.com/HubDevCode/Kalulu", "assets": [] })
}

#[test]
#[ignore = "usa la rete e l'audio"]
fn news_come_once_after_an_update() {
    let folder = std::path::PathBuf::from(std::env::var_os("XDG_DATA_HOME").unwrap()).join("kalulu");
    std::fs::create_dir_all(&folder).unwrap();
    let current = env!("CARGO_PKG_VERSION");
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as i64;
    let notes = "## Highlights\n- **Everything** is new\n- See the [site](https://example.org)\n\nThank you.";
    let memory = json!({ "tried_at": now, "checked_at": now, "ran": "2.9.0", "releases": [release("99.0.0", notes), release(current, notes), release("2.9.0", "")] });
    kalulu_data::Data::open(&folder.join("kalulu.db")).unwrap().put("aggiornamenti", "HubDevCode/Kalulu", &memory).unwrap();
    let (app, stage) = open();
    let (nav, prefs, update) = (app.global::<Nav>(), app.global::<Prefs>(), app.global::<Update>());
    nav.set_setup(false);
    stage.rest(700);
    // Prima volta dopo l'aggiornamento: le novità di quella installata.
    assert_eq!((nav.get_dialog(), update.get_news_title().as_str()), (Dialog::News, format!("What's new in Kalulu {current}").as_str()));
    assert_eq!(update.get_news().row_count(), 4);
    assert!(!update.get_news_download());
    stage.shot("novita");
    app.global::<Look>().set_compact(true);
    stage.rest(500);
    stage.shot("novita-telefono");
    nav.set_dialog(Dialog::Update);
    stage.rest(500);
    stage.shot("proposta");
    nav.set_dialog(Dialog::None);
    prefs.invoke_show("updates".into());
    stage.rest(700);
    stage.shot("aggiornamenti");
    assert_eq!((update.get_state().as_str(), update.get_action().as_str()), ("Kalulu 99.0.0 is available", if cfg!(windows) { "Update" } else { "Download" }));
    let rows = || prefs.get_groups().iter().flat_map(|g| g.rows.iter().map(|r| r.title.to_string()).collect::<Vec<_>>()).collect::<Vec<_>>();
    assert!(rows().ends_with(&["Kalulu 99.0.0".into(), format!("Kalulu {current}"), "Kalulu 2.9.0".into()]));
    // Toccando una versione se ne leggono le novità.
    prefs.invoke_pressed("release:2.9.0".into());
    assert_eq!((nav.get_dialog(), update.get_news().row_count()), (Dialog::News, 1));
    nav.set_dialog(Dialog::None);
    // La lingua cambia subito, dappertutto, e si salva.
    prefs.invoke_show("content".into());
    prefs.invoke_picked("app-language".into(), 1);
    stage.rest(600);
    assert_eq!((prefs.get_title().as_str(), update.get_state().as_str()), ("Contenuti", "È uscito Kalulu 99.0.0"));
    assert_eq!(prefs.get_root().row_data(0).unwrap().title, "Interfaccia");
    stage.shot("italiano");
    prefs.invoke_picked("app-language".into(), 0);
    stage.rest(600);
    assert_eq!(prefs.get_title(), "Content");
    kalulu_app::close();
}
