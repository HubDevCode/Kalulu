//! Condividere: le scelte, l'immagine da mandare, i posti dove mandarla e il passaggio al telefono.

use kalulu_lang::{mark, tr, trf};
use super::*;
use super::reel::Reel;
use kalulu_share::{self as studio, Family, Piece, Placed, Spot, Style};
use slint::{Image, Rgb8Pixel, SharedPixelBuffer};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::AtomicU64;
#[cfg(target_os = "linux")]
use std::process::{Command, Stdio};

/// Larghezza degli stili in piccolo, dell'anteprima e dell'immagine vera.
const SAMPLE: u32 = 144;
const PREVIEW: u32 = 480;
const REAL: u32 = 1080;
/// Quanto resta aperto il passaggio al telefono.
const OPEN_FOR: Duration = Duration::from_secs(600);

/// Che cosa si sta condividendo.
#[derive(Default)]
pub(super) struct Sharing {
    pub title: String,
    artist: String,
    address: String,
    /// Si manda una frase: valgono le sue scelte.
    pub words: bool,
    /// Tutte le righe del testo.
    pub text: Vec<String>,
    /// Si aspetta di sapere se c'è un testo, prima di disegnare.
    waiting: bool,
    /// Si è già scelto qualcosa: non si cambia più stile da soli.
    touched: bool,
    /// Dove si sono messi i pezzi, e lo stile per cui valgono.
    spots: [Spot; studio::PIECES.len()],
    worn: (usize, usize, bool),
    /// Le righe scelte l'ultima volta che si è guardato.
    pub picked: (usize, usize),
    /// Dove sono i pezzi nell'anteprima, quale si sta regolando e da dove lo si trascina.
    boxes: Vec<Placed>,
    held: Option<Piece>,
    pulled: Option<Placed>,
    cover: Option<Arc<image::RgbImage>>,
    /// Una scheda del racconto dell'anno, che si disegna da sola.
    still: Option<crate::story::Still>,
    tint: [u8; 3],
    /// Il brano, il suo pezzo e il video che se ne fa.
    pub reel: Reel,
    /// Si sta disegnando; vero dentro se intanto è cambiato qualcosa.
    drawing: Option<bool>,
    /// Cambia a ogni apertura: ciò che arriva tardi non conta più.
    pub turn: u32,
    /// Il passaggio al telefono, se aperto.
    pub phone: Option<Phone>,
    /// Gli stili in piccolo: per quali scelte sono stati disegnati, e chi li disegna adesso.
    samples: Option<(bool, Style, (usize, usize))>,
    drawer: Drawer,
}

/// Il turno di chi disegna gli stili in piccolo. Quando si butta, chi stava disegnando smette.
#[derive(Default)]
struct Drawer(Arc<AtomicU64>);

impl Drop for Drawer {
    fn drop(&mut self) {
        self.0.fetch_add(1, Relaxed);
    }
}

pub(super) struct Phone {
    stop: Arc<AtomicBool>,
    gift: Arc<Mutex<Gift>>,
}

/// Ciò che il telefono viene a prendere.
pub(super) struct Gift {
    pub data: Vec<u8>,
    pub film: bool,
}

impl Drop for Phone {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

pub(super) fn connect(app: &App) {
    let p = app.global::<Poster>();
    p.on_open_words(|| with(|e| e.share_words()));
    p.on_changed(|| {
        with(|e| {
            e.choices_changed();
            e.keep_poster();
            e.poster_changed();
        })
    });
    p.on_hold(|i| with(|e| e.hold_piece(e.sharing.borrow().boxes.get(i.max(0) as usize).map(|b| b.piece))));
    p.on_grab(|x, y| with(|e| e.grab_piece(x, y)));
    p.on_pull(|x, y| with(|e| e.pull_piece(x, y)));
    p.on_drop(|| with(|e| e.drop_piece()));
    p.on_put(|x, y| with(|e| e.set_spot(|spot| Spot { moved: true, x, y, ..spot })));
    p.on_resize(|size| with(|e| e.resize_piece(size)));
    p.on_put_back(|all| with(|e| e.put_back(all)));
    p.on_save(|| with(|e| if e.is_film() { e.save_film() } else { e.save_poster() }));
    p.on_copy_image(|| with(|e| e.copy_poster(tr("Image copied"))));
    p.on_copy_text(|| with(|e| e.copy(&e.share_text(false), tr("Lyrics copied"))));
    p.on_copy_link(|| with(|e| e.copy(&e.sharing.borrow().address, tr("Link copied"))));
    p.on_send(|to| with(|e| e.send_to(to)));
    p.on_to_phone(|| with(|e| if e.is_film() { e.film_to_phone() } else { e.to_phone() }));
    p.on_from_here(|| with(|e| e.start_from_here()));
    p.on_stop(|| with(|e| e.stop_film()));
    p.on_closed(|| {
        with(|e| {
            let turn = e.sharing.borrow().turn.wrapping_add(1);
            e.sharing.replace(Sharing { turn, ..Default::default() });
        })
    });
}

fn bytes(c: Color) -> [u8; 3] {
    [c.red(), c.green(), c.blue()]
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// La pagina del servizio, già scritta. Instagram non ne ha: lì si incolla.
fn destination(to: i32, text: &str, address: &str) -> String {
    let (both, words, link) = (encode(&format!("{text}\n{address}")), encode(text), encode(address));
    match to {
        0 => "https://www.instagram.com/".into(),
        1 => format!("https://wa.me/?text={both}"),
        2 => format!("https://t.me/share/url?url={link}&text={words}"),
        3 => format!("https://x.com/intent/post?text={words}&url={link}"),
        4 => format!("https://www.facebook.com/sharer/sharer.php?u={link}"),
        5 => format!("https://www.threads.net/intent/post?text={both}"),
        6 => format!("https://www.reddit.com/submit?url={link}&title={words}"),
        _ => format!("mailto:?subject={words}&body={both}"),
    }
}

/// Apre un indirizzo col programma del computer.
pub(super) fn open_outside(address: &str) -> bool {
    #[cfg(target_os = "android")]
    return !kalulu_phone::ask("open", address).is_empty();
    #[cfg(windows)]
    return kalulu_windows::open(address);
    #[cfg(target_os = "linux")]
    launch(address)
}

#[cfg(target_os = "linux")]
fn launch(address: &str) -> bool {
    match Command::new("xdg-open").arg(address).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
            true
        }
        Err(_) => false,
    }
}

#[cfg(target_os = "android")]
fn copy_picture(png: &[u8]) -> bool {
    crate::phone::give_picture("copy-picture", png)
}

