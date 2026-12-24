//! Copertine animate, videoclip e filmati degli artisti.

use super::*;
use kalulu_player::film::{Film, Picture};
use kalulu_visuals::{Clip, Settings, Source};
use slint::{Image, Rgb8Pixel, SharedPixelBuffer};

/// Il lato corto dei filmati: di più non si nota e scalda il computer.
const SIDE: u32 = 480;
/// Al massimo venticinque immagini al secondo.
const FRAME: Duration = Duration::from_millis(38);
/// Immagini pronte in anticipo: circa mezzo secondo, una ventina di MB.
const AHEAD: usize = 14;
/// Dopo una pausa così lunga (la rete, il computer sospeso) l'orologio riparte da qui.
const LATE: Duration = Duration::from_millis(500);

/// Un filmato che gira. Si ferma quando viene buttato.
pub(super) struct Reel {
    pub url: String,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
}

impl Drop for Reel {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

type Show = fn(&App, Image);

impl Reel {
    /// `show` mette ogni immagine al suo posto; `failed` se il filmato non si vede.
    fn start(
        clip: Clip,
        source: impl FnOnce() -> Option<String> + Send + 'static,
        show: Show,
        failed: impl FnOnce() + Send + 'static,
    ) -> Self {
        let reel = Self { url: clip.url.clone(), stop: Default::default(), paused: Default::default() };
        let (stop, paused) = (reel.stop.clone(), reel.paused.clone());
        std::thread::spawn(move || {
            let played = source().ok_or_else(|| "non scaricato".to_owned()).and_then(|source| {
                run(&source, &clip, &stop, &paused, show).map_err(|e| e.to_string())
            });
            if let Err(e) = played
                && !stop.load(Relaxed)
            {
                eprintln!("filmato: {e}");
                failed();
            }
        });
        reel
    }

    fn pause(&self, paused: bool) {
        self.paused.store(paused, Relaxed);
    }
}

/// Legge le immagini in anticipo; ognuna dice da quale pezzo viene.
fn read(
    source: &str,
    clip: &Clip,
    stop: &AtomicBool,
    out: &std::sync::mpsc::SyncSender<(usize, Picture)>,
) -> Result<(), sound::decoder::Error> {
    let mut film = Film::open(source, &clip.headers, SIDE)?;
    let parts = if clip.parts.is_empty() { vec![(0, u64::MAX)] } else { clip.parts.clone() };
    for turn in 0.. {
        let (from, to) = parts[turn % parts.len()];
        if turn > 0 || from > 0 {
            film.seek(from)?;
        }
        let mut last: Option<u64> = None;
        while let Some(picture) = film.next()? {
            if picture.at_ms >= to {
                break;
            }
            if last.is_some_and(|l| picture.at_ms.saturating_sub(l) < FRAME.as_millis() as u64) {
                continue;
            }
            last = Some(picture.at_ms);
            if stop.load(Relaxed) || out.send((turn, picture)).is_err() {
                return Ok(());
            }
        }
        // Un filmato di una sola immagine non deve girare a vuoto.
        if last.is_none_or(|l| l <= from) {
            std::thread::sleep(Duration::from_secs(1));
        }
        if stop.load(Relaxed) {
            break;
        }
    }
    Ok(())
}

fn run(source: &str, clip: &Clip, stop: &Arc<AtomicBool>, paused: &AtomicBool, show: Show) -> Result<(), sound::decoder::Error> {
    let (out, pictures) = std::sync::mpsc::sync_channel(AHEAD);
    std::thread::scope(|threads| {
        let reader = threads.spawn(move || read(source, clip, stop, &out));
        let busy = Arc::new(AtomicBool::new(false));
        let mut clock: Option<(Instant, usize, u64)> = None;
        for (turn, picture) in pictures {
            while paused.load(Relaxed) && !stop.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(100));
                clock = None;
            }
            if stop.load(Relaxed) {
                break;
            }
            let (start, _, first) = match clock {
                Some(c) if c.1 == turn => c,
                // Un pezzo nuovo comincia subito dopo quello di prima.
                _ => (Instant::now() + clock.map_or(Duration::ZERO, |_| FRAME), turn, picture.at_ms),
            };
            let due = start + Duration::from_millis(picture.at_ms.saturating_sub(first));
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            clock = (due.elapsed() < LATE).then_some((start, turn, first));
            // Se la grafica è indietro questa immagine si salta.
            if busy.swap(true, Relaxed) {
                continue;
            }
            let pixels = SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(&picture.pixels, picture.width, picture.height);
            let (busy, stop) = (busy.clone(), stop.clone());
            on_screen(move |e| {
                busy.store(false, Relaxed);
                if !stop.load(Relaxed) {
                    e.ui(|app| show(app, Image::from_rgb8(pixels)));
                }
            });
        }
        reader.join().unwrap_or(Ok(()))
    })
}

