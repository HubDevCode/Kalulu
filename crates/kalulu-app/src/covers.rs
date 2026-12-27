//! Copertine: scaricate in pochi thread, tenute sul disco e ridotte alla misura che serve.

use material_colors::{
    color::Rgb,
    quantize::{Quantizer, QuantizerCelebi},
    score::Score,
};
use slint::{Color, Image, Rgb8Pixel, SharedPixelBuffer};
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// Lato delle copertine nelle liste e nelle schede.
pub const SMALL: u32 = 226;
/// Lato della copertina del brano in ascolto.
pub const LARGE: u32 = 640;
/// L'immagine in cima a una pagina: larga fino a qui, con le sue proporzioni.
pub const HERO: u32 = 1400;
/// Più larga di così si taglia ai lati, o la sfumatura dei bordi resterebbe fuori.
const WIDEST: f32 = 2.0;
/// La parte di ogni lato che svanisce.
const VEIL: f32 = 0.12;
/// Lato dell'immagine sfocata.
const HAZE: u32 = 72;
const WORKERS: usize = if cfg!(target_os = "android") { 3 } else { 6 };
/// Nell'app minimale: meno fili, meno immagini in memoria e più piccole.
const WORKERS_LIGHT: usize = 2;
const MEMORY_LIGHT: usize = 150;
const LARGE_LIGHT: u32 = 420;
const HERO_LIGHT: u32 = 720;
/// Quante ne arrivano sullo schermo in una volta.
const AT_ONCE: usize = 6;
const AT_ONCE_LIGHT: usize = 16;
const MAX_BYTES: u64 = 10 << 20;
const MEMORY_LIMIT: usize = 400;
/// Le copertine che stanno dentro al programma, come `interna:radio`.
pub const BUILT_IN: &str = "interna:";
/// Quattro copertine in una: gli indirizzi, uno per riga.
const MOSAIC: &str = "mosaico:";

macro_rules! drawn {
    ($($name:literal),*) => { [$(($name, include_bytes!(concat!("../assets/covers/library_cover_", $name, ".webp")) as &[u8])),*] };
}

/// L'immagine di una copertina interna.
pub fn built_in(url: &str) -> Option<&'static [u8]> {
    let all = drawn!["liked", "downloaded", "top100", "cached", "uploaded", "podcasts", "episodes_for_later", "radio", "history", "local", "local_phone"];
    let name = url.strip_prefix(BUILT_IN)?;
    // Il disegno di un computer, sul telefono, no.
    let name = if cfg!(target_os = "android") && name == "local" { "local_phone" } else { name };
    all.into_iter().find(|c| c.0 == name).map(|c| c.1)
}

/// L'indirizzo della copertina di una playlist: quattro insieme, o la prima se sono meno.
pub fn mosaic(urls: Vec<String>) -> Option<String> {
    if urls.len() >= 4 { Some(format!("{MOSAIC}{}", urls[..4].join("\n"))) } else { urls.into_iter().next() }
}

#[derive(Clone)]
pub struct Cover {
    pub image: Image,
    pub tint: Color,
    pub shade: Color,
    /// Piccola e sfocata, per gli sfondi. Solo per quella grande.
    pub haze: Option<Image>,
    /// La stessa, tonda e che svanisce ai bordi.
    pub mist: Option<Image>,
    /// Quella della testata, coi lati che svaniscono.
    pub veil: Option<Image>,
}

type Key = (String, u32);

/// Una copertina pronta, ancora fuori dal thread della grafica.
struct Loaded {
    key: Key,
    pixels: Option<SharedPixelBuffer<Rgb8Pixel>>,
    haze: Option<SharedPixelBuffer<Rgb8Pixel>>,
    veil: Option<SharedPixelBuffer<slint::Rgba8Pixel>>,
    tint: Rgb,
}

#[derive(Default)]
struct Queue {
    todo: VecDeque<Key>,
    done: Vec<Loaded>,
}

