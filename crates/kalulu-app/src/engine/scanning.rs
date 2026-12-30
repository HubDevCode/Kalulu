//! Il lettore dei codici: le barre di Spotify fino al brano, i QR fino alla stanza o a ciò che dice il link.

use super::*;
use kalulu_camera::{Camera, News, Shot};
use kalulu_codes::Look as Picture;
use kalulu_desktop::Link;
use kalulu_lang::tr;
use kalulu_services::Recognized;
use kalulu_spotify::model::Track;
use kalulu_spotify::{Match as Heard, Target};
use slint::{Image, Rgb8Pixel, SharedPixelBuffer};
use std::sync::mpsc::{Receiver, sync_channel};

/// Sotto a questa distanza il codice è certo; sopra deve uscire uguale due volte di fila.
const CERTAIN: f32 = 0.5;
/// Le foto si rimpiccioliscono fin qui: una più grande non si legge meglio.
const LARGEST: u32 = 2400;
/// Fra un'immagine mostrata e l'altra, nell'app minimale.
const SHOT_WAIT: Duration = Duration::from_millis(80);

/// La fotocamera accesa. Senza più questo si spegne.
pub(super) struct Scanner {
    camera: Camera,
    stop: Arc<AtomicBool>,
}

impl Drop for Scanner {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

/// Un codice letto.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Seen {
    /// Il numero delle barre di Spotify.
    Bars(u64),
    /// Il link di un QR.
    Link(Link),
}

/// Il QR di una stanza, o di un altro link che Kalulu sa aprire. Gli altri QR non contano.
fn link_in(picture: Picture) -> Option<Link> {
    kalulu_codes::find_qr(picture).and_then(|text| Link::parse(&text))
}

/// A che cosa porta un codice, già letto.
enum Behind {
    Track(Box<Track>),
    List(kalulu_spotify::Source),
    Other,
    Unknown,
}

pub(super) fn connect(app: &App) {
    let scan = app.global::<Scan>();
    scan.on_start(|| with(|e| e.scan()));
    scan.on_closed(|| with(|e| e.stop_scan()));
    scan.on_light(|on| {
        with(|e| {
            if let Some(scanner) = &*e.scanner.borrow() {
                scanner.camera.torch(on);
            }
        })
    });
    scan.on_listen(|| with(|e| if e.hearing.borrow().is_none() { e.recognize() }));
    scan.on_choose(|| {
        work(
            || {
                let path = crate::FileDialog::new().set_title(tr("Choose an image")).add_filter(tr("Images"), &["png", "jpg", "jpeg", "webp"]).pick_file()?;
                Some(image::open(path).map(|picture| code_in(&picture)))
            },
            |e, read| match read {
                Some(Ok(Some(seen))) => e.saw(seen),
                Some(Ok(None)) => e.scan_failed(tr("There's no code Kalulu can read in this image, or it's too small")),
                Some(Err(why)) => {
                    eprintln!("code: {why}");
                    e.scan_failed(tr("Couldn't read this image"));
                }
                None => {}
            },
        );
    });
}

/// Il codice in una foto o in uno screenshot.
pub(super) fn code_in(picture: &image::DynamicImage) -> Option<Seen> {
    let side = picture.width().max(picture.height());
    // Più piccola le barre si riempiono e il rumore sparisce: spesso si legge dove quella intera no.
    [side.min(LARGEST), 1200, 600].into_iter().filter(|s| *s <= side).find_map(|to| {
        let light = if to < side { picture.resize(to, to, image::imageops::FilterType::Triangle).into_luma8() } else { picture.to_luma8() };
        let (width, height) = (light.width() as usize, light.height() as usize);
        let picture = || Picture { light: &light, width, height };
        link_in(picture()).map(Seen::Link).or_else(|| kalulu_codes::find(picture()).map(|code| Seen::Bars(code.number)))
    })
}

