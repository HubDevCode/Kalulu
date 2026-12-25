//! Un'importazione dall'inizio alla fine: legge, trova i brani, li salva.

use crate::web::{Http, Loading, Provider, Web, provider_of};
use crate::{Error, MAX_TRACKS, Source, Track, decode, load_link, matching, parse, prepare_file};
use kalulu_core::{Duplicates, PlaylistError, Playlists, Votes};
use kalulu_data::{Data, Playlist};
use kalulu_files::LocalFiles;
use kalulu_youtube::YouTube;
use kalulu_youtube::pages::{Filter, Item, Song};
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// I brani già riconosciuti: importando di nuovo la stessa playlist non si cercano più.
const FOUND: &str = "brani importati";
const WORKERS: usize = 4;
const TRIES: u32 = 3;

/// Chi cerca su YouTube Music.
pub trait Finder: Send + Sync {
    fn search(&self, query: &str) -> Result<Vec<Song>, String>;
    fn song(&self, id: &str) -> Result<Option<Song>, String>;
    /// Quelli che esistono, in qualunque ordine.
    fn songs(&self, ids: &[&str]) -> Result<Vec<Song>, String> {
        let found: Result<Vec<_>, _> = ids.iter().map(|id| self.song(id)).collect();
        Ok(found?.into_iter().flatten().collect())
    }
    /// Titolo, copertina e brani di una playlist di YouTube.
    fn playlist(&self, id: &str) -> Result<(String, Option<String>, Vec<Song>), String>;
}

impl<T: Finder + ?Sized> Finder for Arc<T> {
    fn search(&self, query: &str) -> Result<Vec<Song>, String> {
        (**self).search(query)
    }
    fn song(&self, id: &str) -> Result<Option<Song>, String> {
        (**self).song(id)
    }
    fn songs(&self, ids: &[&str]) -> Result<Vec<Song>, String> {
        (**self).songs(ids)
    }
    fn playlist(&self, id: &str) -> Result<(String, Option<String>, Vec<Song>), String> {
        (**self).playlist(id)
    }
}

impl Finder for YouTube {
    fn search(&self, query: &str) -> Result<Vec<Song>, String> {
        let found = self
            .search_only(query, Filter::Songs)
            .map_err(|e| e.to_string())?;
        let songs = found.items.into_iter().filter_map(|i| match i {
            Item::Song(s) => Some(s),
            _ => None,
        });
        Ok(songs.collect())
    }
    fn song(&self, id: &str) -> Result<Option<Song>, String> {
        let songs = Finder::songs(self, &[id])?;
        Ok(songs.into_iter().find(|s| s.id == id))
    }
    fn songs(&self, ids: &[&str]) -> Result<Vec<Song>, String> {
        YouTube::songs(self, ids).map_err(|e| e.to_string())
    }
    fn playlist(&self, id: &str) -> Result<(String, Option<String>, Vec<Song>), String> {
        let page = YouTube::playlist(self, id).map_err(|e| e.to_string())?;
        let songs = self
            .playlist_songs(id, |_| true)
            .map_err(|e| e.to_string())?;
        Ok((page.playlist.title, page.playlist.thumbnail, songs))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Destination {
    /// Una playlist nuova su questo computer.
    NewLocal,
    /// Una playlist nuova anche su YouTube Music.
    NewOnYouTube,
    Existing(String),
    /// I brani che piacciono.
    Liked,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// La playlist in cui sono finiti; `None` per i "mi piace".
    pub playlist: Option<String>,
    pub total: usize,
    /// Quanti sono stati aggiunti davvero: quelli che c'erano già non contano.
    pub added: usize,
    /// Quelli che su YouTube Music non ci sono.
    pub missing: Vec<Track>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    Matching {
        done: usize,
        total: usize,
        title: String,
        artist: String,
    },
    Saving {
        done: usize,
        total: usize,
    },
    Done(Outcome),
    Failed(Error),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub title: String,
    pub provider: Option<Provider>,
    /// Quale playlist è, partendo da uno, e quante se ne importano.
    pub index: (usize, usize),
    pub progress: Progress,
}

impl Status {
    pub fn is_running(&self) -> bool {
        matches!(
            self.progress,
            Progress::Matching { .. } | Progress::Saving { .. }
        )
    }
}

/// Copiarlo costa poco: le copie sono la stessa cosa.
#[derive(Clone)]
pub struct Importer(Arc<Inner>);

struct Inner {
    web: Box<dyn Web>,
    finder: Box<dyn Finder>,
    data: Data,
    files: LocalFiles,
    playlists: Playlists,
    votes: Votes,
    /// I brani delle playlist di YouTube lette da poco.
    known: Mutex<HashMap<String, Song>>,
    status: Mutex<Option<Status>>,
    stop: AtomicBool,
    changed: Box<dyn Fn() + Send + Sync>,
}

/// Il codice di una playlist di YouTube, da solo o dentro a un link.
fn youtube_list(input: &str) -> Option<String> {
    let input = input.trim();
    let id = match input.split_once("list=") {
        Some((_, rest)) => rest.split(['&', '#']).next()?,
        None => input,
    };
    let valid = id.len() >= 10
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c));
    valid.then(|| id.strip_prefix("VL").unwrap_or(id).into())
}

