//! Quello che si muove dietro alla musica: copertine animate, filmati di Spotify, videoclip e immagini
//! degli artisti. Qui si trovano gli indirizzi e si decide cosa mostrare; disegnare tocca alla grafica.

mod apple;
mod canvas;
mod cut;
mod names;
mod plan;
mod web;

pub use apple::{ArtistArt, Cover, Size, Unavailable};
pub use canvas::Query;
pub use cut::{cut, middle};

use apple::Apple;
use canvas::Canvas;
use kalulu_data::Data;
use kalulu_spotify::Spotify;
use kalulu_youtube::pages::Song;
use kalulu_youtube::{Counterpart, Error, Hints, Segment, YouTube};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::collections::HashSet;
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};
use web::{Http, Web, is_apple, is_spotify};

const DAY: i64 = 24 * 60 * 60 * 1000;
const FOUND_MS: i64 = 30 * DAY;
const MISS_MS: i64 = 7 * DAY;
const VIDEOS: &str = "music_video";
const RETRY: Duration = Duration::from_secs(30);
const RECOVER: Duration = Duration::from_secs(5);
/// Del videoclip si mostrano pezzetti così.
const CLIP_MS: u64 = 3_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    MusicVideo,
    SpotifyCanvas,
    AppleMusic,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Le copertine animate di Apple Music.
    pub covers: bool,
    /// Videoclip e filmati di Spotify al posto della copertina.
    pub canvas: bool,
    /// Il filmato sulla schermata di blocco dell'iPhone, anche con copertine animate e Canvas spenti nel player.
    pub lock: bool,
    /// Chi viene prima. Chi manca va in fondo.
    pub order: Vec<Source>,
    pub off: Vec<Source>,
    pub cover_size: Size,
    /// I videoclip di YouTube: da guardare e come Canvas.
    pub videos: bool,
    /// Altezza dei videoclip e di quelli usati come Canvas; 0 decide Kalulu.
    pub video_height: u32,
    pub canvas_height: u32,
    pub artist_images: bool,
    pub artist_videos: bool,
    pub artist_video_size: Size,
    /// Quanto spazio possono prendere i filmati salvati.
    pub disk_bytes: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            covers: false,
            canvas: false,
            lock: true,
            order: vec![
                Source::MusicVideo,
                Source::SpotifyCanvas,
                Source::AppleMusic,
            ],
            off: Vec::new(),
            cover_size: Size::Medium,
            videos: true,
            video_height: 480,
            canvas_height: 480,
            artist_images: false,
            artist_videos: false,
            artist_video_size: Size::Medium,
            disk_bytes: 512 << 20,
        }
    }
}

impl Settings {
    /// Le fonti per la schermata di blocco, in ordine. I videoclip no: si guardano solo dalla rete.
    pub fn lock_sources(&self) -> Vec<Source> {
        if !self.lock {
            return Vec::new();
        }
        let mut all = Self { covers: true, canvas: true, videos: false, ..self.clone() }.sources();
        all.retain(|s| *s != Source::MusicVideo);
        all
    }

    /// Le fonti accese, in ordine.
    pub fn sources(&self) -> Vec<Source> {
        let mut all = self.order.clone();
        all.extend(Self::default().order);
        let mut seen = Vec::new();
        for source in all {
            let on = match source {
                Source::AppleMusic => self.covers,
                Source::SpotifyCanvas => self.canvas,
                Source::MusicVideo => self.canvas && self.videos,
            };
            if on && !self.off.contains(&source) && !seen.contains(&source) {
                seen.push(source);
            }
        }
        seen
    }
}

/// Un filmato pronto da mostrare.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub source: Source,
    /// MP4, WebM o HLS.
    pub url: String,
    /// Da mandare con ogni richiesta.
    pub headers: Vec<(String, String)>,
    pub tall: Option<String>,
    pub preview: Option<String>,
    pub tall_preview: Option<String>,
    /// I pezzi da mostrare a giro, in millisecondi. Vuoto: tutto, ricominciando.
    pub parts: Vec<(u64, u64)>,
    /// Chi l'ha dato, per il videoclip.
    profile: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub song: Option<String>,
    pub clips: Vec<Clip>,
    pub pending: Vec<Source>,
    order: Vec<Source>,
}

