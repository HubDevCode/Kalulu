//! Il giro di Kalulu, finita la prima configurazione: cinque filmati dell'app vera che si ripetono, uno per
//! ogni cosa che altrimenti resterebbe nascosta. Si rivede dalle impostazioni.
//! I filmati sono in `assets/giro`, ripresi con `strumenti/giro_riprese.py` e montati con `giro_montaggio.py`.

use super::motion::Reel;
use super::pulse::Late;
use super::*;
use crate::{Tour, TourStep};
use kalulu_lang::{mark, tr};
use kalulu_visuals::{Clip, Source};
use slint::{Image, Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer};

macro_rules! films {
    ($folder:literal) => {
        [
            include_bytes!(concat!("../../assets/giro/", $folder, "/1.mp4")),
            include_bytes!(concat!("../../assets/giro/", $folder, "/2.mp4")),
            include_bytes!(concat!("../../assets/giro/", $folder, "/3.mp4")),
            include_bytes!(concat!("../../assets/giro/", $folder, "/4.mp4")),
            include_bytes!(concat!("../../assets/giro/", $folder, "/5.mp4")),
        ]
    };
}

type Films = [&'static [u8]; 5];

/// Telefono e computer, in inglese e in italiano.
const FILMS: [(&str, Films); 4] = [("tel-en", films!("tel-en")), ("tel-it", films!("tel-it")), ("pc-en", films!("pc-en")), ("pc-it", films!("pc-it"))];

/// Titolo, e che cosa fare sul telefono e sul computer.
const STEPS: [(&str, &str, &str); 5] = [
    (
        mark("Your accounts are right here"),
        mark("Open the menu at the top left and tap your picture: sign in, connect Spotify and the other services, or go to settings."),
        mark("Click your picture at the top left: sign in, connect Spotify and the other services, or go to settings."),
    ),
    (
        mark("Bring your playlists with you"),
        mark("In the library, tap the arrow at the top right. Paste a link, open a file or connect Spotify: Kalulu finds the songs."),
        mark("Open Playlists and albums, then the arrow at the top right. Paste a link, open a file or connect Spotify: Kalulu finds the songs."),
    ),
    (
        mark("Heard it? Seen it? Find it"),
        mark("In Search, tap the rabbit and let it hear the music, or hum the song. Have a Spotify code? Tap the button below and point the camera at it."),
        mark("In Search, click the rabbit and let it hear the music, or hum the song. Have a Spotify code? Show it to the webcam or choose an image."),
    ),
    (
        mark("Cover, vinyl or Canvas"),
        mark("You choose how your music looks: in settings, open Appearance, then Player style or Cover."),
        mark("You choose how your music looks: the buttons are under the player, and you can mix them."),
    ),
    (
        mark("Covers you can move"),
        mark("Tap the cover in the player: it opens large, tilts with your phone and catches the light."),
        mark("Click the cover in the player: it opens large. Drag it to tilt it and catch the light."),
    ),
];

/// Il lato corto dei filmati: di più non ne hanno.
const SIDE: u32 = 1000;
/// Trenta immagini al secondo, un po' meno per non perderne.
const EVERY: Duration = Duration::from_millis(30);
/// L'altezza della copia sfocata.
const SOFT: u32 = 200;

/// Una copia piccola, trasparente in alto e sempre più sfocata scendendo: ingrandita sopra al filmato lo scioglie.
/// `text` è dove comincia il testo, in parti del filmato: la sfocatura parte poco sopra.
fn melt(picture: &SharedPixelBuffer<Rgb8Pixel>, text: f32) -> SharedPixelBuffer<Rgba8Pixel> {
    let (w, h) = (picture.width(), picture.height());
    let (small_w, small_h) = ((w * SOFT / h.max(1)).max(1), SOFT);
    let pixels = picture.as_slice();
    let small = image::RgbImage::from_fn(small_w, small_h, |x, y| {
        let mut sum = [0u32; 3];
        for (dx, dy) in [(1, 1), (3, 1), (1, 3), (3, 3)] {
            let p = pixels[(((y * 4 + dy) * h / (small_h * 4)) * w + (x * 4 + dx) * w / (small_w * 4)) as usize];
            sum.iter_mut().zip([p.r, p.g, p.b]).for_each(|(s, c)| *s += u32::from(c));
        }
        image::Rgb(sum.map(|s| (s / 4) as u8))
    });
    let light = image::imageops::fast_blur(&small, 1.6);
    let heavy = image::imageops::fast_blur(&small, 7.0);
    let ramp = |at: f32, from: f32, to: f32| {
        let t = ((at - from) / (to - from)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let mut out = SharedPixelBuffer::<Rgba8Pixel>::new(small_w, small_h);
    for (i, p) in out.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (i as u32 % small_w, i as u32 / small_w);
        let at = y as f32 / small_h as f32;
        let (much, solid) = (ramp(at, text - 0.09, text + 0.12), ramp(at, text - 0.12, text));
        let (a, b) = (light.get_pixel(x, y).0, heavy.get_pixel(x, y).0);
        let mix = |i: usize| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * much) as u8;
        *p = Rgba8Pixel { r: mix(0), g: mix(1), b: mix(2), a: (solid * 255.0) as u8 };
    }
    out
}

/// Il primo fotogramma di un filmato nuovo va nell'altro posto, e la schermata ci sfuma sopra.
fn show(app: &App, picture: SharedPixelBuffer<Rgb8Pixel>) {
    let tour = app.global::<Tour>();
    if tour.get_awaited() {
        tour.set_awaited(false);
        tour.set_side(1.0 - tour.get_side());
    }
    let soft = Image::from_rgba8(melt(&picture, tour.get_melt()));
    let sharp = Image::from_rgb8(picture);
    if tour.get_side() == 0.0 {
        tour.set_even(sharp);
        tour.set_even_soft(soft);
    } else {
        tour.set_odd(sharp);
        tour.set_odd_soft(soft);
    }
}

/// Il filmato su disco: FFmpeg legge da un file. Uno di una versione vecchia ha un'altra misura e si riscrive.
fn film(folder: &str, at: usize, bytes: &[u8]) -> Option<String> {
    let base = if cfg!(target_os = "android") { std::env::temp_dir() } else { dir("XDG_CACHE_HOME", ".cache") };
    let base = base.join("giro");
    let path = base.join(format!("{folder}-{}-{}.mp4", at + 1, bytes.len()));
    if std::fs::metadata(&path).is_ok_and(|m| m.len() == bytes.len() as u64) {
        return Some(path.to_string_lossy().into_owned());
    }
    let written = std::fs::create_dir_all(&base).and_then(|()| std::fs::write(&path, bytes));
    if let Err(e) = written {
        eprintln!("tour: {e}");
        return None;
    }
    Some(path.to_string_lossy().into_owned())
}

/// I testi, per la forma che ha la finestra.
fn write(app: &App) {
    let compact = app.global::<Look>().get_compact();
    let steps = STEPS.map(|(title, phone, computer)| TourStep { title: tr(title).into(), text: tr(if compact { phone } else { computer }).into() });
    app.global::<Tour>().set_steps(list(steps.to_vec()));
}

/// Senza motore: gli stessi testi, senza filmati.
pub(super) fn sample(app: &App) {
    write(app);
}

pub(super) fn connect(app: &App) {
    let tour = app.global::<Tour>();
    tour.on_turned(|| with(|e| e.turn_tour()));
    tour.on_done(|| {
        with(|e| {
            e.tour.take();
            e.saved.borrow_mut().tour_seen = true;
            e.save_settings();
        })
    });
}

impl Engine {
    /// Apre il giro dal primo passo.
    pub(super) fn begin_tour(&self) {
        self.ui(|app| {
            let tour = app.global::<Tour>();
            if tour.get_open() {
                return;
            }
            write(app);
            tour.set_step(0);
            tour.set_open(true);
        });
    }

    /// Mette il filmato giusto per il passo e la finestra. A schermo spento non gira niente.
    fn turn_tour(&self) {
        let Some(app) = self.app.upgrade() else { return };
        let (tour, look) = (app.global::<Tour>(), app.global::<Look>());
        if !tour.get_open() {
            return;
        }
        let folder = match (look.get_compact(), kalulu_lang::chosen() == "it") {
            (true, false) => 0,
            (true, true) => 1,
            (false, false) => 2,
            (false, true) => 3,
        };
        let at = tour.get_step().clamp(0, STEPS.len() as i32 - 1) as usize;
        let (name, films) = FILMS[folder];
        let url = format!("{name}/{at}");
        if let Some(reel) = &*self.tour.borrow()
            && reel.url == url
        {
            return reel.pause(look.get_asleep());
        }
        if tour.get_steps().row_count() > 0 && self.tour.borrow().is_some() {
            // Girando il telefono o stringendo la finestra cambiano anche le parole.
            let compact = look.get_compact();
            for (i, (title, phone, computer)) in STEPS.iter().enumerate() {
                tour.get_steps().set_row_data(i, TourStep { title: tr(title).into(), text: tr(if compact { phone } else { computer }).into() });
            }
        }
        self.tour.take();
        tour.set_awaited(true);
        let source = move || film(name, at, films[at]);
        let reel = Reel::start(Clip::simple(Source::AppleMusic, url), SIDE, EVERY, source, (Late::Tour, show), || {});
        self.tour.replace(Some(reel));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_melts_downwards() {
        let mut tall = SharedPixelBuffer::<Rgb8Pixel>::new(720, 1600);
        tall.make_mut_slice().fill(Rgb8Pixel { r: 200, g: 40, b: 10 });
        let soft = melt(&tall, 0.68);
        assert_eq!((soft.width(), soft.height()), (90, SOFT));
        let at = |y: u32| soft.as_slice()[(y * soft.width() + 40) as usize];
        assert_eq!((at(0).a, at(SOFT / 2).a, at(SOFT - 1).a), (0, 0, 255));
        assert!(at(118).a < at(130).a && at(SOFT - 1).r.abs_diff(200) < 4);
    }

    #[test]
    fn every_film_opens_and_moves() {
        for (folder, films) in FILMS {
            for (i, bytes) in films.iter().enumerate() {
                let file = std::env::temp_dir().join(format!("kalulu-giro-{}-{folder}-{i}.mp4", std::process::id()));
                std::fs::write(&file, bytes).unwrap();
                let mut film = kalulu_player::film::Film::open(file.to_str().unwrap(), &[], SIDE).unwrap();
                let (first, second) = (film.next().unwrap().unwrap(), film.next().unwrap().unwrap());
                std::fs::remove_file(&file).ok();
                assert_eq!(first.height > first.width, folder.starts_with("tel"), "{folder}/{}", i + 1);
                // Più svelti di così il lettore ne salterebbe una sì e una no.
                assert!(second.at_ms - first.at_ms >= EVERY.as_millis() as u64);
            }
        }
    }
}
