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
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

/// Lato delle copertine nelle liste, e nelle schede degli schermi poco fitti.
pub const SMALL: u32 = 226;
/// Le misure delle schede sugli schermi fitti, dalla più piccola.
const CARDS: [u32; 3] = [SMALL, 360, 480];
/// Lato della copertina del brano in ascolto.
pub const LARGE: u32 = 640;
/// L'immagine in cima a una pagina: larga fino a qui, con le sue proporzioni.
pub const HERO: u32 = 2400;
/// La stessa più leggera: arriva prima, e nell'app minimale è l'unica.
pub const HERO_FIRST: u32 = 720;
/// Quella grande si tiene al massimo così: larga, e alta.
const HERO_SHOWN: (u32, u32) = (2000, 1400);
/// Più larga di così si taglia ai lati, o la sfumatura dei bordi resterebbe fuori.
const WIDEST: f32 = 2.0;
/// La parte di ogni lato che svanisce.
const VEIL: f32 = 0.12;
/// Lato dell'immagine sfocata.
const HAZE: u32 = 72;
/// Quasi sempre aspettano la rete: con pochi, un indirizzo lento ferma tutte le altre.
const WORKERS: usize = 8;
/// Quanti possono lavorare sulle immagini insieme: quello invece occupa il processore.
const DRAWING: usize = if cfg!(phone) { 3 } else { 6 };
/// Quanto si aspetta a richiedere un'immagine persa, la prima volta e al massimo, e dopo quante volte ci si ferma.
/// Quella di una pagina ancora aperta altrimenti non arriverebbe più.
const WAIT: Duration = Duration::from_secs(2);
const LONGEST_WAIT: Duration = Duration::from_secs(16);
const TRIES: u32 = 30;
/// Quante si tengono da parte per quando si cambia pagina o si torna nell'app.
const GIVEN: usize = 300;
/// Nell'app minimale: meno fili, meno immagini in memoria e più piccole.
const WORKERS_LIGHT: usize = 4;
const MEMORY_LIGHT: usize = 200;
const LARGE_LIGHT: u32 = 420;
/// Quante ne arrivano sullo schermo in una volta.
const AT_ONCE: usize = 6;
const AT_ONCE_LIGHT: usize = 16;
const MAX_BYTES: u64 = 10 << 20;
/// Contate in copertine piccole: una grande vale per quante ce ne stanno dentro.
const MEMORY_LIMIT: usize = 500;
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
    let name = if cfg!(phone) && name == "local" { "local_phone" } else { name };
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
    /// La copia per le liste, da una copertina da scheda: così non si scarica due volte.
    small: Option<SharedPixelBuffer<Rgb8Pixel>>,
    tint: Rgb,
    /// Non è arrivata per colpa della rete: vale la pena richiederla.
    lost: bool,
}

impl Loaded {
    fn nothing(key: Key, lost: bool) -> Self {
        Self { key, pixels: None, haze: None, veil: None, small: None, tint: Rgb::new(0, 0, 0), lost }
    }
}