/// Cerca il codice nelle immagini che arrivano, finché ce ne sono.
fn read_all(shots: &Receiver<(Vec<u8>, usize, usize)>, stop: &AtomicBool) -> Option<Seen> {
    let mut last = None;
    while let Ok((light, width, height)) = shots.recv() {
        if stop.load(Relaxed) {
            return None;
        }
        // Un QR ha i suoi controlli: letto una volta è certo.
        if let Some(link) = link_in(Picture { light: &light, width, height }) {
            return Some(Seen::Link(link));
        }
        let Some(code) = kalulu_codes::find(Picture { light: &light, width, height }) else { continue };
        if code.distance < CERTAIN || last == Some(code.number) {
            return Some(Seen::Bars(code.number));
        }
        last = Some(code.number);
    }
    None
}

fn recognized(track: &Track) -> Recognized {
    Recognized {
        track_id: places::track_key(track),
        title: track.name.clone(),
        artist: track.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", "),
        album: track.album.as_ref().map(|a| a.name.clone()).filter(|a| !a.is_empty()),
        cover: track.album.as_ref().and_then(|a| a.image.clone()),
        isrc: track.isrc.clone(),
        spotify_url: Some(format!("https://open.spotify.com/track/{}", track.id)),
        ..Default::default()
    }
}

impl Engine {
    /// Apre il lettore e accende la fotocamera.
    pub(super) fn scan(&self) {
        // Il coniglio smette di ascoltare.
        if self.hearing.borrow().is_some() {
            self.recognize();
        }
        self.scanner.take();
        self.reading.set(self.reading.get() + 1);
        self.ui(|app| {
            let scan = app.global::<Scan>();
            scan.set_picture(Default::default());
            scan.set_message(Default::default());
            scan.set_live(false);
            scan.set_has_torch(false);
            scan.set_torch(false);
            scan.set_phase(0);
            scan.set_open(true);
        });
        #[cfg(target_os = "android")]
        if !pocket::allowed("camera") {
            return;
        }
        self.open_eye();
    }

    fn open_eye(&self) {
        let stop = Arc::new(AtomicBool::new(false));
        // Chi legge può restare indietro: le immagini di troppo si buttano, quella mostrata resta fluida.
        let (shots, all) = sync_channel(1);
        let ended = stop.clone();
        std::thread::spawn(move || {
            if let Some(seen) = read_all(&all, &ended) {
                on_screen(move |e| {
                    if !ended.load(Relaxed) {
                        #[cfg(target_os = "android")]
                        kalulu_phone::ask("buzz", "");
                        e.saw(seen);
                    }
                });
            }
        });
        let (ended, busy) = (stop.clone(), Arc::new(AtomicBool::new(false)));
        let camera = Camera::open(move |news| {
            if ended.load(Relaxed) {
                return;
            }
            let ended = ended.clone();
            match news {
                News::Open(torch) => on_screen(move |e| {
                    if !ended.load(Relaxed) {
                        e.ui(|app| app.global::<Scan>().set_has_torch(torch));
                    }
                }),
                News::Failed => on_screen(move |e| {
                    if !ended.load(Relaxed) {
                        e.scan_failed(tr("Couldn't open the camera. You can choose an image with the code."));
                    }
                }),
                News::Shot(Shot { width, height, light, colour }) => {
                    shots.try_send((light, width, height)).ok();
                    if busy.swap(true, Relaxed) {
                        return;
                    }
                    let picture = SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(&colour, width as u32, height as u32);
                    let busy = busy.clone();
                    on_screen(move |e| {
                        // Ogni immagine ridisegna la pagina: nell'app minimale se ne mostrano meno, e se ne leggono altrettante.
                        if crate::still() {
                            Timer::single_shot(SHOT_WAIT, move || busy.store(false, Relaxed));
                        } else {
                            busy.store(false, Relaxed);
                        }
                        if !ended.load(Relaxed) {
                            e.show_shot(picture);
                        }
                    });
                }
            }
        });
        self.scanner.replace(Some(Scanner { camera, stop }));
    }

    fn show_shot(&self, picture: SharedPixelBuffer<Rgb8Pixel>) {
        let Some(app) = self.app.upgrade() else { return };
        let (scan, nav) = (app.global::<Scan>(), app.global::<Nav>());
        // Andati altrove la fotocamera non deve restare accesa.
        if nav.get_page() != Page::Search || nav.get_expanded() {
            return scan.invoke_leave();
        }
        scan.set_picture(Image::from_rgb8(picture));
        scan.set_live(true);
    }

