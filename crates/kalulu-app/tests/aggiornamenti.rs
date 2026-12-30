//! Gli aggiornamenti e la lingua col motore vero: le novità dopo un aggiornamento, la proposta, l'elenco delle
//! versioni. Le versioni sono finte e già in memoria. Va lanciato con `HOME` e le cartelle XDG in un posto di prova.

use kalulu_app::{Dialog, Look, Nav, Prefs, Start, Update};
use palco::open;
use serde_json::json;
use slint::{ComponentHandle, Model};

mod palco;

fn release(version: &str, notes: &str) -> serde_json::Value {
    json!({ "tag_name": format!("v{version}"), "body": notes, "published_at": "2026-12-24T10:00:00Z", "html_url": "https://github.com/HubDevCode/Kalulu", "assets": [] })
}

#[cfg(target_os = "linux")]
const PACKAGE: &[u8] = b"la versione nuova";

/// Fa credere a Kalulu di girare da una AppImage, e mette la versione nuova su un server qui dentro.
#[cfg(target_os = "linux")]
fn single_file(memory: &std::path::Path) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/Kalulu-99.0.0-linux-x86_64.AppImage", server.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut stream, _) = server.accept().unwrap();
        stream.read(&mut [0; 4096]).unwrap();
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", PACKAGE.len()).unwrap();
        stream.write_all(PACKAGE).unwrap();
    });
    let digest: String = Sha256::digest(PACKAGE).iter().map(|b| format!("{b:02x}")).collect();
    let data = kalulu_data::Data::open(memory).unwrap();
    let mut known: serde_json::Value = data.get("aggiornamenti", "HubDevCode/Kalulu").unwrap().unwrap();
    known["releases"][0]["assets"] = json!([{ "name": "Kalulu-99.0.0-linux-x86_64.AppImage", "state": "uploaded", "size": PACKAGE.len(), "digest": format!("sha256:{digest}"), "browser_download_url": address }]);
    data.put("aggiornamenti", "HubDevCode/Kalulu", &known).unwrap();
    let image = std::path::PathBuf::from(std::env::var_os("HOME").unwrap()).join("Le mie app/Kalulu.AppImage");
    std::fs::create_dir_all(image.parent().unwrap()).unwrap();
    std::fs::write(&image, "la versione vecchia").unwrap();
    // Nessun altro filo è ancora partito.
    unsafe {
        std::env::set_var("APPDIR", std::env::current_exe().unwrap().parent().unwrap());
        std::env::set_var("APPIMAGE", &image);
    }
    image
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
    #[cfg(target_os = "linux")]
    let image = single_file(&folder.join("kalulu.db"));
    let (app, stage) = open();
    let (nav, prefs, update) = (app.global::<Nav>(), app.global::<Prefs>(), app.global::<Update>());
    #[cfg(target_os = "linux")]
    let image = {
        // La configurazione iniziale chiede di installare, e finché non si risponde non si va avanti.
        let start = app.global::<Start>();
        assert!(nav.get_setup() && start.get_steps().row_data(1).unwrap().kind == "install");
        stage.window.set_size(slint::PhysicalSize::new(1280, 800));
        nav.set_dialog(Dialog::None);
        nav.set_setup_step(1);
        stage.rest(700);
        stage.shot("installa");
        let press = |x: f32, y: f32| {
            let (position, button) = (slint::LogicalPosition::new(x, y), slint::platform::PointerEventButton::Left);
            stage.window.dispatch_event(slint::platform::WindowEvent::PointerMoved { position });
            stage.window.dispatch_event(slint::platform::WindowEvent::PointerPressed { position, button });
            stage.window.dispatch_event(slint::platform::WindowEvent::PointerReleased { position, button });
            stage.rest(600);
        };
        // «Continua», in fondo a sinistra.
        let next = || press(320.0, 716.0);
        next();
        assert_eq!(nav.get_setup_step(), 1, "si va avanti senza scegliere");
        start.invoke_leave_there();
        next();
        assert_eq!(nav.get_setup_step(), 2, "dopo la scelta non si va avanti");
        nav.set_setup_step(1);
        assert!(image.is_file());
        start.invoke_install_here();
        stage.wait("installazione", 10, || start.get_install() == 2);
        stage.rest(600);
        stage.shot("installato");
        let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap()).join("Applications/Kalulu.AppImage");
        assert!(home.is_file() && !image.exists());
        assert_eq!(start.get_steps().row_data(1).unwrap().kind, "install");
        nav.set_dialog(Dialog::News);
        home
    };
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
    assert_eq!((update.get_state().as_str(), update.get_action().as_str()), ("Kalulu 99.0.0 is available", "Update"));
    let rows = || prefs.get_groups().iter().flat_map(|g| g.rows.iter().map(|r| r.title.to_string()).collect::<Vec<_>>()).collect::<Vec<_>>();
    assert!(rows().windows(3).any(|w| w == ["Kalulu 99.0.0".into(), format!("Kalulu {current}"), "Kalulu 2.9.0".into()]));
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
    #[cfg(target_os = "linux")]
    {
        // Sta nella lista delle applicazioni, e la voce apre il file unico.
        let data = std::path::PathBuf::from(std::env::var_os("XDG_DATA_HOME").unwrap());
        let entry = std::fs::read_to_string(data.join("applications/kalulu.desktop")).unwrap();
        assert!(entry.contains(&format!("Exec=\"{}\" %u", image.display())) && entry.contains("Icon=") && !entry.contains("NoDisplay"));
        // L'aggiornamento prende il posto del file, senza chiudere niente.
        update.invoke_act();
        stage.wait("aggiornamento", 20, || update.get_action() == "Restart");
        assert_eq!(update.get_state(), "Kalulu 99.0.0 is installed");
        assert_eq!(std::fs::read(&image).unwrap(), PACKAGE);
        assert!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&image).unwrap().permissions()) & 0o100 != 0);
        assert_eq!(std::fs::read_dir(image.parent().unwrap()).unwrap().count(), 1);
        stage.rest(500);
        stage.shot("aggiornato");
        // Disinstallando spariscono il file e la voce, non i dati.
        prefs.invoke_pressed("uninstall-app".into());
        assert!(!image.exists() && !data.join("applications/kalulu.desktop").exists() && data.join("kalulu/kalulu.db").is_file());
    }
    kalulu_app::close();
}
