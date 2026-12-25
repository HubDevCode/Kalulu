//! NetEase Cloud Music e QQ Music col motore vero, senza account: pagina dei servizi, Home, ricerca e ascolto.
//! Va lanciato come `dal_vero`, con le cartelle XDG in un posto di prova.

use kalulu_app::{Catalog, Dialog, Kind, Lyrics, Nav, Page, Player, Prefs};
use palco::open;
use slint::{ComponentHandle, Model};

mod palco;

#[test]
#[ignore = "usa la rete e l'audio"]
fn a_chinese_service_fills_the_app() {
    let (app, stage) = open();
    let (player, catalog, nav, prefs) = (app.global::<Player>(), app.global::<Catalog>(), app.global::<Nav>(), app.global::<Prefs>());
    player.invoke_set_volume(0.0);
    nav.set_setup(false);
    stage.rest(300);
    let on = |id: &str| prefs.get_groups().iter().flat_map(|g| g.rows.iter().collect::<Vec<_>>()).find(|r| r.id == id).unwrap_or_else(|| panic!("manca {id}"));
    let names = || catalog.get_kinds().iter().map(|k| k.to_string()).collect::<Vec<_>>();
    let titles = || catalog.get_shelves().iter().map(|s| s.title.to_string()).collect::<Vec<_>>();

    prefs.invoke_show("services".into());
    stage.rest(600);
    stage.shot("cina-servizi");
    for (key, name, song) in [("netease", "NetEase Cloud Music", "晴天 周杰伦"), ("qqmusic", "QQ Music", "成都 赵雷")] {
        prefs.invoke_show(format!("s:{key}").into());
        assert_eq!(prefs.get_title(), name);
        assert!(!on(&format!("{key}-only")).enabled);
        prefs.invoke_toggled(format!("{key}-on").into(), true);
        assert!(on(&format!("{key}-on")).on && names().contains(&name.to_string()));
        stage.wait("righe del servizio", 25, || titles().iter().any(|t| t.contains(name)));
        prefs.invoke_toggled(format!("{key}-only").into(), true);
        assert!(on(&format!("{key}-only")).on);
        assert_eq!(names().len(), 5);
        stage.rest(400);
        stage.shot(&format!("cina-{key}-pagina"));
        prefs.set_open(false);

        nav.invoke_go(Page::Home);
        stage.rest(1500);
        stage.wait("solo il servizio", 25, || !titles().is_empty() && titles().iter().all(|t| t.contains(name)));
        stage.rest(6000);
        stage.shot(&format!("cina-{key}-home"));

        // Tutto, poi solo album e artisti.
        nav.invoke_go(Page::Search);
        for (kind, wanted) in [(3, Kind::Artist), (2, Kind::Album), (1, Kind::Song)] {
            catalog.set_results(Default::default());
            catalog.set_kind(kind);
            // QQ Music non trova un artista se accanto c'è un titolo.
            let artist = song.split(' ').next_back().unwrap();
            catalog.invoke_search(if kind == 1 { song } else { artist }.into());
            stage.wait("ricerca", 20, || catalog.get_results().row_count() > 0);
            assert!(catalog.get_results().iter().all(|i| i.kind == wanted && i.song.id.starts_with(key)), "{wanted:?}");
        }
        stage.wait("suggerimenti", 15, || catalog.get_suggestions().row_count() > 0);
        stage.rest(2000);
        stage.shot(&format!("cina-{key}-ricerca"));
        let first = catalog.get_results().row_data(0).unwrap();
        println!("        {} - {}", first.song.title, first.song.artist);
        player.invoke_start(first.clone());
        stage.wait("brano che suona", 40, || player.get_song().id == first.song.id && player.get_playing() && player.get_progress() > 0.0);
        stage.wait("coda", 25, || player.get_songs().row_count() > 5);
        stage.wait("testo", 30, || app.global::<Lyrics>().get_verses().row_count() > 10);
        player.invoke_seek(0.5);
        stage.wait("salto a metà", 20, || player.get_progress() > 0.49);

        // Una classifica, dalla Home.
        let chart = catalog.get_shelves().iter().last().unwrap().items.row_data(0).unwrap();
        nav.invoke_show(chart);
        stage.wait("classifica", 25, || catalog.get_songs().row_count() > 5);
        stage.rest(2500);
        stage.shot(&format!("cina-{key}-classifica"));
        prefs.invoke_show(format!("s:{key}").into());
        prefs.invoke_toggled(format!("{key}-only").into(), false);
        assert!(names().len() > 7);
        prefs.set_open(false);
    }
    // Due «Solo» insieme: Home e ricerca mostrano tutti e due, e YouTube Music no.
    for key in ["netease", "qqmusic"] {
        prefs.invoke_show(format!("s:{key}").into());
        prefs.invoke_toggled(format!("{key}-only").into(), true);
    }
    for key in ["netease", "qqmusic"] {
        prefs.invoke_show(format!("s:{key}").into());
        assert!(on(&format!("{key}-only")).on, "{key}");
    }
    stage.shot("cina-insieme-pagina");
    prefs.set_open(false);
    assert_eq!(names()[5..], ["NetEase Cloud Music", "QQ Music"]);
    nav.invoke_go(Page::Home);
    let services = ["NetEase Cloud Music", "QQ Music"];
    let own = ["Quick access", "Keep listening", "Forgotten favorites"];
    stage.wait("tutti e due nella Home", 25, || {
        let all = titles();
        services.iter().all(|s| all.iter().any(|t| t.contains(s))) && all.iter().all(|t| own.contains(&t.as_str()) || services.iter().any(|s| t.contains(s)))
    });
    println!("        {:?}", titles());
    stage.rest(5000);
    stage.shot("cina-insieme-home");
    nav.invoke_go(Page::Search);
    for kind in [1, 0] {
        catalog.set_results(Default::default());
        catalog.set_kind(kind);
        catalog.invoke_search("周杰伦".into());
        stage.wait("ricerca insieme", 20, || catalog.get_results().row_count() > 0);
        let ids: Vec<String> = catalog.get_results().iter().map(|i| i.song.id.to_string()).collect();
        println!("        {} risultati: {:?}", ids.len(), &ids[..6]);
        assert!(ids.iter().all(|i| i.starts_with("netease") || i.starts_with("qqmusic")));
        assert!(["netease", "qqmusic"].iter().all(|k| ids[..12].iter().any(|i| i.starts_with(k))));
    }
    catalog.set_typing(true);
    stage.rest(3000);
    stage.shot("cina-insieme-ricerca");
    // Spento il «Solo» di uno resta l'altro.
    prefs.invoke_show("s:netease".into());
    prefs.invoke_toggled("netease-only".into(), false);
    prefs.set_open(false);
    nav.invoke_go(Page::Home);
    stage.wait("resta solo l'altro", 10, || titles().iter().all(|t| !t.contains("NetEase")) && titles().iter().any(|t| t.contains("QQ Music")));

    for (name, dialog) in [("netease", Dialog::Netease), ("qqmusic", Dialog::Qqmusic)] {
        app.global::<kalulu_app::Accounts>().set_window(false);
        nav.set_dialog(dialog);
        stage.rest(500);
        stage.shot(&format!("cina-{name}-accesso"));
    }
    // Spenti tutti e due torna come prima.
    for key in ["netease", "qqmusic"] {
        prefs.invoke_show(format!("s:{key}").into());
        prefs.invoke_toggled(format!("{key}-on").into(), false);
    }
    assert_eq!(names().len(), 7);
}
