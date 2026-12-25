//! Il passaggio al telefono: la pagina che offre l'immagine o il video nella rete di casa, e dall'altra parte
//! l'app che lo prende e lo dà alle storie di Instagram.

use super::share::encode;
use super::*;
use kalulu_desktop::Gift as Asked;
use kalulu_lang::tr;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};

/// Quanto resta aperto il passaggio al telefono.
const OPEN_FOR: Duration = Duration::from_secs(600);
/// Il più grande che si prende da un altro Kalulu.
const MOST: u64 = 200 << 20;

pub(super) struct Phone {
    stop: Arc<AtomicBool>,
    pub gift: Arc<Mutex<Gift>>,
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

/// L'indirizzo di questo computer nella rete di casa. Non manda niente: chiede solo da dove uscirebbe.
pub(super) fn own_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    socket.local_addr().ok().map(|a| a.ip()).filter(|ip| !ip.is_unspecified() && !ip.is_loopback())
}

/// Una parola che non si indovina.
fn secret() -> String {
    use std::hash::{BuildHasher, RandomState};
    format!("{:016x}{:016x}", RandomState::new().hash_one(1), RandomState::new().hash_one(2))
}

/// Il sito, che è una pagina sicura: solo da lì il browser del telefono può condividere un file.
const SITE: &str = "https://kalulu.vercel.app";

const LOOK: &str = "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'><meta name=referrer content=no-referrer><title>Kalulu</title>\
<style>body{margin:0;padding:0 20px 28px;background:#141218;color:#e6e0e9;font:16px/1.45 sans-serif;text-align:center}img,video{max-width:100%;max-height:64vh;border-radius:20px;margin:20px auto 12px;display:block}\
a{display:block;max-width:340px;margin:12px auto;padding:16px 26px;border-radius:28px;background:#4a4458;color:#e8def8;font-weight:700;text-decoration:none}a.main{background:#d0bcff;color:#381e72}p{max-width:340px;margin:10px auto;color:#cac4d0}[hidden]{display:none}</style>";

/// La pagina che il telefono apre. Salvare si può sempre; condividere solo dove il telefono lo permette.
fn page(at: SocketAddr, key: &str, film: bool) -> String {
    let (seen, file, name, save) = if film {
        ("<video src='video.mp4' controls playsinline loop></video>", "video.mp4", "kalulu.mp4", tr("Save the video"))
    } else {
        ("<img src='immagine.png' alt=''>", "immagine.png", "kalulu.png", tr("Save the image"))
    };
    let mut page = format!("{LOOK}{seen}");
    // L'app e il sito accettano solo la rete di casa: fuori di lì il tasto non servirebbe.
    if let SocketAddr::V4(at) = at
        && at.ip().is_private()
    {
        let query = Asked { at, key: key.into(), film }.query();
        let site = encode(&format!("{SITE}/condividi/#{query}"));
        let app = format!("intent://share?{query}#Intent;scheme=kalulu;package=dev.kalulu.app;S.browser_fallback_url={site};end").replace('&', "&amp;");
        page += &format!("<a class=main id=share hidden href=\"{app}\">{}</a><p id=where hidden>{}</p>", tr("Share"), tr("To Instagram Stories or any other app."));
    }
    page += &format!("<a href='{file}' download='{name}'>{save}</a><p id=apple hidden>{}</p>", tr("On iPhone the browser won't let this page open Instagram: save it, then add it to your story from the gallery."));
    page + "<script>var u=navigator.userAgent,o=function(i){var e=document.getElementById(i);if(e)e.hidden=false};if(/Android/.test(u)){o('share');o('where')}else if(/iPhone|iPad|iPod/.test(u)||/Macintosh/.test(u)&&navigator.maxTouchPoints>1)o('apple')</script>"
}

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