impl Clip {
    /// Solo l'indirizzo, da mostrare tutto.
    pub fn simple(source: Source, url: String) -> Self {
        clip(source, url)
    }
}

impl State {
    /// Il filmato da mostrare. Finché una fonte più importante sta cercando, si aspetta.
    pub fn clip(&self) -> Option<&Clip> {
        self.best(|_| true)
    }

    /// Solo la copertina animata, dove il Canvas non si vede.
    pub fn cover(&self) -> Option<&Clip> {
        self.best(|s| s == Source::AppleMusic)
    }

    /// Solo quello che fa da sfondo.
    pub fn backdrop(&self) -> Option<&Clip> {
        self.best(|s| s != Source::AppleMusic)
    }

    fn best(&self, wanted: impl Fn(Source) -> bool) -> Option<&Clip> {
        for source in self.order.iter().filter(|s| wanted(**s)) {
            let found = self.clips.iter().find(|c| c.source == *source);
            if found.is_some() || self.pending.contains(source) {
                return found;
            }
        }
        None
    }
}

/// Copiarlo costa poco.
#[derive(Clone)]
pub struct Visuals(Arc<Inner>);

struct Inner {
    youtube: YouTube,
    data: Data,
    web: Arc<dyn Web>,
    apple: Apple,
    canvas: Canvas,
    folder: PathBuf,
    spotify: Mutex<Option<Spotify>>,
    settings: Mutex<Settings>,
    state: Mutex<Arc<State>>,
    song: Mutex<Option<Song>>,
    /// Cambia a ogni brano: le ricerche vecchie non scrivono più.
    turn: AtomicU64,
    recovered: Mutex<HashSet<String>>,
    changed: Box<dyn Fn() + Send + Sync>,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    id: String,
    map: Vec<(u64, u64, u64)>,
}

fn random(limit: u64) -> u64 {
    RandomState::new().hash_one(limit) % limit.max(1)
}

/// Quattro momenti a caso del videoclip.
fn parts(duration_ms: u64, random: impl Fn(u64) -> u64) -> Vec<(u64, u64)> {
    if duration_ms == 0 {
        return Vec::new();
    }
    let length = CLIP_MS.min(duration_ms);
    let start = || random(duration_ms - length + 1);
    std::iter::repeat_with(start)
        .take(4)
        .map(|start| (start, start + length))
        .collect()
}

/// Riprova tre volte, a trenta secondi, finché `still` è vero.
fn patiently<T>(
    still: impl Fn() -> bool,
    find: impl Fn() -> Result<Option<T>, Error>,
) -> Option<T> {
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(RETRY);
        }
        if !still() {
            return None;
        }
        match find() {
            Ok(found) => return found,
            Err(e) if !e.is_network() => return None,
            Err(_) => {}
        }
    }
    None
}

impl Visuals {
    /// `folder` tiene i filmati salvati. `changed` viene chiamata, da un altro filo, quando lo stato cambia.
    pub fn new(
        youtube: YouTube,
        data: Data,
        folder: PathBuf,
        changed: Box<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self::with(Arc::new(Http::default()), youtube, data, folder, changed)
    }

    fn with(
        web: Arc<dyn Web>,
        youtube: YouTube,
        data: Data,
        folder: PathBuf,
        changed: Box<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self(Arc::new(Inner {
            apple: Apple::new(web.clone(), data.clone()),
            canvas: Canvas::new(web.clone()),
            youtube,
            data,
            web,
            folder,
            spotify: Mutex::default(),
            settings: Mutex::default(),
            state: Mutex::default(),
            song: Mutex::default(),
            turn: AtomicU64::new(0),
            recovered: Mutex::default(),
            changed,
        }))
    }

    pub fn state(&self) -> Arc<State> {
        self.0.state.lock().unwrap().clone()
    }

