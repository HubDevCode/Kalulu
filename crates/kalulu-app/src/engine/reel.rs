//! Il video da condividere: cerca il filmato, il testo e il pezzo di musica, ne mostra l'anteprima viva e lo scrive.

use kalulu_lang::{tr, trf};
use super::gift::Gift;
use super::*;
use kalulu_share::{self as studio, Clip, Film, Job, Need, Progress, Pulse, Style, Sung};
use kalulu_lyrics::{Lyrics as Text, Request, Timing, Update};
use slint::{Image, SharedPixelBuffer};

/// Larghezza dell'anteprima, e quanto dura ogni sua immagine.
const PREVIEW: u32 = 360;
const FRAME: Duration = Duration::from_millis(36);
/// Quanto si aspetta prima di prendere la musica: chi sceglie il punto passa per tanti altri.
const PATIENCE: Duration = Duration::from_millis(500);
/// Il verso comincia un attimo dopo il video.
const BREATH: f32 = 0.4;

/// Ciò che si sa del brano da mettere in video.
#[derive(Default)]
pub(super) struct Reel {
    song: Option<yt::Song>,
    /// `None` finché non si è cercato.
    clip: Option<Option<Clip>>,
    pub sung: Option<Vec<Sung>>,
    looking: bool,
    sound: Option<Sound>,
    /// Chi sta prendendo la musica, e da dove.
    hearing: Option<(f32, f32, Arc<AtomicBool>)>,
    stage: Option<Arc<Stage>>,
    /// Le righe scelte da cui parte il video, e se dura quanto loro.
    line: Option<(usize, usize, bool)>,
    making: Option<Arc<Progress>>,
    /// Il video già fatto, con le sue scelte.
    made: Option<(Order, PathBuf)>,
}

/// Tutto ciò da cui nasce un video.
type Order = (Style, f32, Vec<String>, Vec<Sung>);

#[derive(Clone)]
struct Sound {
    start: f32,
    /// Quanto se n'era chiesto: può essercene meno se il brano finisce.
    asked: f32,
    piece: Arc<Vec<[f32; 2]>>,
    pulse: Pulse,
}

impl Sound {
    fn covers(&self, start: f32, seconds: f32) -> bool {
        (self.start - start).abs() < 0.01 && self.asked + 0.01 >= seconds
    }
}

/// L'anteprima che gira nel suo thread. Quando si butta si ferma.
#[derive(Default)]
struct Stage {
    stop: AtomicBool,
    next: Mutex<Option<Scene>>,
}

struct Scene {
    poster: studio::Poster,
    style: Style,
    sung: Vec<Sung>,
    clip: Option<Clip>,
    pulse: Pulse,
    start: f32,
}

impl Reel {
    pub fn clip(&self) -> Option<Clip> {
        self.clip.clone().flatten()
    }

    /// C'è ciò che serve a questo stile?
    fn allows(&self, need: Need, words: bool) -> bool {
        match need {
            Need::Nothing => true,
            Need::Clip => matches!(self.clip, Some(Some(_))),
            Need::Words => words,
        }
    }

    /// Perché mancano degli stili.
    fn note(&self, words: bool) -> &'static str {
        match (&self.clip, &self.sung) {
            (None, _) | (_, None) => tr("Looking for the song's clip and lyrics…"),
            (Some(None), Some(_)) if !words => tr("I found neither a clip nor lyrics for this song: Canvas, Frame and the phrase styles can't be made here."),
            (Some(None), _) => tr("I found no clip for this song: Canvas and Frame can't be made here."),
            (_, Some(_)) if !words => tr("I found no lyrics for this song: the phrase styles can't be made here."),
            (_, Some(s)) if s.is_empty() => tr("These lyrics have no timing: the words are spread over the clip."),
            _ => "",
        }
    }
}

impl Drop for Reel {
    fn drop(&mut self) {
        if let Some(stage) = &self.stage {
            stage.stop.store(true, Relaxed);
        }
        if let Some((.., stop)) = &self.hearing {
            stop.store(true, Relaxed);
        }
        if let Some(making) = &self.making {
            making.stop.store(true, Relaxed);
        }
        // Sul telefono l'app che l'ha ricevuto può leggerlo anche dopo: si toglie al prossimo.
        #[cfg(not(target_os = "android"))]
        if let Some((.., path)) = &self.made {
            std::fs::remove_file(path).ok();
        }
    }
}

