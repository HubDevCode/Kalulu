//! Condividere: l'immagine da mandare, i posti dove mandarla e il passaggio al telefono.

use super::*;
use crate::poster::{self, Style};
use slint::{Image, Rgb8Pixel, SharedPixelBuffer};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
#[cfg(not(target_os = "android"))]
use std::process::{Command, Stdio};

/// Larghezza dell'anteprima e dell'immagine vera.
const PREVIEW: u32 = 420;
const REAL: u32 = 1080;
/// Quanto resta aperto il passaggio al telefono.
const OPEN_FOR: Duration = Duration::from_secs(600);

/// Che cosa si sta condividendo.
#[derive(Default)]
pub(super) struct Sharing {
    title: String,
    artist: String,
    address: String,
    words: bool,
    cover: Option<Arc<image::RgbImage>>,
    /// Una scheda del racconto dell'anno, che si disegna da sola.
    still: Option<crate::story::Still>,
    tint: [u8; 3],
    shade: [u8; 3],
    /// Si sta disegnando; vero dentro se intanto è cambiato qualcosa.
    drawing: Option<bool>,
    /// Cambia a ogni apertura: ciò che arriva tardi non conta più.
    turn: u32,
    /// Il passaggio al telefono, se aperto.
    phone: Option<Phone>,
}

struct Phone {
    stop: Arc<AtomicBool>,
    picture: Arc<Mutex<Vec<u8>>>,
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
            e.keep_poster();
            e.draw_poster();
        })
    });
    p.on_save(|| with(|e| e.save_poster()));
    p.on_copy_image(|| with(|e| e.copy_poster("Immagine copiata")));
    p.on_copy_text(|| with(|e| e.copy(&e.share_text(false), "Parole copiate")));
    p.on_copy_link(|| with(|e| e.copy(&e.sharing.borrow().address, "Collegamento copiato")));
    p.on_send(|to| with(|e| e.send_to(to)));
    p.on_to_phone(|| with(|e| e.to_phone()));
    p.on_closed(|| with(|e| e.sharing.borrow_mut().phone = None));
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
    #[cfg(not(target_os = "android"))]
    launch(address)
}

#[cfg(not(target_os = "android"))]
fn launch(address: &str) -> bool {
    let mut command = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        let mut c = Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        Command::new("xdg-open")
    };
    match command.arg(address).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
            true
        }
        Err(_) => false,
    }
}

/// Mette un'immagine negli appunti, con lo strumento che c'è.
#[cfg(target_os = "android")]
fn copy_picture(png: &[u8]) -> bool {
    crate::phone::give_picture("copy-picture", png)
}

/// Mette un'immagine negli appunti, con lo strumento che c'è.
#[cfg(not(target_os = "android"))]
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
<style>body{margin:0;background:#141218;color:#e6e0e9;font:16px sans-serif;text-align:center}img{max-width:92vw;max-height:76vh;border-radius:20px;margin:20px auto 12px;display:block}\
a{display:inline-block;margin:8px;padding:14px 26px;border-radius:28px;background:#d0bcff;color:#381e72;font-weight:700;text-decoration:none}</style>\
<img src='immagine.png' alt='Da condividere'><a href='immagine.png' download='kalulu.png'>Salva l'immagine</a><p>Poi scegli l'immagine dalla galleria quando crei la storia.</p>";

fn answer(stream: TcpStream, key: &str, picture: &Mutex<Vec<u8>>) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(20)))?;
    let mut line = String::new();
    BufReader::new((&stream).take(4096)).read_line(&mut line)?;
    let path = line.strip_prefix("GET ").and_then(|l| l.split(' ').next()).unwrap_or_default();
    let (status, kind, body) = match path.strip_prefix('/').and_then(|p| p.strip_prefix(key)) {
        Some("/") => ("200 OK", "text/html; charset=utf-8", PAGE.as_bytes().to_vec()),
        Some("/immagine.png") => ("200 OK", "image/png", picture.lock().unwrap().clone()),
        _ => ("404 Not Found", "text/plain", Vec::new()),
    };
    let mut out = &stream;
    write!(out, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len())?;
    out.write_all(&body)
}