#[cfg(windows)]
fn copy_picture(png: &[u8]) -> bool {
    let Some(picture) = log("appunti", image::load_from_memory(png)) else { return false };
    let picture = picture.into_rgba8();
    log("appunti", kalulu_windows::clipboard::put_image(png, &picture, picture.width(), picture.height())).is_some()
}

/// Mette un'immagine negli appunti, con lo strumento che c'è.
#[cfg(target_os = "linux")]
fn copy_picture(png: &[u8]) -> bool {
    let tools: [(&str, &[&str]); 2] = [("wl-copy", &["--type", "image/png"]), ("xclip", &["-selection", "clipboard", "-t", "image/png"])];
    tools.iter().any(|(tool, options)| {
        let Ok(mut child) = Command::new(tool).args(*options).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return false };
        let sent = child.stdin.take().is_some_and(|mut pipe| pipe.write_all(png).is_ok());
        sent && child.wait().is_ok_and(|s| s.success())
    })
}

fn png(image: &image::RgbaImage) -> Vec<u8> {
    let mut data = std::io::Cursor::new(Vec::new());
    image.write_to(&mut data, image::ImageFormat::Png).ok();
    data.into_inner()
}

/// Il titolo senza «(feat. …)», se gli ospiti sono già tra gli artisti.
fn short_title<'a>(title: &'a str, artist: &str) -> &'a str {
    let cut = [" (feat.", " [feat.", " (ft."].iter().find_map(|mark| title.find(mark));
    match cut {
        Some(at) if at > 0 && artist.contains([',', '&']) => &title[..at],
        _ => title,
    }
}

/// L'indirizzo di questo computer nella rete di casa. Non manda niente: chiede solo da dove uscirebbe.
fn own_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    socket.local_addr().ok().map(|a| a.ip()).filter(|ip| !ip.is_unspecified() && !ip.is_loopback())
}

/// Una parola che non si indovina.
fn secret() -> String {
    use std::hash::{BuildHasher, RandomState};
    format!("{:016x}{:016x}", RandomState::new().hash_one(1), RandomState::new().hash_one(2))
}

const PAGE: &str = "<!doctype html><html lang=it><meta charset=utf-8><meta name=viewport content='width=device-width'><title>Kalulu</title>\
<style>body{margin:0;background:#141218;color:#e6e0e9;font:16px sans-serif;text-align:center}img,video{max-width:92vw;max-height:76vh;border-radius:20px;margin:20px auto 12px;display:block}\
a{display:inline-block;margin:8px;padding:14px 26px;border-radius:28px;background:#d0bcff;color:#381e72;font-weight:700;text-decoration:none}</style>";
const PAGE_PICTURE: &str = mark("<img src='immagine.png' alt='To share'><a href='immagine.png' download='kalulu.png'>Save the image</a><p>Then pick the image from your gallery when you create the story.</p>");
const PAGE_FILM: &str = mark("<video src='video.mp4' controls playsinline loop></video><a href='video.mp4' download='kalulu.mp4'>Save the video</a><p>Then pick the video from your gallery when you create the story.</p>");

/// Il pezzo chiesto con `Range: bytes=da-a`: i telefoni i video li leggono così.
fn range(line: &str, length: usize) -> Option<(usize, usize)> {
    let (name, asked) = line.split_once(':')?;
    let (from, to) = asked.trim().strip_prefix("bytes=").filter(|_| name.eq_ignore_ascii_case("range"))?.split_once('-')?;
    let last = length.checked_sub(1)?;
    let (from, to) = match from.parse() {
        Ok(from) => (from, to.trim().parse().unwrap_or(last)),
        // Solo gli ultimi.
        Err(_) => (length.saturating_sub(to.trim().parse().ok()?), last),
    };
    (from <= to.min(last)).then_some((from, to.min(last)))
}

fn answer(stream: TcpStream, key: &str, gift: &Mutex<Gift>) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(20)))?;
    let mut lines = BufReader::new((&stream).take(8192)).lines();
    let line = lines.next().transpose()?.unwrap_or_default();
    let asked: Vec<String> = lines.map_while(Result::ok).take_while(|l| !l.is_empty()).collect();
    let path = line.strip_prefix("GET ").and_then(|l| l.split(' ').next()).unwrap_or_default();
    let (status, kind, part, body) = {
        let gift = gift.lock().unwrap();
        let (file, kind, page) = if gift.film { ("/video.mp4", "video/mp4", tr(PAGE_FILM)) } else { ("/immagine.png", "image/png", tr(PAGE_PICTURE)) };
        match path.strip_prefix('/').and_then(|p| p.strip_prefix(key)) {
            Some("/") => ("200 OK", "text/html; charset=utf-8", String::new(), format!("{PAGE}{page}").into_bytes()),
            Some(name) if name == file => match asked.iter().find_map(|l| range(l, gift.data.len())) {
                Some((from, to)) => ("206 Partial Content", kind, format!("Content-Range: bytes {from}-{to}/{}\r\n", gift.data.len()), gift.data[from..=to].to_vec()),
                None => ("200 OK", kind, String::new(), gift.data.clone()),
            },
            _ => ("404 Not Found", "text/plain", String::new(), Vec::new()),
        }
    };
    let mut out = &stream;
    write!(out, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\n{part}Cache-Control: no-store\r\nConnection: close\r\n\r\n", body.len())?;
    out.write_all(&body)
}

/// Apre il passaggio: dà l'indirizzo da inquadrare.
fn open_phone(ip: IpAddr, gift: Gift) -> std::io::Result<(String, Phone)> {
    let listener = TcpListener::bind(SocketAddr::new(ip, 0))?;
    listener.set_nonblocking(true)?;
    let key = secret();
    let address = format!("http://{}/{key}/", listener.local_addr()?);
    let phone = Phone { stop: Default::default(), gift: Arc::new(Mutex::new(gift)) };
    let (stop, gift) = (phone.stop.clone(), phone.gift.clone());
    std::thread::spawn(move || {
        let end = Instant::now() + OPEN_FOR;
        while !stop.load(Relaxed) && Instant::now() < end {
            match listener.accept() {
                Ok((stream, _)) => {
                    let (key, gift) = (key.clone(), gift.clone());
                    std::thread::spawn(move || stream.set_nonblocking(false).and_then(|()| answer(stream, &key, &gift)));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(150)),
            }
        }
    });
    Ok((address, phone))
}