/// Le righe coi loro tempi in secondi. `offset` è l'anticipo scelto per il testo, in millisecondi.
fn sung(text: &Text, offset: i64) -> Vec<Sung> {
    if text.timing() == Timing::None {
        return Vec::new();
    }
    let at = |ms: u64| ms.saturating_add_signed(-offset) as f32 / 1000.0;
    let line = |(i, line): (usize, &kalulu_lyrics::Line)| {
        let end = text.end_of(i).unwrap_or(line.start + 4_000);
        Sung {
            text: line.text.trim().to_owned(),
            start: at(line.start),
            end: at(end),
            words: line.words.iter().map(|w| (w.text.trim().to_owned(), at(w.start), at(w.end))).filter(|w| !w.0.is_empty()).collect(),
        }
    };
    text.lines.iter().enumerate().map(line).filter(|s| !s.text.is_empty()).collect()
}

/// Dove si scrivono i video da mandare: uno solo alla volta.
fn workshop() -> PathBuf {
    let base = if cfg!(target_os = "android") { std::env::temp_dir() } else { dir("XDG_CACHE_HOME", ".cache") };
    base.join("condivisi")
}

/// Ciò che è arrivato da un altro Kalulu, dove le altre app lo possono leggere.
pub(super) fn received(film: bool, data: &[u8]) -> std::io::Result<PathBuf> {
    let path = if film { fresh_path()? } else { workshop().join("Kalulu.png") };
    std::fs::create_dir_all(workshop())?;
    std::fs::write(&path, data)?;
    Ok(path)
}

/// Un posto nuovo, tolti i video di prima.
fn fresh_path() -> std::io::Result<PathBuf> {
    let folder = workshop();
    std::fs::create_dir_all(&folder)?;
    for old in std::fs::read_dir(&folder)?.flatten().map(|f| f.path()) {
        if old.extension().is_some_and(|e| e == "mp4") {
            std::fs::remove_file(old).ok();
        }
    }
    let now = UNIX_EPOCH.elapsed().unwrap_or_default().as_millis();
    Ok(folder.join(format!("Kalulu-{now}.mp4")))
}

fn take(online: &Online, song: &yt::Song, start: f32, seconds: f32, stop: &AtomicBool) -> Result<Vec<[f32; 2]>, String> {
    let opened = sound::Library::open(online, song, &HashSet::new()).map_err(|e| e.to_string())?;
    studio::listen(opened.media().map_err(|e| e.to_string())?, start, seconds, stop)
}

/// Gira finché non la si ferma: le scelte nuove entrano al volo, senza ricominciare da capo.
fn play(stage: &Stage) {
    #[cfg(target_os = "android")]
    crate::phone::step_aside();
    let mut film: Option<(Film, f32, f32)> = None;
    let mut clock = Instant::now();
    let busy = Arc::new(AtomicBool::new(false));
    let hands = std::thread::available_parallelism().map_or(1, |n| (n.get() / 3).clamp(1, 3));
    while !stage.stop.load(Relaxed) {
        let next = stage.next.lock().unwrap().take();
        if let Some(s) = next {
            if film.as_ref().is_some_and(|f| f.1 != s.start) {
                clock = Instant::now();
            }
            let seconds = s.style.seconds.max(1.0);
            let made = Film::new(&s.poster, &s.style, s.sung, s.clip.as_ref(), s.pulse, s.start, PREVIEW);
            let boxes = made.boxes().to_vec();
            on_screen(move |e| e.pieces_arrived(true, boxes));
            film = Some((made, s.start, seconds));
        }
        let Some((film, _, seconds)) = &mut film else {
            std::thread::sleep(FRAME);
            continue;
        };
        let began = Instant::now();
        // Se la finestra è indietro si aspetta: disegnare di più non servirebbe.
        if !busy.swap(true, Relaxed) {
            let (w, h) = film.size();
            let mut pixels = SharedPixelBuffer::<slint::Rgba8Pixel>::new(w, h);
            film.draw(clock.elapsed().as_secs_f32() % *seconds, pixels.make_mut_bytes(), hands);
            let busy = busy.clone();
            on_screen(move |e| {
                busy.store(false, Relaxed);
                e.ui(|app| {
                    let p = app.global::<Poster>();
                    if p.get_moving() && !p.get_making() {
                        p.set_preview(Image::from_rgba8(pixels));
                        p.set_busy(false);
                    }
                });
            });
        }
        // Sui telefoni lenti si riposa almeno quanto si lavora.
        let took = began.elapsed();
        std::thread::sleep(FRAME.saturating_sub(took).max(took / 2));
    }
}