pub struct Covers {
    dir: PathBuf,
    queue: Arc<(Mutex<Queue>, Condvar)>,
    ready: HashMap<Key, Cover>,
    /// In che ordine sono arrivate: a memoria piena se ne va la più vecchia.
    order: VecDeque<Key>,
    /// Chieste, e quelle che non esistono: non si richiedono.
    asked: HashSet<Key>,
    /// Vedi [`Covers::hold`].
    held: bool,
}

/// I colori già trovati, tenuti sul disco accanto alle copertine: sceglierli costa dieci volte leggere l'immagine.
struct Tints {
    file: PathBuf,
    known: Mutex<HashMap<u64, [u8; 3]>>,
}

impl Tints {
    const ROW: usize = 11;

    fn open(dir: &Path) -> Self {
        // Quelli dell'app minimale sono scelti con meno cura: non si mescolano.
        let file = dir.join(if crate::still() { "colori-minimale" } else { "colori" });
        let rows = std::fs::read(&file).unwrap_or_default();
        let known = rows.chunks_exact(Self::ROW).map(|r| (u64::from_le_bytes(r[..8].try_into().unwrap()), [r[8], r[9], r[10]])).collect();
        Self { file, known: Mutex::new(known) }
    }

    /// Il colore di questa copertina, da `find` solo la prima volta.
    fn of(&self, key: u64, find: impl FnOnce() -> Rgb) -> Rgb {
        if let Some([r, g, b]) = self.known.lock().unwrap().get(&key).copied() {
            return Rgb::new(r, g, b);
        }
        let tint = find();
        let color = [tint.red, tint.green, tint.blue];
        let mut known = self.known.lock().unwrap();
        if known.insert(key, color).is_none()
            && let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&self.file)
        {
            use std::io::Write;
            file.write_all(&[&key.to_le_bytes()[..], &color].concat()).ok();
        }
        tint
    }
}