#[derive(Default)]
struct Queue {
    todo: VecDeque<Key>,
    /// Quelle della pagina di prima: si prendono quando non c'è altro.
    later: VecDeque<Key>,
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
    /// Perse per strada, da richiedere; quante volte ci si è già provato; se si sta già aspettando.
    lost: Vec<Key>,
    tries: HashMap<Key, u32>,
    waiting: bool,
    /// Quelle a cui per adesso si è rinunciato: vedi [`Covers::revive`].
    given: Vec<Key>,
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
        let agent = agent();
        std::fs::create_dir_all(&dir).ok();
        let tints = Arc::new(Tints::open(&dir));
        for _ in 0..if crate::still() { WORKERS_LIGHT } else { WORKERS } {
            let (queue, notify, agent, dir, tints) = (queue.clone(), notify.clone(), agent.clone(), dir.clone(), tints.clone());
            std::thread::spawn(move || {
                #[cfg(phone)]
                crate::phone::step_aside();
                loop {
                    let key = {
                        let mut q = queue.1.wait_while(queue.0.lock().unwrap(), |q| q.todo.is_empty() && q.later.is_empty()).unwrap();
                        let q = &mut *q;
                        q.todo.pop_front().or_else(|| q.later.pop_front()).unwrap()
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
        Self { dir, queue, ready: HashMap::new(), order: VecDeque::new(), asked: HashSet::new(), lost: Vec::new(), tries: HashMap::new(), waiting: false, given: Vec::new(), held: false }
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
        self.ready.retain(|key, _| !is_hero(key.1));
        self.asked.retain(|key| !is_hero(key.1));
        self.tries.retain(|key, _| !is_hero(key.1));
        // Nemmeno quelle ancora in coda servono più: con una rete lenta ritarderebbero le altre.
        self.queue.0.lock().unwrap().todo.retain(|key| !is_hero(key.1));
    }

    /// Si apre una pagina: le copertine chieste finora lasciano il passo alle sue.
    pub fn step_back(&mut self) {
        self.revive();
        let mut q = self.queue.0.lock().unwrap();
        let q = &mut *q;
        q.later.append(&mut q.todo);
    }

    /// Riprova quelle a cui si era rinunciato: magari è tornata la rete, o adesso esistono.
    pub fn revive(&mut self) {
        let given = std::mem::take(&mut self.given);
        let mut q = self.queue.0.lock().unwrap();
        for key in given.into_iter().filter(|key| self.asked.contains(key)) {
            self.tries.remove(&key);
            q.later.push_back(key);
        }
        self.queue.1.notify_all();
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
            let (tint, shade) = (Color::from_rgb_u8(l.tint.red, l.tint.green, l.tint.blue), Color::from_rgb_u8(l.tint.red / 4, l.tint.green / 4, l.tint.blue / 4));
            if let Some(small) = l.small {
                let key = (l.key.0.clone(), SMALL);
                self.asked.insert(key.clone());
                self.order.push_back(key.clone());
                self.ready.insert(key, Cover { image: Image::from_rgb8(small), tint, shade, haze: None, mist: None, veil: None });
                any = true;
            }
            if l.lost {
                let tries = self.tries.entry(l.key.clone()).or_default();
                *tries += 1;
                if *tries < TRIES { self.lost.push(l.key) } else { self.give_up(l.key) }
                continue;
            }
            self.tries.remove(&l.key);
            if let Some(pixels) = l.pixels {
                let cover = Cover {
                    image: Image::from_rgb8(pixels),
                    mist: l.haze.as_ref().map(|h| Image::from_rgba8(misty(h))),
                    haze: l.haze.map(Image::from_rgb8),
                    veil: l.veil.map(Image::from_rgba8),
                    tint,
                    shade,
                };
                self.order.push_back(l.key.clone());
                self.ready.insert(l.key, cover);
                any = true;
            } else if l.key.0.starts_with("https://") {
                self.give_up(l.key);
            }
        }
        // Chi è sullo schermo tiene la sua copia. Le ultime arrivate restano: qualcuno le sta per prendere.
        self.keep(if crate::still() { MEMORY_LIGHT } else { MEMORY_LIMIT });
        (any, more)
    }

    fn give_up(&mut self, key: Key) {
        eprintln!("copertina non trovata: {}", key.0.split('/').nth(2).unwrap_or_default());
        if self.given.len() < GIVEN && !self.given.contains(&key) {
            self.given.push(key);
        } else {
            // Chi la vorrà ancora la richiederà.
            self.tries.remove(&key);
            self.asked.remove(&key);
        }
    }

    /// Fra quanto richiamare [`Covers::again`], se qualcosa si è perso e non si sta già aspettando.
    pub fn again_in(&mut self) -> Option<Duration> {
        if self.lost.is_empty() || self.waiting {
            return None;
        }
        self.waiting = true;
        // Conta la più fresca: una che non arriva mai non deve far aspettare le altre.
        let least = self.lost.iter().filter_map(|key| self.tries.get(key)).min().copied().unwrap_or(1);
        Some((WAIT * (1 << least.saturating_sub(1).min(8))).min(LONGEST_WAIT))
    }

    /// Rimette in coda quelle perse, se servono ancora.
    pub fn again(&mut self) {
        self.waiting = false;
        let lost = std::mem::take(&mut self.lost);
        let mut q = self.queue.0.lock().unwrap();
        q.todo.extend(lost.into_iter().filter(|key| self.asked.contains(key)));
        self.queue.1.notify_all();
    }

    /// Ne tiene al massimo `most`, le più nuove, contate in copertine piccole.
    pub fn keep(&mut self, most: usize) {
        let weight = |cover: &Cover| (cover.image.size().width * cover.image.size().height).div_ceil(SMALL * SMALL) as usize;
        let mut total: usize = self.ready.values().map(weight).sum();
        while total > most
            && let Some(key) = self.order.pop_front()
        {
            // Una richiesta di nuovo ha il suo posto più avanti.
            if !self.order.contains(&key)
                && let Some(gone) = self.ready.remove(&key)
            {
                total -= weight(&gone);
                self.asked.remove(&key);
            }
        }
    }
}

/// Prima gli indirizzi IPv4: certe reti danno anche un IPv6 che non porta da nessuna parte, e si perderebbe tutto il
/// tempo ad aspettarlo.
#[derive(Debug)]
struct OldFirst(DefaultResolver);

impl Resolver for OldFirst {
    fn resolve(&self, uri: &ureq::http::Uri, config: &ureq::config::Config, timeout: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let mut all = self.0.resolve(uri, config, timeout)?;
        all.sort_by_key(|a| a.is_ipv6());
        Ok(all)
    }
}

fn agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_resolve(Some(Duration::from_secs(8)))
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_recv_response(Some(Duration::from_secs(12)))
        .timeout_global(Some(Duration::from_secs(40)))
        .max_idle_connections_per_host(WORKERS)
        .build();
    ureq::Agent::with_parts(config, DefaultConnector::default(), OldFirst(DefaultResolver::default()))
}

/// Il permesso di lavorare su un'immagine, finché lo si tiene.
struct Desk;

static AT_WORK: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

impl Desk {
    fn take() -> Self {
        *AT_WORK.1.wait_while(AT_WORK.0.lock().unwrap(), |n| *n >= DRAWING).unwrap() += 1;
        Self
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        *AT_WORK.0.lock().unwrap() -= 1;
        AT_WORK.1.notify_one();
    }
}

fn decode(data: &[u8]) -> Option<image::DynamicImage> {
    let _desk = Desk::take();
    image::load_from_memory(data).ok()
}

/// Una copertina grande, subito: da chiamare fuori dal thread della grafica.
pub fn picture(dir: &Path, url: &str) -> Option<(image::RgbImage, [u8; 3])> {
    let found = load(&agent(), dir, None, (url.into(), LARGE));
    let pixels = found.pixels?;
    let raw = pixels.as_slice().iter().flat_map(|p| [p.r, p.g, p.b]).collect();
    let image = image::RgbImage::from_raw(pixels.width(), pixels.height(), raw)?;
    Some((image, [found.tint.red, found.tint.green, found.tint.blue]))
}

/// Una copertina a una misura qualunque, subito: come [`picture`].
#[cfg(feature = "vetro")]
pub fn pixels(dir: &Path, url: &str, side: u32) -> Option<SharedPixelBuffer<Rgb8Pixel>> {
    static AGENT: std::sync::LazyLock<ureq::Agent> = std::sync::LazyLock::new(agent);
    load(&AGENT, dir, None, (url.into(), side)).pixels
}

fn load(agent: &ureq::Agent, dir: &Path, tints: Option<&Tints>, key: Key) -> Loaded {
    if let Some(urls) = key.0.strip_prefix(MOSAIC) {
        let part = if key.1 >= LARGE { LARGE } else { key.1 };
        let mut whole = image::RgbImage::new(part, part);
        let (mut any, mut lost) = (false, false);
        for (i, url) in urls.lines().take(4).enumerate() {
            // Alla misura delle liste: di solito è già sul disco.
            let one = load(agent, dir, tints, (url.into(), if key.1 >= LARGE { LARGE } else { SMALL }));
            lost |= one.lost;
            let Some(p) = one.pixels else { continue };
            let raw = p.as_slice().iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            let Some(one) = image::RgbImage::from_raw(p.width(), p.height(), raw) else { continue };
            let (half, i) = (part / 2, i as u32);
            image::imageops::replace(&mut whole, &image::imageops::thumbnail(&one, half, half), (i % 2 * half).into(), (i / 2 * half).into());
            any = true;
        }
        if !any {
            return Loaded::nothing(key, lost);
        }
        return finish(tints, key, image::DynamicImage::ImageRgb8(whole));
    }
    if let Some(picture) = built_in(&key.0).and_then(|b| image::load_from_memory(b).ok()) {
        return finish(tints, key, picture);
    }
    let file = file_of(dir, &key);
    let own = local(&key.0);
    let stored = std::fs::read(own.unwrap_or(&file)).ok();
    let fresh = stored.is_none();
    if own.is_some() && fresh {
        return Loaded::nothing(key, false);
    }
    let stored = stored.and_then(|d| decode(&d));
    if own.is_some() {
        return stored.map_or_else(|| Loaded::nothing(key.clone(), false), |picture| finish(tints, key.clone(), picture));
    }
    // Prima si chiedeva l'immagine intera, e di una larga arrivava una striscia bassa: quelle si riscaricano.
    if let Some(picture) = stored.as_ref().filter(|p| !strip(p, &key)) {
        touch(&file);
        return finish(tints, key, picture.clone());
    }
    // Una più grande già sul disco va bene lo stesso.
    if let Some(picture) = kin(dir, &key, key.1) {
        return finish(tints, key, picture);
    }
    let (mut found, mut lost) = (None, false);
    for address in addresses(&key.0, key.1) {
        match fetch(agent, &address) {
            Ok(data) => {
                // Una pagina al posto dell'immagine, come quella d'accesso di certe reti: più tardi andrà.
                let Some(picture) = decode(&data) else {
                    lost = true;
                    continue;
                };
                let tall = |p: &image::DynamicImage| p.width().min(p.height());
                if found.as_ref().is_none_or(|old| tall(&picture) > tall(old)) {
                    store(&file, &data);
                    found = Some(picture);
                }
                // Per una testata si parte dalla più grande; per una scheda basta che non si ingrandisca troppo.
                if is_hero(key.1) || found.as_ref().is_some_and(|p| tall(p) * 4 >= key.1 * 3) {
                    break;
                }
            }
            Err(network) => lost |= network,
        }
    }
    if found.is_none() && stored.is_none() {
        for address in spares(&key.0, key.1) {
            match fetch(agent, &address).map(|data| (decode(&data), data)) {
                Ok((Some(picture), data)) => {
                    store(&file, &data);
                    found = Some(picture);
                    break;
                }
                Ok(_) => lost = true,
                Err(network) => lost |= network,
            }
        }
    }
    let Some(picture) = found.or(stored) else {
        if !fresh {
            std::fs::remove_file(&file).ok();
        }
        // Senza rete la scheda si accontenta di una più piccola, se era già sul disco.
        let spare = (key.1 < LARGE).then(|| kin(dir, &key, 0)).flatten();
        let spare = spare.map(|picture| finish(tints, (key.0.clone(), SMALL), picture));
        return match spare {
            Some(one) => Loaded { small: one.pixels, tint: one.tint, ..Loaded::nothing(key, lost) },
            None => Loaded::nothing(key, lost),
        };
    };
    finish(tints, key, picture)
}

fn file_of(dir: &Path, key: &Key) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    dir.join(format!("{:016x}", hasher.finish()))
}

/// La stessa copertina già sul disco in un'altra misura, larga almeno `least`.
fn kin(dir: &Path, key: &Key, least: u32) -> Option<image::DynamicImage> {
    if is_hero(key.1) {
        return None;
    }
    [LARGE, CARDS[2], CARDS[1], SMALL].into_iter().filter(|side| *side != key.1 && *side >= least).find_map(|side| {
        let file = file_of(dir, &(key.0.clone(), side));
        let picture = decode(&std::fs::read(&file).ok()?).filter(|p| !strip(p, key))?;
        touch(&file);
        Some(picture)
    })
}

/// Segna che serve ancora: a cartella piena se ne vanno prima quelle che nessuno guarda più.
fn touch(file: &Path) {
    let old = file.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e > Duration::from_secs(86_400)));
    if old {
        std::fs::File::open(file).and_then(|f| f.set_modified(std::time::SystemTime::now())).ok();
    }
}

