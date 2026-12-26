//! Testi, equalizzatore, playlist, scarichi e menu col motore vero, senza account.
//! Come `dal_vero`, ma serve anche `HOME` in una cartella di prova: gli scarichi vanno in Musica.

use kalulu_app::{Action, Catalog, Dialog, Imports, ImportStep, Kind, Library, Lists, Lyrics, Nav, Page, Player, Sound, Stats};
use palco::open;
use slint::{ComponentHandle, Model};

mod palco;

#[test]
#[ignore = "usa la rete e l'audio"]
fn every_page_talks_to_the_engine() {
    let (app, stage) = open();
    let (player, catalog, nav) = (app.global::<Player>(), app.global::<Catalog>(), app.global::<Nav>());
    let (lyrics, sound, lists) = (app.global::<Lyrics>(), app.global::<Sound>(), app.global::<Lists>());
    player.invoke_set_volume(0.0);
    nav.set_setup(false);
    stage.wait("home", 25, || catalog.get_shelves().row_count() > 0);

    // Ricerca per tipo, poi un brano con il testo.
    catalog.set_kind(1);
    catalog.invoke_search("daft punk get lucky".into());
    stage.wait("ricerca dei brani", 15, || catalog.get_results().row_count() > 3);
    assert!(catalog.get_results().iter().all(|i| i.kind == Kind::Song));
    stage.wait("suggerimenti", 10, || catalog.get_suggestions().row_count() > 0);
    let song = catalog.get_results().row_data(0).unwrap();
    assert!(!song.song.length.is_empty());
    player.invoke_start(song.clone());
    stage.wait("brano che suona", 25, || player.get_playing() && player.get_progress() > 0.0);
    stage.wait("testo a tempo", 40, || lyrics.get_synced() && lyrics.get_verses().row_count() > 10);
    nav.set_expanded(true);
    player.invoke_seek(0.3);
    stage.wait("riga cantata", 10, || lyrics.get_line() > 2);
    stage.wait("sfondo sfocato", 15, || player.get_haze_even().size().width > 0 || player.get_haze_odd().size().width > 0);
    // La pagina nasce quando viene disegnata, poi scorre fino alla riga.
    stage.shot("testo");
    stage.rest(1500);
    stage.shot("testo");
    let before = lyrics.get_now();
    stage.rest(300);
    assert!(lyrics.get_now() > before);
    lyrics.invoke_shift(250);
    assert_eq!(lyrics.get_offset(), 250);
    lyrics.invoke_seek(8);
    stage.wait("riga toccata", 5, || lyrics.get_line() == 8);
    lyrics.set_translate(true);
    lyrics.invoke_help_changed();
    stage.wait("traduzione", 40, || lyrics.get_verses().iter().any(|v| !v.translation.is_empty()));
    nav.set_expanded(false);

    // Suono.
    nav.invoke_go(Page::Equalizer);
    stage.wait("frequenze", 10, || sound.get_levels().iter().any(|l| l > 0.05));
    let flat = sound.invoke_curve(300.0, 100.0, false, 0);
    sound.invoke_choose_preset(2);
    assert!(sound.get_equalizer() && sound.get_preset() == 2);
    assert_ne!(sound.invoke_curve(300.0, 100.0, false, 0), flat);
    sound.invoke_move_band(0, 0.05, 9.0);
    assert!(sound.get_edited() && sound.get_bands().row_data(0).unwrap().gain == 9.0);
    sound.invoke_save_profile("Prova".into());
    assert_eq!(sound.get_profiles().row_count(), 1);
    stage.rest(500);
    stage.shot("equalizzatore");
    sound.invoke_set_equalizer(false);
    sound.invoke_sleep(5);
    stage.wait("timer", 3, || sound.get_sleep_left().starts_with("4:5"));
    sound.invoke_sleep(0);
    stage.wait("timer spento", 3, || sound.get_sleep_left().is_empty());

    // Menu: playlist, dettagli, coda.
    nav.invoke_open_menu_at(song.clone(), 500.0, 300.0);
    assert!(nav.get_about().has_artist);
    stage.rest(300);
    stage.shot("menu");
    nav.set_menu(false);
    lists.invoke_create("Prova".into());
    stage.wait("playlist in libreria", 5, || app.global::<Library>().get_items().iter().any(|i| i.song.title == "Prova"));
    let playlist = app.global::<Library>().get_items().iter().find(|i| i.song.title == "Prova").unwrap();
    nav.invoke_show(playlist.clone());
    stage.wait("playlist aperta", 5, || catalog.get_songs().row_count() == 1);
    nav.invoke_open_menu_at(song.clone(), 500.0, 300.0);
    assert!(nav.get_about().inside);
    nav.invoke_act(Action::Remove);
    stage.wait("tolto", 5, || !catalog.get_loading() && catalog.get_songs().row_count() == 0);
    nav.invoke_undo();
    stage.wait("rimesso", 5, || catalog.get_songs().row_count() == 1);
    // Ordine, ricerca e scelta di più brani in un album vero.
    catalog.set_kind(3);
    catalog.invoke_search("random access memories daft punk".into());
    stage.wait("album trovato", 15, || catalog.get_results().row_data(0).is_some_and(|i| i.kind == Kind::Album));
    nav.invoke_show(catalog.get_results().row_data(0).unwrap());
    stage.wait("album", 15, || catalog.get_songs().row_count() > 8);
    let titles = || catalog.get_songs().iter().map(|s| s.title.to_lowercase()).collect::<Vec<_>>();
    let (original, total) = (titles(), catalog.get_songs().row_count());
    catalog.set_sort(1);
    catalog.invoke_arrange();
    let mut sorted = original.clone();
    sorted.sort();
    assert_eq!(titles(), sorted);
    catalog.set_query("lucky".into());
    catalog.invoke_arrange();
    assert_eq!(catalog.get_songs().row_count(), 1);
    catalog.invoke_play(0);
    stage.wait("in coda tutto l'album ordinato", 20, || {
        player.get_song().title.to_lowercase().contains("lucky") && player.get_songs().row_count() >= total
    });
    catalog.set_query("".into());
    catalog.invoke_arrange();
    let first = catalog.get_songs().row_data(0).unwrap().id;
    catalog.invoke_pick(first.clone());
    assert!(catalog.invoke_is_picked(first, 0) && catalog.get_picked() == 1);
    catalog.invoke_pick_all();
    assert_eq!(catalog.get_picked() as usize, total);
    catalog.invoke_picked_to_playlist();
    assert!(nav.get_dialog() == Dialog::Playlist);
    lists.invoke_create("Scelti".into());
    stage.wait("playlist dai brani scelti", 5, || app.global::<Library>().get_items().iter().any(|i| i.song.title == "Scelti"));
    nav.set_dialog(Dialog::None);
    catalog.invoke_act_picked(Action::Enqueue);
    stage.wait("scelti in coda", 5, || player.get_songs().row_count() >= total * 2 || catalog.get_picked() == 0);
    player.invoke_start(song.clone());
    stage.wait("di nuovo il brano", 20, || {
        player.get_current() == 0 && player.get_songs().row_data(0).is_some_and(|s| s.id == song.song.id) && player.get_playing()
    });
    nav.invoke_open_menu_at(song.clone(), 0.0, 0.0);
    nav.invoke_act(Action::Details);
    assert!(nav.get_dialog() == Dialog::Details && lists.get_facts().row_count() > 4);
    nav.set_dialog(Dialog::None);
    nav.set_menu(false);
    stage.wait("coda", 20, || player.get_songs().row_count() > 5);
    let id = |i| player.get_songs().row_data(i).unwrap().id;
    let (second, third) = (id(1), id(2));
    player.invoke_move(1, 2);
    stage.wait("spostato", 3, || id(1) == third && id(2) == second);
    let count = player.get_songs().row_count();
    player.invoke_remove(1);
    stage.wait("tolto dalla coda", 3, || player.get_songs().row_count() == count - 1);
    nav.invoke_undo();
    stage.wait("rimesso in coda", 3, || id(1) == third);

    // Un elenco incollato diventa una playlist.
    let imports = app.global::<Imports>();
    imports.invoke_open();
    imports.invoke_read("Daft Punk - One More Time\nDaft Punk - Aerodynamic".into());
    stage.wait("elenco letto", 5, || imports.get_step() == ImportStep::Pick && imports.get_rows().row_count() == 1);
    imports.set_name("Incollata".into());
    imports.invoke_start();
    stage.wait("fine dell'importazione", 40, || imports.get_step() == ImportStep::Done);
    assert_eq!(imports.get_found().parse::<usize>().unwrap() + imports.get_missing().row_count(), 2);
    stage.wait("importata", 5, || app.global::<Library>().get_items().iter().any(|i| i.song.title == "Incollata"));
    imports.invoke_open();
    assert_eq!(imports.get_last(), "Incollata", "il resoconto si può riaprire");
    imports.invoke_read("https://example.com/niente".into());
    stage.wait("link sbagliato", 20, || !imports.get_error().is_empty() || imports.get_step() == ImportStep::Pick);
    imports.invoke_back();

    // Scarichi.
    nav.invoke_act(Action::Download);
    stage.wait("scaricato", 60, || lists.get_ready().row_count() == 1);
    nav.invoke_go(Page::Downloads);
    stage.rest(800);
    stage.shot("scaricati");

    // Pagine che leggono dalla rete o dagli ascolti.
    let page = |id: &str| kalulu_app::Item { kind: Kind::Playlist, song: kalulu_app::Song { id: id.into(), title: id.into(), ..Default::default() } };
    nav.invoke_show(page("radio"));
    stage.wait("radio", 20, || catalog.get_related().row_count() > 0);
    stage.wait("copertina della radio", 10, || catalog.get_portrait().size().width > 0 && catalog.get_portrait_drawn());
    stage.shot("radio");
    catalog.invoke_search_podcasts("storia".into());
    stage.wait("podcast", 20, || catalog.get_podcasts().row_count() > 0);
    let podcasts = app.global::<kalulu_app::Podcasts>();
    nav.invoke_show(catalog.get_podcasts().row_data(0).unwrap());
    stage.wait("episodi", 30, || podcasts.get_inside() && podcasts.get_episodes().row_count() > 0);
    stage.rest(1500);
    stage.shot("podcast-aperto");
    // Un ascolto conta dopo trenta secondi.
    stage.rest(29_000);
    player.invoke_skip(1);
    stage.rest(1000);
    nav.invoke_go(Page::Stats);
    stage.shot("plays");
    stage.wait("plays", 5, || app.global::<Stats>().get_plays() == "1");
    stage.shot("plays");
    kalulu_app::close();
}
