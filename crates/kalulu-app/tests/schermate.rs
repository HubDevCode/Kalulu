//! Disegna le schermate in PNG senza aprire finestre: `target/schermate/*.png`.

use kalulu_app::{CoverStyle, Look, Page};
use slint::{
    ComponentHandle, PhysicalSize, PlatformError, Rgb8Pixel,
    platform::{
        Platform, WindowAdapter,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::{fs, io::BufWriter, path::Path, rc::Rc};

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
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        let height = window.size().height;
        let mut pixels = vec![Rgb8Pixel::default(); (SIZE.0 * height) as usize];
        assert!(window.draw_if_needed(|r| {
            r.render(&mut pixels, SIZE.0 as usize);
        }));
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
    app.set_expanded(true);
    shot("player-vinile");
    app.global::<Look>().set_cover(CoverStyle::Rounded);
    app.invoke_song_changed(1);
    app.set_current(1);
    shot("player-copertina");
}