/// Tutta o niente: se l'app si chiude a metà non resta un'immagine tagliata.
fn store(file: &Path, data: &[u8]) {
    static NUMBER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let part = file.with_extension(NUMBER.fetch_add(1, std::sync::atomic::Ordering::Relaxed).to_string());
    if std::fs::write(&part, data).and_then(|()| std::fs::rename(&part, file)).is_err() {
        std::fs::remove_file(&part).ok();
    }
}

/// I byte di un indirizzo. L'errore dice se è colpa della rete, e quindi se riprovare ha senso.
fn fetch(agent: &ureq::Agent, address: &str) -> Result<Vec<u8>, bool> {
    // Un collegamento tenuto aperto può essere caduto nel frattempo: si riprova subito, una volta.
    let first = agent.get(address).call();
    let answer = if matches!(first, Err(ureq::Error::Io(_) | ureq::Error::ConnectionFailed)) { agent.get(address).call() } else { first };
    let mut response = answer.map_err(|e| match e {
        ureq::Error::StatusCode(code) => code == 408 || code == 429 || code >= 500,
        _ => true,
    })?;
    response.body_mut().with_config().limit(MAX_BYTES).read_to_vec().map_err(|e| !matches!(e, ureq::Error::BodyExceedsLimit(_)))
}