    pub(super) fn stop_scan(&self) {
        self.scanner.take();
        // Una risposta che arriva adesso non serve più.
        self.reading.set(self.reading.get() + 1);
        self.ui(|app| {
            let scan = app.global::<Scan>();
            scan.set_open(false);
            scan.set_live(false);
        });
        // L'ultima immagine resta mentre il riquadro torna coniglio.
        Timer::single_shot(Duration::from_millis(900), || {
            with(|e| {
                e.ui(|app| {
                    let scan = app.global::<Scan>();
                    if !scan.get_open() {
                        scan.set_picture(Default::default());
                    }
                })
            })
        });
    }

    /// La finestra del telefono si nasconde o torna: la fotocamera la segue, la pagina resta.
    #[cfg(target_os = "android")]
    pub(super) fn scan_seen(&self, seen: bool) {
        if !seen {
            self.scanner.take();
            return self.ui(|app| app.global::<Scan>().set_live(false));
        }
        let waiting = self.app.upgrade().is_some_and(|app| app.global::<Scan>().get_open() && app.global::<Scan>().get_phase() == 0);
        if waiting && self.scanner.borrow().is_none() && !kalulu_phone::ask("allowed", "camera").is_empty() {
            self.open_eye();
        }
    }

    pub(super) fn scan_failed(&self, why: &str) {
        self.scanner.take();
        self.ui(|app| {
            let scan = app.global::<Scan>();
            scan.set_live(false);
            scan.set_message(why.into());
            scan.set_phase(2);
        });
    }

    fn saw(self: &Rc<Self>, seen: Seen) {
        match seen {
            Seen::Bars(number) => self.scanned(number),
            Seen::Link(link) => {
                if self.app.upgrade().is_some_and(|app| app.global::<Scan>().get_open()) {
                    self.stop_scan();
                    self.open_link(link);
                }
            }
        }
    }

    /// Un codice letto: si chiede a Spotify a che cosa porta.
    fn scanned(self: &Rc<Self>, number: u64) {
        if !self.app.upgrade().is_some_and(|app| app.global::<Scan>().get_open()) {
            return;
        }
        self.scanner.take();
        self.ui(|app| {
            app.global::<Scan>().set_live(false);
            app.global::<Scan>().set_phase(1);
        });
        let turn = self.reading.get() + 1;
        self.reading.set(turn);
        let library = self.reader.library.clone();
        work(
            move || {
                Ok(match library.scanned(number)? {
                    Some(Target::Track(id)) => Behind::Track(Box::new(library.track(&id)?)),
                    Some(Target::List(source)) => Behind::List(source),
                    Some(Target::Other) => Behind::Other,
                    None => Behind::Unknown,
                })
            },
            move |e, found: Result<Behind, kalulu_spotify::model::Error>| {
                if e.reading.get() != turn {
                    return;
                }
                match found {
                    Ok(Behind::Track(track)) => e.show_scanned(*track),
                    Ok(Behind::List(source)) => e.show_list(&source, tr("Opening the code…")),
                    Ok(Behind::Other) => e.scan_failed(tr("This code doesn't lead to music: Kalulu opens songs, albums, artists and playlists")),
                    Ok(Behind::Unknown) => e.scan_failed(tr("Spotify doesn't know this code. Try again with better light.")),
                    Err(why) => {
                        eprintln!("code: {why}");
                        e.scan_failed(&why.to_string());
                    }
                }
            },
        );
    }

