//! Disegna le schermate in PNG senza aprire finestre: `target/schermate/*.png`.

use kalulu_app::{CoverStyle, Look, Page};
use slint::{
    ComponentHandle, PhysicalSize, PlatformError, Rgb8Pixel,
    platform::{
        Platform, WindowAdapter,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::{fs, io::BufWriter, path::Path, rc::Rc, time::Duration};

const SIZE: (u32, u32) = (1440, 900);

struct Headless(Rc<MinimalSoftwareWindow>);

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

#[test]
fn schermate() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Headless(window.clone()))).unwrap();
    let app = kalulu_app::window().unwrap();
    app.show().unwrap();
    window.set_size(PhysicalSize::new(SIZE.0, SIZE.1));

    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/schermate");
    fs::create_dir_all(&dir).unwrap();
    let shot = |name: &str| {
        let height = window.size().height;
        let mut pixels = vec![Rgb8Pixel::default(); (SIZE.0 * height) as usize];
        // Il primo giro fa partire le animazioni, il secondo le trova finite.
        for wait in [0, 600] {
            std::thread::sleep(Duration::from_millis(wait));
            slint::platform::update_timers_and_animations();
            window.request_redraw();
            assert!(window.draw_if_needed(|r| {
                r.render(&mut pixels, SIZE.0 as usize);
            }));
        }
        assert!(pixels.iter().any(|p| *p != pixels[0]), "{name} è vuota");
        let file = BufWriter::new(fs::File::create(dir.join(format!("{name}.png"))).unwrap());
        let mut png = png::Encoder::new(file, SIZE.0, height);
        png.set_color(png::ColorType::Rgb);
        let bytes: Vec<u8> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        png.write_header().unwrap().write_image_data(&bytes).unwrap();
    };

    shot("home");
    // Più alta, per vedere anche le righe in basso.
    window.set_size(PhysicalSize::new(SIZE.0, 1240));
    shot("home-intera");
    window.set_size(PhysicalSize::new(SIZE.0, SIZE.1));
    app.set_page(Page::Dj);
    shot("dj");
    app.set_page(Page::Settings);
    shot("impostazioni");
    app.set_setup(true);
    for step in 0..5 {
        app.set_setup_step(step);
        shot(&format!("configurazione-{}", step + 1));
    }
    app.set_setup(false);
    app.set_expanded(true);
    // Il braccio a inizio, metà e fine brano, poi in pausa.
    for (name, progress) in [("inizio", 0.0), ("meta", 0.5), ("fine", 0.98)] {
        app.set_progress(progress);
        shot(&format!("player-vinile-{name}"));
    }
    app.set_playing(false);
    shot("player-vinile-pausa");
    app.set_playing(true);
    app.set_progress(0.38);
    app.global::<Look>().set_cover(CoverStyle::Rounded);
    app.invoke_song_changed(1);
    app.set_current(1);
    shot("player-copertina");
}