fn key(track: &Track, provider: Provider) -> String {
    let lower = |t: &str| t.trim().to_lowercase();
    let reference = track.reference.as_deref().unwrap_or_default();
    let parts = [
        &lower(&track.title),
        &lower(&track.artist),
        &lower(&track.album),
        reference,
    ];
    format!("{}\n{}", provider.name(), parts.join("\n"))
}

impl Importer {
    /// `changed` avvisa che c'è da ridisegnare.
    pub fn new(
        youtube: YouTube,
        data: Data,
        files: LocalFiles,
        playlists: Playlists,
        votes: Votes,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self::with(
            Box::<Http>::default(),
            Box::new(youtube),
            data,
            files,
            playlists,
            votes,
            Box::new(changed),
        )
    }

    fn with(
        web: Box<dyn Web>,
        finder: Box<dyn Finder>,
        data: Data,
        files: LocalFiles,
        playlists: Playlists,
        votes: Votes,
        changed: Box<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self(Arc::new(Inner {
            web,
            finder,
            data,
            files,
            playlists,
            votes,
            known: Mutex::default(),
            status: Mutex::default(),
            stop: AtomicBool::new(false),
            changed,
        }))
    }

    /// Come [`Importer::new`], cercando i brani con `finder`.
    pub fn with_finder(
        finder: Box<dyn Finder>,
        data: Data,
        files: LocalFiles,
        playlists: Playlists,
        votes: Votes,
    ) -> Self {
        let web = Box::<Http>::default();
        Self::with(web, finder, data, files, playlists, votes, Box::new(|| {}))
    }

    /// Trova i brani su YouTube Music senza salvarli. Aspetta la rete.
    pub fn resolve(&self, tracks: &[Track]) -> Result<Vec<Option<Song>>, Error> {
        self.find_all(tracks, None)
    }

    /// Un link, il codice di una playlist o un elenco incollato. Aspetta la rete.
    pub fn read(&self, input: &str, country: &str, loading: Loading) -> Result<Source, Error> {
        let input = input.trim();
        if input.is_empty() {
            return Err(Error::Empty);
        }
        let one_line = !input.contains('\n');
        match provider_of(input).filter(|_| one_line) {
            Some(Provider::YouTube) => {
                let id = youtube_list(input).ok_or(Error::BadLink)?;
                let (title, cover, songs) =
                    self.0.finder.playlist(&id).map_err(|_| Error::NotFound)?;
                if songs.is_empty() {
                    return Err(Error::Empty);
                }
                let tracks = songs.iter().map(|s| Track {
                    video_id: Some(s.id.clone()),
                    ..Track::of(&s.title, s.artist_names())
                });
                let source = Source {
                    title,
                    cover,
                    tracks: tracks.collect(),
                    provider: Some(Provider::YouTube),
                    csv: None,
                };
                self.0
                    .known
                    .lock()
                    .unwrap()
                    .extend(songs.into_iter().map(|s| (s.id.clone(), s)));
                Ok(source)
            }
            Some(_) => load_link(&*self.0.web, input, country, loading),
            None => {
                let tracks = parse(input, &|_| None)?;
                if tracks.is_empty() {
                    return Err(Error::NothingRecognized);
                }
                Ok(Source {
                    tracks,
                    ..Default::default()
                })
            }
        }
    }