    /// Il brano si vede subito; intanto lo si cerca su YouTube Music.
    pub(super) fn show_scanned(&self, track: Track) {
        self.stop_scan();
        let found = recognized(&track);
        self.hummed.take();
        self.show_match(found.clone(), true);
        self.ui(|app| app.global::<Match>().set_scanned(true));
        let (resolver, data) = (self.reader.resolver.clone(), self.data.clone());
        work(
            move || {
                let song = match resolver.resolve(&track) {
                    Heard::Found { song, .. } => Some(*song),
                    Heard::Missing => None,
                    Heard::Failed(why) => {
                        eprintln!("code: {why}");
                        None
                    }
                };
                let found = Recognized { video_id: song.as_ref().map(|s| s.id.clone()), ..found };
                log("riconoscimenti", data.remember_recognition(&found));
                (found, song)
            },
            |e, (found, song)| {
                let same = e.matched.borrow().as_ref().is_some_and(|m| m.track_id == found.track_id);
                if same {
                    // Con durata, album e artisti veri, come quelli canticchiati.
                    e.hummed.replace(song.map(|s| (s, None)).into_iter().collect());
                    e.show_match(found, false);
                }
            },
        );
    }

    /// `title` resta finché la pagina non sa il suo.
    pub(super) fn show_list(&self, source: &kalulu_spotify::Source, title: &str) {
        use kalulu_spotify::Source;
        use kalulu_spotify::library::{Card, CardKind};
        let (kind, id) = match source {
            Source::Album(id) => (CardKind::Album, id),
            Source::Artist(id) => (CardKind::Artist, id),
            Source::Playlist(id) => (CardKind::Playlist, id),
            Source::Liked | Source::Mix(_) => return,
        };
        self.stop_scan();
        let item = self.card(&Card { kind, id: id.clone(), name: title.into(), ..Default::default() });
        self.ui(|app| app.global::<Nav>().invoke_show(item));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un codice come quello che disegna Spotify, bianco su nero.
    fn drawn(number: u64, unit: u32) -> image::DynamicImage {
        let bars = kalulu_codes::heights(number);
        image::GrayImage::from_fn(400 * unit, 100 * unit, |x, y| {
            let (x, y) = (x as f32 / unit as f32, y as f32 / unit as f32);
            let bar = bars.iter().enumerate().any(|(i, h)| (x - 103.36 - 12.42 * i as f32).abs() < 3.36 && (y - 50.0).abs() < 5.5 + 3.5 * f32::from(*h));
            image::Luma([if bar { 255 } else { 0 }])
        })
        .into()
    }

    #[test]
    fn from_pictures_of_any_size() {
        for unit in [1, 3, 10] {
            assert_eq!(code_in(&drawn(26560102031, unit)), Some(Seen::Bars(26560102031)), "{unit}");
        }
        assert!(code_in(&image::DynamicImage::new_luma8(300, 300)).is_none());
    }

    #[test]
    fn one_sharp_picture_is_enough_and_leaving_stops() {
        let shot = |n| {
            let light = drawn(n, 2).into_luma8();
            let (w, h) = (light.width() as usize, light.height() as usize);
            (light.into_raw(), w, h)
        };
        let read = |stop| {
            let (send, all) = sync_channel(3);
            send.send((vec![0; 640 * 480], 640, 480)).unwrap();
            send.send(shot(67775490487)).unwrap();
            drop(send);
            read_all(&all, &AtomicBool::new(stop))
        };
        assert_eq!((read(false), read(true)), (Some(Seen::Bars(67775490487)), None));
    }

    #[test]
    fn a_room_from_its_own_picture() {
        let qr = |text: &str| {
            let picture = share::code(text).unwrap().to_rgb8().unwrap();
            let one = image::RgbImage::from_raw(picture.width(), picture.height(), picture.as_bytes().to_vec()).unwrap();
            image::DynamicImage::from(one).resize(400, 400, image::imageops::FilterType::Nearest)
        };
        let invite = kalulu_together::invitation("ROOM1234");
        assert_eq!(code_in(&qr(&invite)), Some(Seen::Link(Link::Room("ROOM1234".into()))));
        // Il menu di un ristorante non interessa.
        assert_eq!(code_in(&qr("https://example.com/menu")), None);
    }

    #[test]
    fn what_is_known_of_a_scanned_song() {
        let track = Track { id: "abc".into(), name: "Hello".into(), ..Default::default() };
        let found = recognized(&track);
        assert_eq!((found.track_id.as_str(), found.title.as_str(), found.album, found.sure), ("spotify:track:abc", "Hello", None, None));
    }
}