impl Covers {
    /// `notify` parte da un altro thread quando c'è qualcosa da prendere con [`Covers::collect`].
    pub fn new(dir: PathBuf, notify: impl Fn() + Send + Sync + 'static) -> Self {
        let queue = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let notify = Arc::new(notify);
        let agent = ureq::Agent::new_with_config(
            ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).build(),
        );
        std::fs::create_dir_all(&dir).ok();
        let tints = Arc::new(Tints::open(&dir));
        for _ in 0..if crate::still() { WORKERS_LIGHT } else { WORKERS } {
            let (queue, notify, agent, dir, tints) = (queue.clone(), notify.clone(), agent.clone(), dir.clone(), tints.clone());
            std::thread::spawn(move || {
                #[cfg(target_os = "android")]
                crate::phone::step_aside();
                loop {
                    let key = {
                        let mut q = queue.1.wait_while(queue.0.lock().unwrap(), |q| q.todo.is_empty()).unwrap();
                        q.todo.pop_front().unwrap()
                    };
                    let loaded = load(&agent, &dir, Some(&tints), key);
                    let mut q = queue.0.lock().unwrap();
                    q.done.push(loaded);
                    // Se ce n'erano già altre, l'avviso è ancora in viaggio.
                    if q.done.len() == 1 {
                        drop(q);
                        notify();
                    }
                }
            });
        }
        Self { dir, queue, ready: HashMap::new(), order: VecDeque::new(), asked: HashSet::new(), held: false }
    }

    pub fn folder(&self) -> PathBuf {
        self.dir.clone()
    }

    /// Toglie subito quello che avanza, partendo dalle copertine più vecchie.
    pub fn set_limit(&self, bytes: u64) {
        let dir = self.dir.clone();
        std::thread::spawn(move || trim(&dir, bytes));
    }

    pub fn get(&self, url: &str, side: u32) -> Option<&Cover> {
        self.ready.get(&(url.to_owned(), side))
    }

    /// Chiede una copertina, se non c'è già. Quelle urgenti passano davanti.
    pub fn ask(&mut self, url: &str, side: u32, urgent: bool) {
        if self.held {
            return;
        }
        let key = (url.to_owned(), side);
        if !(url.starts_with("https://") || url.starts_with(BUILT_IN) || url.starts_with(MOSAIC) || local(url).is_some()) || self.ready.contains_key(&key) || !self.asked.insert(key.clone()) {
            return;
        }
        let mut q = self.queue.0.lock().unwrap();
        if urgent { q.todo.push_front(key) } else { q.todo.push_back(key) }
        self.queue.1.notify_one();
    }

    /// Finché è vero non si chiede niente: per preparare righe che forse sono già sullo schermo.
    pub fn hold(&mut self, on: bool) {
        self.held = on;
    }

    /// Dimentica le testate: pesano molto e se ne guarda una alla volta.
    pub fn forget_heroes(&mut self) {
        self.ready.retain(|key, _| key.1 != HERO);
        self.asked.retain(|key| key.1 != HERO);
    }

    /// Dimentica tutte quelle grandi: cambiando peso all'app si rifanno alla misura nuova.
    pub fn forget_large(&mut self) {
        self.ready.retain(|key, _| key.1 < LARGE);
        self.asked.retain(|key| key.1 < LARGE);
    }

    /// Prende quelle arrivate, poche alla volta: metterne tante sullo schermo insieme si sente mentre si
    /// scorre. Dice se ce n'è almeno una e se ne restano.
    pub fn collect(&mut self) -> (bool, bool) {
        let (done, more) = {
            let mut q = self.queue.0.lock().unwrap();
            let some = q.done.len().min(if crate::still() { AT_ONCE_LIGHT } else { AT_ONCE });
            (q.done.drain(..some).collect::<Vec<_>>(), !q.done.is_empty())
        };
        let mut any = false;
        for l in done {
            if let Some(pixels) = l.pixels {
                let cover = Cover {
                    image: Image::from_rgb8(pixels),
                    mist: l.haze.as_ref().map(|h| Image::from_rgba8(misty(h))),
                    haze: l.haze.map(Image::from_rgb8),
                    veil: l.veil.map(Image::from_rgba8),
                    tint: Color::from_rgb_u8(l.tint.red, l.tint.green, l.tint.blue),
                    shade: Color::from_rgb_u8(l.tint.red / 4, l.tint.green / 4, l.tint.blue / 4),
                };
                self.order.push_back(l.key.clone());
                self.ready.insert(l.key, cover);
                any = true;
            }
        }
        // Chi è sullo schermo tiene la sua copia. Le ultime arrivate restano: qualcuno le sta per prendere.
        self.keep(if crate::still() { MEMORY_LIGHT } else { MEMORY_LIMIT });
        (any, more)
    }

    /// Ne tiene al massimo `most`, le più nuove.
    pub fn keep(&mut self, most: usize) {
        while self.ready.len() > most
            && let Some(key) = self.order.pop_front()
        {
            // Una richiesta di nuovo ha il suo posto più avanti.
            if !self.order.contains(&key) && self.ready.remove(&key).is_some() {
                self.asked.remove(&key);
            }
        }
    }
}

/// Una copertina grande, subito: da chiamare fuori dal thread della grafica.
pub fn picture(dir: &Path, url: &str) -> Option<(image::RgbImage, [u8; 3])> {
    let agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).build().into();
    let found = load(&agent, dir, None, (url.into(), LARGE));
    let pixels = found.pixels?;
    let raw = pixels.as_slice().iter().flat_map(|p| [p.r, p.g, p.b]).collect();
    let image = image::RgbImage::from_raw(pixels.width(), pixels.height(), raw)?;
    Some((image, [found.tint.red, found.tint.green, found.tint.blue]))
}

