//! Le immagini vere su uno schermo fitto da telefono: la testata di un artista arriva nitida e le schede hanno la
//! copertina alla loro misura. Va lanciato con `HOME` e le cartelle XDG in un posto di prova.

use kalulu_app::{Catalog, Kind, Nav, Player};
use palco::open;
use slint::platform::WindowEvent;
use slint::{ComponentHandle, Model, PhysicalSize};

mod palco;

#[test]
#[ignore = "usa la rete e l'audio"]
fn pictures_are_sharp_on_a_dense_screen() {
    let (app, stage) = open();
    app.global::<Player>().invoke_set_volume(0.0);
    let (nav, catalog) = (app.global::<Nav>(), app.global::<Catalog>());
    nav.set_starting(false);
    nav.set_setup(false);
    stage.window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 3.0 });
    stage.window.set_size(PhysicalSize::new(1236, 2745));
    stage.rest(500);
    catalog.invoke_search("Daft Punk".into());
    let artist = || catalog.get_results().iter().find(|i| i.kind == Kind::Artist);
    stage.wait("i risultati", 40, || artist().is_some());
    nav.invoke_show(artist().unwrap());
    // Le scelte sono quelle di partenza: prima qui l'immagine spariva appena arrivati i dati.
    stage.wait("lo sfondo sfocato o l'immagine", 40, || catalog.get_portrait_haze().size().width > 0);
    stage.wait("la prima immagine", 40, || catalog.get_portrait().size().width > 0);
    println!("prima: {:?}", catalog.get_portrait().size());
    stage.wait("quella piena", 40, || catalog.get_portrait().size().width > 1000);
    stage.wait("i brani", 40, || catalog.get_songs().row_count() > 0);
    stage.wait("le copertine dei brani", 40, || catalog.get_songs().iter().take(5).all(|s| s.cover.size().width > 0));
    // Disegnata una volta, l'immagine compare sfumando.
    stage.pixels();
    stage.rest(1000);
    println!("dopo: {:?}", catalog.get_portrait().size());
    assert!(catalog.get_portrait().size().width > 1000, "arrivati i dati l'immagine sparisce");
    stage.shot("copertine-artista");
    // Le schede in fondo alla pagina aspettano quelle chieste prima, della home.
    let count = || {
        let items: Vec<_> = catalog.get_related().iter().flat_map(|r| r.items.iter().collect::<Vec<_>>()).filter(|i| !i.song.art.is_empty()).collect();
        (items.iter().filter(|i| i.song.sharp.size().width == 480 && i.song.cover.size().width == 226).count(), items.len())
    };
    stage.wait("le schede", 40, || { let (sharp, all) = count(); all > 0 && sharp * 10 >= all * 9 });
    println!("schede nitide: {:?}", count());
}