impl Engine {
    /// Si sa di che brano si tratta: se ne può fare un video.
    pub(super) fn film_of(self: &Rc<Self>, song: yt::Song) {
        let here = self.state.borrow().song.as_ref().is_some_and(|s| s.id == song.id);
        let playing = self.position();
        let length = song.duration.map(|s| s as f32).or(here.then_some(playing.duration_ms as f32 / 1000.0)).unwrap_or(0.0);
        let seconds = self.saved.borrow().poster.seconds;
        // Da dove si sta ascoltando; per gli altri un po' dentro, che spesso è il ritornello.
        let start = if here { playing.ms as f32 / 1000.0 } else { length * 0.3 };
        self.ui(|app| {
            let p = app.global::<Poster>();
            p.set_has_video(true);
            p.set_here(here);
            p.set_length(length);
            p.set_start(start.min(length - seconds).max(0.0).floor());
        });
        self.sharing.borrow_mut().reel.song = Some(song);
        self.look_for_words();
        self.poster_changed();
    }

    pub(super) fn start_from_here(self: &Rc<Self>) {
        let now = self.position().ms as f32 / 1000.0;
        self.ui(|app| {
            let p = app.global::<Poster>();
            p.set_start(now.min(p.get_length() - p.get_style().seconds).max(0.0));
        });
        self.poster_changed();
    }

    /// Cerca il filmato, una volta sola e solo se si vuole un video.
    fn look_for_parts(self: &Rc<Self>) {
        let mut s = self.sharing.borrow_mut();
        let Some(song) = s.reel.song.clone().filter(|_| !s.reel.looking) else { return };
        s.reel.looking = true;
        let turn = s.turn;
        drop(s);
        let visuals = self.visuals.clone();
        work(move || visuals.backdrop_of(&song).map(Clip), move |e, clip| e.part_arrived(turn, |r| r.clip = Some(clip)));
    }

    /// Il testo: quello che si sta ascoltando c'è già, gli altri si cercano.
    pub(super) fn look_for_words(self: &Rc<Self>) {
        let (turn, song, words) = {
            let s = self.sharing.borrow();
            (s.turn, s.reel.song.clone(), s.words)
        };
        let id = song.as_ref().map(|s| s.id.clone()).unwrap_or_default();
        let offset = self.data.song(&id).ok().flatten().map_or(0, |s| s.lyrics_offset_ms) + i64::from(self.saved.borrow().style.offset);
        let read = move |text: &Text| {
            let lines: Vec<String> = text.lines.iter().map(|l| l.text.trim().to_owned()).filter(|l| !l.is_empty()).collect();
            (lines, sung(text, offset))
        };
        let here = self.state.borrow().song.as_ref().is_some_and(|s| s.id == id);
        if let Some(text) = (here || words).then(|| self.found_words()).flatten() {
            let (lines, sung) = read(&text);
            return self.words_arrived(turn, lines, sung);
        }
        let Some(song) = song else { return self.words_arrived(turn, Vec::new(), Vec::new()) };
        self.ui(|app| app.global::<Poster>().set_finding(true));
        let request = Request {
            id: song.id.clone(),
            title: song.title.clone(),
            artist: song.artist_names(),
            album: song.album.as_ref().map(|a| a.name.clone()),
            duration_ms: song.duration.map(|s| u64::from(s) * 1000),
            is_video: song.is_video(),
        };
        let updates = self.finder.find(request, false);
        work(
            move || {
                let texts = updates.into_iter().filter_map(|u| if let Update::Lyrics(text) = u { Some(read(&text)) } else { None });
                texts.filter(|t| !t.0.is_empty()).last().unwrap_or_default()
            },
            move |e, (lines, sung)| e.words_arrived(turn, lines, sung),
        );
    }