/// Un'immagine larga tenuta troppo bassa per il quadrato che deve riempire.
fn strip(picture: &image::DynamicImage, key: &Key) -> bool {
    let (wide, tall) = (picture.width(), picture.height());
    !is_hero(key.1) && resizable(&key.0) && wide != tall && wide.min(tall) < key.1
}

fn is_hero(side: u32) -> bool {
    side == HERO || side == HERO_FIRST
}

/// Il lato delle copertine nelle schede: la misura più piccola che lo schermo non deve ingrandire troppo.
pub fn card_side(dense: f32, light: bool) -> u32 {
    let need = dense * if cfg!(phone) { 152.0 } else { 176.0 };
    let side = CARDS.into_iter().find(|side| *side as f32 * 1.1 >= need).unwrap_or(CARDS[2]);
    if light { side.min(CARDS[1]) } else { side }
}

/// Una copia piccola e sfocata, per lo sfondo di una pagina che aspetta la sua immagine.
pub fn soft(cover: &Image) -> Option<Image> {
    let from = cover.to_rgb8()?;
    let raw = from.as_slice().iter().flat_map(|p| [p.r, p.g, p.b]).collect();
    let picture = image::RgbImage::from_raw(from.width(), from.height(), raw).filter(|p| p.width() > 0)?;
    Some(Image::from_rgb8(hazed(&picture)))
}

