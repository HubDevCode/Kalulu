//! Le impostazioni col motore vero, senza account: ogni pagina si apre, ogni scelta cambia davvero
//! e si ritrova nel file. Va lanciato con `HOME` e le cartelle XDG in un posto di prova.

use kalulu_app::{Look, Lyrics, Nav, Prefs, Setting, SettingKind};
use palco::open;
use slint::{ComponentHandle, Model};
use std::collections::HashSet;

mod palco;

/// Aprono porte o icone sul computer di chi prova.
const OUTSIDE: [&str; 5] = ["tray", "remote-on", "remote-network", "connect-on", "together-on"];

fn rows(prefs: &Prefs) -> Vec<Setting> {
    prefs.get_groups().iter().flat_map(|g| g.rows.iter().collect::<Vec<_>>()).collect()
}

#[test]
#[ignore = "usa la rete e l'audio"]
fn every_setting_does_what_it_says() {
    let (app, stage) = open();
    let (prefs, nav, look) = (app.global::<Prefs>(), app.global::<Nav>(), app.global::<Look>());
    nav.set_setup(false);
    stage.rest(300);
    prefs.invoke_show("".into());
    // Il pannello compare con una dissolvenza, che parte dal primo disegno.
    stage.shot("impostazioni-ingresso");
    stage.rest(500);
    assert!(prefs.get_open() && prefs.get_page() == "appearance");
    let mut todo: Vec<_> = prefs.get_root().iter().flat_map(|g| g.rows.iter().map(|r| r.id).collect::<Vec<_>>()).collect();
    todo.push("services".into());
    let mut seen = HashSet::new();
    let mut settings = 0;
    while let Some(page) = todo.pop() {
        if !seen.insert(page.clone()) {
            continue;
        }
        prefs.invoke_show(page.clone());
        stage.rest(40);
        assert!(!prefs.get_title().is_empty(), "{page} non c'è");
        let all = rows(&prefs);
        assert!(!all.is_empty(), "{page} è vuota");
        stage.shot(&format!("impostazioni-{}", page.replace(':', "-")));
        let ids: HashSet<_> = all.iter().map(|r| r.id.clone()).collect();
        assert_eq!(ids.len(), all.len(), "{page} ha due righe con lo stesso nome");
        todo.extend(all.iter().filter(|r| r.kind == SettingKind::Link).map(|r| r.id.clone()));
        for row in all.into_iter().filter(|r| r.enabled && !OUTSIDE.contains(&r.id.as_str())) {
            // Cambiando lingua e paese la home si ricarica: le sue righe si provano alla fine.
            if row.id.starts_with("home:") {
                continue;
            }
            let now = || rows(&prefs).into_iter().find(|r| r.id == row.id);
            match row.kind {
                SettingKind::Toggle => {
                    prefs.invoke_toggled(row.id.clone(), !row.on);
                    assert_eq!(now().map(|r| r.on), Some(!row.on), "{page}: {}", row.title);
                    prefs.invoke_toggled(row.id.clone(), row.on);
                    assert_eq!(now().map(|r| r.on), Some(row.on), "{page}: {}", row.title);
                }
                SettingKind::Choice if row.options.row_count() > 1 => {
                    let last = row.options.row_count() as i32 - 1;
                    let other = if row.chosen == last { 0 } else { last };
                    prefs.invoke_picked(row.id.clone(), other);
                    assert_eq!(now().map(|r| r.chosen), Some(other), "{page}: {}", row.title);
                    prefs.invoke_picked(row.id.clone(), row.chosen);
                    assert_eq!(now().map(|r| r.chosen), Some(row.chosen), "{page}: {}", row.title);
                }
                SettingKind::Slider => {
                    prefs.invoke_moved(row.id.clone(), row.to);
                    let moved = now().map(|r| r.value).unwrap_or_default();
                    assert!((moved - row.to).abs() < 0.01, "{page}: {} {moved}", row.title);
                    prefs.invoke_moved(row.id.clone(), row.initial);
                }
                _ => continue,
            }
            settings += 1;
        }
    }
    println!("{} pagine, {settings} scelte provate", seen.len());

    // Quello che si sceglie si vede.
    prefs.invoke_show("appearance".into());
    prefs.invoke_picked("mode".into(), 1);
    stage.rest(400);
    stage.shot("impostazioni-chiaro");
    prefs.invoke_picked("mode".into(), 2);
    prefs.invoke_toggled("material-you".into(), false);
    assert!(rows(&prefs).iter().any(|r| r.kind == SettingKind::Colors));
    stage.shot("impostazioni-colori");
    prefs.invoke_toggled("material-you".into(), true);
    let before = app.window().scale_factor();
    prefs.invoke_picked("density".into(), 3);
    assert!((app.window().scale_factor() / before - 1.25).abs() < 0.01);
    stage.rest(100);
    stage.shot("impostazioni-grandi");
    prefs.invoke_picked("density".into(), 5);
    assert!((app.window().scale_factor() - before).abs() < 0.01);
    prefs.invoke_show("lyrics".into());
    prefs.invoke_moved("size".into(), 48.0);
    assert_eq!(app.global::<Lyrics>().get_size(), 48.0);
    prefs.invoke_show("player-style".into());
    prefs.invoke_toggled("square-play".into(), true);
    assert!(look.get_square_play());

    // Le sezioni della home, quando ha finito di caricarsi.
    prefs.invoke_show("content".into());
    let section = |prefs: &Prefs| rows(prefs).into_iter().find(|r| r.id.starts_with("home:"));
    stage.wait("sezioni della home", 25, || {
        prefs.invoke_show("content".into());
        section(&prefs).is_some()
    });
    stage.rest(4000);
    prefs.invoke_show("content".into());
    let first = section(&prefs).unwrap();
    prefs.invoke_toggled(first.id.clone(), !first.on);
    assert_eq!(rows(&prefs).into_iter().find(|r| r.id == first.id).map(|r| r.on), Some(!first.on));
    prefs.invoke_toggled(first.id, first.on);

    // La ricerca guarda in tutte le pagine e porta alla riga, accesa tra le sue vicine.
    let found = || prefs.get_found().iter().flat_map(|g| g.rows.iter().map(|r| r.id.to_string()).collect::<Vec<_>>()).collect::<Vec<_>>();
    prefs.invoke_search("velocita riproduzione".into());
    let speed = found().into_iter().find(|id| id.ends_with("#speed")).unwrap();
    prefs.invoke_find(speed.as_str().into());
    assert_eq!(prefs.get_marked(), "speed");
    assert!(rows(&prefs).len() > 1 && rows(&prefs).iter().any(|r| r.id == "speed"));
    stage.rest(500);
    // Le righe nascono al primo disegno, poi si scorre.
    stage.shot("impostazioni-ricerca");
    stage.rest(400);
    assert!(prefs.get_marks() > 0);
    stage.shot("impostazioni-ricerca");
    // Una riga in fondo a una pagina lunga deve finire in vista.
    prefs.invoke_search("allinea i testi per cantante".into());
    stage.rest(500);
    assert_eq!((prefs.get_page().as_str(), prefs.get_marked().as_str()), ("lyrics", "sides"));
    // Le righe nascono al primo disegno, poi si scorre.
    stage.shot("impostazioni-ricerca-in-fondo");
    stage.rest(400);
    assert!(prefs.get_marks() > 0);
    stage.shot("impostazioni-ricerca-in-fondo");
    // Sul telefono prima i risultati, poi la pagina, e indietro ai risultati.
    look.set_compact(true);
    prefs.invoke_search("sfocatura".into());
    assert!(prefs.get_page().is_empty() && !found().is_empty());
    prefs.invoke_find(found()[0].as_str().into());
    assert!(!prefs.get_page().is_empty() && !prefs.get_marked().is_empty());
    prefs.invoke_back();
    assert!(prefs.get_page().is_empty() && prefs.get_marked().is_empty() && !found().is_empty());
    look.set_compact(false);
    prefs.invoke_search("qwertyzx".into());
    assert!(found().is_empty());
    prefs.invoke_search("".into());
    // Discord: l'anteprima segue i testi, e toccarla accende la modalità avanzata.
    let presence = app.global::<kalulu_app::Presence>();
    prefs.invoke_show("s:discord".into());
    assert!(!presence.get_signed() && presence.get_title() == "Kalulu" && presence.get_details() == "Titolo del brano");
    look.set_compact(true);
    stage.window.set_size(slint::PhysicalSize::new(412, 1500));
    stage.shot("discord");
    stage.rest(500);
    stage.shot("discord-senza-account");
    prefs.invoke_toggled("discord-on".into(), true);
    prefs.invoke_picked("discord-listen".into(), 2);
    assert_eq!(presence.get_buttons().iter().collect::<Vec<_>>(), ["Ascolta su Kalulu", "Ascolta su YouTube Music"]);
    prefs.invoke_picked("discord-listen".into(), 1);
    assert_eq!(presence.get_buttons().iter().collect::<Vec<_>>(), ["Ascolta su Kalulu"]);
    stage.shot("discord");
    stage.rest(500);
    stage.shot("discord-pulsante");
    prefs.invoke_toggled("discord-on".into(), false);
    presence.invoke_edit(true);
    presence.set_target("state".into());
    assert_eq!(presence.invoke_template("state".into()), "{artist.name}");
    presence.invoke_save("state".into(), "di {artist.name}".into());
    presence.invoke_save("name".into(), "La mia musica".into());
    assert!(presence.get_state() == "di Artista" && presence.get_title() == "La mia musica");
    presence.set_signed(true);
    presence.set_name("Alba".into());
    presence.set_note("@alba · Connesso".into());
    stage.shot("discord");
    stage.rest(500);
    stage.shot("discord-modifica");
    presence.set_target("".into());
    presence.invoke_save("name".into(), "".into());
    assert_eq!(presence.get_title(), "Kalulu");
    presence.invoke_edit(false);
    look.set_compact(false);
    stage.window.set_size(slint::PhysicalSize::new(1280, 900));
    // Le voci del menu e le icone in alto si scelgono.
    let spots = app.global::<kalulu_app::Spots>();
    let listed = || spots.get_groups().iter().flat_map(|g| g.rows.iter().map(|r| r.id.to_string()).collect::<Vec<_>>()).collect::<Vec<_>>();
    assert!(!listed().iter().any(|id| ["settings", "services", "stats", "sleep"].contains(&id.as_str())));
    prefs.invoke_show("spots".into());
    prefs.invoke_toggled("spot:stats".into(), true);
    assert!(listed().contains(&"stats".into()));
    prefs.invoke_toggled("spot:stats".into(), false);
    assert!(!listed().contains(&"stats".into()));
    prefs.invoke_picked("icon:2".into(), 18);
    assert_eq!(spots.get_icons().iter().map(|s| s.id.to_string()).collect::<Vec<_>>(), ["stats", "history", "settings"]);
    // L'icona scelta arriva alla finestra e, su disco, a chi apre i link.
    prefs.invoke_show("appearance".into());
    let badge = look.get_badge().to_rgba8().expect("la finestra non ha icona");
    prefs.invoke_picked("app-icon".into(), 6);
    assert!(look.get_badge().to_rgba8().unwrap().as_bytes() != badge.as_bytes(), "l'icona non cambia");
    stage.rest(500);
    let data = std::path::PathBuf::from(std::env::var_os("XDG_DATA_HOME").unwrap());
    if cfg!(windows) {
        assert!(data.join("kalulu/icona.ico").is_file());
    } else {
        assert!(data.join("kalulu/icona.png").is_file());
        assert!(std::fs::read_to_string(data.join("applications/kalulu-link.desktop")).unwrap().contains("Icon="));
    }
    prefs.invoke_picked("app-icon".into(), 0);
    prefs.invoke_show("fonts".into());
    prefs.invoke_back();
    assert_eq!(prefs.get_page(), "appearance");
    prefs.invoke_back();
    assert!(!prefs.get_open());

    // Per restare aperti serve l'icona: senza, la chiusura torna a chiudere tutto. Qui l'icona si può solo togliere.
    prefs.invoke_show("".into());
    prefs.invoke_find("appearance#closing".into());
    let closing = || rows(&prefs).into_iter().find(|r| r.id == "closing").unwrap();
    assert!(closing().enabled && closing().chosen == 0);
    prefs.invoke_picked("closing".into(), 1);
    assert_eq!(closing().chosen, 1);
    stage.rest(600);
    stage.shot("impostazioni-finestra");
    prefs.invoke_toggled("tray".into(), false);
    assert!(!closing().enabled && closing().chosen == 0);
    stage.rest(300);
    stage.shot("impostazioni-senza-icona");
    prefs.invoke_close();
    app.global::<Nav>().set_setup(true);
    app.global::<Nav>().set_setup_step(9);
    prefs.invoke_toggled("tray".into(), false);
    stage.rest(1500);
    stage.shot("impostazioni-abitudini");
    app.global::<Nav>().set_setup(false);

    // E resta scritto.
    stage.rest(500);
    let folder = std::path::PathBuf::from(std::env::var_os("XDG_CONFIG_HOME").unwrap());
    let saved = std::fs::read_to_string(folder.join("kalulu/impostazioni.json")).unwrap();
    assert!(saved.contains("\"square_play\": true") || saved.contains("\"square_play\":true"));
    kalulu_app::close();
}