/// Il codice da inquadrare, un pixel per quadretto.
fn code(text: &str) -> Option<Image> {
    let code = qrcode::QrCode::new(text).ok()?;
    let (side, cells) = (code.width(), code.to_colors());
    let edge = side + 4;
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(edge as u32, edge as u32);
    pixels.make_mut_slice().fill(Rgb8Pixel { r: 255, g: 255, b: 255 });
    for (i, cell) in cells.iter().enumerate() {
        if *cell == qrcode::Color::Dark {
            pixels.make_mut_slice()[(i / side + 2) * edge + i % side + 2] = Rgb8Pixel { r: 0, g: 0, b: 0 };
        }
    }
    Some(Image::from_rgb8(pixels))
}

fn style_of(s: &PosterStyle) -> Style {
    let color = |c: &str| studio::parse(c).map(studio::code).unwrap_or_default();
    let at = |i: i32| i.max(0) as usize;
    Style {
        format: at(s.format),
        layout: at(s.layout),
        back: at(s.back),
        mood: at(s.mood),
        seed: color(&s.seed),
        back_color: color(&s.back_color),
        ink: color(&s.ink),
        second: color(&s.second),
        font: studio::families().get(at(s.font)).map(|f| f.1.to_owned()).unwrap_or_default(),
        align: s.align.clamp(0, 2) as u8,
        text: s.text,
        size: s.size,
        cover: s.cover,
        title: s.title,
        artist: s.artist,
        words: s.words,
        code: s.code,
        bar: s.bar,
        logo: s.logo,
        icon: s.icon,
        icon_name: studio::ICONS.get(at(s.icon_name)).map(|i| i.0.to_owned()).unwrap_or_default(),
        place: at(s.place),
        mark: s.mark,
        film: at(s.film),
        film_back: at(s.film_back),
        effect: at(s.effect),
        seconds: s.seconds,
        strength: s.strength,
        sharp: s.sharp,
        spots: Default::default(),
    }
}

/// Le scelte come le vuole la finestra. `icon` è l'icona dell'app, per chi non ne ha scelta una.
fn shown_style(s: &Style, icon: &str) -> PosterStyle {
    let icon = if s.icon_name.is_empty() { icon } else { &s.icon_name };
    PosterStyle {
        format: s.format as i32,
        layout: s.layout.min(studio::PAGES.len() - 1) as i32,
        back: s.back as i32,
        mood: s.mood as i32,
        seed: s.seed.as_str().into(),
        back_color: s.back_color.as_str().into(),
        ink: s.ink.as_str().into(),
        second: s.second.as_str().into(),
        font: studio::families().iter().position(|f| f.1 == s.font).unwrap_or(0) as i32,
        align: s.align.into(),
        text: s.text,
        size: s.size,
        cover: s.cover,
        title: s.title,
        artist: s.artist,
        words: s.words,
        code: s.code,
        bar: s.bar,
        logo: s.logo,
        icon: s.icon,
        icon_name: studio::ICONS.iter().position(|i| i.0 == icon).unwrap_or(0) as i32,
        place: s.place as i32,
        mark: s.mark,
        film: s.film.min(studio::FILMS.len() - 1) as i32,
        film_back: s.film_back as i32,
        effect: s.effect as i32,
        seconds: s.seconds,
        strength: s.strength,
        sharp: s.sharp,
    }
}

/// Riscrive i nomi degli stili nella lingua scelta.
pub(super) fn name_choices(app: &App) {
    let p = app.global::<Poster>();
    fill(&p, p.get_verses().row_count() > 0);
}