fn load(agent: &ureq::Agent, dir: &Path, tints: Option<&Tints>, key: Key) -> Loaded {
    if let Some(urls) = key.0.strip_prefix(MOSAIC) {
        let part = if key.1 >= LARGE { LARGE } else { key.1 };
        let mut whole = image::RgbImage::new(part, part);
        let mut any = false;
        for (i, url) in urls.lines().take(4).enumerate() {
            // Alla misura delle liste: di solito è già sul disco.
            let one = load(agent, dir, tints, (url.into(), if key.1 >= LARGE { LARGE } else { SMALL }));
            let Some(p) = one.pixels else { continue };
            let raw = p.as_slice().iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            let Some(one) = image::RgbImage::from_raw(p.width(), p.height(), raw) else { continue };
            let (half, i) = (part / 2, i as u32);
            image::imageops::replace(&mut whole, &image::imageops::thumbnail(&one, half, half), (i % 2 * half).into(), (i / 2 * half).into());
            any = true;
        }
        if !any {
            return Loaded { key, pixels: None, haze: None, veil: None, tint: Rgb::new(0, 0, 0) };
        }
        return finish(tints, key, image::DynamicImage::ImageRgb8(whole));
    }
    if let Some(picture) = built_in(&key.0).and_then(|b| image::load_from_memory(b).ok()) {
        return finish(tints, key, picture);
    }
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    let file = dir.join(format!("{:016x}", hasher.finish()));
    let own = local(&key.0);
    let stored = std::fs::read(own.unwrap_or(&file)).ok();
    let fresh = stored.is_none();
    if own.is_some() && fresh {
        return Loaded { key, pixels: None, haze: None, veil: None, tint: Rgb::new(0, 0, 0) };
    }
    let data = stored.or_else(|| {
        let mut response = agent.get(sized(&key.0, key.1)).call().ok()?;
        response.body_mut().with_config().limit(MAX_BYTES).read_to_vec().ok()
    });
    let picture = data.as_ref().and_then(|d| image::load_from_memory(d).ok());
    if picture.is_none() && !fresh && own.is_none() {
        std::fs::remove_file(&file).ok();
    }
    let Some(picture) = picture else {
        return Loaded { key, pixels: None, haze: None, veil: None, tint: Rgb::new(0, 0, 0) };
    };
    if let (true, Some(data)) = (fresh, &data) {
        std::fs::write(&file, data).ok();
    }
    finish(tints, key, picture)
}

/// Dall'immagine letta a quella pronta per lo schermo.
fn finish(tints: Option<&Tints>, key: Key, picture: image::DynamicImage) -> Loaded {
    let light = crate::still();
    let hero = if light { HERO_LIGHT } else { HERO };
    let ready = if key.1 == HERO {
        let widest = (picture.height() as f32 * WIDEST) as u32;
        let spare = picture.width().saturating_sub(widest);
        let cut = picture.crop_imm(spare / 2, 0, picture.width() - spare, picture.height());
        // Quelle piccole le ingrandisce lo schermo.
        if cut.width() > hero { cut.resize(hero, hero, image::imageops::FilterType::Triangle) } else { cut }
    } else {
        let side = if light { key.1.min(LARGE_LIGHT) } else { key.1 };
        picture.resize_to_fill(side, side, image::imageops::FilterType::Triangle)
    };
    let ready = ready.into_rgb8();
    let find = || main_color(&ready, light);
    let tint = match tints {
        Some(tints) => {
            let mut hasher = DefaultHasher::new();
            key.hash(&mut hasher);
            tints.of(hasher.finish(), find)
        }
        None => find(),
    };
    let pixels = SharedPixelBuffer::clone_from_slice(ready.as_raw(), ready.width(), ready.height());
    let haze = (key.1 >= LARGE && !light).then(|| {
        let soft = image::imageops::blur(&image::imageops::thumbnail(&ready, HAZE, HAZE), HAZE as f32 / 12.0);
        SharedPixelBuffer::clone_from_slice(soft.as_raw(), HAZE, HAZE)
    });
    let veil = (key.1 == HERO).then(|| veiled(&ready));
    Loaded { key, pixels: Some(pixels), haze, veil, tint }
}

