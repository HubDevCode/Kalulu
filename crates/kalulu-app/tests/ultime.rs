//! Link, scorciatoie, comandi da fuori, filmati, nomi e riepilogo col motore vero, senza account.
//! Come `funzioni`: vuole `HOME` e le cartelle XDG di prova.

use kalulu_app::{Catalog, Choice, Dialog, Kind, Library, Lists, Motion, Nav, Outside, Page, Player, Recap};
use palco::open;
use slint::{ComponentHandle, Model};
use std::io::{Read, Write};

mod palco;

fn post(port: u16, path: &str, key: &str, body: &str) -> String {
    let mut socket = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    socket.set_read_timeout(Some(std::time::Duration::from_secs(20))).unwrap();
    let length = body.len();
    write!(
        socket,
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {key}\r\nContent-Type: application/json\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
    )
    .unwrap();
    let mut reply = String::new();
    socket.read_to_string(&mut reply).ok();
    reply
}

#[test]
#[ignore = "usa la rete e l'audio"]
fn the_last_features_talk_to_the_engine() {
    let (app, stage) = open();
    let (player, catalog, nav) = (app.global::<Player>(), app.global::<Catalog>(), app.global::<Nav>());
    player.invoke_set_volume(0.0);
    nav.set_setup(false);

    // Un link incollato nella ricerca parte da solo. Get Lucky, dall'album con la copertina animata.
    catalog.invoke_search("https://music.youtube.com/watch?v=4D7u5KF7SP8".into());
    stage.wait("brano dal link", 30, || player.get_playing() && player.get_progress() > 0.0);
    println!("        {} · {}", player.get_song().title, player.get_song().artist);

    // Tasti.
    assert!(nav.invoke_key(" ".into(), 0, true) && nav.invoke_key(" ".into(), 0, false));
    stage.wait("pausa con lo spazio", 3, || !player.get_playing());
    assert!(nav.invoke_key("n".into(), 0, true));
    nav.invoke_key("n".into(), 0, false);
    assert!(nav.invoke_key("/".into(), 1, true) && nav.get_dialog() == Dialog::Help);
    nav.invoke_key("/".into(), 1, false);
    nav.set_dialog(Dialog::Devices);
    stage.shot("dispositivi");
    stage.rest(3000);
    stage.shot("dispositivi");
    nav.set_dialog(Dialog::None);

    // Col Canvas spento «Brano» mostra solo la copertina, «Video» il videoclip.
    let motion = app.global::<Motion>();
    player.invoke_play(0);
    stage.wait("primo brano", 10, || player.get_current() == 0);
    motion.set_covers(true);
    motion.set_videos(false);
    motion.set_artists(true);
    motion.set_artist_videos(true);
    motion.invoke_changed_options();
    stage.wait("musica", 20, || player.get_playing());
    stage.rest(4000);
    assert!(player.get_film().size().width == 0 && player.get_video().size().width == 0);
    player.invoke_show_video(true);
    stage.wait("videoclip", 45, || player.get_video().size().width > 0);
    // Deve cambiare molte volte, non solo una.
    for turn in 0..60 {
        let first = player.get_video().to_rgb8().unwrap();
        stage.wait(&format!("immagine {turn}"), 10, || player.get_video().to_rgb8().is_some_and(|f| f.as_bytes() != first.as_bytes()));
    }
    nav.set_expanded(true);
    stage.rest(1500);
    stage.shot("filmato");
    player.invoke_show_video(false);
    stage.wait("di nuovo la copertina", 5, || player.get_video().size().width == 0 && !player.get_video_on());
    stage.rest(1500);
    stage.shot("solo-copertina");
    assert!(player.get_canvas().size().width == 0);
    // Acceso, il filmato fa da sfondo al player aperto e gira anche in pausa.
    player.invoke_toggle_canvas();
    assert!(player.get_canvas_wanted() && motion.get_videos());
    stage.wait("canvas", 60, || player.get_canvas().size().width > 0);
    player.invoke_toggle();
    stage.wait("pausa", 5, || !player.get_playing());
    let still = player.get_canvas().to_rgb8().unwrap();
    stage.wait("canvas in pausa", 10, || player.get_canvas().to_rgb8().is_some_and(|f| f.as_bytes() != still.as_bytes()));
    stage.rest(600);
    stage.shot("canvas");
    // Davanti allo sfondo ci può stare anche il videoclip.
    player.invoke_toggle();
    player.invoke_show_video(true);
    stage.wait("video sul canvas", 45, || player.get_video().size().width > 0 && player.get_canvas_on());
    stage.rest(600);
    stage.shot("canvas-video");
    player.invoke_show_video(false);
    stage.wait("canvas senza video", 45, || !player.get_video_on() && player.get_canvas().size().width > 0);
    player.invoke_toggle();
    player.set_canvas_bare(true);
    stage.rest(300);
    stage.shot("canvas-solo");
    player.invoke_toggle();
    // Cambiando brano lo sfondo non sparisce: tiene il posto la copertina nuova.
    if player.get_songs().row_count() > 1 {
        player.invoke_change(1);
        stage.wait("altro brano", 10, || player.get_current() == 1);
        assert!(player.get_canvas_on() && player.get_canvas_left().size().width > 0);
        stage.wait("il suo canvas o niente", 60, || !player.get_canvas_hold());
        player.invoke_play(0);
        stage.wait("si torna al primo", 10, || player.get_current() == 0);
    }
    nav.set_expanded(false);
    stage.wait("senza canvas", 5, || !player.get_canvas_on() && !player.get_canvas_bare());

    // Pagina di un artista, e il suo nome cambiato.
    catalog.set_kind(4);
    catalog.invoke_search("daft punk".into());
    stage.wait("artista", 20, || catalog.get_results().row_data(0).is_some_and(|i| i.kind == Kind::Artist));
    let artist = catalog.get_results().row_data(0).unwrap();
    nav.invoke_show(artist.clone());
    stage.wait("pagina dell'artista", 20, || catalog.get_songs().row_count() > 0);
    stage.wait("foto grande", 30, || catalog.get_portrait().size().width > 0 || catalog.get_film().size().width > 0);
    stage.rest(500);
    stage.shot("artista");
    nav.invoke_open_menu_at(artist, 0.0, 0.0);
    app.global::<Lists>().invoke_rename("I robot".into());
    assert_eq!(nav.get_item().song.title, "I robot");
    assert!(catalog.get_songs().iter().any(|s| s.artist.contains("I robot")));
    app.global::<Lists>().invoke_rename("".into());
    assert_eq!(nav.get_item().song.title, "Daft Punk");
    nav.set_menu(false);

    // La libreria in ordine scelto a mano.
    let lists = app.global::<Lists>();
    nav.set_subject(kalulu_app::Item { kind: Kind::Song, song: player.get_song() });
    for name in ["Prima", "Seconda"] {
        lists.invoke_create(name.into());
        stage.wait(name, 5, || app.global::<Library>().get_items().iter().any(|i| i.song.title == name));
    }
    let titles = || app.global::<Library>().get_items().iter().map(|i| i.song.title.to_string()).collect::<Vec<_>>();
    let library = app.global::<Library>();
    let by_hand = library.get_sorts().iter().position(|s| s == "Ordine manuale").unwrap();
    library.invoke_sort_by(by_hand as i32);
    let (before, first) = (titles(), library.get_fixed());
    library.invoke_move(first + 1, first);
    let first = first as usize;
    assert_eq!((&titles()[first], &titles()[first + 1]), (&before[first + 1], &before[first]));

    // Un altro programma comanda Kalulu.
    let outside = app.global::<Outside>();
    outside.set_enabled(true);
    outside.set_mcp(true);
    outside.invoke_changed_options();
    stage.wait("server", 3, || outside.get_note().starts_with("http://127.0.0.1:"));
    let port = outside.get_note().split(':').nth(2).unwrap().split('/').next().unwrap().parse().unwrap();
    assert!(post(port, "/api/v1/niente", "chiave-falsa", "{}").starts_with("HTTP/1.1 401"));
    outside.invoke_add("Prova".into());
    let key = outside.get_key().to_string();
    let clients: Vec<Choice> = outside.get_clients().iter().collect();
    assert!(!key.is_empty() && clients.len() == 1);
    let list = post(port, "/mcp", &key, r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
    assert!(list.starts_with("HTTP/1.1 200") && list.contains("inputSchema"), "{list}");
    outside.invoke_revoke(clients[0].id.clone());
    assert!(post(port, "/mcp", &key, "{}").starts_with("HTTP/1.1 401"));
    outside.set_enabled(false);
    outside.invoke_changed_options();
    // La porta si libera in un altro thread.
    stage.wait("server spento", 3, || std::net::TcpStream::connect(("127.0.0.1", port)).is_err());

    // Il riepilogo ha bisogno di un ascolto, che conta dopo trenta secondi.
    motion.set_covers(false);
    motion.set_videos(false);
    motion.invoke_changed_options();
    stage.wait("copertina ferma", 3, || player.get_film().size().width == 0);
    player.invoke_play(0);
    stage.wait("di nuovo musica", 20, || player.get_playing() && player.get_progress() > 0.0);
    stage.rest(33_000);
    player.invoke_skip(1);
    stage.rest(1500);
    let queue = || player.get_songs().iter().map(|s| s.id).collect::<Vec<_>>();
    let before = queue();
    let recap = app.global::<Recap>();
    recap.invoke_start();
    stage.wait("riepilogo", 25, || recap.get_open());
    // Due ascolti: poche schede, ma tutte vere.
    assert!(recap.get_count() >= 4, "{}", recap.get_count());
    stage.wait("scena", 10, || recap.get_scene().size().width > 0);
    stage.wait("colonna sonora", 15, || player.get_songs().row_data(0).is_some_and(|s| s.id != before[0]) || queue().len() != before.len());
    recap.invoke_step(1);
    assert_eq!(recap.get_at(), 1);
    stage.shot("riepilogo");
    stage.rest(900);
    stage.shot("riepilogo");
    recap.set_open(false);
    recap.invoke_turned();
    stage.wait("la coda di prima", 10, || queue() == before);
    nav.invoke_go(Page::Home);
    kalulu_app::close();
}
