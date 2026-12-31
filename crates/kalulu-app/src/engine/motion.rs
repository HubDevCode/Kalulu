//! Copertine animate, videoclip e filmati degli artisti.

use kalulu_lang::{tr, trf};
use super::pulse::Late;
use super::*;
use kalulu_player::film::{Film, Picture};
use kalulu_youtube::Segment;
use kalulu_visuals::{Clip, Settings, Source};
use slint::{Image, Rgb8Pixel, SharedPixelBuffer};

/// Il lato corto delle copertine animate: di più non si nota e scalda il computer.
const SIDE: u32 = 480;
/// Il lato corto dei Canvas di Spotify, che sono fatti così.
const CANVAS: u32 = 720;
/// Il lato lungo della copia sfocata che sta dietro ai Canvas stretti.
const SOFT: u32 = 64;
/// Millisecondi di distanza dalla musica oltre i quali si salta al punto giusto.
const JUMP: u64 = 1500;
/// Al massimo venticinque immagini al secondo.
const FRAME: Duration = Duration::from_millis(38);
/// Immagini pronte in anticipo: circa mezzo secondo, una ventina di MB.
const AHEAD: usize = 14;
/// Dopo una pausa così lunga (la rete, il computer sospeso) l'orologio riparte da qui.
const BEHIND: Duration = Duration::from_millis(500);

/// Un filmato che gira. Si ferma quando viene buttato.
pub(super) struct Reel {
    pub url: String,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    /// Fa da sfondo.
    canvas: bool,
}

impl Drop for Reel {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

type Show = (Late, fn(&App, SharedPixelBuffer<Rgb8Pixel>));

fn show_cover(app: &App, picture: SharedPixelBuffer<Rgb8Pixel>) {
    app.global::<Player>().set_film(Image::from_rgb8(picture));
}

/// Il Canvas sullo sfondo. Per quelli stretti serve anche la copia sfocata che riempie i lati sul computer.
fn show_canvas(app: &App, picture: SharedPixelBuffer<Rgb8Pixel>) {
    let player = app.global::<Player>();
    if picture.height() > picture.width() && !app.global::<Look>().get_compact() {
        player.set_canvas_soft(Image::from_rgb8(soften(&picture)));
    }
    player.set_canvas(Image::from_rgb8(picture));
    player.set_canvas_hold(false);
}

/// Pochi punti molto sfumati: ingranditi sembrano una sfocatura e non costano niente.
fn soften(picture: &SharedPixelBuffer<Rgb8Pixel>) -> SharedPixelBuffer<Rgb8Pixel> {
    let (w, h) = (picture.width(), picture.height());
    let (small_w, small_h) = ((w * SOFT / h.max(1)).max(1), SOFT.min(h.max(1)));
    let pixels = picture.as_slice();
    // Quattro punti per casella bastano: poi si sfuma tutto.
    let small = image::RgbImage::from_fn(small_w, small_h, |x, y| {
        let mut sum = [0u32; 3];
        for (dx, dy) in [(1, 1), (3, 1), (1, 3), (3, 3)] {
            let at = ((y * 4 + dy) * h / (small_h * 4)) * w + (x * 4 + dx) * w / (small_w * 4);
            let p = pixels[at as usize];
            sum.iter_mut().zip([p.r, p.g, p.b]).for_each(|(s, c)| *s += u32::from(c));
        }
        image::Rgb(sum.map(|s| (s / 4) as u8))
    });
    let soft = image::imageops::blur(&small, 2.5);
    SharedPixelBuffer::clone_from_slice(soft.as_raw(), soft.width(), soft.height())
}

impl Reel {
    /// `every` è il tempo minimo tra due immagini; `show` mette ogni immagine al suo posto; `failed` se il filmato non si vede.
    pub(super) fn start(
        clip: Clip,
        side: u32,
        every: Duration,
        source: impl FnOnce() -> Option<String> + Send + 'static,
        show: Show,
        failed: impl FnOnce() + Send + 'static,
    ) -> Self {
        let reel = Self { url: clip.url.clone(), stop: Default::default(), paused: Default::default(), canvas: false };
        let (stop, paused) = (reel.stop.clone(), reel.paused.clone());
        std::thread::spawn(move || {
            let played = source().ok_or_else(|| tr("not downloaded").to_owned()).and_then(|source| {
                run(&source, &clip, side, every, &stop, &paused, show).map_err(|e| e.to_string())
            });
            if let Err(e) = played
                && !stop.load(Relaxed)
            {
                eprintln!("clip: {e}");
                failed();
            }
        });
        reel
    }

