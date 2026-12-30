//! Una finestra finta per usare l'app vera nei test.

use kalulu_app::App;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{EventLoopProxy, Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, EventLoopError, PhysicalSize, PlatformError, Rgb8Pixel};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

type Job = Box<dyn FnOnce() + Send>;

struct Screenless {
    window: Rc<MinimalSoftwareWindow>,
    jobs: Sender<Job>,
}

struct Proxy(Sender<Job>);

impl EventLoopProxy for Proxy {
    fn quit_event_loop(&self) -> Result<(), EventLoopError> {
        Ok(())
    }
    fn invoke_from_event_loop(&self, job: Job) -> Result<(), EventLoopError> {
        self.0.send(job).map_err(|_| EventLoopError::EventLoopTerminated)
    }
}

impl Platform for Screenless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.window.clone())
    }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(Proxy(self.jobs.clone())))
    }
}

pub struct Stage {
    pub window: Rc<MinimalSoftwareWindow>,
    jobs: Receiver<Job>,
    start: Instant,
}

impl Stage {
    fn turn(&self) {
        if let Ok(job) = self.jobs.recv_timeout(Duration::from_millis(10)) {
            job();
        }
        slint::platform::update_timers_and_animations();
    }

    pub fn wait(&self, what: &str, limit: u64, ready: impl Fn() -> bool) {
        let from = Instant::now();
        while !ready() {
            assert!(from.elapsed() < Duration::from_secs(limit), "{what}: troppo tempo");
            self.turn();
        }
        println!("{:>6} ms  {what} in {} ms", self.start.elapsed().as_millis(), from.elapsed().as_millis());
    }

    pub fn rest(&self, ms: u64) {
        let from = Instant::now();
        while from.elapsed() < Duration::from_millis(ms) {
            self.turn();
        }
    }

    pub fn pixels(&self) -> Vec<Rgb8Pixel> {
        let size = self.window.size();
        let mut pixels = vec![Rgb8Pixel::default(); (size.width * size.height) as usize];
        self.window.request_redraw();
        self.window.draw_if_needed(|r| {
            r.render(&mut pixels, size.width as usize);
        });
        pixels
    }

    pub fn shot(&self, name: &str) {
        let (size, pixels) = (self.window.size(), self.pixels());
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/dal-vero");
        std::fs::create_dir_all(&dir).unwrap();
        let file = std::fs::File::create(dir.join(format!("{name}.png"))).unwrap();
        let mut png = png::Encoder::new(std::io::BufWriter::new(file), size.width, size.height);
        png.set_color(png::ColorType::Rgb);
        let bytes: Vec<u8> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        png.write_header().unwrap().write_image_data(&bytes).unwrap();
    }
}

/// Apre l'app con dati e configurazione in cartelle di prova.
pub fn open() -> (App, Stage) {
    for variable in ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"] {
        assert!(std::env::var_os(variable).is_some(), "{variable} deve puntare a una cartella di prova");
    }
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let (jobs, receiver) = channel();
    slint::platform::set_platform(Box::new(Screenless { window: window.clone(), jobs })).unwrap();
    let stage = Stage { window: window.clone(), jobs: receiver, start: Instant::now() };
    let app = kalulu_app::open().unwrap();
    app.show().unwrap();
    window.set_size(PhysicalSize::new(1440, 900));
    window.dispatch_event(WindowEvent::WindowActiveChanged(true));
    (app, stage)
}
