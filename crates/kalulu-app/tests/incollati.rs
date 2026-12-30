//! I link incollati nella ricerca col motore vero, senza nessun account. Va lanciato con `HOME` e le cartelle XDG
//! in un posto di prova.

use kalulu_app::{Catalog, Nav, Page};
use palco::open;
use slint::{ComponentHandle, Model, PhysicalSize};

mod palco;

#[test]
#[ignore = "usa la rete"]
fn pasted_links_open() {
    let (app, stage) = open();
    let (nav, catalog) = (app.global::<Nav>(), app.global::<Catalog>());
    nav.set_setup(false);
    stage.rest(300);
    let paste = |link: &str| {
        nav.invoke_go(Page::Search);
        stage.rest(300);
        catalog.set_typed(link.into());
        catalog.invoke_search(link.into());
    };
    let rows = |title: &str| catalog.get_related().iter().any(|r| r.title == title && r.items.row_count() > 0);

    paste("https://open.spotify.com/intl-it/artist/4tZwfgrHOc3mvqYlEYSvVi?si=x");
    stage.wait("artista di Spotify", 40, || nav.get_page() != Page::Search && !catalog.get_biography().is_empty());
    for title in ["Albums", "Singles and EPs", "Compilations", "Appears on", "Similar artists"] {
        assert!(rows(title), "manca la riga {title}: {:?}", catalog.get_related().iter().map(|r| r.title.to_string()).collect::<Vec<_>>());
    }
    stage.rest(2500);
    stage.shot("incollato-artista");
    // La biografia sta in fondo: si vede togliendo il resto, sul computer e sul telefono.
    let (related, songs) = (catalog.get_related(), catalog.get_songs());
    catalog.set_related(Default::default());
    catalog.set_songs(Default::default());
    stage.rest(500);
    stage.shot("incollato-biografia");
    stage.window.set_size(PhysicalSize::new(412, 915));
    stage.rest(900);
    stage.shot("incollato-biografia-telefono");
    stage.window.set_size(PhysicalSize::new(1440, 900));
    catalog.set_related(related);
    catalog.set_songs(songs);

    paste("spotify:track:0DiWol3AO6WpXZgp0goxAV");
    // Un brano si vede nel riquadro dei brani riconosciuti, sopra la pagina.
    let found = app.global::<kalulu_app::Match>();
    stage.wait("brano di Spotify", 40, || found.get_state() == 1 && found.get_playable());
    // Il riquadro compare con un'animazione, che parte dal primo disegno.
    stage.shot("incollato-brano");
    stage.rest(1800);
    stage.shot("incollato-brano");
    assert!(found.get_song().title.contains("One More Time"), "{}", found.get_song().title);
    found.invoke_close();

    paste("https://music.apple.com/us/album/discovery/697194953");
    stage.wait("album di Apple Music", 60, || nav.get_page() != Page::Search || catalog.get_results().row_count() > 5 || !catalog.get_link_problem().is_empty());
    stage.rest(1500);
    stage.shot("incollato-apple");
    assert!(catalog.get_link_problem().is_empty(), "{}", catalog.get_link_problem());

    paste("https://example.com/niente");
    stage.wait("link sbagliato", 5, || !catalog.get_link_problem().is_empty());
    assert_eq!(catalog.get_results().row_count(), 0);
    stage.rest(400);
    stage.shot("incollato-sbagliato");

    // Le parole si cercano come sempre, e i link non restano fra le ricerche recenti.
    paste("daft punk");
    stage.wait("parole", 30, || catalog.get_results().row_count() > 3);
    assert!(catalog.get_link_problem().is_empty());
    paste("");
    stage.rest(500);
    let last: Vec<String> = catalog.get_suggestions().iter().map(Into::into).collect();
    assert!(last.iter().all(|s| !s.contains("http") && !s.contains("spotify:")), "{last:?}");
}