fn answer(stream: TcpStream, at: SocketAddr, key: &str, gift: &Mutex<Gift>) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(20)))?;
    let mut lines = BufReader::new((&stream).take(8192)).lines();
    let line = lines.next().transpose()?.unwrap_or_default();
    let asked: Vec<String> = lines.map_while(Result::ok).take_while(|l| !l.is_empty()).collect();
    // Prima di leggere, il browser può chiedere se il sito ha il permesso.
    let (asking, wanted) = match line.strip_prefix("OPTIONS ") {
        Some(rest) => (true, Some(rest)),
        None => (false, line.strip_prefix("GET ")),
    };
    let path = wanted.and_then(|l| l.split(' ').next()).unwrap_or_default();
    let (status, kind, part, body) = {
        let gift = gift.lock().unwrap();
        let (file, kind) = if gift.film { ("/video.mp4", "video/mp4") } else { ("/immagine.png", "image/png") };
        match path.strip_prefix('/').and_then(|p| p.strip_prefix(key)) {
            Some("/") if !asking => ("200 OK", "text/html; charset=utf-8", String::new(), page(at, key, gift.film).into_bytes()),
            Some(name) if name == file && asking => ("204 No Content", kind, "Access-Control-Allow-Methods: GET\r\nAccess-Control-Allow-Headers: Range\r\nAccess-Control-Allow-Private-Network: true\r\n".into(), Vec::new()),
            Some(name) if name == file => match asked.iter().find_map(|l| range(l, gift.data.len())) {
                Some((from, to)) => ("206 Partial Content", kind, format!("Content-Range: bytes {from}-{to}/{}\r\n", gift.data.len()), gift.data[from..=to].to_vec()),
                None => ("200 OK", kind, String::new(), gift.data.clone()),
            },
            _ => ("404 Not Found", "text/plain", String::new(), Vec::new()),
        }
    };
    let mut out = &stream;
    write!(out, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\n{part}Access-Control-Allow-Origin: {SITE}\r\nVary: Origin\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len())?;
    out.write_all(&body)
}

/// Apre il passaggio: dà l'indirizzo da inquadrare.
pub(super) fn open_phone(ip: IpAddr, gift: Gift) -> std::io::Result<(String, Phone)> {
    let listener = TcpListener::bind(SocketAddr::new(ip, 0))?;
    listener.set_nonblocking(true)?;
    let (key, at) = (secret(), listener.local_addr()?);
    let address = format!("http://{at}/{key}/");
    let phone = Phone { stop: Default::default(), gift: Arc::new(Mutex::new(gift)) };
    let (stop, gift) = (phone.stop.clone(), phone.gift.clone());
    std::thread::spawn(move || {
        let end = Instant::now() + OPEN_FOR;
        while !stop.load(Relaxed) && Instant::now() < end {
            match listener.accept() {
                Ok((stream, _)) => {
                    let (key, gift) = (key.clone(), gift.clone());
                    std::thread::spawn(move || stream.set_nonblocking(false).and_then(|()| answer(stream, at, &key, &gift)));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(150)),
            }
        }
    });
    Ok((address, phone))
}

/// Prende il file da un altro Kalulu. Niente giri verso altri indirizzi, e dev'essere proprio ciò che dice di essere.
fn fetch(gift: &Asked, part: impl Fn(f32)) -> Result<Vec<u8>, &'static str> {
    let lost = tr("I can't reach the computer: both must be on the same network and the code lasts ten minutes");
    let odd = tr("That isn't an image or a video from Kalulu");
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_global(Some(Duration::from_secs(180)))
        .max_redirects(0)
        .proxy(None)
        .build()
        .into();
    let mut reply = agent.get(gift.url()).call().map_err(|_| lost)?;
    let kind = if gift.film { "video/mp4" } else { "image/png" };
    if reply.status() != 200 || reply.body().mime_type() != Some(kind) {
        return Err(odd);
    }
    let long = reply.body().content_length().unwrap_or(0);
    if long > MOST {
        return Err(odd);
    }
    let mut from = reply.body_mut().as_reader().take(MOST + 1);
    let (mut data, mut piece) = (Vec::with_capacity(long as usize), vec![0; 64 << 10]);
    loop {
        let read = from.read(&mut piece).map_err(|_| lost)?;
        if read == 0 {
            break;
        }
        data.extend_from_slice(&piece[..read]);
        if long > 0 {
            part(data.len() as f32 / long as f32);
        }
    }
    let known = if gift.film { data.get(4..8) == Some(b"ftyp") } else { data.starts_with(b"\x89PNG\r\n\x1a\n") };
    if known && data.len() as u64 <= MOST { Ok(data) } else { Err(odd) }
}

pub(super) fn connect(app: &App) {
    app.global::<Present>().on_take(|story| with(|e| e.take_gift(story)));
}

impl Engine {
    /// Dalla pagina aperta col codice. Qui non parte niente: si chiede che cosa farne.
    pub(super) fn offer_gift(&self, gift: Asked) {
        // Sul computer non c'è a chi darlo.
        if !cfg!(target_os = "android") {
            return self.toast(tr("This isn't a Kalulu link"));
        }
        self.ui(|app| {
            let p = app.global::<Present>();
            p.set_film(gift.film);
            p.set_from(gift.at.ip().to_string().into());
            p.set_busy(false);
            p.set_part(0.0);
            p.set_error("".into());
            app.global::<Nav>().set_dialog(Dialog::Gift);
        });
        self.gift.replace(Some(gift));
    }