    /// Un file CSV, TSV, M3U, JSON o di testo. I percorsi al suo interno partono dalla sua cartella.
    pub fn read_file(&self, path: &Path) -> Result<Source, Error> {
        let bytes = std::fs::read(path).map_err(|_| Error::Unreadable)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let source = prepare_file(&decode(&bytes)?, &name, &file_resolver(path))?;
        if source.csv.is_none() && source.tracks.is_empty() {
            return Err(Error::NothingRecognized);
        }
        Ok(source)
    }

    /// Una playlist che si chiama già così, per avvisare prima di crearne un'altra.
    pub fn existing(&self, name: &str) -> Option<Playlist> {
        let all = self.0.data.playlists(true).ok()?;
        all.into_iter().find(|p| p.name.trim() == name.trim())
    }

    pub fn status(&self) -> Option<Status> {
        self.0.status.lock().unwrap().clone()
    }

    /// Toglie dallo schermo un'importazione finita.
    pub fn dismiss(&self) {
        self.0.status.lock().unwrap().take_if(|s| !s.is_running());
        (self.0.changed)();
    }

    /// I brani già salvati restano.
    pub fn cancel(&self) {
        self.0.stop.store(true, Ordering::Relaxed);
    }

    /// Importa in un altro thread. Falso se un'altra importazione è in corso.
    pub fn start(&self, source: Source, name: &str, destination: Destination) -> bool {
        self.start_all(
            vec![Source {
                title: name.into(),
                ..source
            }],
            destination,
        )
    }

    /// Più playlist una dopo l'altra, ognuna col suo nome.
    pub fn start_all(&self, sources: Vec<Source>, destination: Destination) -> bool {
        let Some(first) = sources.first() else {
            return false;
        };
        {
            let mut status = self.0.status.lock().unwrap();
            if status.as_ref().is_some_and(Status::is_running) {
                return false;
            }
            self.0.stop.store(false, Ordering::Relaxed);
            *status = Some(first_status(first, (1, sources.len())));
        }
        (self.0.changed)();
        let this = self.clone();
        std::thread::spawn(move || {
            let count = sources.len();
            for (i, source) in sources.iter().enumerate() {
                *this.0.status.lock().unwrap() = Some(first_status(source, (i + 1, count)));
                let result = this.run(source, &destination);
                let stopped = result == Err(Error::Cancelled);
                // Con più playlist lo stato finale è quello dell'ultima.
                this.step(match result {
                    Ok(outcome) => Progress::Done(outcome),
                    Err(e) => Progress::Failed(e),
                });
                if stopped {
                    break;
                }
            }
        });
        true
    }

    fn step(&self, progress: Progress) {
        if let Some(status) = self.0.status.lock().unwrap().as_mut() {
            status.progress = progress;
        }
        (self.0.changed)();
    }

    fn stopped(&self) -> bool {
        self.0.stop.load(Ordering::Relaxed)
    }

