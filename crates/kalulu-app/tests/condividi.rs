//! Il popup per condividere col motore vero, senza account: un brano, i suoi pezzi, i video e il telefono che li prende.
//! Come `funzioni`: vuole `HOME` e le cartelle XDG di prova. I video restano in `target/dal-vero`.

use kalulu_app::{Catalog, Dialog, Lyrics, Nav, Player, Poster, PosterStyle};
use palco::open;
use slint::{ComponentHandle, Model};

mod palco;

#[test]
#[ignore = "usa la rete e l'audio"]
fn a_song_becomes_a_video() {
    let (app, stage) = open();
    let (player, nav, poster) = (app.global::<Player>(), app.global::<Nav>(), app.global::<Poster>());
    player.invoke_set_volume(0.0);
    nav.set_setup(false);
    app.global::<Catalog>().invoke_search("https://music.youtube.com/watch?v=4D7u5KF7SP8".into());
    stage.wait("brano dal link", 30, || player.get_playing() && player.get_progress() > 0.0);
    stage.wait("testo", 40, || app.global::<Lyrics>().get_verses().row_count() > 4);
    player.invoke_toggle();
    app.global::<Lyrics>().set_from(6);

    nav.set_dialog(Dialog::Verses);
    stage.shot("condividi");
    stage.wait("immagine", 20, || poster.get_preview().size().width > 0 && !poster.get_busy());
    stage.wait("stili in piccolo", 30, || poster.get_pages().iter().all(|f| f.kinds.iter().all(|p| p.picture.size().width > 0)));
    stage.rest(800);
    stage.shot("condividi");
    assert!(poster.get_has_video() && poster.get_length() > 100.0);

    poster.set_style(PosterStyle { icon_name: 4, ..poster.get_style() });
    assert!(poster.get_verses().row_count() > 4 && poster.get_group() == 0);
    poster.set_moving(true);
    poster.invoke_changed();
    stage.wait("anteprima", 10, || !poster.get_busy() && poster.get_preview().size().width == 360);
    let first = poster.get_preview().to_rgba8().unwrap();
    stage.wait("si muove", 5, || poster.get_preview().to_rgba8().is_some_and(|p| p.as_bytes() != first.as_bytes()));
    stage.wait("filmato e testo", 60, || !poster.get_note().starts_with("Looking") && !poster.get_note().starts_with("Cerco"));
    println!("        parte da {} s; {}", poster.get_start(), poster.get_note());
    stage.rest(3000);
    stage.shot("condividi-video");

    let films: Vec<_> = poster.get_films().iter().flat_map(|f| f.kinds.iter().collect::<Vec<_>>()).collect();
    for (i, film) in films.into_iter().map(|f| (f.index, f)).filter(|(i, f)| f.ready && [0, 1, 3, 13].contains(i)) {
        poster.set_style(PosterStyle { film: i, ..poster.get_style() });
        poster.invoke_changed();
        poster.invoke_to_phone();
        assert!(poster.get_making());
        stage.wait(&format!("video {}", film.name), 90, || !poster.get_making() && !poster.get_phone().is_empty());
        let mut reply = ureq::get(format!("{}video.mp4", poster.get_phone())).call().unwrap();
        let data = reply.body_mut().with_config().limit(100 << 20).read_to_vec().unwrap();
        assert!(data.len() > 100_000 && &data[4..8] == b"ftyp");
        std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/dal-vero/{}.mp4", film.name)), data).unwrap();
    }
    stage.rest(500);
    stage.shot("condividi-telefono");

    // Annullare lascia tutto com'era.
    poster.set_style(PosterStyle { film: 11, seconds: 60.0, sharp: true, ..poster.get_style() });
    poster.invoke_changed();
    assert!(poster.get_phone().is_empty());
    poster.invoke_to_phone();
    stage.wait("comincia", 60, || poster.get_part() > 0.01);
    poster.invoke_stop();
    stage.wait("annullato", 10, || !poster.get_making());
    assert!(poster.get_phone().is_empty());
    nav.set_dialog(Dialog::None);
    stage.rest(1500);
}