    fn settings(&self) -> MutexGuard<'_, Settings> {
        self.0.settings.lock().unwrap()
    }

    pub fn set_settings(&self, settings: Settings) {
        if std::mem::replace(&mut *self.settings(), settings.clone()) != settings {
            let song = self.0.song.lock().unwrap().clone();
            self.start(song);
        }
    }

    /// L'account con cui chiedere i filmati direttamente a Spotify.
    pub fn set_spotify(&self, spotify: Option<Spotify>) {
        *self.0.spotify.lock().unwrap() = spotify;
    }

    /// Ricerca i filmati del brano di adesso: serve quando cambia dove si possono prendere.
    pub fn again(&self) {
        let song = self.0.song.lock().unwrap().clone();
        self.start(song);
    }

    /// Il brano da mostrare; `None` quando il player non si vede, per non usare la rete.
    pub fn show(&self, song: Option<&Song>) {
        if self.0.song.lock().unwrap().as_ref().map(|s| &s.id) != song.map(|s| &s.id) {
            self.start(song.cloned());
        }
    }

    fn start(&self, song: Option<Song>) {
        let turn = self.0.turn.fetch_add(1, SeqCst) + 1;
        *self.0.song.lock().unwrap() = song.clone();
        self.0.recovered.lock().unwrap().clear();
        let order = match &song {
            Some(song) if !song.is_podcast() => self.settings().sources(),
            _ => Vec::new(),
        };
        self.change(turn, |state| {
            *state = State {
                song: song.as_ref().map(|s| s.id.clone()),
                clips: Vec::new(),
                pending: order.clone(),
                order: order.clone(),
            }
        });
        for source in order {
            let (this, song) = (self.clone(), song.clone().unwrap_or_default());
            std::thread::spawn(move || {
                let clip = this.find(source, &song, turn);
                this.change(turn, |state| {
                    state.pending.retain(|s| *s != source);
                    state.clips.extend(clip);
                });
            });
        }
    }

    fn change(&self, turn: u64, edit: impl FnOnce(&mut State)) {
        {
            let mut state = self.0.state.lock().unwrap();
            if self.0.turn.load(SeqCst) != turn {
                return;
            }
            edit(Arc::make_mut(&mut state));
        }
        (self.0.changed)();
    }

    fn find(&self, source: Source, song: &Song, turn: u64) -> Option<Clip> {
        let still = || self.0.turn.load(SeqCst) == turn;
        match source {
            Source::MusicVideo => patiently(still, || self.video_clip(song, &HashSet::new(), self.canvas_height())),
            Source::SpotifyCanvas => {
                let account = self.0.spotify.lock().unwrap().clone();
                let url = self.0.canvas.find(&query(song), account.as_ref());
                url.ok().flatten().map(|url| clip(source, url))
            }
            Source::AppleMusic => {
                let cover = self.cover(song)?;
                Some(Clip {
                    tall: cover.tall,
                    preview: cover.preview,
                    tall_preview: cover.tall_preview,
                    ..clip(source, cover.url)
                })
            }
        }
    }

    /// L'altezza dei videoclip che fanno da Canvas: sono sfondi, senza una scelta basta la 720.
    fn canvas_height(&self) -> u32 {
        Some(self.settings().canvas_height).filter(|h| *h > 0).unwrap_or(720)
    }

    fn video_clip(&self, song: &Song, excluded: &HashSet<String>, height: u32) -> Result<Option<Clip>, Error> {
        let id = if song.is_video() {
            song.id.clone()
        } else {
            match self.music_video(song)? {
                Some(found) => found.id,
                None => return Ok(None),
            }
        };
        let video = self
            .0
            .youtube
            .video(&id, height, &Hints::default(), excluded)?;
        Ok(Some(Clip {
            headers: video.headers,
            parts: parts(video.duration_ms, random),
            profile: video.profile,
            ..clip(Source::MusicVideo, video.url)
        }))
    }

    /// Il videoclip da guardare a tempo col brano, e dove si trova ogni pezzo della musica.
    pub fn film(&self, song: &Song) -> Result<Option<(Clip, Vec<Segment>)>, Error> {
        let map = if song.is_video() { Vec::new() } else { self.music_video(song)?.map(|c| c.map).unwrap_or_default() };
        let height = Some(self.settings().video_height).filter(|h| *h > 0).unwrap_or(1080);
        let clip = self.video_clip(song, &HashSet::new(), height)?;
        Ok(clip.map(|clip| (Clip { parts: Vec::new(), ..clip }, map)))
    }

    /// Il videoclip di un brano, con la corrispondenza dei tempi se YouTube la dà. Si ricorda per un mese.
    pub fn music_video(&self, song: &Song) -> Result<Option<Counterpart>, Error> {
        if let Ok(Some((saved, age))) = self.0.data.get_with_age::<Option<Saved>>(VIDEOS, &song.id)
            && age <= if saved.is_some() { FOUND_MS } else { MISS_MS }
        {
            return Ok(saved.map(|s| Counterpart {
                id: s.id,
                song: None,
                map: s
                    .map
                    .into_iter()
                    .map(|(from, to, length)| Segment { from, to, length })
                    .collect(),
            }));
        }
        let found = self.0.youtube.other_version(song)?;
        let saved = found.as_ref().map(|c| Saved {
            id: c.id.clone(),
            map: c.map.iter().map(|s| (s.from, s.to, s.length)).collect(),
        });
        let _ = self.0.data.put(VIDEOS, &song.id, &saved);
        Ok(found)
    }

    /// La copertina animata, anche per un album da aprire.
    pub fn cover(&self, song: &Song) -> Option<Cover> {
        let artists: Vec<&str> = song.artists.iter().map(|a| a.name.as_str()).collect();
        let size = self.settings().cover_size;
        self.0.apple.cover(
            &song.title,
            &artists.join(", "),
            song.album.as_ref().map(|a| a.name.as_str()),
            // Senza il segno "esplicito" non si sa: YouTube lo dimentica spesso.
            song.explicit.then_some(true),
            size,
            &self.0.youtube.locale(),
        )
    }

    /// Immagine, filmato e logo di un artista, secondo le impostazioni.
    pub fn artist(&self, name: &str) -> Result<Option<ArtistArt>, Unavailable> {
        let wanted = self.settings().clone();
        self.0.apple.artist(
            name,
            (wanted.artist_images, wanted.artist_videos),
            wanted.artist_video_size,
            &self.0.youtube.locale(),
        )
    }

    /// Il filmato da far girare dietro a un brano qualunque, già scaricato: il Canvas, o la copertina animata.
    pub fn backdrop_of(&self, song: &Song) -> Option<PathBuf> {
        self.saved_from(song, &[Source::SpotifyCanvas, Source::AppleMusic])
    }

    /// Il primo filmato che si trova tra queste fonti, già scaricato. I videoclip si guardano solo dalla rete.
    pub fn saved_from(&self, song: &Song, sources: &[Source]) -> Option<PathBuf> {
        sources.iter().find_map(|source| match source {
            Source::SpotifyCanvas => {
                let account = self.0.spotify.lock().unwrap().clone();
                self.save(&self.0.canvas.find(&query(song), account.as_ref()).ok()??)
            }
            Source::AppleMusic => {
                let cover = self.cover(song)?;
                self.save(&cover.tall.unwrap_or(cover.url))
            }
            Source::MusicVideo => None,
        })
    }

    /// Cerca in anticipo per il brano dopo, così quando parte è già pronto.
    pub fn prepare(&self, song: &Song) {
        let (this, song) = (self.clone(), song.clone());
        let sources = self.settings().sources();
        std::thread::spawn(move || {
            if sources.contains(&Source::AppleMusic)
                && let Some(cover) = this.cover(&song)
            {
                this.save(&cover.url);
            }
            if sources.contains(&Source::MusicVideo) && !song.is_video() {
                let _ = this.music_video(&song);
            }
        });
    }

    /// Un filmato non si vede: si passa alla fonte dopo. Il videoclip si richiede una volta a un altro client.
    pub fn failed(&self, url: &str) {
        let turn = self.0.turn.load(SeqCst);
        let state = self.state();
        let Some(broken) = state.clips.iter().find(|c| c.url == url).cloned() else {
            return;
        };
        let song = self.0.song.lock().unwrap().clone();
        let again = broken.source == Source::MusicVideo
            && self
                .0
                .recovered
                .lock()
                .unwrap()
                .insert(broken.profile.clone())
            && self.0.recovered.lock().unwrap().len() == 1;
        self.change(turn, |state| {
            state.clips.retain(|c| c.url != url);
            if again {
                state.pending.push(broken.source);
            }
        });
        let Some(song) = song.filter(|_| again) else {
            return;
        };
        let this = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(RECOVER);
            if this.0.turn.load(SeqCst) != turn {
                return;
            }
            let clip = this.video_clip(&song, &[broken.profile].into(), this.canvas_height());
            this.change(turn, |state| {
                state.pending.retain(|s| *s != Source::MusicVideo);
                state.clips.extend(clip.ok().flatten());
            });
        });
    }

    /// Scarica un filmato di Apple o Spotify e dice dov'è. Se c'è già non usa la rete.
    pub fn save(&self, url: &str) -> Option<PathBuf> {
        let name: String = Sha1::digest(url)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let path = self.0.folder.join(format!("{name}.mp4"));
        if let Ok(file) = std::fs::File::options().append(true).open(&path) {
            // L'ultimo uso decide chi si butta per primo.
            let _ = file.set_modified(SystemTime::now());
            return Some(path);
        }
        let allowed = |url: &str| is_apple(url) || is_spotify(url);
        let body = plan::fetch(self.0.web.as_ref(), url, allowed)?;
        std::fs::create_dir_all(&self.0.folder).ok()?;
        let part = path.with_extension(format!("{:x}.part", random(u64::MAX)));
        let written = std::fs::write(&part, body).and_then(|()| std::fs::rename(&part, &path));
        if written.is_err() {
            let _ = std::fs::remove_file(&part);
            return None;
        }
        let limit = self.settings().disk_bytes;
        prune(&self.0.folder, limit, &path);
        Some(path)
    }

    /// Quanto spazio prendono i filmati salvati.
    pub fn disk_used(&self) -> u64 {
        files(&self.0.folder).iter().map(|f| f.1).sum()
    }

    /// Dimentica tutto quello che ha trovato e scaricato.
    pub fn clear(&self) {
        self.0.apple.clear();
        let _ = self.0.data.delete(VIDEOS, None);
        prune(&self.0.folder, 0, Path::new(""));
    }
}

