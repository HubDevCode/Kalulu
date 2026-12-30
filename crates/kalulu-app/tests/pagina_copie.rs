//! La pagina delle copie nella configurazione iniziale, nelle tre forme della finestra: `target/schermate/pagina-*.png`.

use kalulu_app::{BackupCopy, Look, Nav, Restoring, Start};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{ComponentHandle, Model, ModelRc, PhysicalSize, PlatformError, Rgb8Pixel, VecModel};
use std::rc::Rc;
use std::time::{Duration, Instant};

struct Here(Rc<MinimalSoftwareWindow>, Instant);

impl Platform for Here {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
    fn duration_since_start(&self) -> Duration {
        self.1.elapsed()
    }
}

#[test]
fn the_page_of_the_backups() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Here(window.clone(), Instant::now()))).unwrap();
    let app = kalulu_app::example().unwrap();
    app.show().unwrap();
    let (nav, restoring) = (app.global::<Nav>(), app.global::<Restoring>());
    let copy = |title: &str, note: &str| BackupCopy { title: title.into(), note: note.into(), safety: false };
    let found = ModelRc::new(VecModel::from(vec![
        copy("30/12/2026, 10:19", "Automatic backup · 12 MB"),
        copy("28/12/2026, 21:40", "Downloads · 12 MB"),
        copy("02/11/2026, 18:05", "Meld · 9 MB"),
        copy("01/11/2026, 18:05", "Meld · 9 MB"),
    ]));
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/schermate");
    std::fs::create_dir_all(&folder).unwrap();
    for (name, w, h) in [("telefono", 390, 844), ("computer", 1280, 800), ("quadrato", 360, 360)] {
        window.set_size(PhysicalSize::new(w, h));
        nav.set_setup(true);
        let page = app.global::<Start>().get_steps().iter().position(|s| s.kind == "backup").unwrap();
        for (state, copies) in [("trovate", found.clone()), ("niente", ModelRc::default())] {
            restoring.set_copies(copies);
            nav.set_setup_step(page as i32);
            let from = Instant::now();
            let mut pixels = vec![Rgb8Pixel::default(); (w * h) as usize];
            while from.elapsed() < Duration::from_millis(1300) {
                slint::platform::update_timers_and_animations();
                window.draw_if_needed(|r| {
                    r.render(&mut pixels, w as usize);
                });
                std::thread::sleep(Duration::from_millis(15));
            }
            let file = std::io::BufWriter::new(std::fs::File::create(folder.join(format!("pagina-{name}-{state}.png"))).unwrap());
            let mut png = png::Encoder::new(file, w, h);
            png.set_color(png::ColorType::Rgb);
            let bytes: Vec<u8> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            png.write_header().unwrap().write_image_data(&bytes).unwrap();
        }
    }
    assert!(app.global::<Look>().get_square());
}