/// Apre il passaggio: dà l'indirizzo da inquadrare.
fn open_phone(ip: IpAddr, picture: Vec<u8>) -> std::io::Result<(String, Phone)> {
    let listener = TcpListener::bind(SocketAddr::new(ip, 0))?;
    listener.set_nonblocking(true)?;
    let key = secret();
    let address = format!("http://{}/{key}/", listener.local_addr()?);
    let phone = Phone { stop: Default::default(), picture: Arc::new(Mutex::new(picture)) };
    let (stop, picture) = (phone.stop.clone(), phone.picture.clone());
    std::thread::spawn(move || {
        let end = Instant::now() + OPEN_FOR;
        while !stop.load(Relaxed) && Instant::now() < end {
            match listener.accept() {
                Ok((stream, _)) => {
                    let (key, picture) = (key.clone(), picture.clone());
                    std::thread::spawn(move || stream.set_nonblocking(false).and_then(|()| answer(stream, &key, &picture)));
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

fn style_of(p: &Poster) -> Style {
    let color = |c: slint::SharedString| poster::parse(&c).map(|_| c.trim_start_matches('#').to_lowercase()).unwrap_or_default();
    Style {
        story: p.get_story(),
        layout: p.get_layout().max(0) as usize,
        back: p.get_back().max(0) as usize,
        back_color: color(p.get_back_color()),
        ink: color(p.get_ink()),
        second: color(p.get_second()),
        align: p.get_align().clamp(0, 2) as u8,
        text: p.get_text(),
        size: p.get_size(),
        logo: p.get_logo(),
        cover: p.get_cover(),
    }
}

impl Engine {
    /// La finestra per condividere una cosa qualunque.
    pub(super) fn share(&self, item: &Item, address: String) {
        self.start_sharing(&item.song, address, false);
        self.ui(|app| app.global::<Nav>().set_dialog(Dialog::Share));
    }

    /// Una scheda del racconto dell'anno: si sceglie solo se verticale o quadrata.
    pub(super) fn share_picture(&self, still: crate::story::Still, title: String) {
        let turn = self.sharing.borrow().turn.wrapping_add(1);
        self.sharing.replace(Sharing { title, still: Some(still), turn, ..Default::default() });
        self.ui(|app| {
            let p = app.global::<Poster>();
            p.set_fixed(true);
            p.set_story(true);
            p.set_address("".into());
            p.set_phone("".into());
            p.set_preview(Default::default());
            p.set_busy(true);
            app.global::<Nav>().set_dialog(Dialog::Share);
        });
        self.draw_poster();
    }

    fn share_words(&self) {
        let Some(app) = self.app.upgrade() else { return };
        let song = app.global::<Player>().get_song();
        let address = if song.id.is_empty() || song.id.starts_with("local_") { String::new() } else { self.song_address(&song.id) };
        self.start_sharing(&song, address, true);
    }

    fn start_sharing(&self, song: &Song, address: String, words: bool) {
        let turn = self.sharing.borrow().turn.wrapping_add(1);
        self.sharing.replace(Sharing {
            title: song.title.to_string(),
            artist: song.artist.to_string(),
            address: address.clone(),
            words,
            tint: bytes(song.tint),
            shade: bytes(song.shade),
            turn,
            ..Default::default()
        });
        let style = self.saved.borrow().poster.clone();
        self.ui(|app| {
            let p = app.global::<Poster>();
            p.set_fixed(false);
            p.set_story(style.story);
            p.set_layout(style.layout as i32);
            p.set_back(style.back as i32);
            p.set_back_color(style.back_color.into());
            p.set_ink(style.ink.into());
            p.set_second(style.second.into());
            p.set_align(style.align.into());
            p.set_text(style.text);
            p.set_size(style.size);
            p.set_logo(style.logo);
            p.set_cover(style.cover);
            p.set_address(address.into());
            p.set_phone("".into());
            p.set_preview(Default::default());
            p.set_busy(true);
        });
        self.show_swatches();
        let (dir, url) = (self.covers.borrow().folder(), song.art.to_string());
        if url.is_empty() {
            return self.draw_poster();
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
                    s.shade = tint.map(|v| v / 4);
                }
                e.show_swatches();
                e.draw_poster();
            },
        );
    }

    /// I colori della copertina e qualcuno sempre buono.
    fn show_swatches(&self) {
        let s = self.sharing.borrow();
        let turned = |by: usize| std::array::from_fn(|i| s.tint[(i + by) % 3]);
        let lighter = s.tint.map(|v| v + (255 - v) / 2);
        let own = [s.tint, lighter, s.tint.map(|v| v / 2), s.shade, turned(1), turned(2)];
        let fixed = [[255, 255, 255], [245, 240, 230], [18, 18, 18], [0, 0, 0], [103, 80, 164], [214, 41, 118], [255, 112, 67], [255, 202, 40], [30, 215, 96], [0, 188, 212], [41, 98, 255]];
        let mut all: Vec<[u8; 3]> = Vec::new();
        for c in own.into_iter().chain(fixed) {
            if !all.contains(&c) {
                all.push(c);
            }
        }
        let swatch = |[r, g, b]: [u8; 3]| {
            let ink = Color::from_rgb_u8(r, g, b);
            Swatch { ink, code: poster::code(ink).into() }
        };
        self.ui(|app| app.global::<Poster>().set_swatches(list(all.into_iter().map(swatch).collect())));
    }

    fn poster(&self) -> Option<(poster::Poster, Style)> {
        let app = self.app.upgrade()?;
        let s = self.sharing.borrow();
        let lines = if s.words { self.shared_lines() } else { Vec::new() };
        let poster = poster::Poster {
            lines,
            title: s.title.clone(),
            artist: s.artist.clone(),
            cover: s.cover.clone(),
            tint: s.tint,
            shade: s.shade,
            font: self.saved.borrow().choices.font.clone(),
        };
        Some((poster, style_of(&app.global::<Poster>())))
    }

    /// Chi disegna l'immagine com'è scelta adesso, largo quanto gli si chiede.
    fn drawer(&self) -> Option<Box<dyn Fn(u32) -> Option<image::RgbaImage> + Send>> {
        if let Some(still) = self.sharing.borrow().still.clone() {
            let story = self.app.upgrade()?.global::<Poster>().get_story();
            return Some(Box::new(move |width| still(story, width)));
        }
        let (poster, style) = self.poster()?;
        Some(Box::new(move |width| poster.draw(&style, width)))
    }

    fn shared_lines(&self) -> Vec<String> {
        let Some(app) = self.app.upgrade() else { return Vec::new() };
        let lyrics = app.global::<Lyrics>();
        let (from, count) = (lyrics.get_from().max(0) as usize, lyrics.get_count().max(0) as usize);
        lyrics.get_verses().iter().skip(from).take(count).map(|v| if v.gap { "♪".into() } else { v.text.to_string() }).filter(|t| !t.trim().is_empty()).collect()
    }

    fn keep_poster(&self) {
        if self.sharing.borrow().still.is_some() {
            return;
        }
        if let Some((_, style)) = self.poster() {
            self.saved.borrow_mut().poster = style;
            self.apply_soon(600);
        }
    }

    /// Ridisegna l'anteprima. Se se ne sta già facendo una, aspetta che finisca.
    fn draw_poster(&self) {
        if let Some(again) = &mut self.sharing.borrow_mut().drawing {
            *again = true;
            return;
        }
        let Some(draw) = self.drawer() else { return };
        let turn = self.sharing.borrow().turn;
        self.sharing.borrow_mut().drawing = Some(false);
        let real = self.sharing.borrow().phone.is_some();
        work(
            move || (draw(PREVIEW), real.then(|| draw(REAL)).flatten().map(|p| png(&p))),
            move |e, (picture, full)| {
                if e.sharing.borrow().turn != turn {
                    return;
                }
                let again = e.sharing.borrow_mut().drawing.take() == Some(true);
                if let Some(picture) = picture {
                    let pixels = SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(picture.as_raw(), picture.width(), picture.height());
                    e.ui(|app| {
                        let p = app.global::<Poster>();
                        p.set_preview(Image::from_rgba8(pixels));
                        p.set_busy(false);
                    });
                }
                if let (Some(full), Some(phone)) = (full, &e.sharing.borrow().phone) {
                    *phone.picture.lock().unwrap() = full;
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
                Some(picture) => done(e, picture),
                None => e.toast("Non riesco a fare l'immagine"),
            },
        );
    }

    fn save_poster(&self) {
        let name = format!("{}.png", self.sharing.borrow().title.replace('/', "-"));
        self.real_poster(move |_, picture| {
            work(
                move || {
                    let path = crate::FileDialog::new().set_title("Salva l'immagine").set_file_name(name).save_file()?;
                    Some(std::fs::write(&path, png(&picture)).map_err(|e| e.to_string()).and_then(|()| crate::deliver(&path)))
                },
                |e, saved| match saved {
                    Some(Ok(())) => e.toast("Immagine salvata"),
                    Some(Err(why)) => e.toast(&format!("Non riesco a salvarla: {why}")),
                    None => {}
                },
            );
        });
    }

    fn copy_poster(&self, text: &'static str) {
        self.real_poster(move |_, picture| {
            work(
                move || copy_picture(&png(&picture)),
                move |e, copied| e.toast(if copied { text } else { "Per copiare le immagini serve wl-copy o xclip: intanto puoi salvarla" }),
            );
        });
    }

    /// Le parole, o il nome del brano; con il collegamento se serve.
    fn share_text(&self, link: bool) -> String {
        let s = self.sharing.borrow();
        let name = if s.artist.is_empty() { s.title.clone() } else { format!("{} · {}", s.title, s.artist) };
        let mut text = if s.words { format!("{}\n\n{name}", self.shared_lines().join("\n")) } else { name };
        if link && !s.address.is_empty() {
            text = format!("{text}\n{}", s.address);
        }
        text
    }

    fn send_to(&self, to: i32) {
        let address = destination(to, &self.share_text(false), &self.sharing.borrow().address);
        if to == 0 {
            // Instagram non accetta immagini da fuori: si copia e la si incolla nel nuovo post.
            self.copy_poster("Immagine copiata: incollala nel nuovo post");
        }
        if !open_outside(&address) {
            self.copy(&self.share_text(true), "Non riesco ad aprire il browser: testo copiato");
        }
    }

    fn to_phone(&self) {
        let turn = self.sharing.borrow().turn;
        self.real_poster(move |e, picture| {
            if e.sharing.borrow().turn != turn {
                return;
            }
            #[cfg(target_os = "android")]
            if crate::phone::give_picture("share-picture", &png(&picture)) {
                return;
            }
            let Some(ip) = own_address() else { return e.toast("Il computer non è in rete: salva l'immagine e mandala al telefono") };
            match open_phone(ip, png(&picture)) {
                Ok((address, phone)) => {
                    e.sharing.borrow_mut().phone = Some(phone);
                    e.ui(|app| {
                        let p = app.global::<Poster>();
                        p.set_code(code(&address).unwrap_or_default());
                        p.set_phone(address.into());
                    });
                }
                Err(why) => e.toast(&format!("Non riesco ad aprire il passaggio al telefono: {why}")),
            }
        });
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
        let (address, phone) = open_phone(Ipv4Addr::LOCALHOST.into(), b"immagine".to_vec()).unwrap();
        let get = |url: &str| ureq::get(url).call().ok().and_then(|mut a| a.body_mut().read_to_vec().ok());
        assert!(String::from_utf8(get(&address).unwrap()).unwrap().contains("immagine.png"));
        assert_eq!(get(&format!("{address}immagine.png")).unwrap(), b"immagine");
        *phone.picture.lock().unwrap() = b"altra".to_vec();
        assert_eq!(get(&format!("{address}immagine.png")).unwrap(), b"altra");
        let host = address.rsplit_once('/').unwrap().0.rsplit_once('/').unwrap().0;
        assert!(get(&format!("{host}/")).is_none() && get(&format!("{address}../etc/passwd")).is_none());
    }

    #[test]
    fn the_code_has_a_white_edge() {
        let image = code("http://192.168.1.2:4000/abc/").unwrap();
        let pixels = image.to_rgb8().unwrap();
        assert!(pixels.width() > 24 && pixels.as_slice()[0].r == 255);
        assert_eq!(pixels.as_slice()[2 * pixels.width() as usize + 2].r, 0);
    }
}