    pub(super) fn pause(&self, paused: bool) {
        self.paused.store(paused, Relaxed);
    }
}

/// Legge le immagini in anticipo; ognuna dice da quale pezzo viene.
fn read(
    source: &str,
    clip: &Clip,
    side: u32,
    every: Duration,
    stop: &AtomicBool,
    out: &std::sync::mpsc::SyncSender<(usize, Picture)>,
) -> Result<(), sound::decoder::Error> {
    let mut film = Film::open(source, &clip.headers, side)?;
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
            if last.is_some_and(|l| picture.at_ms.saturating_sub(l) < every.as_millis() as u64) {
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

fn run(source: &str, clip: &Clip, side: u32, every: Duration, stop: &Arc<AtomicBool>, paused: &AtomicBool, show: Show) -> Result<(), sound::decoder::Error> {
    let (out, pictures) = std::sync::mpsc::sync_channel(if side > CANVAS { AHEAD / 2 } else { AHEAD });
    std::thread::scope(|threads| {
        let reader = threads.spawn(move || read(source, clip, side, every, stop, &out));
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
                _ => (Instant::now() + clock.map_or(Duration::ZERO, |_| every), turn, picture.at_ms),
            };
            let due = start + Duration::from_millis(picture.at_ms.saturating_sub(first));
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            clock = (due.elapsed() < BEHIND).then_some((start, turn, first));
            // Se la grafica è indietro questa immagine si salta.
            if busy.swap(true, Relaxed) {
                continue;
            }
            let pixels = SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(&picture.pixels, picture.width, picture.height);
            let (busy, stop) = (busy.clone(), stop.clone());
            on_screen(move |e| {
                busy.store(false, Relaxed);
                if !stop.load(Relaxed) {
                    let (slot, show) = show;
                    e.with_pulse(slot, move |app| {
                        if !stop.load(Relaxed) {
                            show(app, pixels);
                        }
                    });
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
            // Quelli di adesso sono spenti per forza: non sono una scelta.
            if e.minimal() {
                return;
            }
            e.ui(|app| {
                let motion = app.global::<Motion>();
                let settings = &mut e.saved.borrow_mut().motion;
                settings.covers = motion.get_covers();
                settings.canvas = motion.get_videos();
                settings.artist_images = motion.get_artists();
                settings.artist_videos = motion.get_artist_videos();
            });
            let motion = e.saved.borrow().motion.clone();
            e.ui(|app| app.global::<Player>().set_canvas_wanted(motion.canvas));
            e.visuals.set_settings(motion);
            e.save_settings();
            e.show_motion();
        })
    });
    app.global::<Player>().on_toggle_canvas(|| with(|e| e.toggle_canvas()));
    // Il videoclip a tutto schermo: il telefono si gira di lato, sul computer si allarga la finestra.
    app.global::<crate::Cinema>().on_turn(|on| {
        #[cfg(phone)]
        kalulu_phone::ask("turn", if on { "1" } else { "" });
        with(|e| {
            #[cfg(not(phone))]
            e.set_full(on);
            e.show_motion();
        });
    });
    app.global::<Player>().on_show_video(|on| with(|e| e.set_video(on)));
    motion.on_clear(|| {
        with(|e| {
            let visuals = e.visuals.clone();
            work(move || visuals.clear(), |e, ()| {
                e.show_motion_space();
                e.toast(tr("Space freed"));
            });
        })
    });
}

/// L'orologio della musica, per i videoclip: dove si era, quando, e se suona.
pub(super) type Beat = Arc<Mutex<(u64, Instant, bool)>>;

fn now(beat: &Beat) -> (u64, bool) {
    let (ms, at, playing) = *beat.lock().unwrap();
    (if playing { ms + at.elapsed().as_millis() as u64 } else { ms }, playing)
}

/// Dove si trova nel videoclip un punto del brano.
fn there(map: &[Segment], ms: u64) -> u64 {
    match map.iter().rev().find(|s| s.from <= ms) {
        Some(s) => s.to + (ms - s.from).min(s.length),
        None => map.first().map_or(ms, |s| s.to.saturating_sub(s.from - ms)),
    }
}

/// Mostra il videoclip seguendo la musica: se si è indietro salta delle immagini, se si va altrove lo segue.
fn follow(clip: &Clip, map: &[Segment], height: u32, beat: &Beat, stop: &Arc<AtomicBool>) -> Result<(), sound::decoder::Error> {
    let mut film = Film::open(&clip.url, &clip.headers, height)?;
    let mut patience = JUMP;
    let mut last = None;
    while !stop.load(Relaxed) {
        let place = there(map, now(beat).0);
        if place > JUMP && last.is_none() {
            film.seek(place)?;
        }
        let Some(picture) = film.next()? else {
            // Il video è finito prima del brano: può servire di nuovo se si torna indietro.
            let end = last.unwrap_or(0);
            while !stop.load(Relaxed) && there(map, now(beat).0) + JUMP > end {
                std::thread::sleep(Duration::from_millis(200));
            }
            last = None;
            film.seek(there(map, now(beat).0))?;
            continue;
        };
        last = Some(picture.at_ms);
        // Si aspetta il momento dell'immagine, tenendo d'occhio la musica.
        loop {
            let place = there(map, now(beat).0);
            if stop.load(Relaxed) {
                return Ok(());
            }
            if picture.at_ms.abs_diff(place) > patience {
                film.seek(place)?;
                // La rete può metterci un po': non si salta di nuovo subito.
                patience = JUMP * 5;
                break;
            }
            if picture.at_ms > place + 12 {
                std::thread::sleep(Duration::from_millis((picture.at_ms - place).min(80)));
                continue;
            }
            if picture.at_ms + 120 > place {
                patience = JUMP;
                let pixels = SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(&picture.pixels, picture.width, picture.height);
                let stop = stop.clone();
                on_screen(move |e| {
                    if !stop.load(Relaxed) {
                        e.with_pulse(Late::Video, move |app| {
                            if !stop.load(Relaxed) {
                                let player = app.global::<Player>();
                                player.set_video(Image::from_rgb8(pixels));
                                player.set_video_busy(false);
                            }
                        });
                    }
                });
            }
            break;
        }
    }
    Ok(())
}

/// La prima immagine del filmato, già ritagliata, e il filmato ritagliato senza rifarlo se si può. Stanno accanto
/// all'originale, così contano nello stesso spazio e si buttano insieme.
#[cfg(feature = "vetro")]
fn lock_parts(film: &std::path::Path, shape: f64) -> Option<(PathBuf, Option<PathBuf>)> {
    let (frame, cut) = (film.with_extension("jpg"), film.with_extension("cut.mp4"));
    // L'ultimo uso decide chi si butta per primo.
    let kept = |path: &PathBuf| std::fs::File::options().append(true).open(path).is_ok_and(|f| f.set_modified(std::time::SystemTime::now()).is_ok());
    if !kept(&frame) {
        let picture = Film::open(&film.to_string_lossy(), &[], CANVAS).ok()?.next().ok()??;
        let whole = image::RgbImage::from_raw(picture.width, picture.height, picture.pixels)?;
        let (w, h) = kalulu_visuals::middle(picture.width, picture.height, shape);
        let part = image::imageops::crop_imm(&whole, (picture.width - w) / 2, (picture.height - h) / 2, w, h).to_image();
        part.save(&frame).ok()?;
    }
    if !kept(&cut) {
        let made = kalulu_visuals::cut(&std::fs::read(film).ok()?, shape);
        if made.is_none_or(|made| std::fs::write(&cut, made).is_err()) {
            return Some((frame, None));
        }
    }
    Some((frame, Some(cut)))
}

impl Engine {
    /// Dalla copertina al videoclip e ritorno. Vale anche per i brani dopo, finché non si torna indietro.
    pub(super) fn set_video(&self, on: bool) {
        self.watching.set(on && self.used().motion.videos);
        self.show_video(true);
        self.show_motion();
    }

    fn toggle_canvas(self: &Rc<Self>) {
        if self.minimal() {
            return self.tell_minimal();
        }
        let on = !self.saved.borrow().motion.canvas;
        self.asked_canvas.set(on);
        self.film(|f| {
            f.canvas = on;
            // Acceso senza nessuna fonte non farebbe niente.
            if on && f.sources().iter().all(|s| *s == Source::AppleMusic) {
                f.off.retain(|s| *s == Source::AppleMusic);
            }
        });
    }

    /// Fa partire il videoclip del brano in ascolto, se si sta guardando.
    fn show_video(&self, asked: bool) {
        let state = self.state.borrow().clone();
        let Some(app) = self.app.upgrade() else { return };
        let player = app.global::<Player>();
        let song = state.song.clone().filter(|s| !kalulu_youtube::elsewhere::is_unknown(&s.id) && !s.is_podcast());
        player.set_has_video(song.is_some() && self.used().motion.videos);
        let wanted = song.filter(|_| self.watching.get());
        let id = wanted.as_ref().map(|s| s.id.clone()).unwrap_or_default();
        if *self.watched.borrow() == id {
            return;
        }
        self.watched.replace(id.clone());
        self.asked_video.set(asked);
        if let Some(old) = self.video.take() {
            old.store(true, Relaxed);
        }
        player.set_video(Default::default());
        player.set_video_on(wanted.is_some());
        player.set_video_busy(wanted.is_some());
        let Some(song) = wanted else { return };
        let stop = Arc::new(AtomicBool::new(false));
        self.video.replace(Some(stop.clone()));
        let (visuals, beat, height) = (self.visuals.clone(), self.beat.clone(), self.saved.borrow().motion.video_height);
        std::thread::spawn(move || {
            let found = visuals.film(&song);
            if stop.load(Relaxed) {
                return;
            }
            let problem = match found {
                Ok(Some((clip, map))) => follow(&clip, &map, height, &beat, &stop).err().map(|e| {
                    eprintln!("music video: {e}");
                    tr("Couldn't open the music video")
                }),
                Ok(None) => Some(tr("No music video available for this song")),
                Err(e) => {
                    eprintln!("music video: {e}");
                    Some(tr("Couldn't find the music video"))
                }
            };
            let Some(text) = problem.filter(|_| !stop.load(Relaxed)) else { return };
            on_screen(move |e| {
                if *e.watched.borrow() == id {
                    e.no_video(text);
                }
            });
        });
    }

    fn no_video(&self, why: &str) {
        self.ui(|app| {
            let player = app.global::<Player>();
            player.set_video_on(false);
            player.set_video_busy(false);
        });
        if self.asked_video.replace(false) {
            self.watching.set(false);
            self.toast(why);
        }
        self.show_motion();
    }

    /// Dice ai videoclip a che punto è la musica.
    pub(super) fn keep_beat(&self, ms: u64, playing: bool) {
        *self.beat.lock().unwrap() = (ms, Instant::now(), playing);
    }

    pub(super) fn fill_motion(&self, app: &App) {
        let (motion, saved) = (app.global::<Motion>(), self.used().motion);
        motion.set_covers(saved.covers);
        motion.set_videos(saved.canvas);
        app.global::<Player>().set_canvas_wanted(saved.canvas);
        motion.set_artists(saved.artist_images);
        motion.set_artist_videos(saved.artist_videos);
        self.visuals.set_settings(saved);
        self.show_motion_space();
    }

    fn show_motion_space(&self) {
        let used = self.visuals.disk_used() / 1_000_000;
        self.ui(|app| app.global::<Motion>().set_space(trf!("{used} MB of saved clips", used = used).into()));
    }

    /// Cerca il filmato del brano in ascolto, ma solo se la copertina si vede.
    pub(super) fn show_motion(&self) {
        self.show_video(false);
        let Some(app) = self.app.upgrade() else { return };
        let state = self.state.borrow().clone();
        let seen = app.global::<Nav>().get_cover_seen() && !(app.global::<Player>().get_video_on() && app.global::<Look>().get_compact());
        self.visuals.show(state.song.as_ref().filter(|_| seen));
        self.show_clip();
        self.pace_reel(&app, state.playing);
        let player = app.global::<Player>();
        if theme::set_over_film(app.global::<Nav>().get_expanded() && player.get_canvas_on() || app.global::<crate::Cinema>().get_open()) {
            refresh(&app);
        }
    }

    /// Il Canvas gira anche in pausa, come in Meld; la copertina animata segue la musica.
    /// Se il testo copre tutto non si vede niente: ci si ferma.
    fn pace_reel(&self, app: &App, playing: bool) {
        let hidden = app.global::<Nav>().get_lyrics() && app.global::<Look>().get_compact();
        if let Some(reel) = &*self.reel.borrow() {
            reel.pause(hidden || !(playing || reel.canvas));
        }
    }

    pub(super) fn show_clip(&self) {
        #[cfg(feature = "vetro")]
        self.lock_film();
        let Some(app) = self.app.upgrade() else { return };
        // Il Canvas è lo sfondo del player aperto; nel pannello di lato c'è solo la copertina.
        let wide = app.global::<Nav>().get_expanded();
        let state = self.visuals.state();
        // Guardando un videoclip la copertina non c'è, ma sul computer lo sfondo sì.
        let clip = match (wide, app.global::<Player>().get_video_on()) {
            (true, false) => state.clip(),
            (true, true) => state.backdrop(),
            (false, _) => state.cover(),
        }
        .cloned();
        if state.pending.is_empty() && state.song.is_some() && self.asked_canvas.take() && state.backdrop().is_none() {
            self.toast(tr("No Canvas available for this song"));
        }
        let player = app.global::<Player>();
        // Il posto si tiene solo finché un Canvas può ancora arrivare.
        let had = player.get_canvas_hold() || self.reel.borrow().as_ref().is_some_and(|r| r.canvas);
        let coming = match &clip {
            Some(clip) => clip.source != Source::AppleMusic,
            None => !state.pending.is_empty(),
        };
        let hold = wide && had && coming && player.get_canvas().size().width == 0;
        if clip.as_ref().map(|c| &c.url) == self.reel.borrow().as_ref().map(|r| &r.url) {
            player.set_canvas_hold(hold);
            return;
        }
        self.reel.take();
        player.set_film(Default::default());
        if player.get_canvas().size().width > 0 || !wide {
            player.set_canvas_left(if wide { player.get_canvas() } else { Default::default() });
        }
        player.set_canvas_hold(wide && had && coming);
        player.set_canvas(Default::default());
        player.set_canvas_soft(Default::default());
        let Some(clip) = clip else { return };
        let (visuals, url) = (self.visuals.clone(), clip.url.clone());
        let broken = (visuals.clone(), url.clone());
        // I filmati corti si tengono sul disco; il videoclip si guarda dalla rete.
        let keep = clip.source != Source::MusicVideo;
        let source = move || if keep { Some(visuals.save(&url)?.to_string_lossy().into_owned()) } else { Some(url) };
        let (side, show): (u32, Show) = match clip.source {
            Source::AppleMusic => (SIDE, (Late::Film, show_cover)),
            Source::SpotifyCanvas => (CANVAS, (Late::Canvas, show_canvas)),
            // Più grande dello schermo non serve a nessuno.
            Source::MusicVideo => (Some(self.saved.borrow().motion.canvas_height).filter(|h| *h > 0).unwrap_or(CANVAS), (Late::Canvas, show_canvas)),
        };
        let mut reel = Reel::start(clip.clone(), side, FRAME, source, show, move || broken.0.failed(&broken.1));
        reel.canvas = clip.source != Source::AppleMusic;
        self.reel.replace(Some(reel));
        self.pace_reel(&app, self.state.borrow().playing);
    }

    /// Il filmato per la schermata di blocco dell'iPhone. Lì il player non si vede: si cerca a parte, una volta per
    /// brano, anche se nel player i filmati sono spenti.
    #[cfg(feature = "vetro")]
    fn lock_film(&self) {
        use std::sync::atomic::AtomicU64;
        thread_local!(static LAST: RefCell<(String, Vec<Source>)> = Default::default());
        static TURN: AtomicU64 = AtomicU64::new(0);
        let state = self.state.borrow().clone();
        let song = state.song.clone().filter(|s| !s.is_podcast());
        let sources = song.as_ref().map(|_| self.used().motion.lock_sources()).unwrap_or_default();
        let wanted = (song.as_ref().map(|s| s.id.clone()).unwrap_or_default(), sources.clone());
        if LAST.with_borrow(|l| *l == wanted) {
            return;
        }
        // Fermo non si cerca: se ne riparla quando parte.
        if !state.playing && !sources.is_empty() {
            TURN.fetch_add(1, Relaxed);
            LAST.take();
            return;
        }
        LAST.set(wanted);
        let turn = TURN.fetch_add(1, Relaxed) + 1;
        let Some(song) = song.filter(|_| !sources.is_empty()) else {
            kalulu_phone::ask("film", "{}");
            return;
        };
        let next = state.queue.upcoming().first().map(|e| e.song.clone()).filter(|s| !s.is_podcast());
        let visuals = self.visuals.clone();
        std::thread::spawn(move || {
            // Saltando da un brano all'altro non si scarica niente.
            std::thread::sleep(Duration::from_millis(600));
            let still = || TURN.load(Relaxed) == turn;
            if !still() {
                return;
            }
            // Le proporzioni le dice iOS; niente se adesso non è il caso, per esempio col risparmio energetico.
            let Some(shape) = kalulu_phone::ask("film-shape", "").parse::<f64>().ok().filter(|s| *s > 0.0) else { return };
            // Quello del brano dopo si prepara adesso: quando parte è già pronto.
            for (what, song) in [("film", Some(song)), ("film-next", next)] {
                let Some(song) = song else { continue };
                let Some(film) = visuals.saved_from(&song, &sources).filter(|_| still()) else { continue };
                let Some((frame, cut)) = lock_parts(&film, shape) else { continue };
                if !still() {
                    return;
                }
                kalulu_phone::ask(what, &serde_json::json!({ "id": song.id, "film": film, "frame": frame, "cut": cut }).to_string());
            }
        });
    }

    /// Immagine e filmato grandi in cima alla pagina di un artista.
    /// L'immagine che c'è già resta finché non ne arriva una migliore.
    pub(super) fn show_portrait(&self, name: Option<&str>, turn: u64) {
        self.artist_reel.take();
        self.ui(|app| app.global::<Catalog>().set_film(Default::default()));
        if name.is_none() {
            self.forget_portrait();
        }
        let wanted: Settings = self.used().motion;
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
                let reel = Reel::start(clip, SIDE, FRAME, source, (Late::Artist, |app, picture| app.global::<Catalog>().set_film(Image::from_rgb8(picture))), || {});
                e.artist_reel.replace(Some(reel));
            }
        });
    }

