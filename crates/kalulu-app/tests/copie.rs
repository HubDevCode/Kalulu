//! Le copie col motore vero: al primo avvio si riparte da quella trovata, poi quelle nuove vanno anche nella cartella
//! scelta e si possono riaprire. Va lanciato con `HOME` e le cartelle XDG in un posto di prova, dentro a `dbus-run-session`.

use kalulu_app::{Dialog, Nav, Restoring};
use kalulu_data::{Data, Playlist, backup_name};
use palco::open;
use serde_json::{Value, json};
use slint::{ComponentHandle, Model};
use std::path::PathBuf;

mod palco;

#[test]
#[ignore = "usa la rete e l'audio"]
fn a_backup_brings_everything_back() {
    let folder = |name: &str| PathBuf::from(std::env::var_os(name).unwrap()).join("kalulu");
    let (config, data) = (folder("XDG_CONFIG_HOME").join("impostazioni.json"), folder("XDG_DATA_HOME"));
    let there = PathBuf::from(std::env::var_os("HOME").unwrap()).join("Le mie copie");
    for dir in [config.parent().unwrap(), &data.join("copie"), &there] {
        std::fs::create_dir_all(dir).unwrap();
    }
    // La copia di un altro dispositivo: una playlist, le sue impostazioni e la sua cartella, che qui non vale.
    let other = Data::in_memory().unwrap();
    other.put_playlist(&Playlist { name: "Notte".into(), editable: true, ..Default::default() }, Some(&[])).unwrap();
    let settings = json!({ "setup_done": true, "tour_seen": true, "choices": { "auto_backup": 1, "backup_folder": "/altrove", "backup_folder_name": "altrove" } });
    let found = format!("{}.zip", backup_name("kalulu-backup", 1_767_000_000_000));
    other.backup(&data.join("copie").join(&found), &settings.to_string()).unwrap();
    // Qui è la prima volta, ma la cartella c'è già, con una copia di prima.
    std::fs::write(&config, json!({ "choices": { "backup_folder": there, "backup_folder_name": "Le mie copie" } }).to_string()).unwrap();
    let old = there.join(format!("{}.zip", backup_name("kalulu-backup", 1_766_000_000_000)));
    std::fs::copy(data.join("copie").join(&found), &old).unwrap();

    let (app, stage) = open();
    let (nav, restoring) = (app.global::<Nav>(), app.global::<Restoring>());
    assert!(nav.get_setup());
    stage.rest(500);
    stage.shot("copie-primo-avvio");
    restoring.invoke_start();
    stage.wait("elenco", 10, || nav.get_dialog() == Dialog::Backup && restoring.get_picking());
    assert_eq!(restoring.get_copies().row_count(), 2);
    stage.rest(500);
    stage.shot("copie-elenco");
    restoring.invoke_open(0);
    // Al primo avvio non si chiede se unire: si riparte e la configurazione è finita.
    stage.wait("ripristino", 20, || !nav.get_setup());
    assert_eq!(nav.get_dialog(), Dialog::None);
    let here = Data::open(&data.join("kalulu.db")).unwrap();
    assert!(here.playlists(true).unwrap().iter().any(|p| p.name == "Notte"));

    // Le copie automatiche si sono accese: quella nuova arriva anche nella cartella di qui.
    let copies = || std::fs::read_dir(&there).unwrap().count();
    stage.wait("copia nella cartella", 30, || copies() == 2);
    assert!(old.exists());
    let read = || serde_json::from_slice::<Value>(&std::fs::read(&config).unwrap()).unwrap();
    stage.wait("impostazioni", 10, || read()["setup_done"] == true);
    assert_eq!(read()["choices"]["backup_folder"], json!(there));
    stage.rest(1000);

    // Da adesso si sceglie se unire, e tra le copie c'è quella fatta prima di ripristinare.
    restoring.invoke_start();
    stage.wait("elenco di nuovo", 10, || nav.get_dialog() == Dialog::Backup && restoring.get_picking());
    let all: Vec<_> = restoring.get_copies().iter().collect();
    assert_eq!((all.len(), all.iter().filter(|c| c.safety).count()), (4, 1), "{all:?}");
    stage.rest(500);
    stage.shot("copie-elenco-dopo");
    restoring.invoke_open(3);
    stage.wait("scelta", 10, || !restoring.get_picking());
    assert_eq!(nav.get_dialog(), Dialog::Backup);
    stage.rest(500);
    stage.shot("copie-scelta");
    restoring.invoke_choose(true);
    stage.rest(3000);
    assert_eq!(here.playlists(true).unwrap().iter().filter(|p| p.name == "Notte").count(), 1, "unendo la playlist si è raddoppiata");
}