    fn run(&self, source: &Source, destination: &Destination) -> Result<Outcome, Error> {
        let inner = &self.0;
        let from_csv = match &source.csv {
            Some(csv) if source.tracks.is_empty() => csv.tracks(&csv.guess(), &|_| None)?,
            _ => Vec::new(),
        };
        let tracks = if from_csv.is_empty() {
            &source.tracks
        } else {
            &from_csv
        };
        if tracks.is_empty() || source.title.trim().is_empty() {
            return Err(Error::Empty);
        }
        if tracks.len() > MAX_TRACKS {
            return Err(Error::TooMany);
        }
        let found = self.find_all(tracks, source.provider)?;
        let missing: Vec<Track> = tracks
            .iter()
            .zip(&found)
            .filter(|(_, s)| s.is_none())
            .map(|(t, _)| t.clone())
            .collect();
        let mut renamed = Vec::new();
        for (track, song) in tracks.iter().zip(&found) {
            let (Some(song), Some(title)) = (song, &track.custom_title) else {
                continue;
            };
            // Un nome scelto da chi ascolta non si tocca.
            let new = matches!(inner.data.song(&song.id), Ok(None));
            if new && *title != song.title {
                renamed.push((song.id.clone(), title.clone()));
            }
        }
        let songs: Vec<Song> = found.into_iter().flatten().collect();
        if songs.is_empty() {
            return Err(Error::NothingFound);
        }
        self.step(Progress::Saving {
            done: 0,
            total: songs.len(),
        });
        let mut outcome = Outcome {
            playlist: None,
            total: tracks.len(),
            added: 0,
            missing,
        };
        let save = |e: PlaylistError| match e {
            PlaylistError::LocalSong => Error::LocalFiles,
            e => Error::Save(e.to_string()),
        };
        if *destination == Destination::Liked {
            outcome.added = inner
                .votes
                .like_all(&songs)
                .map_err(|e| Error::Save(e.to_string()))?;
        } else {
            let local_song = songs.iter().any(|s| kalulu_youtube::elsewhere::is_unknown(&s.id));
            if *destination == Destination::NewOnYouTube && local_song {
                return Err(Error::LocalFiles);
            }
            let id = match destination {
                Destination::Existing(id) => id.clone(),
                _ => {
                    let on_youtube = *destination == Destination::NewOnYouTube;
                    let new = inner
                        .playlists
                        .create(&source.title, &[], on_youtube)
                        .map_err(save)?;
                    self.describe_source(&new.playlist, source);
                    new.playlist
                }
            };
            // Una playlist già importata riceve solo quello che manca, contando le copie.
            let songs = self.only_new(&id, songs)?;
            let progress = |done, total| {
                self.step(Progress::Saving { done, total });
                !self.stopped()
            };
            let added = inner
                .playlists
                .add(&id, &songs, Duplicates::Add, progress)
                .map_err(save)?;
            outcome.added = added.entries.len();
            outcome.playlist = Some(id);
        }
        for (id, title) in renamed {
            inner.data.set_custom_names(&id, Some(&title), None).ok();
        }
        if self.stopped() {
            Err(Error::Cancelled)
        } else {
            Ok(outcome)
        }
    }

    fn describe_source(&self, id: &str, source: &Source) {
        if let Ok(Some(playlist)) = self.0.data.playlist(id) {
            let changed = Playlist {
                cover: source.cover.clone(),
                source: source.provider.map(|p| p.name().into()),
                ..playlist
            };
            self.0.data.put_playlist(&changed, None).ok();
        }
    }

    /// I brani che nella playlist non ci sono ancora, contando le copie.
    pub fn only_new(&self, id: &str, songs: Vec<Song>) -> Result<Vec<Song>, Error> {
        let save = |e: kalulu_data::Error| Error::Save(e.to_string());
        let playlist = self.0.data.playlist(id).map_err(save)?;
        let id = playlist.map(|p| p.id).unwrap_or_default();
        let mut there: HashMap<String, usize> = HashMap::new();
        for entry in self.0.data.playlist_songs(&id).map_err(save)? {
            *there.entry(entry.song.id).or_default() += 1;
        }
        let new = |s: &Song| match there.get_mut(&s.id).filter(|n| **n > 0) {
            Some(left) => {
                *left -= 1;
                false
            }
            None => true,
        };
        Ok(songs.into_iter().filter(new).collect())
    }

    /// Trova tutti i brani, quattro alla volta. Si ferma se la ricerca non funziona.
    fn find_all(
        &self,
        tracks: &[Track],
        provider: Option<Provider>,
    ) -> Result<Vec<Option<Song>>, Error> {
        let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let found = Mutex::new(vec![None; tracks.len()]);
        let failure = Mutex::new(None);
        std::thread::scope(|scope| {
            for _ in 0..WORKERS.min(tracks.len()) {
                scope.spawn(|| {
                    while !self.stopped() && failure.lock().unwrap().is_none() {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(track) = tracks.get(i) else { break };
                        match self.find(track, provider) {
                            Ok(song) => found.lock().unwrap()[i] = song,
                            Err(e) => *failure.lock().unwrap() = Some(e),
                        }
                        self.step(Progress::Matching {
                            done: done.fetch_add(1, Ordering::Relaxed) + 1,
                            total: tracks.len(),
                            title: track.title.clone(),
                            artist: track.artist.clone(),
                        });
                    }
                });
            }
        });
        if self.stopped() {
            return Err(Error::Cancelled);
        }
        match failure.into_inner().unwrap() {
            Some(e) => Err(e),
            None => Ok(found.into_inner().unwrap()),
        }
    }