    /// Le righe da cantare nel video: quelle scelte, o tutte.
    pub(super) fn sung_lines(&self, start: f32, seconds: f32) -> Vec<Sung> {
        let (from, count) = self.picked_lines();
        let s = self.sharing.borrow();
        let all = s.reel.sung.as_deref().unwrap_or_default();
        let only = self.app.upgrade().is_none_or(|app| app.global::<Poster>().get_only());
        let chosen: Vec<Sung> = all.iter().skip(from).take(count).cloned().collect();
        // Se il pezzo è altrove quelle righe non si canterebbero mai.
        let heard = chosen.iter().any(|l| l.start < start + seconds && l.end > start);
        if only && heard { chosen } else { all.to_vec() }
    }

    fn part_arrived(self: &Rc<Self>, turn: u32, put: impl FnOnce(&mut Reel)) {
        if self.sharing.borrow().turn != turn {
            return;
        }
        put(&mut self.sharing.borrow_mut().reel);
        self.show_parts();
        self.forget_samples();
        if self.is_film() {
            self.poster_changed();
        }
    }

    /// Quali stili si possono fare, e perché gli altri no.
    pub(super) fn show_parts(&self) {
        let s = self.sharing.borrow();
        self.ui(|app| {
            let p = app.global::<Poster>();
            let words = !s.text.is_empty();
            for (i, style) in studio::FILMS.iter().enumerate() {
                share::change_kind(&p, true, i, |kind| PosterKind { ready: s.reel.allows(style.need, words), ..kind });
            }
            p.set_note(s.reel.note(words).into());
        });
    }

    /// Le scelte del video; se lo stile non si può fare se ne usa uno che non ha bisogno di niente.
    fn film_plan(&self) -> Option<(studio::Poster, Style)> {
        let (poster, mut style) = self.poster()?;
        let s = self.sharing.borrow();
        if !s.reel.allows(studio::FILMS[style.film.min(studio::FILMS.len() - 1)].need, !s.text.is_empty()) {
            style.film = Style::default().film;
        }
        Some((poster, style))
    }

    /// Aggiorna l'anteprima viva, e prende la musica se il pezzo è cambiato.
    pub(super) fn show_film(self: &Rc<Self>) {
        self.look_for_parts();
        self.aim_film();
        let Some((poster, style)) = self.film_plan() else { return };
        self.show_parts();
        self.hear(poster.at, style.seconds);
        let sung = self.sung_lines(poster.at, style.seconds);
        let mut s = self.sharing.borrow_mut();
        // Il passaggio al telefono darebbe ancora il video di prima.
        if s.phone.is_some() && !s.reel.made.as_ref().is_some_and(|m| (&m.0.0, m.0.1, &m.0.2, &m.0.3) == (&style, poster.at, &poster.lines, &sung)) {
            s.phone = None;
            self.ui(|app| app.global::<Poster>().set_phone("".into()));
        }
        let pulse = s.reel.sound.as_ref().filter(|h| h.covers(poster.at, 0.0)).map(|h| h.pulse.clone()).unwrap_or_default();
        let scene = Scene { sung, clip: s.reel.clip(), pulse, start: poster.at, poster, style };
        let stage = s.reel.stage.get_or_insert_with(|| {
            let stage = Arc::new(Stage::default());
            let own = stage.clone();
            std::thread::spawn(move || play(&own));
            stage
        });
        stage.next.lock().unwrap().replace(scene);
    }

