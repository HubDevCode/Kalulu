//! L'app col motore vero, senza finestra: rete, audio a volume zero e immagini in `target/dal-vero`.
//! `XDG_CONFIG_HOME=… XDG_DATA_HOME=… XDG_CACHE_HOME=… cargo test --test dal_vero -- --ignored --nocapture`

use kalulu_app::{Catalog, Kind, Library, Mix, Mixing, Nav, Page, Player};
use palco::open;
use slint::{ComponentHandle, Model, PhysicalSize};
use std::time::{Duration, Instant};

mod palco;

#[test]
#[ignore = "usa la rete e l'audio"]
fn plays_searches_and_browses() {
    let (app, stage) = open();
    let window = stage.window.clone();
    let (player, catalog, nav) = (app.global::<Player>(), app.global::<Catalog>(), app.global::<Nav>());
    player.invoke_set_volume(0.0);
    nav.set_setup(false);

    stage.wait("home", 20, || catalog.get_shelves().row_count() > 0);
    stage.rest(3000);
    stage.shot("home");

    catalog.invoke_search("daft punk discovery".into());
    stage.wait("ricerca", 15, || catalog.get_results().row_count() > 0);
    let results = catalog.get_results();
    let first = |kind| results.iter().find(|i| i.kind == kind).unwrap_or_else(|| panic!("manca {kind:?}"));
    let (album, song) = (first(Kind::Album), first(Kind::Song));

    player.invoke_start(song);
    stage.wait("brano che suona", 20, || player.get_playing() && player.get_note().is_empty() && player.get_progress() > 0.0);
    let before = player.get_progress();
    stage.rest(2000);
    assert!(player.get_progress() > before, "il brano non avanza");
    stage.wait("coda della radio", 15, || player.get_songs().row_count() > 5);
    stage.wait("copertina grande", 15, || player.get_cover().size().width > 0);
    player.invoke_seek(0.5);
    stage.wait("salto a metà", 15, || player.get_progress() > 0.49);
    stage.rest(1500);
    stage.shot("in-ascolto");
    stage.wait("analisi per il DJ", 40, || !player.get_mix_title().is_empty());
    nav.invoke_go(Page::Dj);
    stage.rest(500);
    stage.shot("dj");
    // Le regolazioni a mano cambiano davvero il prossimo passaggio.
    let mix = app.global::<Mix>();
    let automatic = mix.get_length();
    mix.set_technique(6);
    mix.set_length(0.1);
    mix.invoke_tune();
    stage.wait("tecnica scelta a mano", 5, || player.get_mix_title().starts_with("Dissolvenza"));
    mix.set_preset(2);
    nav.invoke_settings_changed();
    assert_eq!((mix.get_technique(), mix.get_length()), (0, automatic), "lo stile pronto rimette i suoi valori");
    // La transizione fatta a mano tra questi due brani.
    let mixing = app.global::<Mixing>();
    stage.wait("editor", 5, || mixing.get_ready() && mixing.get_look() == 0);
    mixing.invoke_choose_look(2);
    stage.wait("Rise", 5, || mixing.get_look() == 2);
    mixing.invoke_set_bars(4);
    stage.wait("quattro battute", 5, || mixing.get_bars() == 4);
    mixing.invoke_choose(1, 5);
    stage.wait("tre bande", 5, || mixing.get_look() == -1 && mixing.get_eq() == 5);
    let shape = || mixing.invoke_shape(1, 0, 600.0, 150.0, 0);
    let before = shape();
    mixing.invoke_nudge(1, 8);
    stage.wait("ingresso spostato", 5, || shape() != before);
    window.set_size(PhysicalSize::new(1440, 1500));
    stage.rest(400);
    stage.shot("editor");
    window.set_size(PhysicalSize::new(1440, 900));
    // Se nella cache c'è già il modello, si provano anche voce e base separate.
    let model = std::env::var("XDG_CACHE_HOME").is_ok_and(|c| std::path::Path::new(&c).join("kalulu/modelli/htdemucs.onnx").exists());
    if model {
        mix.set_parts(true);
        mix.invoke_parts_changed();
        for (look, name) in [(9, "mashup"), (8, "drop")] {
            mixing.invoke_choose_look(look);
            stage.wait(name, 5, || mixing.get_look() == look);
            if look == 9 && !player.get_mix_title().starts_with("Mashup") {
                stage.rest(30_000);
                println!("  {}", player.get_mix_title());
                continue;
            }
            stage.wait("voce e base separate", 60, || !mixing.invoke_shape(0, 8, 600.0, 150.0, 0).is_empty());
            window.set_size(PhysicalSize::new(1440, 1500));
            stage.rest(300);
            stage.shot(name);
            window.set_size(PhysicalSize::new(1440, 900));
        }
    }
    let next = player.get_songs().row_data(player.get_current() as usize + 1).unwrap().id;
    mixing.invoke_listen();
    stage.wait("la transizione si sente", 30, || (0.3..0.7).contains(&mixing.get_playhead()));
    stage.wait("passaggio al prossimo brano", 30, || player.get_song().id == next);
    let moves = mixing.get_moves();
    assert!(mixing.get_live() && player.get_songs().row_data(player.get_current() as usize).unwrap().id == next);
    stage.wait("fine della transizione", 40, || player.get_song().id == next && mixing.get_playhead() >= 0.8);
    let over = Instant::now();
    stage.wait("la coppia resta ancora un po'", 5, || !mixing.get_live());
    assert!(over.elapsed() > Duration::from_millis(600), "cambiata dopo {:?}", over.elapsed());
    assert_eq!(mixing.get_moves(), moves + 1);
    window.set_size(PhysicalSize::new(1440, 1500));
    stage.rest(100);
    stage.shot("cambio");
    stage.rest(700);
    stage.shot("dopo-il-cambio");
    window.set_size(PhysicalSize::new(1440, 900));
    player.invoke_toggle();
    stage.wait("pausa", 3, || !player.get_playing());
    player.invoke_like();
    stage.wait("mi piace in libreria", 5, || {
        player.get_liked() && app.global::<Library>().get_items().row_data(0).is_some_and(|i| i.song.artist.contains("1 brano"))
    });

    nav.invoke_show(album);
    stage.wait("album", 15, || catalog.get_songs().row_count() > 3);
    stage.rest(1500);
    stage.shot("album");
    let title = catalog.get_songs().row_data(2).unwrap().title;
    catalog.invoke_play(2);
    stage.wait("terzo brano dell'album", 20, || player.get_song().title == title && player.get_playing() && player.get_note().is_empty());
    player.invoke_skip(1);
    stage.wait("brano dopo", 20, || player.get_current() == 3 && player.get_note().is_empty());

    let song = player.get_song();
    nav.invoke_show_artist(song);
    stage.wait("artista", 15, || nav.get_item().kind == Kind::Artist && catalog.get_related().row_count() > 0);
    stage.rest(2000);
    window.set_size(PhysicalSize::new(412, 915));
    stage.rest(600);
    stage.shot("mobile-artista");
    nav.invoke_go(Page::Home);
    stage.rest(600);
    stage.shot("mobile-home");
    nav.invoke_go(Page::Search);
    stage.rest(600);
    stage.shot("mobile-cerca");
    nav.set_expanded(true);
    stage.rest(900);
    stage.shot("mobile-player");
    kalulu_app::close();
}