    fn find(&self, track: &Track, provider: Option<Provider>) -> Result<Option<Song>, Error> {
        let inner = &self.0;
        if let Some(file) = &track.file {
            return inner
                .files
                .song_at(file)
                .map_err(|e| Error::Save(e.to_string()));
        }
        if let Some(id) = &track.video_id
            && let Some(song) = inner.known.lock().unwrap().get(id)
        {
            return Ok(Some(song.clone()));
        }
        let key = provider
            .filter(|_| track.video_id.is_none())
            .map(|p| key(track, p));
        if let Some(key) = &key
            && let Ok(Some(song)) = inner.data.get::<Song>(FOUND, key)
            && matching::best(track, std::slice::from_ref(&song)).is_some()
        {
            return Ok(Some(song));
        }
        let mut attempt = 0;
        let song = loop {
            attempt += 1;
            match self.look_up(track, provider) {
                Ok(song) => break song,
                Err(_) if attempt < TRIES && !self.stopped() => {
                    std::thread::sleep(Duration::from_millis(500) * attempt);
                }
                Err(_) => return Err(Error::SearchFailed),
            }
        };
        if let (Some(key), Some(song)) = (&key, &song) {
            inner.data.put(FOUND, key, &json!(song)).ok();
        }
        Ok(song)
    }

    fn look_up(&self, track: &Track, provider: Option<Provider>) -> Result<Option<Song>, String> {
        let finder = &self.0.finder;
        if let Some(id) = &track.video_id
            && let Some(song) = finder.song(id)?
        {
            return Ok(Some(song));
        }
        for query in matching::queries(track, provider) {
            if let Some(song) = matching::best(track, &finder.search(&query)?) {
                return Ok(Some(song.clone()));
            }
        }
        Ok(None)
    }
}

fn first_status(source: &Source, index: (usize, usize)) -> Status {
    let total = source.tracks.len();
    Status {
        title: source.title.clone(),
        provider: source.provider,
        index,
        progress: Progress::Matching {
            done: 0,
            total,
            title: String::new(),
            artist: String::new(),
        },
    }
}