    /// Il video parte dalla frase scelta e, se si vuole, dura quanto lei.
    pub(super) fn aim_film(&self) {
        let Some(app) = self.app.upgrade() else { return };
        let p = app.global::<Poster>();
        let (from, count) = self.picked_lines();
        let wanted = (from, count, p.get_fit());
        let mut s = self.sharing.borrow_mut();
        if s.reel.line == Some(wanted) {
            return;
        }
        let Some(sung) = &s.reel.sung else { return };
        let (Some(first), Some(last)) = (sung.get(from), sung.iter().skip(from).take(count).last()) else { return };
        let mut style = p.get_style();
        if wanted.2 {
            style.seconds = (last.end - first.start + BREATH + 0.8).clamp(5.0, 60.0).ceil();
        }
        p.set_start((first.start - BREATH).min(p.get_length() - style.seconds).max(0.0));
        p.set_style(style);
        s.reel.line = Some(wanted);
    }

    pub(super) fn stop_reel(&self) {
        if let Some(stage) = self.sharing.borrow_mut().reel.stage.take() {
            stage.stop.store(true, Relaxed);
        }
    }

    /// Prende la musica del pezzo, quando si è finito di sceglierlo.
    fn hear(&self, start: f32, seconds: f32) {
        let mut s = self.sharing.borrow_mut();
        if s.reel.sound.as_ref().is_some_and(|h| h.covers(start, seconds)) {
            return;
        }
        if let Some((from, long, stop)) = &s.reel.hearing {
            if *from == start && *long >= seconds {
                return;
            }
            stop.store(true, Relaxed);
        }
        let Some(song) = s.reel.song.clone() else { return };
        let (turn, stop) = (s.turn, Arc::new(AtomicBool::new(false)));
        s.reel.hearing = Some((start, seconds, stop.clone()));
        let (online, wanted) = (self.online.clone(), stop.clone());
        work(
            move || {
                std::thread::sleep(PATIENCE);
                if wanted.load(Relaxed) {
                    return Err(String::new());
                }
                let piece = take(&online, &song, start, seconds, &wanted)?;
                let pulse = Pulse::of(&piece);
                Ok(Sound { start, asked: seconds, piece: Arc::new(piece), pulse })
            },
            move |e, heard| {
                if e.sharing.borrow().turn != turn || stop.load(Relaxed) {
                    return;
                }
                e.sharing.borrow_mut().reel.hearing = None;
                match heard {
                    Ok(heard) => {
                        e.sharing.borrow_mut().reel.sound = Some(heard);
                        if e.is_film() {
                            e.show_film();
                        }
                    }
                    Err(why) => e.toast(&trf!("Couldn't get the music for this clip: {why}", why = why)),
                }
            },
        );
    }

    pub(super) fn stop_film(&self) {
        if let Some(making) = &self.sharing.borrow().reel.making {
            making.stop.store(true, Relaxed);
        }
    }