fn clip(source: Source, url: String) -> Clip {
    Clip {
        source,
        url,
        headers: Vec::new(),
        tall: None,
        preview: None,
        tall_preview: None,
        parts: Vec::new(),
        profile: String::new(),
    }
}

fn query(song: &Song) -> Query {
    Query {
        title: song.title.clone(),
        artists: song.artists.iter().map(|a| a.name.clone()).collect(),
        album: song.album.as_ref().map(|a| a.name.clone()),
        duration_ms: song.duration.map(|d| u64::from(d) * 1000),
    }
}

/// Solo i nostri filmati e le loro prime immagini, dal più vecchio.
fn files(folder: &Path) -> Vec<(SystemTime, u64, PathBuf)> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut files: Vec<_> = entries
        .filter(|e| e.path().extension().is_some_and(|x| x == "mp4" || x == "jpg"))
        .filter_map(|e| {
            let info = e.metadata().ok()?;
            Some((info.modified().ok()?, info.len(), e.path()))
        })
        .collect();
    files.sort();
    files
}

fn prune(folder: &Path, limit: u64, keep: &Path) {
    let files = files(folder);
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    for (_, size, path) in files {
        if total <= limit {
            break;
        }
        if path != keep && std::fs::remove_file(&path).is_ok() {
            total -= size;
        }
    }
}

