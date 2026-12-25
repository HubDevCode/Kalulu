//! Il sito di accesso dentro Kalulu, col motore vero e senza account.
//! Come `funzioni`: vuole `HOME` e le cartelle XDG di prova, e `kalulu-token` già costruito.

use kalulu_app::{Accounts, Dialog, Nav, Site};
use palco::open;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, PhysicalSize, SharedString};

mod palco;

#[test]
#[ignore = "usa la rete e WebKit"]
fn the_login_page_lives_inside_the_window() {
    // La pagina sta accanto al programma: qui il programma è la prova.
    let here = std::env::current_exe().unwrap();
    let program = here.parent().unwrap().with_file_name("kalulu-token");
    assert!(program.exists(), "prima: cargo build -p kalulu-token");
    std::fs::copy(&program, here.with_file_name("kalulu-token")).unwrap();

    let (app, stage) = open();
    let (nav, site, accounts) = (app.global::<Nav>(), app.global::<Site>(), app.global::<Accounts>());
    nav.set_setup(false);
    let size = |w, h| {
        stage.window.set_size(PhysicalSize::new(w, h));
        stage.rest(100);
        stage.shot("sito");
    };
    let send = |event| stage.window.dispatch_event(event);
    let tap = |x: f32, y: f32| {
        let (position, button) = (LogicalPosition::new(x, y), PointerEventButton::Left);
        send(WindowEvent::PointerMoved { position });
        send(WindowEvent::PointerPressed { position, button });
        stage.rest(80);
        send(WindowEvent::PointerReleased { position, button });
    };
    let write = |text: SharedString| {
        send(WindowEvent::KeyPressed { text: text.clone() });
        send(WindowEvent::KeyReleased { text });
        stage.rest(40);
    };
    send(WindowEvent::WindowActiveChanged(true));
    size(412, 860);
    assert!(accounts.get_window());

    // Aprire il riquadro apre subito la pagina, dentro la finestra.
    nav.set_dialog(Dialog::Google);
    stage.rest(100);
    stage.shot("sito");
    stage.wait("pagina di Google", 25, || site.get_ready() && site.get_place() == "accounts.google.com");
    stage.rest(5000);
    stage.shot("sito");
    // Tocca il campo e scrive.
    tap(200.0, 64.0 + 244.0);
    for c in "prova".chars() {
        write(c.to_string().into());
    }
    // Uno sbaglio si cancella: resta «pro».
    write(Key::Backspace.into());
    write(Key::Backspace.into());
    stage.rest(1000);
    stage.shot("sito-google");
    size(1280, 900);
    stage.rest(2500);
    stage.shot("sito-largo");
    write(Key::Escape.into());
    assert!(!site.get_open() && !site.get_ready() && nav.get_dialog() == Dialog::Google);
    stage.rest(500);
    stage.shot("sito-chiuso");
    nav.set_dialog(Dialog::None);

    // I servizi cinesi: la pagina dove si entra davvero.
    size(1280, 900);
    for (dialog, place, name) in [(Dialog::Netease, "music.163.com", "netease"), (Dialog::Qqmusic, "y.qq.com", "qqmusic")] {
        nav.set_dialog(dialog);
        // Il riquadro nasce quando si disegna.
        stage.rest(100);
        stage.shot("sito");
        stage.wait(place, 30, || site.get_ready() && site.get_place() == place);
        stage.rest(if name == "netease" { 20000 } else { 8000 });
        stage.shot(&format!("sito-{name}"));
        // Senza accesso non si entra da soli.
        assert!(site.get_open() && nav.get_dialog() == dialog);
        site.invoke_leave();
        nav.set_dialog(Dialog::None);
        stage.rest(300);
        stage.shot("sito");
    }

    // Discord si apre dalle impostazioni, senza riquadri in mezzo.
    size(412, 860);
    app.global::<kalulu_app::Presence>().invoke_login();
    stage.shot("sito");
    stage.wait("pagina di Discord", 25, || site.get_ready() && site.get_place() == "discord.com");
    stage.rest(10_000);
    tap(200.0, 64.0 + 200.0);
    for c in "prova".chars() {
        write(c.to_string().into());
    }
    write(Key::Backspace.into());
    stage.rest(1000);
    stage.shot("sito-discord");
    site.invoke_leave();
    stage.rest(500);
    stage.shot("sito");

    // Le altre pagine dei servizi: si scorre col dito.
    size(412, 860);
    accounts.invoke_visit("https://sonosphere.fm/join".into());
    stage.shot("sito-altra");
    stage.wait("altra pagina", 25, || site.get_ready() && site.get_outside());
    stage.rest(5000);
    stage.shot("sito-altra");
    let button = PointerEventButton::Left;
    send(WindowEvent::PointerPressed { position: LogicalPosition::new(200.0, 700.0), button });
    for i in 0..20 {
        send(WindowEvent::PointerMoved { position: LogicalPosition::new(200.0, 700.0 - i as f32 * 20.0) });
        stage.rest(20);
    }
    send(WindowEvent::PointerReleased { position: LogicalPosition::new(200.0, 320.0), button });
    stage.rest(1200);
    stage.shot("sito-altra-giu");
    site.invoke_leave();
    assert!(!site.get_open());
    kalulu_app::close();
}