pub(super) fn connect(app: &App) {
    let motion = app.global::<Motion>();
    motion.on_changed_options(|| {
        with(|e| {
            e.ui(|app| {
                let motion = app.global::<Motion>();
                let settings = &mut e.saved.borrow_mut().motion;
                settings.covers = motion.get_covers();
                settings.canvas = motion.get_videos();
                settings.artist_images = motion.get_artists();
                settings.artist_videos = motion.get_artist_videos();
            });
            e.visuals.set_settings(e.saved.borrow().motion.clone());
            e.save_settings();
            e.show_motion();
        })
    });
    motion.on_clear(|| {
        with(|e| {
            let visuals = e.visuals.clone();
            work(move || visuals.clear(), |e, ()| {
                e.show_motion_space();
                e.toast("Spazio liberato");
            });
        })
    });
}

impl Engine {
    pub(super) fn fill_motion(&self, app: &App) {
        let (motion, saved) = (app.global::<Motion>(), self.saved.borrow().motion.clone());
        motion.set_covers(saved.covers);
        motion.set_videos(saved.canvas);
        motion.set_artists(saved.artist_images);
        motion.set_artist_videos(saved.artist_videos);
        self.visuals.set_settings(saved);
        self.show_motion_space();
    }

    fn show_motion_space(&self) {
        let used = self.visuals.disk_used() / 1_000_000;
        self.ui(|app| app.global::<Motion>().set_space(format!("{used} MB di filmati salvati").into()));
    }

    /// Cerca il filmato del brano in ascolto, ma solo se la copertina si vede.
    pub(super) fn show_motion(&self) {
        let Some(app) = self.app.upgrade() else { return };
        let state = self.state.borrow().clone();
        let seen = app.global::<Nav>().get_cover_seen() && !self.saved.borrow().motion.sources().is_empty();
        self.visuals.show(state.song.as_ref().filter(|_| seen));
        if let Some(reel) = &*self.reel.borrow() {
            reel.pause(!state.playing);
        }
        self.show_clip();
    }

    pub(super) fn show_clip(&self) {
        let state = self.visuals.state();
        let clip = state.clip().cloned();
        if clip.as_ref().map(|c| &c.url) == self.reel.borrow().as_ref().map(|r| &r.url) {
            return;
        }
        self.reel.take();
        self.ui(|app| app.global::<Player>().set_film(Default::default()));
        let Some(clip) = clip else { return };
        let (visuals, url) = (self.visuals.clone(), clip.url.clone());
        let broken = (visuals.clone(), url.clone());
        // I filmati corti si tengono sul disco; il videoclip si guarda dalla rete.
        let keep = clip.source != Source::MusicVideo;
        let source = move || if keep { Some(visuals.save(&url)?.to_string_lossy().into_owned()) } else { Some(url) };
        let reel = Reel::start(
            clip,
            source,
            |app, image| app.global::<Player>().set_film(image),
            move || broken.0.failed(&broken.1),
        );
        reel.pause(!self.state.borrow().playing);
        self.reel.replace(Some(reel));
    }

    /// Immagine e filmato grandi in cima alla pagina di un artista.
    pub(super) fn show_portrait(&self, name: Option<&str>, turn: u64) {
        self.portrait.take();
        self.artist_reel.take();
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_portrait(Default::default());
            catalog.set_portrait_veil(Default::default());
            catalog.set_portrait_haze(Default::default());
            catalog.set_film(Default::default());
        });
        let wanted: Settings = self.saved.borrow().motion.clone();
        let Some(name) = name.filter(|_| wanted.artist_images || wanted.artist_videos) else { return };
        let (visuals, name) = (self.visuals.clone(), name.to_owned());
        work(move || visuals.artist(&name).ok().flatten(), move |e, art| {
            let Some(art) = art.filter(|_| e.opening.get() == turn) else { return };
            if let Some(image) = art.image {
                e.show_hero(Some(&image));
            }
            if let Some(url) = art.video {
                let visuals = e.visuals.clone();
                let clip = Clip::simple(Source::AppleMusic, url.clone());
                let source = move || Some(visuals.save(&url)?.to_string_lossy().into_owned());
                let reel = Reel::start(clip, source, |app, image| app.global::<Catalog>().set_film(image), || {});
                e.artist_reel.replace(Some(reel));
            }
        });
    }

    /// L'immagine in cima alla pagina. Quella di prima resta finché non arriva la nuova.
    pub(super) fn show_hero(&self, url: Option<&str>) {
        let Some(url) = url.filter(|u| !u.is_empty()) else { return };
        self.covers.borrow_mut().ask(url, HERO, true);
        self.portrait.replace(Some(url.into()));
        self.portrait_arrived();
    }

    pub(super) fn portrait_arrived(&self) {
        if let Some(url) = &*self.portrait.borrow()
            && let Some(cover) = self.covers.borrow().get(url, HERO)
        {
            self.ui(|app| {
                let catalog = app.global::<Catalog>();
                catalog.set_portrait(cover.image.clone());
                catalog.set_portrait_veil(cover.veil.clone().unwrap_or_default());
                catalog.set_portrait_haze(cover.haze.clone().unwrap_or_default());
            });
        }
    }

    /// Il filmato dell'artista si ferma quando si cambia pagina.
    pub(super) fn rest_portrait(&self) {
        self.ui(|app| {
            let nav = app.global::<Nav>();
            let seen = nav.get_page() == Page::Collection && !nav.get_expanded();
            if let Some(reel) = &*self.artist_reel.borrow() {
                reel.pause(!seen);
            }
        });
    }
}