/// Si accorge di un filmato fermo: quindici secondi senza un'immagine nuova.
#[derive(Debug, Default)]
pub struct Watchdog {
    frames: u64,
    since: Option<Instant>,
}

impl Watchdog {
    /// Da chiamare ogni tanto con quante immagini sono state disegnate.
    pub fn is_stuck(&mut self, now: Instant, frames: u64, playing: bool) -> bool {
        if !playing || frames != self.frames {
            self.frames = frames;
            self.since = playing.then_some(now);
            return false;
        }
        now - *self.since.get_or_insert(now) >= Duration::from_secs(15)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apple::tests::{Fake, pages};
    use kalulu_youtube::Locale;
    use serde_json::json;

    fn visuals(folder: &Path, web: Fake) -> Visuals {
        let locale = Locale {
            language: "it".into(),
            country: "IT".into(),
        };
        let youtube = YouTube::new(locale, None);
        let data = Data::in_memory().unwrap();
        Visuals::with(Arc::new(web), youtube, data, folder.into(), Box::new(|| {}))
    }

    fn wait(visuals: &Visuals) -> Arc<State> {
        for _ in 0..200 {
            if visuals.state().pending.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        visuals.state()
    }

    #[test]
    fn ordine_delle_fonti() {
        let mut settings = Settings {
            covers: true,
            order: vec![Source::AppleMusic, Source::AppleMusic],
            ..Default::default()
        };
        assert_eq!(settings.sources(), [Source::AppleMusic]);
        settings.canvas = true;
        settings.off = vec![Source::SpotifyCanvas];
        assert_eq!(settings.sources(), [Source::AppleMusic, Source::MusicVideo]);
        settings.videos = false;
        assert_eq!(settings.sources(), [Source::AppleMusic]);
    }

    #[test]
    fn aspetta_la_fonte_piu_importante() {
        let mut state = State {
            order: vec![
                Source::MusicVideo,
                Source::SpotifyCanvas,
                Source::AppleMusic,
            ],
            pending: vec![Source::SpotifyCanvas],
            clips: vec![clip(Source::AppleMusic, "a".into())],
            ..Default::default()
        };
        assert_eq!(state.clip(), None);
        state.pending.clear();
        assert_eq!(state.clip().unwrap().url, "a");
        state.clips.push(clip(Source::MusicVideo, "v".into()));
        assert_eq!(state.cover().unwrap().url, "a");
        assert_eq!(state.backdrop().unwrap().url, "v");
        state.pending.push(Source::SpotifyCanvas);
        assert_eq!(state.clip().unwrap().url, "v");
    }

    #[test]
    fn pezzi_del_videoclip() {
        assert_eq!(parts(10_000, |max| max - 1), [(7_000, 10_000); 4]);
        assert_eq!(parts(2_000, |_| 0), [(0, 2_000); 4]);
        assert!(parts(0, |_| 0).is_empty());
        assert!((0..50).all(|_| random(7) < 7));
    }

    #[test]
    fn segue_il_brano_e_salva() {
        let songs = json!([{ "kind": "song", "trackId": 2, "trackName": "Hello", "artistName": "Adele",
            "collectionId": 20, "collectionName": "25" }]);
        let mut web = Fake {
            pages: pages(songs),
            ..Default::default()
        };
        let list = "#EXTM3U\n#EXTINF:1,\na.mp4\n";
        web.pages.push(("/v/a720.m3u8", 200, list.into()));
        web.pages.push(("/v/a.mp4", 200, "filmato".into()));
        let folder = tempfile::tempdir().unwrap();
        let visuals = visuals(folder.path(), web);
        visuals.set_settings(Settings {
            covers: true,
            ..Default::default()
        });
        let song = Song {
            id: "abc".into(),
            title: "Hello".into(),
            artists: vec![kalulu_youtube::pages::ArtistRef {
                id: None,
                name: "Adele".into(),
            }],
            album: Some(kalulu_youtube::pages::AlbumRef {
                id: None,
                name: "25".into(),
            }),
            ..Default::default()
        };
        visuals.show(Some(&song));
        let url = wait(&visuals).clip().unwrap().url.clone();
        let path = visuals.save(&url).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"filmato");
        assert_eq!(visuals.disk_used(), 7);
        assert_eq!(visuals.save("https://example.com/a.mp4"), None);
        visuals.failed(&url);
        assert_eq!(visuals.state().clip(), None);
        visuals.show(None);
        assert_eq!(*visuals.state(), State::default());
        visuals.clear();
        assert_eq!(visuals.disk_used(), 0);
    }

    #[test]
    fn butta_i_piu_vecchi() {
        let folder = tempfile::tempdir().unwrap();
        let file = |name: &str, age: u64| {
            let path = folder.path().join(name);
            std::fs::write(&path, [0; 10]).unwrap();
            let file = std::fs::File::options().append(true).open(&path).unwrap();
            let at = SystemTime::now() - Duration::from_secs(age);
            file.set_modified(at).unwrap();
            path
        };
        let (old, new, other) = (file("a.mp4", 90), file("b.mp4", 10), file("c.txt", 99));
        prune(folder.path(), 10, &new);
        assert!(!old.exists() && new.exists() && other.exists());
    }

    #[test]
    fn filmato_fermo() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut dog = Watchdog::default();
        assert!(!dog.is_stuck(at(0), 0, true));
        assert!(!dog.is_stuck(at(14), 0, true));
        assert!(dog.is_stuck(at(15), 0, true));
        assert!(!dog.is_stuck(at(16), 5, true));
        assert!(!dog.is_stuck(at(20), 5, false));
        assert!(!dog.is_stuck(at(40), 5, true));
    }