/// L'immagine coi lati che svaniscono: sotto si vede quella sfocata.
fn veiled(picture: &image::RgbImage) -> SharedPixelBuffer<slint::Rgba8Pixel> {
    let width = picture.width();
    let mut soft = SharedPixelBuffer::new(width, picture.height());
    for (i, (to, from)) in soft.make_mut_slice().iter_mut().zip(picture.pixels()).enumerate() {
        let x = (i as u32 % width) as f32 / width as f32;
        let alpha = (x.min(1.0 - x) / VEIL).clamp(0.0, 1.0);
        *to = slint::Rgba8Pixel { r: from[0], g: from[1], b: from[2], a: (alpha * 255.0) as u8 };
    }
    soft
}

/// Un cerchio pieno al centro e trasparente ai bordi.
fn misty(haze: &SharedPixelBuffer<Rgb8Pixel>) -> SharedPixelBuffer<slint::Rgba8Pixel> {
    let (side, middle) = (haze.width() as usize, haze.width() as f32 / 2.0);
    let mut soft = SharedPixelBuffer::new(haze.width(), haze.height());
    for (i, (to, from)) in soft.make_mut_slice().iter_mut().zip(haze.as_slice()).enumerate() {
        let far = ((i % side) as f32 + 0.5 - middle).hypot((i / side) as f32 + 0.5 - middle) / middle;
        let near = ((1.0 - far) * 1.6).clamp(0.0, 1.0);
        let alpha = near * near * (3.0 - 2.0 * near);
        *to = slint::Rgba8Pixel { r: from.r, g: from.g, b: from.b, a: (alpha * 255.0) as u8 };
    }
    soft
}

/// Il file, se la copertina è già sul computer.
fn local(url: &str) -> Option<&Path> {
    Some(Path::new(url.strip_prefix("file://").unwrap_or(url))).filter(|p| p.is_absolute())
}

/// Il colore da cui nasce il tema, scelto come fa Android: il più adatto, non il più diffuso.
/// `quick` guarda meno punti e meno colori: quasi sempre è lo stesso, e costa un decimo.
fn main_color(picture: &image::RgbImage, quick: bool) -> Rgb {
    let (side, colors) = if quick { (32, 48) } else { (64, 128) };
    let small = image::imageops::thumbnail(picture, side, side);
    let pixels: Vec<Rgb> = small.pixels().map(|p| Rgb::new(p[0], p[1], p[2])).collect();
    let found = QuantizerCelebi::quantize(&pixels, colors).color_to_count;
    let common = found.iter().max_by_key(|(_, n)| **n).map(|(c, _)| *c);
    Score::score(&found, Some(1), common, None).first().copied().unwrap_or(Rgb::new(122, 90, 240))
}

/// L'indirizzo della copertina alla misura voluta; quelle dei video ne hanno una sola.
pub(crate) fn sized(url: &str, side: u32) -> String {
    let resizable = url.contains("googleusercontent.com/") || url.contains("ggpht.com/");
    match url.rfind('=') {
        Some(at) if resizable && !url[at..].contains('/') => format!("{}=w{side}-h{side}-l90-rj", &url[..at]),
        _ => url.into(),
    }
}

pub fn clear(dir: &Path) {
    trim(dir, 0);
}

/// I byte occupati da una cartella senza sottocartelle.
pub fn size(dir: &Path) -> u64 {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries.filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum()
}