/// Trova i file scritti in una playlist, a partire dalla cartella in cui sta.
pub(crate) fn file_resolver(playlist: &Path) -> impl Fn(&str) -> Option<PathBuf> + use<> {
    let folder = playlist.parent().unwrap_or(Path::new(".")).to_path_buf();
    move |reference: &str| {
        let path = match url::Url::parse(reference) {
            Ok(url) if url.scheme() == "file" => url.to_file_path().ok()?,
            _ => folder.join(reference.replace('\\', "/")),
        };
        path.is_file().then_some(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::{Reply, Request};
    use kalulu_youtube::pages::ArtistRef;
    use std::time::Instant;

    struct NoWeb;
    impl Web for NoWeb {
        fn send(&self, _: &Request) -> Option<Reply> {
            None
        }
    }

    /// Conosce solo i brani di Mina, con il titolo come codice.
    #[derive(Default)]
    struct Catalog {
        searches: AtomicUsize,
        broken: AtomicBool,
    }

    fn song(title: &str) -> Song {
        Song {
            id: title.to_lowercase(),
            title: title.into(),
            artists: vec![ArtistRef {
                id: None,
                name: "Mina".into(),
            }],
            ..Default::default()
        }
    }

    impl Finder for Catalog {
        fn search(&self, query: &str) -> Result<Vec<Song>, String> {
            self.searches.fetch_add(1, Ordering::Relaxed);
            if self.broken.load(Ordering::Relaxed) {
                return Err("giù".into());
            }
            Ok(query.strip_suffix(" Mina").map(song).into_iter().collect())
        }
        fn song(&self, id: &str) -> Result<Option<Song>, String> {
            Ok((id == "abcdefghijk").then(|| song("Abcdefghijk")))
        }
        fn playlist(&self, _: &str) -> Result<(String, Option<String>, Vec<Song>), String> {
            Ok((
                "Di YouTube".into(),
                None,
                vec![song("Uno"), song("Due"), song("Uno")],
            ))
        }
    }

    fn scene() -> (Importer, Arc<Catalog>, Data) {
        let (data, catalog) = (Data::in_memory().unwrap(), Arc::new(Catalog::default()));
        let youtube = YouTube::new(
            kalulu_youtube::Locale {
                language: "it".into(),
                country: "IT".into(),
            },
            None,
        );
        let importer = Importer::with(
            Box::new(NoWeb),
            Box::new(catalog.clone()),
            data.clone(),
            LocalFiles::new(
                data.clone(),
                std::env::temp_dir().join("kalulu-prova-copertine"),
            ),
            Playlists::new(youtube.clone(), data.clone()),
            Votes::new(youtube, data.clone(), |_, _| {}),
            Box::new(|| {}),
        );
        (importer, catalog, data)
    }

    fn wait(importer: &Importer) -> Progress {
        let start = Instant::now();
        while importer.status().unwrap().is_running() {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
        importer.status().unwrap().progress
    }

    fn read(importer: &Importer, input: &str) -> Source {
        importer.read(input, "it", &mut |_, _| true).unwrap()
    }

    #[test]
    fn dal_testo_alla_playlist() {
        let (importer, catalog, data) = scene();
        let mut source = read(
            &importer,
            "Mina - Uno\nBattisti - Due\nMina - Tre\nhttps://youtu.be/abcdefghijk\nMina - Uno",
        );
        source.provider = Some(Provider::Deezer);
        assert!(importer.start(source.clone(), "Estate", Destination::NewLocal));
        let Progress::Done(first) = wait(&importer) else {
            panic!()
        };
        assert_eq!((first.added, first.total, first.missing.len()), (4, 5, 1));
        assert_eq!(first.missing[0].artist, "Battisti");
        let id = first.playlist.unwrap();
        assert_eq!(
            importer.existing("Estate ").unwrap().source.as_deref(),
            Some("Deezer")
        );
        // La seconda volta si cerca solo quello che mancava e non si ripete niente.
        let before = catalog.searches.load(Ordering::Relaxed);
        importer.start(source, "Estate", Destination::Existing(id.clone()));
        let Progress::Done(again) = wait(&importer) else {
            panic!()
        };
        assert_eq!(again.added, 0);
        assert_eq!(catalog.searches.load(Ordering::Relaxed), before + 1);
        assert_eq!(data.playlist_songs(&id).unwrap().len(), 4);
        importer.dismiss();
        assert_eq!(importer.status(), None);
    }

    #[test]
    fn da_youtube_ai_mi_piace_e_guasti() {
        let (importer, catalog, data) = scene();
        let source = read(
            &importer,
            "https://music.youtube.com/playlist?list=PL1234567890&si=x",
        );
        assert_eq!(
            (source.title.as_str(), source.tracks.len()),
            ("Di YouTube", 3)
        );
        importer.start(source.clone(), "Di YouTube", Destination::Liked);
        let Progress::Done(outcome) = wait(&importer) else {
            panic!()
        };
        assert_eq!(outcome.added, 2);
        assert_eq!(
            data.liked_songs(Default::default()).unwrap()[0].song.id,
            "uno"
        );
        importer.start(source, "Di YouTube", Destination::NewOnYouTube);
        assert!(matches!(wait(&importer), Progress::Failed(Error::Save(_))));
        catalog.broken.store(true, Ordering::Relaxed);
        importer.start(
            read(&importer, "Mina - Quattro"),
            "X",
            Destination::NewLocal,
        );
        assert_eq!(wait(&importer), Progress::Failed(Error::SearchFailed));
        assert!(importer.existing("X").is_none());
        assert_eq!(
            importer.read("  ", "it", &mut |_, _| true),
            Err(Error::Empty)
        );
        assert_eq!(
            importer.read("https://youtu.be/abcdefghijk", "it", &mut |_, _| true),
            Err(Error::BadLink)
        );
    }

    #[test]
    fn i_file_accanto_alla_playlist() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Mio disco")).unwrap();
        std::fs::write(dir.path().join("Mio disco/a.mp3"), b"").unwrap();
        let list = dir.path().join("lista.m3u");
        std::fs::write(&list, "#EXTM3U\nMio disco\\a.mp3\nmanca.mp3\n").unwrap();
        let source = scene().0.read_file(&list).unwrap();
        assert_eq!(source.title, "lista");
        assert!(
            source.tracks[0]
                .file
                .as_ref()
                .unwrap()
                .ends_with("Mio disco/a.mp3")
        );
        assert_eq!(source.tracks[1].file, None);
    }
}