    #[test]
    fn la_schermata_di_blocco_non_dipende_dal_player() {
        let mut settings = Settings::default();
        assert!(settings.sources().is_empty());
        assert_eq!(settings.lock_sources(), [Source::SpotifyCanvas, Source::AppleMusic]);
        settings.off = vec![Source::SpotifyCanvas];
        assert_eq!(settings.lock_sources(), [Source::AppleMusic]);
        settings.lock = false;
        assert!(settings.lock_sources().is_empty());
    }

    #[test]
    #[ignore = "usa la rete"]
    fn schermata_di_blocco_dal_vivo() {
        let folder = tempfile::tempdir().unwrap();
        let visuals = Visuals::new(YouTube::new(Locale::system(), None), Data::in_memory().unwrap(), folder.path().into(), Box::new(|| {}));
        for (title, artist, album) in [("Blinding Lights", "The Weeknd", "After Hours"), ("bad guy", "Billie Eilish", "WHEN WE ALL FALL ASLEEP, WHERE DO WE GO?"), ("Espresso", "Sabrina Carpenter", "Short n' Sweet")] {
            let mut song = Song { id: title.into(), title: title.into(), ..Default::default() };
            song.artists = vec![kalulu_youtube::pages::ArtistRef { name: artist.into(), ..Default::default() }];
            song.album = Some(kalulu_youtube::pages::AlbumRef { name: album.into(), ..Default::default() });
            for source in Settings::default().lock_sources() {
                let film = visuals.saved_from(&song, &[source]);
                let made = film.as_ref().map(|f| cut(&std::fs::read(f).unwrap(), 0.75).is_some());
                println!("{title} {source:?}: {film:?} {:?} byte, ritaglio {made:?}", film.as_ref().map(|f| std::fs::metadata(f).unwrap().len()));
            }
        }
    }

    #[test]
    #[ignore = "usa la rete"]
    fn videoclip_dal_vivo() {
        let folder = tempfile::tempdir().unwrap();
        let youtube = YouTube::new(Locale::system(), None);
        let data = Data::in_memory().unwrap();
        let visuals = Visuals::new(youtube.clone(), data, folder.path().into(), Box::new(|| {}));
        let found = youtube
            .search_only("Adele Hello", kalulu_youtube::pages::Filter::Songs)
            .unwrap();
        let song = found
            .items
            .into_iter()
            .find_map(|i| match i {
                kalulu_youtube::pages::Item::Song(s) => Some(s),
                _ => None,
            })
            .unwrap();
        let clip = visuals.video_clip(&song, &HashSet::new(), 480).unwrap().unwrap();
        println!("{} → {} {:?}", song.title, clip.profile, clip.parts);
        assert_eq!(clip.parts.len(), 4);
    }
}