fn hazed(picture: &image::RgbImage) -> SharedPixelBuffer<Rgb8Pixel> {
    let soft = image::imageops::blur(&image::imageops::thumbnail(picture, HAZE, HAZE), HAZE as f32 / 12.0);
    SharedPixelBuffer::clone_from_slice(soft.as_raw(), HAZE, HAZE)
}

/// Dall'immagine letta a quella pronta per lo schermo.
fn finish(tints: Option<&Tints>, key: Key, picture: image::DynamicImage) -> Loaded {
    let _desk = Desk::take();
    let light = crate::still();
    let ready = if is_hero(key.1) {
        let (most_wide, most_tall) = if key.1 == HERO { HERO_SHOWN } else { (HERO_FIRST, HERO_FIRST) };
        let widest = (picture.height() as f32 * WIDEST) as u32;
        let spare = picture.width().saturating_sub(widest);
        let cut = picture.crop_imm(spare / 2, 0, picture.width() - spare, picture.height());
        // Quelle piccole le ingrandisce lo schermo.
        if cut.width() > most_wide || cut.height() > most_tall { cut.resize(most_wide, most_tall, image::imageops::FilterType::Triangle) } else { cut }
    } else {
        let side = if light { key.1.min(LARGE_LIGHT) } else { key.1 };
        picture.resize_to_fill(side, side, image::imageops::FilterType::Triangle)
    };
    let ready = ready.into_rgb8();
    // Da una da scheda nasce anche quella delle liste, e il colore è lo stesso.
    let small = (key.1 > SMALL && key.1 < LARGE).then(|| image::imageops::resize(&ready, SMALL, SMALL, image::imageops::FilterType::Triangle));
    let find = || main_color(small.as_ref().unwrap_or(&ready), light);
    let tint = match tints {
        Some(tints) => {
            let mut hasher = DefaultHasher::new();
            if small.is_some() { (key.0.as_str(), SMALL).hash(&mut hasher) } else { key.hash(&mut hasher) }
            tints.of(hasher.finish(), find)
        }
        None => find(),
    };
    let pixels = SharedPixelBuffer::clone_from_slice(ready.as_raw(), ready.width(), ready.height());
    let haze = (key.1 >= LARGE && !light).then(|| hazed(&ready));
    let veil = is_hero(key.1).then(|| veiled(&ready));
    let small = small.map(|s| SharedPixelBuffer::clone_from_slice(s.as_raw(), SMALL, SMALL));
    Loaded { key, pixels: Some(pixels), haze, veil, small, tint, lost: false }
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
    Some(Path::new(url.strip_prefix("file://").unwrap_or(url))).filter(|p| p.is_absolute() || cfg!(feature = "vetro") && url.starts_with("file://"))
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
    // Le copertine sono quadrate: senza la «p» di un'immagine larga arriverebbe una striscia bassa.
    let square = if is_hero(side) { "" } else { "-p" };
    match url.rfind('=') {
        Some(at) if resizable(url) && !url[at..].contains('/') => format!("{}=w{side}-h{side}{square}-l90-rj", &url[..at]),
        _ => url.into(),
    }
}

