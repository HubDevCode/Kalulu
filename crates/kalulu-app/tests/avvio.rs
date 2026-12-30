//! L'apertura vera: si parte dal chiaro o dallo scuro e il colore dell'ultima copertina arriva sfumando.

mod palco;

use kalulu_app::{Look, Nav, Theme};
use slint::{ComponentHandle, PhysicalSize};

#[test]
fn the_colors_arrive_softly() {
    let home = std::env::temp_dir().join(format!("kalulu-avvio-vero-{}", std::process::id()));
    for (name, file, text) in [
        ("XDG_CONFIG_HOME", "impostazioni.json", r#"{"choices":{"mode":0}}"#),
        ("XDG_DATA_HOME", "avvio.json", r#"{"tint":[200,40,60],"light":true}"#),
        ("XDG_CACHE_HOME", "vuoto", ""),
    ] {
        let folder = home.join(name);
        // Le cartelle dell'app stanno dentro a quelle del sistema.
        std::fs::create_dir_all(folder.join("kalulu")).unwrap();
        std::fs::write(folder.join("kalulu").join(file), text).unwrap();
        // SAFETY: il test è uno solo e l'app non è ancora partita.
        unsafe { std::env::set_var(name, &folder) };
    }
    let (app, stage) = palco::open();
    stage.window.set_size(PhysicalSize::new(400, 800));
    let (nav, theme) = (app.global::<Nav>(), app.global::<Theme>());
    let rgb = |c: slint::Color| [c.red(), c.green(), c.blue()];
    let far = |a: [u8; 3], b: [u8; 3]| (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap();
    let corner = || {
        let p = stage.pixels()[400 * 20 + 20];
        [p.r, p.g, p.b]
    };

    let (ground, end) = (rgb(theme.get_ground()), rgb(theme.get_primary_container()));
    assert_eq!(ground, [0xfa, 0xf8, 0xfc], "il fondo non è quello chiaro");
    assert!(end[0] > end[2], "si parte ancora dal viola: {end:?}");
    nav.set_drawn(true);
    nav.set_starting(true);
    let mut last = corner();
    assert!(far(last, ground) < 3, "si comincia da {last:?} e non da {ground:?}");
    stage.shot("avvio-a");
    let (mut widest, mut steps) = (0, 0);
    for i in 0..90 {
        stage.rest(15);
        let now = corner();
        (widest, steps) = (widest.max(far(now, last)), steps + i32::from(now != last));
        last = now;
        if i == 18 || i == 30 {
            stage.shot(if i == 18 { "avvio-b" } else { "avvio-c" });
        }
    }
    println!("salto più grande {widest}, {steps} passi, da {ground:?} a {last:?}");
    assert!(far(last, end) < 3, "si arriva a {last:?} e non a {end:?}");
    assert!(widest < 40 && steps > 12, "è un taglio: {widest} in {steps} passi");

    // Un cambio a metà di un altro riparte dal colore che si vede.
    let look = app.global::<Look>();
    let light = rgb(theme.get_surface());
    look.invoke_system_changed(true);
    assert_eq!(rgb(theme.get_surface()), light);
    stage.rest(250);
    let middle = rgb(theme.get_surface());
    assert!(far(middle, light) > 5, "non si muove");
    look.invoke_system_changed(false);
    assert!(far(rgb(theme.get_surface()), middle) < 3, "un cambio a metà salta");
    stage.rest(1200);
    assert!(far(rgb(theme.get_surface()), light) < 3);
    kalulu_app::close();
    std::fs::remove_dir_all(&home).ok();
}