    fn take_gift(&self, story: bool) {
        let Some(gift) = self.gift.borrow().clone() else { return };
        self.ui(|app| {
            let p = app.global::<Present>();
            p.set_busy(true);
            p.set_error("".into());
        });
        let wanted = gift.clone();
        let told = std::cell::Cell::new(0.0);
        let show = move |part: f32| {
            if part - told.get() > 0.02 {
                told.set(part);
                on_screen(move |e| e.ui(|app| app.global::<Present>().set_part(part)));
            }
        };
        work(
            move || fetch(&gift, show).and_then(|data| super::reel::received(gift.film, &data).map_err(|_| tr("No room left to write it"))),
            move |e, got| {
                // Nel frattempo si può aver chiuso, o inquadrato un altro codice.
                let still = e.app.upgrade().is_some_and(|app| app.global::<Nav>().get_dialog() == Dialog::Gift);
                if !still || e.gift.borrow().as_ref() != Some(&wanted) {
                    return;
                }
                let error = match got {
                    Ok(path) if hand_over(&path, story) => "",
                    Ok(_) => tr("No app here can take it"),
                    Err(why) => why,
                };
                e.ui(|app| {
                    let p = app.global::<Present>();
                    p.set_busy(false);
                    p.set_error(error.into());
                    if error.is_empty() {
                        app.global::<Nav>().set_dialog(Dialog::None);
                    }
                });
            },
        );
    }
}

/// Dà un file alle storie di Instagram, o fa scegliere l'app.
pub(super) fn hand_over(path: &Path, story: bool) -> bool {
    #[cfg(target_os = "android")]
    return crate::phone::give_file(path, story);
    #[cfg(not(target_os = "android"))]
    {
        let _ = (path, story);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(address: &str, film: bool) -> Asked {
        let mut parts = address.trim_start_matches("http://").split('/');
        Asked { at: parts.next().unwrap().parse().unwrap(), key: parts.next().unwrap().into(), film }
    }

    #[test]
    fn the_app_takes_only_what_it_was_promised() {
        let film = [b"\0\0\0\x18ftypisom".as_slice(), &[7; 300_000]].concat();
        let (address, phone) = open_phone(Ipv4Addr::LOCALHOST.into(), Gift { data: film.clone(), film: true }).unwrap();
        let last = std::cell::Cell::new(0.0);
        assert_eq!(fetch(&asked(&address, true), |p| last.set(p)).unwrap(), film);
        assert_eq!(last.get(), 1.0);
        assert!(fetch(&asked(&address, false), |_| ()).is_err());
        let wrong = Asked { key: "0".repeat(32), ..asked(&address, true) };
        assert!(fetch(&wrong, |_| ()).is_err());
        phone.gift.lock().unwrap().data = b"<html>non un video</html>".to_vec();
        assert!(fetch(&asked(&address, true), |_| ()).is_err());
    }

    #[test]
    fn the_page_offers_the_right_ways() {
        let key = "0123456789abcdef0123456789abcdef";
        let page = page("192.168.1.20:41234".parse().unwrap(), key, true);
        assert!(page.contains("<video") && page.contains("download='kalulu.mp4'"));
        let link = page.split("href=\"").nth(1).unwrap().split('"').next().unwrap().replace("&amp;", "&");
        let (app, rest) = link.split_once("#Intent;").unwrap();
        assert!(matches!(kalulu_desktop::Link::parse(&app.replace("intent://", "kalulu://")), Some(kalulu_desktop::Link::Gift(g)) if g.film && g.key == key));
        // L'indirizzo e la parola segreta non arrivano al sito: stanno dopo il cancelletto.
        let site = rest.split("browser_fallback_url=").nth(1).unwrap();
        assert!(site.starts_with("https%3A%2F%2Fkalulu.vercel.app%2Fcondividi%2F%23at%3D") && !site.contains("%3F"));
        assert!(!super::page("100.64.0.3:41234".parse().unwrap(), key, false).contains("intent://"));
    }

    #[test]
    fn only_our_site_may_read() {
        let (address, _phone) = open_phone(Ipv4Addr::LOCALHOST.into(), Gift { data: b"immagine".to_vec(), film: false }).unwrap();
        let reply = ureq::options(format!("{address}immagine.png")).call().unwrap();
        assert_eq!((reply.status().as_u16(), reply.headers()["access-control-allow-origin"].to_str().unwrap()), (204, SITE));
        let reply = ureq::get(format!("{address}immagine.png")).call().unwrap();
        assert_eq!(reply.headers()["access-control-allow-origin"], SITE);
        assert!(ureq::options(format!("{address}altro")).call().is_err());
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
}