/// Toglie le copertine più vecchie finché la cartella non rientra nel limite.
fn trim(dir: &Path, limit: u64) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<_> = entries
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok().filter(|m| m.is_file())?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    files.sort();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    for (_, len, path) in files {
        if total <= limit {
            break;
        }
        std::fs::remove_file(path).ok();
        total -= len;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_for_the_right_size() {
        assert_eq!(
            sized("https://lh3.googleusercontent.com/abc=w60-h60-l90-rj", 226),
            "https://lh3.googleusercontent.com/abc=w226-h226-l90-rj"
        );
        let video = "https://i.ytimg.com/vi/abc/hq720.jpg?sqp=xyz";
        assert_eq!(sized(video, 226), video);
    }

    #[test]
    fn four_covers_make_one() {
        let dir = std::env::temp_dir().join(format!("kalulu-mosaico-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let urls: Vec<String> = [[250, 0, 0], [0, 250, 0], [0, 0, 250], [250, 250, 0]]
            .into_iter()
            .enumerate()
            .map(|(i, c)| {
                let file = dir.join(format!("{i}.png"));
                image::RgbImage::from_pixel(8, 8, image::Rgb(c)).save(&file).unwrap();
                file.to_string_lossy().into_owned()
            })
            .collect();
        assert_eq!(mosaic(urls[..3].to_vec()).as_deref(), Some(urls[0].as_str()));
        let agent = ureq::Agent::config_builder().build().into();
        let pixels = load(&agent, &dir, None, (mosaic(urls).unwrap(), SMALL)).pixels.unwrap();
        let at = |x: usize, y: usize| pixels.as_slice()[y * SMALL as usize + x];
        assert!(at(20, 20).r > 200 && at(200, 20).g > 200 && at(20, 200).b > 200 && at(200, 200).r > 200);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_sides_of_a_hero_fade_out() {
        let soft = veiled(&image::RgbImage::from_pixel(100, 2, image::Rgb([9, 9, 9])));
        let alpha = |x: usize| soft.as_slice()[x].a;
        assert_eq!((alpha(0), alpha(50)), (0, 255));
        assert!(alpha(6) > 100 && alpha(6) < 150 && alpha(99) < 40);
    }

    #[test]
    fn picks_the_vivid_color_over_the_grey_background() {
        let picture = image::RgbImage::from_fn(64, 64, |x, _| {
            image::Rgb(if x < 44 { [40, 40, 40] } else { [210, 40, 60] })
        });
        for quick in [false, true] {
            let c = main_color(&picture, quick);
            assert!(c.red > 150 && c.green < 90, "{c:?}");
        }
    }

    #[test]
    fn a_color_is_looked_for_once() {
        let dir = std::env::temp_dir().join(format!("kalulu-colori-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let color = |c: Rgb| [c.red, c.green, c.blue];
        let tints = Tints::open(&dir);
        assert_eq!(color(tints.of(7, || Rgb::new(1, 2, 3))), [1, 2, 3]);
        assert_eq!(color(tints.of(7, || unreachable!())), [1, 2, 3]);
        // E nemmeno alla prossima apertura.
        assert_eq!(color(Tints::open(&dir).of(7, || unreachable!())), [1, 2, 3]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn full_memory_lets_go_of_the_oldest() {
        let dir = std::env::temp_dir().join(format!("kalulu-memoria-{}", std::process::id()));
        let mut covers = Covers::new(dir.clone(), || {});
        let key = |i: usize| (format!("https://prova/{i}"), SMALL);
        for i in 0..MEMORY_LIMIT + 10 {
            covers.asked.insert(key(i));
            let pixels = Some(SharedPixelBuffer::new(1, 1));
            covers.queue.0.lock().unwrap().done.push(Loaded { key: key(i), pixels, haze: None, veil: None, tint: Rgb::new(0, 0, 0) });
            covers.collect();
        }
        let has = |i: usize| (covers.get(&key(i).0, SMALL).is_some(), covers.asked.contains(&key(i)));
        assert_eq!((covers.ready.len(), has(9), has(10), has(MEMORY_LIMIT + 9)), (MEMORY_LIMIT, (false, false), (true, true), (true, true)));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn trims_the_oldest_files() {
        let dir = std::env::temp_dir().join(format!("kalulu-copertine-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (i, name) in ["a", "b", "c"].iter().enumerate() {
            let file = std::fs::File::create(dir.join(name)).unwrap();
            file.set_len(10).unwrap();
            file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(i as u64)).unwrap();
        }
        trim(&dir, 20);
        assert!(!dir.join("a").exists() && dir.join("b").exists() && dir.join("c").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