/// Gli elenchi tra cui si sceglie. Con le parole vengono prima gli stili fatti per loro.
fn fill(p: &Poster, words: bool) {
    let names = |all: &[&'static str]| list(all.iter().map(|n| tr(n).into()).collect());
    p.set_formats(names(&studio::FORMATS));
    p.set_backs(names(&studio::BACKS));
    p.set_film_backs(names(&studio::FILM_BACKS));
    p.set_effects(names(&studio::EFFECTS));
    p.set_moods(names(&studio::MOODS));
    p.set_places(names(&studio::PLACES));
    p.set_fonts(list(studio::families().iter().map(|f| tr(f.0).into()).collect()));
    p.set_icons(list(studio::ICONS.iter().map(|i| studio::icon(i.0)).map(|i| Image::from_rgba8(SharedPixelBuffer::clone_from_slice(i.as_raw(), i.width(), i.height()))).collect()));
    p.set_seeds(list(studio::SEEDS.iter().filter_map(|(_, code)| Some(swatch(studio::parse(code)?))).collect()));
    let kind = |index: usize, name: &'static str| PosterKind { index: index as i32, name: tr(name).into(), ready: true, ..Default::default() };
    let families = |rows: Vec<(Family, PosterKind)>, films: bool| {
        let both = if films { tr("Cover and phrase") } else { tr("Cover with the phrase") };
        let mut all = vec![(Family::Words, tr("Phrase")), (Family::Both, both), (Family::Cover, tr("Cover only"))];
        if !words {
            all.reverse();
        }
        let family = |(family, name): (Family, &'static str)| {
            let kinds: Vec<PosterKind> = rows.iter().filter(|r| r.0 == family).map(|r| r.1.clone()).collect();
            (!kinds.is_empty()).then(|| PosterFamily { name: name.into(), kinds: list(kinds) })
        };
        list(all.into_iter().filter_map(family).collect())
    };
    let page = |(i, k): (usize, &studio::PageStyle)| (k.family, PosterKind { back: k.back, align: k.align, cover: k.cover, sized: k.sized, words: k.family == Family::Both, ..kind(i, k.name) });
    p.set_pages(families(studio::PAGES.iter().enumerate().map(page).collect(), false));
    let film = |(i, k): (usize, &studio::FilmStyle)| {
        let family = if k.is_words() { Family::Words } else { Family::Both };
        (family, PosterKind { back: k.back, align: true, cover: k.is_words(), words: !k.is_words(), ready: k.need == studio::Need::Nothing, ..kind(i, k.name) })
    };
    p.set_films(families(studio::FILMS.iter().enumerate().map(film).collect(), true));
    show_kind(p);
}

/// Cambia uno stile nel suo elenco.
pub(super) fn change_kind(p: &Poster, moving: bool, index: usize, change: impl FnOnce(PosterKind) -> PosterKind) {
    let families = if moving { p.get_films() } else { p.get_pages() };
    for family in families.iter() {
        if let Some((at, kind)) = family.kinds.iter().enumerate().find(|(_, k)| k.index == index as i32) {
            return family.kinds.set_row_data(at, change(kind));
        }
    }
}

/// Che cosa si può regolare dello stile scelto.
fn show_kind(p: &Poster) {
    let (style, moving) = (p.get_style(), p.get_moving());
    change_kind(p, moving, if moving { style.film } else { style.layout }.max(0) as usize, |kind| {
        p.set_kind(kind.clone());
        kind
    });
}

/// La coppia di righe che torna più volte: di solito è il ritornello.
fn chorus(lines: &[String]) -> usize {
    let same = |a: usize, b: usize| lines[a].to_lowercase() == lines[b].to_lowercase();
    let last = lines.len().saturating_sub(1);
    let times = |i: usize| (0..last).filter(|j| same(i, *j) && same(i + 1, j + 1)).count();
    // A pari volte vale la prima.
    let best = (0..last).map(|i| (times(i), i)).max_by_key(|(n, i)| (*n, usize::MAX - i));
    match best {
        Some((n, i)) if n > 1 => i,
        _ => lines.len() / 3,
    }
}

fn swatch(color: [u8; 3]) -> Swatch {
    Swatch { ink: Color::from_rgb_u8(color[0], color[1], color[2]), code: studio::code(color).into() }
}

/// Un'immagine disegnata qui, per la finestra.
fn window_image(picture: &image::RgbaImage) -> SharedPixelBuffer<slint::Rgba8Pixel> {
    SharedPixelBuffer::clone_from_slice(picture.as_raw(), picture.width(), picture.height())
}

/// Uno stile dei video in piccolo, fermo. Senza testo a tempo fa vedere il titolo.
fn film_sample(poster: &studio::Poster, style: &Style, mut sung: Vec<studio::Sung>, clip: Option<&studio::Clip>, width: u32) -> Option<image::RgbaImage> {
    if sung.is_empty() && poster.lines.is_empty() && studio::FILMS[style.film].is_words() {
        sung.push(studio::Sung { text: poster.title.clone(), start: poster.at - 2.0, end: poster.at, ..Default::default() });
    }
    let mut film = studio::Film::new(poster, style, sung, clip, Default::default(), poster.at, width);
    let (w, h) = film.size();
    let mut pixels = vec![0; (w * h * 4) as usize];
    film.draw(1.2, &mut pixels, 1);
    image::RgbaImage::from_raw(w, h, pixels)
}

/// La finestra con un brano d'esempio, per le schermate: gli stili sono disegnati davvero.
pub(crate) fn sample(app: &App, poster: &studio::Poster, moving: bool) {
    let p = app.global::<Poster>();
    let style = Style::phrase();
    p.set_style(shown_style(&style, "natale"));
    p.set_moving(moving);
    let verses: Vec<SharedString> = app.global::<Lyrics>().get_verses().iter().filter(|v| !v.gap && !v.text.trim().is_empty()).map(|v| v.text).collect();
    fill(&p, true);
    p.set_from(poster.lines.first().and_then(|l| verses.iter().position(|v| v == l.as_str())).unwrap_or(1) as i32);
    p.set_count(poster.lines.len() as i32);
    p.set_verses(list(verses));
    p.set_has_video(true);
    p.set_length(poster.length);
    p.set_start(poster.at);
    p.set_here(true);
    p.set_swatches(list([poster.tint, [255, 255, 255], [30, 215, 96]].map(swatch).into()));
    let reel = |film: usize, width: u32| film_sample(poster, &Style { film, ..style.clone() }, Vec::new(), None, width);
    for film in [false, true] {
        for i in 0..if film { studio::FILMS.len() } else { studio::PAGES.len() } {
            let picture = if film { reel(i, SAMPLE) } else { poster.draw(&Style { layout: i, ..style.clone() }, SAMPLE) };
            change_kind(&p, film, i, |kind| PosterKind { picture: picture.map(|p| Image::from_rgba8(window_image(&p))).unwrap_or_default(), ready: true, ..kind });
        }
    }
    let boxes = if moving { studio::Film::new(poster, &style, Vec::new(), None, Default::default(), poster.at, SAMPLE).boxes().to_vec() } else { poster.compose(&style, SAMPLE).map(|c| c.1).unwrap_or_default() };
    show_pieces(&p, &boxes, Some(Piece::Words), &style);
    let shown = if moving { reel(style.film, PREVIEW) } else { poster.draw(&style, PREVIEW) };
    p.set_preview(shown.map(|p| Image::from_rgba8(window_image(&p))).unwrap_or_default());
}

/// I pezzi dell'anteprima e quello che si sta regolando.
fn show_pieces(p: &Poster, boxes: &[Placed], held: Option<Piece>, style: &Style) {
    let row = boxes.iter().position(|b| Some(b.piece) == held);
    p.set_pieces(list(boxes.iter().map(|b| tr(studio::PIECES[b.piece as usize]).into()).collect()));
    p.set_held(row.map_or(-1, |r| r as i32));
    if let Some(row) = row {
        show_held(p, &boxes[row]);
        let (from, to, size) = match boxes[row].piece {
            Piece::Words => (0.5, 1.6, style.text),
            Piece::Sign => (0.6, 1.8, style.mark),
            piece => (0.4, 2.0, style.spots[piece as usize].size),
        };
        p.set_held_from(from);
        p.set_held_to(to);
        p.set_held_size(size);
    }
}

fn show_held(p: &Poster, b: &Placed) {
    p.set_held_x(b.x - b.w / 2.0);
    p.set_held_y(b.y - b.h / 2.0);
    p.set_held_w(b.w);
    p.set_held_h(b.h);
}

impl Engine {
    /// La finestra per condividere una cosa qualunque.
    pub(super) fn share(self: &Rc<Self>, item: &Item, address: String) {
        self.start_sharing(&item.song, address, false);
        self.ui(|app| app.global::<Nav>().set_dialog(Dialog::Share));
        if item.kind == Kind::Song {
            let turn = self.sharing.borrow().turn;
            self.sharing.borrow_mut().waiting = true;
            self.ui(|app| app.global::<Poster>().set_finding(true));
            // Il testo di solito arriva subito; se no si comincia dalla copertina.
            work(
                || std::thread::sleep(Duration::from_secs(3)),
                move |e, ()| {
                    if e.sharing.borrow().turn == turn && std::mem::take(&mut e.sharing.borrow_mut().waiting) {
                        e.poster_changed();
                    }
                },
            );
            self.with_song(&item.song, move |e, song| {
                if e.sharing.borrow().turn == turn {
                    e.film_of(song);
                }
            });
        }
    }

    /// Una scheda del racconto dell'anno: si sceglie solo se verticale o quadrata.
    pub(super) fn share_picture(&self, still: crate::story::Still, title: String) {
        let turn = self.sharing.borrow().turn.wrapping_add(1);
        self.sharing.replace(Sharing { title, still: Some(still), turn, ..Default::default() });
        self.ui(|app| {
            let p = app.global::<Poster>();
            p.set_fixed(true);
            p.set_has_video(false);
            p.set_moving(false);
            p.set_style(PosterStyle { format: 1, ..p.get_style() });
            p.set_address("".into());
            p.set_phone("".into());
            p.set_preview(Default::default());
            p.set_busy(true);
            app.global::<Nav>().set_dialog(Dialog::Share);
        });
        self.draw_poster();
    }

    fn share_words(self: &Rc<Self>) {
        let Some(app) = self.app.upgrade() else { return };
        let song = app.global::<Player>().get_song();
        let address = if song.id.is_empty() || song.id.starts_with("local_") { String::new() } else { self.song_address(&song.id) };
        self.start_sharing(&song, address, true);
        let playing = self.state.borrow().song.clone();
        match playing.filter(|s| s.id == song.id.as_str()) {
            Some(playing) => self.film_of(playing),
            None => self.look_for_words(),
        }
    }

    fn start_sharing(self: &Rc<Self>, song: &Song, address: String, words: bool) {
        let turn = self.sharing.borrow().turn.wrapping_add(1);
        self.sharing.replace(Sharing {
            title: song.title.to_string(),
            artist: song.artist.to_string(),
            address: address.clone(),
            words,
            tint: bytes(song.tint),
            turn,
            ..Default::default()
        });
        let mut style = if words { self.saved.borrow().phrase.clone() } else { self.saved.borrow().poster.clone() };
        style.words = words;
        let icon = self.saved.borrow().choices.phone.icon.clone();
        self.ui(|app| {
            let p = app.global::<Poster>();
            p.set_moving(false);
            p.set_verses(Default::default());
            p.set_finding(false);
            p.set_style(shown_style(&style, &icon));
            fill(&p, words);
            p.set_pieces(Default::default());
            p.set_held(-1);
            p.set_fixed(false);
            p.set_has_video(false);
            p.set_making(false);
            p.set_group(if words { 0 } else { 1 });
            p.set_sending(false);
            p.set_length(0.0);
            p.set_note("".into());
            p.set_address(address.into());
            p.set_phone("".into());
            p.set_preview(Default::default());
            p.set_busy(true);
        });
        self.show_swatches();
        let (dir, url) = (self.covers.borrow().folder(), song.art.to_string());
        if url.is_empty() {
            return self.poster_changed();
        }
        work(
            move || crate::covers::picture(&dir, &url),
            move |e, found| {
                if e.sharing.borrow().turn != turn {
                    return;
                }
                if let Some((picture, tint)) = found {
                    let mut s = e.sharing.borrow_mut();
                    s.cover = Some(Arc::new(picture));
                    s.tint = tint;
                    s.samples = None;
                }
                e.show_swatches();
                e.poster_changed();
            },
        );
    }

    /// I colori della copertina e qualcuno sempre buono.
    fn show_swatches(&self) {
        let s = self.sharing.borrow();
        let turned = |by: usize| std::array::from_fn(|i| s.tint[(i + by) % 3]);
        let lighter = s.tint.map(|v| v + (255 - v) / 2);
        let own = [s.tint, lighter, s.tint.map(|v| v / 2), s.tint.map(|v| v / 4), turned(1), turned(2)];
        let fixed = [[255, 255, 255], [245, 240, 230], [18, 18, 18], [0, 0, 0], [103, 80, 164], [214, 41, 118], [255, 112, 67], [255, 202, 40], [30, 215, 96], [0, 188, 212], [41, 98, 255]];
        let mut all: Vec<[u8; 3]> = Vec::new();
        for c in own.into_iter().chain(fixed) {
            if !all.contains(&c) {
                all.push(c);
            }
        }
        self.ui(|app| app.global::<Poster>().set_swatches(list(all.into_iter().map(swatch).collect())));
    }

    /// Di che cosa si parla e come lo si vuole vedere.
    pub(super) fn poster(&self) -> Option<(studio::Poster, Style)> {
        let app = self.app.upgrade()?;
        let p = app.global::<Poster>();
        let (s, saved) = (self.sharing.borrow(), self.saved.borrow());
        let lines = self.shared_lines();
        let poster = studio::Poster {
            lines,
            title: short_title(&s.title, &s.artist).to_owned(),
            artist: s.artist.clone(),
            cover: s.cover.clone(),
            tint: s.tint,
            font: saved.choices.font.clone(),
            icon: saved.choices.phone.icon.clone(),
            address: s.address.clone(),
            at: p.get_start(),
            length: p.get_length(),
        };
        let mut style = style_of(&p.get_style());
        // Finché non se ne sceglie un'altra vale quella dell'app, anche se poi la si cambia.
        if saved.poster.icon_name.is_empty() && style.icon_name == saved.choices.phone.icon {
            style.icon_name.clear();
        }
        style.spots = s.spots;
        Some((poster, style))
    }

    pub(super) fn is_film(&self) -> bool {
        self.app.upgrade().is_some_and(|app| app.global::<Poster>().get_moving())
    }

    /// Una scelta diversa, o è arrivato un pezzo: si ridisegna ciò che si guarda.
    pub(super) fn poster_changed(self: &Rc<Self>) {
        if self.sharing.borrow().waiting {
            return;
        }
        self.draw_samples();
        if self.is_film() { self.show_film() } else { self.draw_poster() }
    }

    /// Gli stili in piccolo, uno alla volta. Se intanto cambia qualcosa si ricomincia.
    fn draw_samples(&self) {
        if self.sharing.borrow().still.is_some() {
            return;
        }
        let Some((poster, style)) = self.poster() else { return };
        let moving = self.is_film();
        // Ciò che non cambia le miniature, o che ognuna ha di suo.
        let style = Style { spots: Default::default(), ..style };
        let effect = if moving { style.effect } else { 0 };
        let key = Style { layout: 0, film: 0, seconds: 0.0, strength: 1.0, sharp: false, effect, ..style.clone() };
        let picked = self.picked_lines();
        let mut s = self.sharing.borrow_mut();
        let first = s.samples.is_none();
        if s.samples.as_ref() == Some(&(moving, key.clone(), picked)) {
            return;
        }
        s.samples = Some((moving, key, picked));
        let turn = s.drawer.0.fetch_add(1, Relaxed) + 1;
        let latest = s.drawer.0.clone();
        let clip = s.reel.clip();
        drop(s);
        let sung = self.sung_lines(poster.at, style.seconds);
        std::thread::spawn(move || {
            #[cfg(target_os = "android")]
            crate::phone::step_aside();
            if !first {
                // Mentre si trascina un cursore non serve.
                std::thread::sleep(Duration::from_millis(350));
            }
            for i in 0..if moving { studio::FILMS.len() } else { studio::PAGES.len() } {
                if latest.load(Relaxed) != turn {
                    return;
                }
                let picture = if moving {
                    film_sample(&poster, &Style { film: i, strength: 1.0, ..style.clone() }, sung.clone(), clip.as_ref(), SAMPLE)
                } else {
                    poster.draw(&Style { layout: i, ..style.clone() }, SAMPLE)
                };
                let Some(picture) = picture.map(|p| window_image(&p)) else { continue };
                let latest = latest.clone();
                on_screen(move |e| {
                    if latest.load(Relaxed) != turn {
                        return;
                    }
                    e.ui(|app| {
                        let p = app.global::<Poster>();
                        change_kind(&p, moving, i, |kind| PosterKind { picture: Image::from_rgba8(picture), ..kind });
                    });
                });
            }
        });
    }

    /// Le miniature vanno rifatte: è arrivato il filmato o il testo.
    pub(super) fn forget_samples(&self) {
        self.sharing.borrow_mut().samples = None;
    }

    /// Chi disegna l'immagine com'è scelta adesso, largo quanto gli si chiede.
    fn drawer(&self) -> Option<Box<dyn Fn(u32) -> Option<(image::RgbaImage, Vec<Placed>)> + Send>> {
        if let Some(still) = self.sharing.borrow().still.clone() {
            let story = self.app.upgrade()?.global::<Poster>().get_style().format == 1;
            return Some(Box::new(move |width| still(story, width).map(|p| (p, Vec::new()))));
        }
        let (poster, style) = self.poster()?;
        Some(Box::new(move |width| poster.compose(&style, width)))
    }

    /// Dalla quale e quante righe si mandano.
    pub(super) fn picked_lines(&self) -> (usize, usize) {
        let Some(app) = self.app.upgrade() else { return (0, 0) };
        let p = app.global::<Poster>();
        (p.get_from().max(0) as usize, p.get_count().max(1) as usize)
    }

    fn shared_lines(&self) -> Vec<String> {
        let (from, count) = self.picked_lines();
        self.sharing.borrow().text.iter().skip(from).take(count).cloned().collect()
    }

    /// Il testo del brano, coi tempi se ci sono. Da adesso la protagonista è la frase.
    pub(super) fn words_arrived(self: &Rc<Self>, turn: u32, lines: Vec<String>, sung: Vec<studio::Sung>) {
        let Some(app) = self.app.upgrade() else { return };
        if self.sharing.borrow().turn != turn {
            return;
        }
        let here = self.position().ms as f32 / 1000.0;
        let (p, lyrics) = (app.global::<Poster>(), app.global::<Lyrics>());
        let mut s = self.sharing.borrow_mut();
        s.waiting = false;
        p.set_finding(false);
        let (from, count) = if s.words {
            // La riga scelta nella pagina del testo. Lo stesso verso può tornare: vale quello più vicino.
            let at = lyrics.get_from().max(0) as usize;
            let text = lyrics.get_verses().row_data(at).map(|v| v.text.trim().to_owned()).unwrap_or_default();
            (lines.iter().enumerate().filter(|(_, l)| **l == text).min_by_key(|(i, _)| i.abs_diff(at)).map_or(0, |(i, _)| i), 2)
        } else if p.get_here() && !sung.is_empty() {
            (sung.iter().rposition(|l| l.start <= here + 0.3).unwrap_or(0), 2)
        } else {
            (chorus(&lines), 2)
        };
        let any = !lines.is_empty();
        s.reel.sung = Some(sung);
        s.text = lines.clone();
        s.samples = None;
        s.picked = (from, count.min(lines.len().max(1)));
        let switch = any && !s.words && !s.touched;
        s.words |= switch;
        drop(s);
        p.set_from(from as i32);
        p.set_count(count.min(lines.len().max(1)) as i32);
        p.set_verses(list(lines.into_iter().map(Into::into).collect()));
        if switch {
            let saved = self.saved.borrow();
            p.set_style(shown_style(&Style { words: true, ..saved.phrase.clone() }, &saved.choices.phone.icon));
            p.set_group(0);
        } else if !any && p.get_group() == 0 {
            p.set_group(1);
        }
        fill(&p, any);
        self.choices_changed();
        self.sharing.borrow_mut().touched = false;
        self.aim_film();
        self.show_parts();
        self.poster_changed();
    }

    /// Ciò che va d'accordo con le scelte nuove: un altro stile ha altri posti, e una frase vuole uno stile che la mostri.
    fn choices_changed(&self) {
        let Some(app) = self.app.upgrade() else { return };
        let p = app.global::<Poster>();
        let (mut style, moving, picked) = (p.get_style(), p.get_moving(), self.picked_lines());
        let mut s = self.sharing.borrow_mut();
        s.touched = true;
        s.waiting = false;
        let again = std::mem::replace(&mut s.picked, picked) != picked;
        let blind = |layout: i32| studio::PAGES.get(layout.max(0) as usize).is_some_and(|l| l.family == Family::Cover);
        if again && !s.text.is_empty() {
            style.words = true;
            if !moving && blind(style.layout) {
                style.layout = Style::phrase().layout as i32;
            }
        }
        let worn = (style.layout as usize, style.film as usize, moving);
        if std::mem::replace(&mut s.worn, worn) != worn {
            s.spots = Default::default();
            s.held = None;
        }
        drop(s);
        p.set_style(style);
        show_kind(&p);
    }

    /// L'anteprima è disegnata: si sa dov'è ogni pezzo.
    pub(super) fn pieces_arrived(&self, moving: bool, boxes: Vec<Placed>) {
        if self.is_film() != moving {
            return;
        }
        let mut s = self.sharing.borrow_mut();
        if s.pulled.is_some() {
            // Il dito è già più avanti.
            return;
        }
        s.boxes = boxes;
        drop(s);
        self.show_held_piece();
    }

    fn show_held_piece(&self) {
        let Some((_, style)) = self.poster() else { return };
        let s = self.sharing.borrow();
        self.ui(|app| show_pieces(&app.global::<Poster>(), &s.boxes, s.held, &style));
    }

    fn hold_piece(&self, piece: Option<Piece>) {
        self.sharing.borrow_mut().held = piece;
        self.show_held_piece();
    }

    /// Il dito si appoggia sull'anteprima: prende il pezzo più piccolo che ha sotto.
    fn grab_piece(&self, x: f32, y: f32) {
        let edge = 0.02;
        let under = |b: &&Placed| (b.x - x).abs() <= b.w / 2.0 + edge && (b.y - y).abs() <= b.h / 2.0 + edge;
        let found = self.sharing.borrow().boxes.iter().filter(under).min_by(|a, b| (a.w * a.h).total_cmp(&(b.w * b.h))).copied();
        self.sharing.borrow_mut().pulled = found;
        self.hold_piece(found.map(|b| b.piece));
    }

    /// `x` e `y` sono la strada fatta dal dito, in parti dell'anteprima.
    fn pull_piece(self: &Rc<Self>, x: f32, y: f32) {
        let Some(placed) = self.sharing.borrow().pulled else { return };
        let Some((_, mut style)) = self.poster() else { return };
        // Vicino al centro ci va da sé.
        let near = |v: f32| if (v - 0.5).abs() < 0.018 { 0.5 } else { v };
        let to = (near(placed.x + x), near(placed.y + y));
        let spot = studio::spot_for(&style, &placed, to);
        style.spots[placed.piece as usize] = spot;
        let at = studio::resting(&style, &placed);
        self.sharing.borrow_mut().spots[placed.piece as usize] = spot;
        self.ui(|app| {
            let p = app.global::<Poster>();
            show_held(&p, &Placed { x: at.0, y: at.1, ..placed });
            p.set_middle_x((at.0 - 0.5).abs() < 0.001);
            p.set_middle_y((at.1 - 0.5).abs() < 0.001);
        });
        self.poster_changed();
    }

    fn drop_piece(self: &Rc<Self>) {
        let held = self.sharing.borrow_mut().pulled.take().is_some();
        self.ui(|app| {
            let p = app.global::<Poster>();
            p.set_middle_x(false);
            p.set_middle_y(false);
            if held {
                p.set_group(2);
            }
        });
        if held {
            self.poster_changed();
        }
    }

    fn set_spot(self: &Rc<Self>, change: impl FnOnce(Spot) -> Spot) {
        let Some(piece) = self.sharing.borrow().held else { return };
        {
            let spot = &mut self.sharing.borrow_mut().spots[piece as usize];
            *spot = change(*spot);
        }
        self.poster_changed();
    }

    fn resize_piece(self: &Rc<Self>, size: f32) {
        let held = self.sharing.borrow().held;
        self.ui(|app| {
            let p = app.global::<Poster>();
            p.set_held_size(size);
            // Parole e firma hanno la grandezza tra le scelte che si ricordano.
            match held {
                Some(Piece::Words) => p.set_style(PosterStyle { text: size, ..p.get_style() }),
                Some(Piece::Sign) => p.set_style(PosterStyle { mark: size, ..p.get_style() }),
                _ => {}
            }
        });
        match held {
            Some(Piece::Words | Piece::Sign) => {
                self.keep_poster();
                self.poster_changed();
            }
            _ => self.set_spot(|spot| Spot { size, ..spot }),
        }
    }

    /// Rimette il pezzo dove lo vuole lo stile, o tutti.
    fn put_back(self: &Rc<Self>, all: bool) {
        let mut s = self.sharing.borrow_mut();
        match s.held {
            Some(piece) if !all => s.spots[piece as usize] = Spot::default(),
            _ => s.spots = Default::default(),
        }
        drop(s);
        self.poster_changed();
    }

    fn keep_poster(&self) {
        if self.sharing.borrow().still.is_some() {
            return;
        }
        if let Some((_, style)) = self.poster() {
            // I posti valgono per questa volta: con un'altra frase non tornerebbero.
            let style = Style { spots: Default::default(), ..style };
            let words = self.sharing.borrow().words;
            let mut saved = self.saved.borrow_mut();
            *if words { &mut saved.phrase } else { &mut saved.poster } = style;
            drop(saved);
            self.apply_soon(600);
        }
    }

    /// Ridisegna l'anteprima. Se se ne sta già facendo una, aspetta che finisca.
    fn draw_poster(&self) {
        self.stop_reel();
        if let Some(again) = &mut self.sharing.borrow_mut().drawing {
            *again = true;
            return;
        }
        let Some(draw) = self.drawer() else { return };
        let turn = self.sharing.borrow().turn;
        self.sharing.borrow_mut().drawing = Some(false);
        let real = self.sharing.borrow().phone.is_some();
        work(
            move || (draw(PREVIEW), real.then(|| draw(REAL)).flatten().map(|p| png(&p.0))),
            move |e, (picture, full)| {
                if e.sharing.borrow().turn != turn {
                    return;
                }
                let again = e.sharing.borrow_mut().drawing.take() == Some(true);
                if let Some((picture, boxes)) = picture {
                    e.pieces_arrived(false, boxes);
                    e.ui(|app| {
                        let p = app.global::<Poster>();
                        // Intanto si può essere passati al video.
                        if !p.get_moving() {
                            p.set_preview(Image::from_rgba8(window_image(&picture)));
                            p.set_busy(false);
                        }
                    });
                }
                if let (Some(full), Some(phone)) = (full, &e.sharing.borrow().phone) {
                    *phone.gift.lock().unwrap() = Gift { data: full, film: false };
                }
                if again {
                    e.draw_poster();
                }
            },
        );
    }

    /// Disegna l'immagine vera e la consegna.
    fn real_poster(&self, done: impl FnOnce(&Rc<Engine>, image::RgbaImage) + Send + 'static) {
        let Some(draw) = self.drawer() else { return };
        work(
            move || draw(REAL),
            |e, picture| match picture {
                Some((picture, _)) => done(e, picture),
                None => e.toast(tr("Couldn't make the image")),
            },
        );
    }

    fn save_poster(&self) {
        let name = format!("{}.png", kalulu_files::disk_name(&self.sharing.borrow().title));
        self.real_poster(move |_, picture| {
            work(
                move || {
                    let path = crate::FileDialog::new().set_title(tr("Save the image")).set_file_name(name).save_file()?;
                    Some(std::fs::write(&path, png(&picture)).map_err(|e| e.to_string()).and_then(|()| crate::deliver(&path)))
                },
                |e, saved| match saved {
                    Some(Ok(())) => e.toast(tr("Image saved")),
                    Some(Err(why)) => e.toast(&trf!("Couldn't save it: {why}", why = why)),
                    None => {}
                },
            );
        });
    }

    fn copy_poster(&self, text: &'static str) {
        self.real_poster(move |_, picture| {
            work(
                move || copy_picture(&png(&picture)),
                move |e, copied| {
                    let failed = if cfg!(windows) { tr("Another program is using the clipboard: try again, or save it") } else { tr("Copying images needs wl-copy or xclip: you can save it meanwhile") };
                    e.toast(if copied { text } else { failed });
                },
            );
        });
    }

    /// Le parole, o il nome del brano; con il collegamento se serve.
    fn share_text(&self, link: bool) -> String {
        let s = self.sharing.borrow();
        let name = if s.artist.is_empty() { s.title.clone() } else { format!("{} · {}", s.title, s.artist) };
        let mut text = if s.words && !s.text.is_empty() { format!("{}\n\n{name}", self.shared_lines().join("\n")) } else { name };
        if link && !s.address.is_empty() {
            text = format!("{text}\n{}", s.address);
        }
        text
    }

    fn send_to(&self, to: i32) {
        let address = destination(to, &self.share_text(false), &self.sharing.borrow().address);
        if to == 0 {
            // Instagram non accetta immagini da fuori: si copia e la si incolla nel nuovo post.
            self.copy_poster(tr("Image copied: paste it into the new post"));
        }
        if !open_outside(&address) {
            self.copy(&self.share_text(true), tr("Couldn't open the browser: text copied"));
        }
    }

    fn to_phone(&self) {
        let turn = self.sharing.borrow().turn;
        self.real_poster(move |e, picture| {
            if e.sharing.borrow().turn != turn {
                return;
            }
            #[cfg(target_os = "android")]
            if crate::phone::give_picture("share-file", &png(&picture)) {
                return;
            }
            e.pass_to_phone(Gift { data: png(&picture), film: false });
        });
    }

    /// Apre il passaggio nella rete di casa e mostra il codice da inquadrare.
    pub(super) fn pass_to_phone(&self, gift: Gift) {
        let Some(ip) = own_address() else { return self.toast(tr("The computer isn't on a network: save it and send it to your phone")) };
        match open_phone(ip, gift) {
            Ok((address, phone)) => {
                self.sharing.borrow_mut().phone = Some(phone);
                self.ui(|app| {
                    let p = app.global::<Poster>();
                    p.set_code(code(&address).unwrap_or_default());
                    p.set_phone(address.into());
                    p.set_sending(true);
                });
            }
            Err(why) => self.toast(&trf!("Couldn't start the transfer to your phone: {why}", why = why)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_gets_text_and_link() {
        for to in 1..8 {
            let address = destination(to, "Però & così", "https://song.link/y/abc");
            assert!(address.contains("https%3A%2F%2Fsong.link%2Fy%2Fabc"), "{address}");
            assert!(to == 4 || address.contains("Per%C3%B2%20%26%20cos%C3%AC"), "{address}");
        }
        assert_eq!(destination(0, "a", "b"), "https://www.instagram.com/");
    }

    #[test]
    fn the_phone_sees_only_the_picture() {
        let (address, phone) = open_phone(Ipv4Addr::LOCALHOST.into(), Gift { data: b"immagine".to_vec(), film: false }).unwrap();
        let get = |url: &str| ureq::get(url).call().ok().and_then(|mut a| a.body_mut().read_to_vec().ok());
        assert!(String::from_utf8(get(&address).unwrap()).unwrap().contains("immagine.png"));
        assert_eq!(get(&format!("{address}immagine.png")).unwrap(), b"immagine");
        phone.gift.lock().unwrap().data = b"altra".to_vec();
        assert_eq!(get(&format!("{address}immagine.png")).unwrap(), b"altra");
        let host = address.rsplit_once('/').unwrap().0.rsplit_once('/').unwrap().0;
        assert!(get(&format!("{host}/")).is_none() && get(&format!("{address}../etc/passwd")).is_none());
    }

    #[test]
    fn the_phone_reads_a_video_in_parts() {
        let (address, _phone) = open_phone(Ipv4Addr::LOCALHOST.into(), Gift { data: b"0123456789".to_vec(), film: true }).unwrap();
        let get = |wanted: &str| {
            let mut a = ureq::get(format!("{address}video.mp4")).header("Range", wanted).call().unwrap();
            (a.status().as_u16(), a.headers().get("content-range").map(|v| v.to_str().unwrap().to_owned()), a.body_mut().read_to_string().unwrap())
        };
        assert_eq!(get("bytes=0-1"), (206, Some("bytes 0-1/10".into()), "01".into()));
        assert_eq!(get("bytes=7-"), (206, Some("bytes 7-9/10".into()), "789".into()));
        assert_eq!(get("bytes=-3").2, "789");
        assert_eq!(get("bytes=5-900").2, "56789");
        assert_eq!(get("bytes=40-"), (200, None, "0123456789".into()));
        assert!(ureq::get(format!("{address}immagine.png")).call().is_err());
    }

    #[test]
    fn the_choices_come_back_the_same() {
        let style = Style { format: 2, layout: 7, seed: "1787e0".into(), icon_name: "kappa".into(), film: 6, seconds: 22.0, code: true, ..Default::default() };
        assert_eq!(style_of(&shown_style(&style, "natale")), style);
    }

    #[test]
    fn the_chorus_is_what_comes_back() {
        let lines: Vec<String> = ["uno", "due", "torna qui", "da me", "tre", "Torna qui", "da me", "fine"].map(Into::into).into();
        assert_eq!(chorus(&lines), 2);
        assert_eq!(chorus(&lines[..4]), 1);
        assert_eq!(chorus(&[]), 0);
    }

    #[test]
    fn guests_are_named_once() {
        assert_eq!(short_title("Get Lucky (feat. Pharrell Williams)", "Daft Punk, Pharrell Williams"), "Get Lucky");
        assert_eq!(short_title("Get Lucky (feat. Pharrell Williams)", "Daft Punk"), "Get Lucky (feat. Pharrell Williams)");
        assert_eq!(short_title("Lights", "A, B"), "Lights");
    }

    #[test]
    fn the_code_has_a_white_edge() {
        let image = code("http://192.168.1.2:4000/abc/").unwrap();
        let pixels = image.to_rgb8().unwrap();
        assert!(pixels.width() > 24 && pixels.as_slice()[0].r == 255);
        assert_eq!(pixels.as_slice()[2 * pixels.width() as usize + 2].r, 0);
    }
}