    /// Fa il video, se non è già pronto, e lo consegna.
    fn make_film(self: &Rc<Self>, done: impl FnOnce(&Rc<Engine>, PathBuf) + Send + 'static) {
        let Some((poster, style)) = self.film_plan() else { return };
        let lines = self.sung_lines(poster.at, style.seconds);
        let key: Order = (style.clone(), poster.at, poster.lines.clone(), lines.clone());
        let mut s = self.sharing.borrow_mut();
        if let Some((.., path)) = s.reel.made.as_ref().filter(|m| m.0 == key && m.1.exists()) {
            let path = path.clone();
            drop(s);
            return done(self, path);
        }
        let Some(song) = s.reel.song.clone().filter(|_| s.reel.making.is_none()) else { return };
        let progress = Arc::new(Progress::default());
        s.reel.making = Some(progress.clone());
        s.phone = None;
        let turn = s.turn;
        let heard = s.reel.sound.clone().filter(|h| h.covers(poster.at, style.seconds));
        let clip = s.reel.clip();
        drop(s);
        // L'anteprima si ferma: al video serve tutto il processore.
        self.stop_reel();
        self.ui(|app| {
            let p = app.global::<Poster>();
            p.set_phone("".into());
            p.set_part(0.0);
            p.set_making(true);
        });
        let watched = progress.clone();
        std::thread::spawn(move || {
            while Arc::strong_count(&watched) > 1 {
                let part = watched.part();
                on_screen(move |e| e.ui(|app| app.global::<Poster>().set_part(part)));
                std::thread::sleep(Duration::from_millis(150));
            }
        });
        let online = self.online.clone();
        work(
            move || {
                #[cfg(target_os = "android")]
                kalulu_phone::ask("awake", "1");
                let made = (|| {
                    let start = poster.at;
                    let mut sound = match heard {
                        Some(heard) => heard.piece.to_vec(),
                        None => take(&online, &song, start, style.seconds, &progress.stop)?,
                    };
                    sound.truncate((style.seconds * sound::RATE as f32) as usize);
                    let path = fresh_path().map_err(|e| e.to_string())?;
                    let done = studio::export(Job { poster, style, lines, clip, sound, start, path: path.clone() }, &progress)?;
                    Ok(done.then_some(path))
                })();
                #[cfg(target_os = "android")]
                kalulu_phone::ask("awake", "");
                made
            },
            move |e, made: Result<Option<PathBuf>, String>| {
                if e.sharing.borrow().turn != turn {
                    if let Ok(Some(path)) = made {
                        std::fs::remove_file(path).ok();
                    }
                    return;
                }
                e.sharing.borrow_mut().reel.making = None;
                e.ui(|app| app.global::<Poster>().set_making(false));
                match made {
                    Ok(Some(path)) => {
                        e.sharing.borrow_mut().reel.made = Some((key, path.clone()));
                        done(e, path);
                    }
                    Ok(None) => {}
                    Err(why) => e.toast(&trf!("Couldn't make the video: {why}", why = why)),
                }
                if e.is_film() {
                    e.show_film();
                }
            },
        );
    }

    pub(super) fn save_film(self: &Rc<Self>) {
        let name = format!("{}.mp4", kalulu_files::disk_name(&self.sharing.borrow().title));
        self.make_film(move |_, film| {
            work(
                move || {
                    let path = crate::FileDialog::new().set_title(tr("Save the video")).set_file_name(name).save_file()?;
                    Some(std::fs::copy(&film, &path).map_err(|e| e.to_string()).and_then(|_| crate::deliver(&path)))
                },
                |e, saved| match saved {
                    Some(Ok(())) => e.toast(tr("Video saved")),
                    Some(Err(why)) => e.toast(&trf!("Couldn't save it: {why}", why = why)),
                    None => {}
                },
            );
        });
    }

    pub(super) fn film_to_phone(self: &Rc<Self>, story: bool) {
        self.make_film(move |e, film| {
            if super::gift::hand_over(&film, story) {
                return;
            }
            match std::fs::read(&film) {
                Ok(data) => e.pass_to_phone(Gift { data, film: true }),
                Err(why) => e.toast(&trf!("I can't find the video anymore: {why}", why = why)),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_follow_the_music() {
        let text = kalulu_lyrics::parse("[00:10.00]Prima riga\n[00:14.00]\n[00:16.50]Seconda riga");
        let lines = sung(&text, 500);
        assert_eq!(lines.len(), 2);
        assert_eq!((lines[0].start, lines[1].start), (9.5, 16.0));
        assert!(lines[0].end <= 13.5 && lines[1].end > 16.0);
        assert!(sung(&kalulu_lyrics::parse("Senza tempi\nneanche qui"), 0).is_empty());
    }

    #[test]
    fn what_is_missing_is_said() {
        let mut reel = Reel::default();
        assert!(reel.allows(Need::Nothing, false) && !reel.allows(Need::Clip, false) && !reel.allows(Need::Words, false));
        assert!(reel.note(false).starts_with("Looking"));
        (reel.clip, reel.sung) = (Some(None), Some(vec![Sung::default()]));
        assert!(reel.allows(Need::Words, true) && !reel.allows(Need::Clip, true) && reel.note(true).contains("clip"));
        reel.clip = Some(Some(Clip("canvas.mp4".into())));
        assert!(reel.allows(Need::Clip, true) && reel.note(true).is_empty());
        reel.sung = Some(Vec::new());
        assert!(reel.note(true).contains("timing") && reel.note(false).contains("no lyrics"));
    }
}