fn resizable(url: &str) -> bool {
    url.contains("googleusercontent.com/") || url.contains("ggpht.com/")
}

/// Dove cercarla, in ordine. Di un video ci sono più misure, ma le più grandi non sempre.
fn addresses(url: &str, side: u32) -> Vec<String> {
    let own = sized(url, side);
    let video = url.split_once("ytimg.com/vi/").and_then(|(_, rest)| rest.split('/').next()).filter(|id| !id.is_empty());
    let Some(id) = video.filter(|_| side > SMALL) else { return vec![own] };
    let names: &[&str] = if side == HERO { &["maxresdefault", "hq720"] } else { &["hq720"] };
    let mut all: Vec<String> = names.iter().map(|name| format!("https://i.ytimg.com/vi/{id}/{name}.jpg")).collect();
    all.retain(|address| *address != own);
    // Quella intera pesa: per una scheda si prende solo se la sua è troppo piccola.
    if side == HERO { all.push(own) } else { all.insert(0, own) }
    all
}

/// Se lì non c'è: l'indirizzo com'era, e di un video la misura che c'è sempre.
fn spares(url: &str, side: u32) -> Vec<String> {
    let known = addresses(url, side);
    let video = url.split_once("ytimg.com/vi/").and_then(|(_, rest)| rest.split('/').next()).filter(|id| !id.is_empty());
    let mut all = vec![url.to_owned()];
    all.extend(video.into_iter().flat_map(|id| ["mqdefault", "hqdefault"].map(|name| format!("https://i.ytimg.com/vi/{id}/{name}.jpg"))));
    all.retain(|address| !known.contains(address));
    all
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
            "https://lh3.googleusercontent.com/abc=w226-h226-p-l90-rj"
        );
        assert_eq!(sized("https://lh3.googleusercontent.com/abc=s0", HERO), "https://lh3.googleusercontent.com/abc=w2400-h2400-l90-rj");
        let video = "https://i.ytimg.com/vi/abc/hq720.jpg?sqp=xyz";
        assert_eq!(sized(video, 226), video);
        assert_eq!(addresses(video, SMALL), [video]);
        assert_eq!(addresses(video, 480), [video, "https://i.ytimg.com/vi/abc/hq720.jpg"]);
        assert_eq!(spares("https://lh3.googleusercontent.com/abc=s0", 226), ["https://lh3.googleusercontent.com/abc=s0"]);
        assert_eq!(spares(video, 226), ["https://i.ytimg.com/vi/abc/mqdefault.jpg", "https://i.ytimg.com/vi/abc/hqdefault.jpg"]);
        assert!(spares("https://i.scdn.co/image/abc", 480).is_empty());
        assert_eq!(addresses(video, HERO), ["https://i.ytimg.com/vi/abc/maxresdefault.jpg", "https://i.ytimg.com/vi/abc/hq720.jpg", video]);
    }

    #[test]
    fn the_open_page_comes_first() {
        let dir = std::env::temp_dir().join(format!("kalulu-turni-{}", std::process::id()));
        let mut covers = Covers::new(dir.clone(), || {});
        // Una coda senza nessuno che la svuota.
        covers.queue = Default::default();
        covers.ask("https://prova/home", SMALL, false);
        covers.step_back();
        covers.ask("https://prova/pagina", SMALL, false);
        let q = covers.queue.0.lock().unwrap();
        assert_eq!((q.todo[0].0.as_str(), q.later[0].0.as_str()), ("https://prova/pagina", "https://prova/home"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn cards_follow_the_density_of_the_screen() {
        assert_eq!([1.0, 1.25, 1.5, 2.0, 3.0, 4.0].map(|d| card_side(d, false)), [226, 226, 360, 360, 480, 480]);
        assert_eq!((card_side(3.0, true), card_side(1.0, true)), (360, 226));
    }

    #[test]
    fn a_card_brings_the_small_one_too() {
        let picture = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(600, 600, image::Rgb([200, 30, 30])));
        let one = finish(None, ("https://prova/a".into(), 480), picture.clone());
        assert_eq!((one.pixels.unwrap().width(), one.small.unwrap().width()), (480, SMALL));
        let hero = finish(None, ("https://prova/a".into(), HERO_FIRST), image::DynamicImage::new_rgb8(2400, 1350));
        assert_eq!((hero.pixels.unwrap().width(), hero.veil.is_some(), hero.small.is_none()), (720, true, true));
        let hero = finish(None, ("https://prova/a".into(), HERO), image::DynamicImage::new_rgb8(2400, 1350));
        assert_eq!(hero.pixels.unwrap().width(), 2000);
    }

    /// Con la rete vera: `cargo test -- --ignored real_pictures`.
    #[test]
    #[ignore]
    fn real_pictures_fill_their_square() {
        let dir = std::env::temp_dir().join(format!("kalulu-vere-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).build().into();
        // Una foto larga di un artista, e il video di un brano.
        let wide = "https://lh3.googleusercontent.com/JFI6JZrS-Lco4UdpqDfHY5Wgwy51VXWxmNdI7bCBU5CDlIpN6WWyisZ7MGlpjbrxEGYMFpsqoR_UwcE=s0";
        let video = "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg";
        for (url, side) in [(wide, SMALL), (wide, 480), (wide, HERO_FIRST), (wide, HERO), (video, 480), (video, HERO)] {
            let key: Key = (url.into(), side);
            // Quella bassa di prima, già sul disco, va sostituita.
            if side == 480 && url == wide {
                image::RgbImage::new(480, 270).save_with_format(file_of(&dir, &key), image::ImageFormat::Png).unwrap();
            }
            let one = load(&agent, &dir, None, key.clone());
            let pixels = one.pixels.expect("non arriva");
            let stored = image::load_from_memory(&std::fs::read(file_of(&dir, &key)).unwrap()).unwrap();
            println!("{side}: scaricata {}x{} in {} byte, mostrata {}x{}", stored.width(), stored.height(), std::fs::metadata(file_of(&dir, &key)).unwrap().len(), pixels.width(), pixels.height());
            assert!(is_hero(side) || stored.height() * 4 >= side * 3, "{side}: ingrandita da {}", stored.height());
        }
        // Senza rete alla scheda basta quella più grande già sul disco.
        let gone: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_nanos(1))).build().into();
        let one = load(&gone, &dir, None, (wide.into(), 360));
        assert!(one.pixels.is_some_and(|p| p.width() == 360) && one.small.is_some(), "senza rete la scheda resta vuota");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn what_the_network_loses_is_asked_again_but_not_forever() {
        let dir = std::env::temp_dir().join(format!("kalulu-perse-{}", std::process::id()));
        let mut covers = Covers::new(dir.clone(), || {});
        let key: Key = ("https://prova/persa".into(), SMALL);
        covers.asked.insert(key.clone());
        let mut waits = Vec::new();
        for i in 0..TRIES {
            covers.queue.0.lock().unwrap().done.push(Loaded::nothing(key.clone(), true));
            covers.collect();
            waits.extend(covers.again_in().map(|w| w.as_secs()));
            assert!(covers.again_in().is_none(), "si aspetta due volte");
            // Senza `again`: rimetterla in coda la farebbe cercare davvero.
            (covers.waiting, covers.lost) = (false, Vec::new());
            assert_eq!(covers.given.len(), usize::from(i == TRIES - 1));
        }
        assert_eq!((waits.len() as u32, &waits[..5]), (TRIES - 1, &[2, 4, 8, 16, 16][..]));
        // Quella che non esiste non si richiede subito, ma alla pagina dopo sì. Una coda che nessuno svuota:
        covers.queue = Default::default();
        covers.given.clear();
        covers.queue.0.lock().unwrap().done.push(Loaded::nothing(key.clone(), false));
        covers.collect();
        assert!(covers.again_in().is_none() && covers.asked.contains(&key));
        covers.step_back();
        assert_eq!(covers.queue.0.lock().unwrap().later, [key.clone()]);
        assert!(covers.given.is_empty() && !covers.tries.contains_key(&key));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Un server finto: a ogni indirizzo la sua risposta, e conta le domande.
    fn server(answer: impl Fn(&str, usize) -> (u16, Vec<u8>) + Send + Sync + 'static) -> (String, Arc<Mutex<Vec<String>>>) {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (address, asked) = (format!("http://{}", listener.local_addr().unwrap()), Arc::new(Mutex::new(Vec::new())));
        let all: Arc<Mutex<Vec<String>>> = asked.clone();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
                let path = lines.next().unwrap_or_default().split(' ').nth(1).unwrap_or_default().to_owned();
                lines.take_while(|l| !l.is_empty()).for_each(drop);
                let before = all.lock().unwrap().iter().filter(|p| **p == path).count();
                all.lock().unwrap().push(path.clone());
                let (code, body) = answer(&path, before);
                // Zero: cade la linea.
                if code > 0 {
                    write!(stream, "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).ok();
                    stream.write_all(&body).ok();
                }
            }
        });
        (address, asked)
    }

    fn png(side: u32) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(side, side, image::Rgb([200, 30, 30])).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_dropped_line_a_login_page_and_a_missing_picture() {
        let dir = std::env::temp_dir().join(format!("kalulu-guai-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (to, asked) = server(|path, before| match path {
            "/cade" if before == 0 => (0, vec![]),
            "/accesso" if before == 0 => (200, b"<html>Accedi alla rete</html>".to_vec()),
            "/manca" => (404, vec![]),
            _ => (200, png(300)),
        });
        let one = |path: &str| load(&agent(), &dir, None, (format!("{to}{path}"), SMALL));
        // Una linea caduta si riprende da sola.
        assert!(one("/cade").pixels.is_some());
        assert_eq!(asked.lock().unwrap().len(), 2);
        // Una pagina non è un'immagine: non resta sul disco, e dopo si richiede.
        let page = one("/accesso");
        assert!(page.lost && page.pixels.is_none());
        assert!(one("/accesso").pixels.is_some());
        let missing = one("/manca");
        assert!(!missing.lost && missing.pixels.is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn another_size_on_the_disk_is_enough() {
        let dir = std::env::temp_dir().join(format!("kalulu-misure-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (to, asked) = server(|_, _| (0, vec![]));
        let url = format!("{to}/a");
        std::fs::write(file_of(&dir, &(url.clone(), 480)), png(480)).unwrap();
        // Una più grande c'è: la rete non serve.
        let small = load(&agent(), &dir, None, (url.clone(), SMALL));
        assert!(small.pixels.is_some_and(|p| p.width() == SMALL) && asked.lock().unwrap().is_empty());
        // Una più piccola fa da segnaposto, ma quella giusta si cerca ancora.
        let url = format!("{to}/b");
        std::fs::write(file_of(&dir, &(url.clone(), SMALL)), png(SMALL)).unwrap();
        let card = load(&agent(), &dir, None, (url, 480));
        assert!(card.lost && card.pixels.is_none() && card.small.is_some());
        std::fs::remove_dir_all(&dir).ok();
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
            covers.queue.0.lock().unwrap().done.push(Loaded { key: key(i), pixels, haze: None, veil: None, small: None, tint: Rgb::new(0, 0, 0), lost: false });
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