    /// Si apre un'altra pagina: l'immagine di prima non c'entra più.
    pub(super) fn forget_portrait(&self) {
        self.portrait.take();
        self.portrait_rank.set(0);
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_portrait(Default::default());
            catalog.set_portrait_veil(Default::default());
            catalog.set_portrait_haze(Default::default());
            catalog.set_portrait_drawn(false);
        });
    }

    /// L'immagine in cima alla pagina. Quella di prima resta finché non arriva la nuova, e se la nuova non
    /// arriva mai resta per sempre.
    pub(super) fn show_hero(&self, url: Option<&str>) {
        let Some(url) = url.filter(|u| !u.is_empty()) else { return };
        if !self.portrait.borrow().iter().any(|u| u == url) {
            self.portrait.borrow_mut().push(url.into());
        }
        {
            // L'ultima chiesta passa davanti: prima quella leggera, che si vede già bene, poi quella piena.
            let mut covers = self.covers.borrow_mut();
            if !crate::still() {
                covers.ask(url, HERO, true);
            }
            covers.ask(url, HERO_FIRST, true);
        }
        if self.portrait_rank.get() == 0 {
            self.ui(|app| app.global::<Catalog>().set_portrait_drawn(url.starts_with(crate::covers::BUILT_IN)));
        }
        self.portrait_arrived();
    }

    pub(super) fn portrait_arrived(&self) {
        let (all, covers) = (self.portrait.borrow(), self.covers.borrow());
        let best = all.iter().enumerate().rev().find_map(|(i, url)| {
            let full = covers.get(url, HERO).map(|c| (i * 2 + 2, url, c));
            full.or_else(|| covers.get(url, HERO_FIRST).map(|c| (i * 2 + 1, url, c)))
        });
        let Some((rank, url, cover)) = best else {
            // Intanto lo sfondo è la copertina della scheda, sfocata.
            if !all.is_empty() && self.portrait_rank.get() == 0 && !crate::still() {
                self.ui(|app| {
                    let catalog = app.global::<Catalog>();
                    if catalog.get_portrait_haze().size().width == 0
                        && let Some(soft) = crate::covers::soft(&app.global::<Nav>().get_item().song.cover)
                    {
                        catalog.set_portrait_haze(soft);
                    }
                });
            }
            return;
        };
        if rank > self.portrait_rank.get() {
            self.portrait_rank.set(rank);
            self.ui(|app| {
                let catalog = app.global::<Catalog>();
                catalog.set_portrait_drawn(url.starts_with(crate::covers::BUILT_IN));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_soft_copy_keeps_shape_and_colour() {
        let mut tall = SharedPixelBuffer::<Rgb8Pixel>::new(720, 1280);
        tall.make_mut_slice().fill(Rgb8Pixel { r: 200, g: 40, b: 10 });
        let soft = soften(&tall);
        assert_eq!((soft.width(), soft.height()), (36, 64));
        assert!(soft.as_slice().iter().all(|p| p.r.abs_diff(200) < 3 && p.g.abs_diff(40) < 3));
    }

    #[test]
    fn the_film_follows_the_song() {
        // Il video ha dieci secondi di scena iniziale e una pausa a metà.
        let map = [Segment { from: 0, to: 10_000, length: 60_000 }, Segment { from: 60_000, to: 85_000, length: 50_000 }];
        assert_eq!((there(&map, 0), there(&map, 5_000), there(&map, 61_000)), (10_000, 15_000, 86_000));
        assert_eq!((there(&map, 500_000), there(&[], 7)), (135_000, 7));
        let late = [Segment { from: 4_000, to: 9_000, length: 1_000 }];
        assert_eq!(there(&late, 1_000), 6_000);
    }
}
