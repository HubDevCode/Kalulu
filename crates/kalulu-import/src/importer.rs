//! Un'importazione dall'inizio alla fine: legge, trova i brani, li salva.

use crate::web::{self, Http, Loading, One, Provider, Web, provider_of};
use crate::{Error, MAX_TRACKS, Source, Track, decode, load_link, matching, parse, prepare_file};
use kalulu_core::{Duplicates, PlaylistError, Playlists, Votes};
use kalulu_data::{Data, Playlist, SavedItem};
use kalulu_files::LocalFiles;
use kalulu_youtube::YouTube;
use kalulu_youtube::pages::{Album, Filter, Item, Song};
use matching::Doubt;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// I brani già riconosciuti: importando di nuovo la stessa playlist non si cercano più.
const FOUND: &str = "brani importati";
/// Quelli scelti da chi ascolta, che valgono più di ogni ricerca.
const CHOSEN: &str = "brani scelti";
/// Da dove viene ogni playlist importata.
const ORIGINS: &str = "origine playlist";
/// L'ultimo resoconto, che si può riaprire.
const REPORTS: &str = "resoconto importazione";
/// Quanti brani si propongono al posto di uno dubbio.
const CANDIDATES: usize = 12;
const WORKERS: usize = 4;
const TRIES: u32 = 3;

/// Chi cerca su YouTube Music.
pub trait Finder: Send + Sync {
    fn search(&self, query: &str) -> Result<Vec<Song>, String>;
    fn song(&self, id: &str) -> Result<Option<Song>, String>;
    fn albums(&self, _query: &str) -> Result<Vec<Album>, String> {
        Ok(Vec::new())
    }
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
    fn albums(&self, query: &str) -> Result<Vec<Album>, String> {
        (**self).albums(query)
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
    fn albums(&self, query: &str) -> Result<Vec<Album>, String> {
        let found = self
            .search_only(query, Filter::Albums)
            .map_err(|e| e.to_string())?;
        let albums = found.items.into_iter().filter_map(|i| match i {
            Item::Album(a) => Some(a),
            _ => None,
        });
        Ok(albums.collect())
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
    /// Un album resta un album: si salva quello di YouTube Music.
    Album,
}

/// Un brano importato che forse non è quello giusto.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Check {
    pub track: Track,
    pub song: Song,
    pub doubt: Doubt,
    /// Prima dell'importazione non era tra quelli che piacciono.
    pub fresh: bool,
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
    /// Quelli importati lo stesso, ma da controllare.
    pub doubtful: Vec<Check>,
}

/// Da leggere al suo turno: di una playlist scelta da un elenco si sa solo come si chiama.
pub struct Job {
    pub title: String,
    pub cover: Option<String>,
    /// Quanti brani dovrebbe avere.
    pub total: usize,
    pub destination: Destination,
    pub load: Box<dyn FnOnce() -> Result<Source, Error> + Send>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Step {
    Waiting,
    Running,
    Done,
    Failed(String),
    Stopped,
}

/// A che punto è, o come è andata, ognuna delle playlist importate insieme.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub title: String,
    pub cover: Option<String>,
    /// Il nome del servizio da cui viene.
    pub provider: Option<String>,
    pub playlist: Option<String>,
    pub liked: bool,
    pub album: bool,
    /// Si stavano aggiungendo i brani nuovi a una playlist che c'era già.
    pub update: bool,
    pub step: Step,
    pub done: usize,
    pub total: usize,
    pub added: usize,
    pub missing: Vec<Track>,
    pub doubtful: Vec<Check>,
}

impl Report {
    fn of(job: &Job) -> Self {
        Self {
            title: job.title.clone(),
            cover: job.cover.clone(),
            provider: None,
            playlist: None,
            liked: job.destination == Destination::Liked,
            album: job.destination == Destination::Album,
            update: matches!(job.destination, Destination::Existing(_)),
            step: Step::Waiting,
            done: 0,
            total: job.total,
            added: 0,
            missing: Vec::new(),
            doubtful: Vec::new(),
        }
    }

    /// Quanti brani sono arrivati, compresi quelli che c'erano già.
    pub fn found(&self) -> usize {
        if self.step == Step::Done { self.total.saturating_sub(self.missing.len()) } else { 0 }
    }
}

/// Da dove viene una playlist, e quali suoi brani sono già arrivati: quelli tolti a mano non tornano.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Origin {
    pub from: String,
    pub provider: Option<String>,
    pub seen: Vec<u64>,
}

struct Match {
    song: Song,
    doubt: Option<Doubt>,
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
    reports: Mutex<Vec<Report>>,
    /// Dove cominciano quelli in corso.
    first: AtomicUsize,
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

fn key(track: &Track, provider: &str) -> String {
    let lower = |t: &str| t.trim().to_lowercase();
    let reference = track.reference.as_deref().unwrap_or_default();
    let parts = [
        &lower(&track.title),
        &lower(&track.artist),
        &lower(&track.album),
        reference,
    ];
    format!("{provider}\n{}", parts.join("\n"))
}

/// Un numero che resta lo stesso da una versione all'altra dell'app (FNV-1a).
fn mark(track: &Track) -> u64 {
    let text = key(track, "") + track.video_id.as_deref().unwrap_or_default();
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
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
        let mut reports: Vec<Report> = data.get(REPORTS, "").ok().flatten().unwrap_or_default();
        for report in &mut reports {
            // L'app si è chiusa mentre importava.
            if matches!(report.step, Step::Waiting | Step::Running) {
                report.step = Step::Stopped;
            }
        }
        Self(Arc::new(Inner {
            web,
            finder,
            data,
            files,
            playlists,
            votes,
            known: Mutex::default(),
            status: Mutex::default(),
            reports: Mutex::new(reports),
            first: AtomicUsize::new(0),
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
        let found = self.find_all(tracks, None)?;
        Ok(found.into_iter().map(|m| m.filter(|m| m.doubt.is_none()).map(|m| m.song)).collect())
    }

    /// Pochi brani da mostrare, cercati insieme: anche quelli dubbi, e senza disturbare l'importazione in corso.
    /// Aspetta la rete.
    pub fn look_for(&self, tracks: &[Track], provider: Option<Provider>) -> Result<Vec<Option<Song>>, Error> {
        std::thread::scope(|scope| {
            let all: Vec<_> = tracks.iter().map(|t| scope.spawn(move || self.find(t, provider))).collect();
            let found = all.into_iter().map(|one| one.join().unwrap_or(Err(Error::SearchFailed)));
            found.map(|one| one.map(|m| m.map(|m| m.song))).collect()
        })
    }

    /// Un brano o un artista da un link di Apple Music. Aspetta la rete.
    pub fn apple(&self, link: &str, country: &str) -> Result<One, Error> {
        web::apple_one(&*self.0.web, link, country)
    }

    /// Dove porta un link accorciato di Spotify. Aspetta la rete.
    pub fn follow(&self, link: &str) -> Option<String> {
        web::follow(&*self.0.web, link)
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
                    origin: Some(input.into()),
                    csv: None,
                };
                self.0
                    .known
                    .lock()
                    .unwrap()
                    .extend(songs.into_iter().map(|s| (s.id.clone(), s)));
                Ok(source)
            }
            Some(_) => load_link(&*self.0.web, input, country, loading)
                .map(|source| Source { origin: Some(input.into()), ..source }),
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

    /// Le importazioni chieste insieme, anche quando sono finite.
    pub fn reports(&self) -> Vec<Report> {
        self.0.reports.lock().unwrap().clone()
    }

    /// Dimentica l'ultimo resoconto.
    pub fn forget(&self) {
        if !self.status().is_some_and(|s| s.is_running()) {
            self.0.reports.lock().unwrap().clear();
            self.keep();
        }
    }

    fn keep(&self) {
        let reports = self.reports();
        self.0.data.put(REPORTS, "", &reports).ok();
    }

    /// Importa in un altro thread. Falso se un'altra importazione è in corso.
    pub fn start(&self, source: Source, name: &str, destination: Destination) -> bool {
        let source = Source {
            title: name.into(),
            ..source
        };
        self.start_all(vec![Job {
            title: name.into(),
            cover: source.cover.clone(),
            total: source.tracks.len(),
            destination,
            load: Box::new(|| Ok(source)),
        }])
    }

    /// Più playlist una dopo l'altra: una che non va non ferma le altre.
    pub fn start_all(&self, jobs: Vec<Job>) -> bool {
        let count = jobs.len();
        let Some(first) = jobs.first() else {
            return false;
        };
        {
            let mut status = self.0.status.lock().unwrap();
            if status.as_ref().is_some_and(Status::is_running) {
                return false;
            }
            self.0.stop.store(false, Ordering::Relaxed);
            *status = Some(first_status(&first.title, first.total, (1, count)));
            let mut reports = self.0.reports.lock().unwrap();
            // Aggiornare una playlist non fa perdere i brani ancora da controllare.
            let update = jobs.iter().all(|j| matches!(j.destination, Destination::Existing(_)));
            reports.retain(|r| update && !(r.missing.is_empty() && r.doubtful.is_empty()));
            self.0.first.store(reports.len(), Ordering::Relaxed);
            reports.extend(jobs.iter().map(Report::of));
        }
        (self.0.changed)();
        let this = self.clone();
        std::thread::spawn(move || {
            let mut last = None;
            for (i, job) in jobs.into_iter().enumerate() {
                *this.0.status.lock().unwrap() = Some(first_status(&job.title, job.total, (i + 1, count)));
                this.report(i, |r| r.step = Step::Running);
                (this.0.changed)();
                let title = job.title;
                let result = (job.load)().and_then(|source| {
                    if this.stopped() {
                        return Err(Error::Cancelled);
                    }
                    // Il nome lo decide chi importa.
                    let source = Source { title, ..source };
                    if let Some(status) = this.0.status.lock().unwrap().as_mut() {
                        status.provider = source.provider;
                    }
                    this.report(i, |r| r.provider = source.provider.map(|p| p.name().into()));
                    this.run(&source, &job.destination)
                });
                let stopped = result == Err(Error::Cancelled);
                this.report(i, |r| match &result {
                    Ok(outcome) => {
                        r.step = Step::Done;
                        r.playlist = outcome.playlist.clone();
                        (r.total, r.added) = (outcome.total, outcome.added);
                        (r.missing, r.doubtful) = (outcome.missing.clone(), outcome.doubtful.clone());
                    }
                    Err(Error::Cancelled) => r.step = Step::Stopped,
                    Err(why) => r.step = Step::Failed(why.to_string()),
                });
                if stopped {
                    this.0.reports.lock().unwrap().iter_mut().filter(|r| r.step == Step::Waiting).for_each(|r| r.step = Step::Stopped);
                }
                this.keep();
                last = Some(match result {
                    Ok(outcome) => Progress::Done(outcome),
                    Err(e) => Progress::Failed(e),
                });
                if stopped {
                    break;
                }
                (this.0.changed)();
            }
            // Finché ce n'è un'altra da fare non si dice che è finita.
            if let Some(last) = last {
                this.step(last);
            }
        });
        true
    }

    fn report(&self, at: usize, change: impl FnOnce(&mut Report)) {
        if let Some(report) = self.0.reports.lock().unwrap().get_mut(self.0.first.load(Ordering::Relaxed) + at) {
            change(report);
        }
    }

    /// Da dove viene una playlist importata, se la si può rileggere.
    pub fn origin(&self, playlist: &str) -> Option<Origin> {
        self.0.data.get(ORIGINS, playlist).ok().flatten()
    }

    /// Che cosa potrebbe essere un brano, il più probabile per primo. Aspetta la rete.
    pub fn candidates(&self, track: &Track, provider: Option<&str>) -> Result<Vec<Song>, Error> {
        let provider = (provider == Some(Provider::Spotify.name())).then_some(Provider::Spotify);
        let mut all: Vec<Song> = Vec::new();
        for query in matching::queries(track, provider) {
            for song in self.search(&query)? {
                if !all.iter().any(|s| s.id == song.id) {
                    all.push(song);
                }
            }
        }
        let first = matching::best(track, &all).or_else(|| matching::near(track, &all).map(|n| n.0));
        if let Some(at) = first.and_then(|f| all.iter().position(|s| s.id == f.id)) {
            all[..=at].rotate_right(1);
        }
        all.truncate(CANDIDATES);
        Ok(all)
    }

    /// I brani che si trovano scrivendo altre parole. Aspetta la rete.
    pub fn search(&self, query: &str) -> Result<Vec<Song>, Error> {
        self.0.finder.search(query).map_err(|_| Error::SearchFailed)
    }

    /// Mette il brano scelto al posto di quello dubbio, o tra quelli non trovati. Aspetta la rete.
    pub fn choose(&self, report: usize, track: &Track, song: &Song) -> Result<(), Error> {
        let save = |e: PlaylistError| Error::Save(e.to_string());
        let wrong = |e: kalulu_data::Error| Error::Save(e.to_string());
        let inner = &self.0;
        let Some(of) = self.reports().get(report).cloned() else {
            return Ok(());
        };
        let old = of.doubtful.iter().find(|c| c.track == *track).cloned();
        let same = old.as_ref().is_some_and(|c| c.song.id == song.id);
        if !same && of.liked {
            inner.votes.set_liked(song, true).map_err(|e| Error::Save(e.to_string()))?;
            if let Some(old) = old.as_ref().filter(|c| c.fresh) {
                inner.votes.set_liked(&old.song, false).map_err(|e| Error::Save(e.to_string()))?;
            }
        } else if !same && let Some(playlist) = &of.playlist {
            let at = |id: &str| {
                let entries = inner.data.playlist_songs(playlist).map_err(wrong)?;
                Ok::<_, Error>(entries.iter().position(|e| e.song.id == id).map(|i| (i, entries[i].entry, entries.len())))
            };
            let place = old.as_ref().map(|c| at(&c.song.id)).transpose()?.flatten();
            inner.playlists.add(playlist, std::slice::from_ref(song), Duplicates::Add, |_, _| true).map_err(save)?;
            if let Some((index, entry, count)) = place {
                // Prende il posto di quello sbagliato.
                inner.playlists.move_song(playlist, count, index).map_err(save)?;
                inner.playlists.remove(playlist, &[entry]).map_err(save)?;
            }
        }
        if let Some(provider) = &of.provider {
            inner.data.put(CHOSEN, &key(track, provider), song).ok();
        }
        if let Some(playlist) = &of.playlist {
            self.see(playlist, [mark(track)]);
        }
        if let Some(r) = inner.reports.lock().unwrap().get_mut(report) {
            r.doubtful.retain(|c| c.track != *track);
            r.missing.retain(|t| t != track);
        }
        self.keep();
        (inner.changed)();
        Ok(())
    }

    fn see(&self, playlist: &str, marks: impl IntoIterator<Item = u64>) {
        if let Some(mut origin) = self.origin(playlist) {
            let known: HashSet<u64> = origin.seen.iter().copied().collect();
            origin.seen.extend(marks.into_iter().filter(|m| !known.contains(m)));
            self.0.data.put(ORIGINS, playlist, &origin).ok();
        }
    }

    fn step(&self, progress: Progress) {
        if let Some(status) = self.0.status.lock().unwrap().as_mut() {
            let at = status.index.0 - 1;
            if let Progress::Matching { done, total, .. } | Progress::Saving { done, total } = &progress {
                let (done, total) = (*done, *total);
                self.report(at, |r| (r.done, r.total) = (r.done.max(done), r.total.max(total)));
            }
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
        let mut tracks = if from_csv.is_empty() {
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
        if *destination == Destination::Album {
            return self.save_album(source);
        }
        // Una playlist già importata riceve solo i brani arrivati dopo.
        let fresh: Vec<Track>;
        if let Destination::Existing(id) = destination
            && let Some(origin) = self.origin(id)
        {
            let seen: HashSet<u64> = origin.seen.into_iter().collect();
            fresh = tracks.iter().filter(|t| !seen.contains(&mark(t))).cloned().collect();
            tracks = &fresh;
            if tracks.is_empty() {
                return Ok(Outcome {
                    playlist: Some(id.clone()),
                    total: 0,
                    added: 0,
                    missing: Vec::new(),
                    doubtful: Vec::new(),
                });
            }
        }
        let found = self.find_all(tracks, source.provider)?;
        let missing: Vec<Track> = tracks
            .iter()
            .zip(&found)
            .filter(|(_, s)| s.is_none())
            .map(|(t, _)| t.clone())
            .collect();
        let marks: Vec<u64> = tracks.iter().zip(&found).filter(|(_, s)| s.is_some()).map(|(t, _)| mark(t)).collect();
        let mut doubtful = Vec::new();
        let mut renamed = Vec::new();
        for (track, found) in tracks.iter().zip(&found) {
            let song = found.as_ref().map(|m| &m.song);
            if let Some(Match { song, doubt: Some(doubt) }) = found {
                let fresh = !inner.data.is_liked(&song.id).unwrap_or(false);
                doubtful.push(Check { track: track.clone(), song: song.clone(), doubt: *doubt, fresh });
            }
            let (Some(song), Some(title)) = (song, &track.custom_title) else {
                continue;
            };
            // Un nome scelto da chi ascolta non si tocca.
            let new = matches!(inner.data.song(&song.id), Ok(None));
            if new && *title != song.title {
                renamed.push((song.id.clone(), title.clone()));
            }
        }
        let songs: Vec<Song> = found.into_iter().flatten().map(|m| m.song).collect();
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
            doubtful,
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
                    if let Some(from) = &source.origin {
                        let origin = Origin {
                            from: from.clone(),
                            provider: source.provider.map(|p| p.name().into()),
                            seen: Vec::new(),
                        };
                        inner.data.put(ORIGINS, &new.playlist, &origin).ok();
                    }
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
            if !self.stopped() {
                self.see(&id, marks);
            }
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

    /// L'album di YouTube Music che corrisponde a quello letto. Aspetta la rete.
    pub fn album(&self, source: &Source) -> Result<Album, Error> {
        let mut wanted = Track::of(&source.title, source.tracks.first().map_or("", |t| &t.artist));
        let query = format!("{} {}", wanted.title, wanted.artist);
        let found = self.0.finder.albums(query.trim()).map_err(|_| Error::SearchFailed)?;
        // Nelle raccolte ogni brano ha il suo artista: basta il titolo.
        if source.tracks.iter().any(|t| t.artist != wanted.artist) && matching::album(&wanted, &found).is_none() {
            wanted.artist.clear();
        }
        matching::album(&wanted, &found).cloned().ok_or(Error::NoAlbum)
    }

    /// Salva l'album di YouTube Music.
    fn save_album(&self, source: &Source) -> Result<Outcome, Error> {
        let album = self.album(source)?;
        self.0.data.save(&SavedItem::Album(album)).map_err(|e| Error::Save(e.to_string()))?;
        Ok(Outcome {
            playlist: None,
            total: source.tracks.len(),
            added: source.tracks.len(),
            missing: Vec::new(),
            doubtful: Vec::new(),
        })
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
    ) -> Result<Vec<Option<Match>>, Error> {
        let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let found = Mutex::new(tracks.iter().map(|_| None).collect::<Vec<_>>());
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

    fn find(&self, track: &Track, provider: Option<Provider>) -> Result<Option<Match>, Error> {
        let inner = &self.0;
        let sure = |song: Song| Some(Match { song, doubt: None });
        if let Some(file) = &track.file {
            let song = inner.files.song_at(file);
            return Ok(song.map_err(|e| Error::Save(e.to_string()))?.and_then(sure));
        }
        if let Some(id) = &track.video_id
            && let Some(song) = inner.known.lock().unwrap().get(id)
        {
            return Ok(sure(song.clone()));
        }
        let chosen = provider.map(|p| key(track, p.name()));
        if let Some(key) = &chosen
            && let Ok(Some(song)) = inner.data.get::<Song>(CHOSEN, key)
        {
            return Ok(sure(song));
        }
        let key = chosen.filter(|_| track.video_id.is_none());
        if let Some(key) = &key
            && let Ok(Some(song)) = inner.data.get::<Song>(FOUND, key)
            && let Some(found) = weigh(track, std::slice::from_ref(&song))
        {
            return Ok(Some(found));
        }
        let mut attempt = 0;
        let found = loop {
            attempt += 1;
            match self.look_up(track, provider) {
                Ok(found) => break found,
                Err(_) if attempt < TRIES && !self.stopped() => {
                    std::thread::sleep(Duration::from_millis(500) * attempt);
                }
                Err(_) => return Err(Error::SearchFailed),
            }
        };
        if let (Some(key), Some(found)) = (&key, &found) {
            inner.data.put(FOUND, key, &json!(found.song)).ok();
        }
        Ok(found)
    }

    fn look_up(&self, track: &Track, provider: Option<Provider>) -> Result<Option<Match>, String> {
        let finder = &self.0.finder;
        if let Some(id) = &track.video_id
            && let Some(song) = finder.song(id)?
        {
            return Ok(Some(Match { song, doubt: None }));
        }
        let mut all = Vec::new();
        for query in matching::queries(track, provider) {
            let songs = finder.search(&query)?;
            if let Some(song) = matching::best(track, &songs) {
                return Ok(Some(Match { song: song.clone(), doubt: None }));
            }
            all.extend(songs);
        }
        Ok(weigh(track, &all))
    }
}

/// Quello giusto, o il più vicino con il suo dubbio.
fn weigh(track: &Track, songs: &[Song]) -> Option<Match> {
    if let Some(song) = matching::best(track, songs) {
        return Some(Match { song: song.clone(), doubt: None });
    }
    let (song, doubt) = matching::near(track, songs)?;
    Some(Match { song: song.clone(), doubt: Some(doubt) })
}

fn first_status(title: &str, total: usize, index: (usize, usize)) -> Status {
    Status {
        title: title.into(),
        provider: None,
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
            let known = query.strip_suffix(" Mina").map(|t| if t == "Dubbio" { song("Dubbio (Live)") } else { song(t) });
            Ok(known.into_iter().collect())
        }
        fn albums(&self, _: &str) -> Result<Vec<Album>, String> {
            let artists = song("").artists;
            Ok(vec![Album { id: "MPRE1".into(), title: "Disco".into(), artists, ..Default::default() }])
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
    fn brani_da_mostrare_senza_salvarli() {
        let (importer, _, data) = scene();
        // Un'importazione fermata prima non deve fermare anche questa.
        importer.cancel();
        let tracks = [Track::of("Uno", "Mina"), Track::of("Due", "Battisti"), Track::of("Dubbio", "Mina")];
        let found = importer.look_for(&tracks, Some(Provider::AppleMusic)).unwrap();
        let ids: Vec<_> = found.iter().map(|s| s.as_ref().map(|s| s.title.as_str())).collect();
        assert_eq!(ids, [Some("Uno"), None, Some("Dubbio (Live)")]);
        assert!(importer.status().is_none() && data.playlists(true).unwrap().is_empty());
        let album = Source { title: "Disco".into(), tracks: vec![Track::of("Uno", "Mina")], ..Default::default() };
        assert_eq!(importer.album(&album).unwrap().id, "MPRE1");
        assert!(data.saved_albums(true).unwrap().is_empty());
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

    fn job(title: &str, destination: Destination, load: impl FnOnce() -> Result<Source, Error> + Send + 'static) -> Job {
        Job { title: title.into(), cover: None, total: 0, destination, load: Box::new(load) }
    }

    fn list(text: &str) -> Source {
        Source {
            tracks: parse(text, &|_| None).unwrap(),
            provider: Some(Provider::Deezer),
            origin: Some("https://deezer.com/playlist/1".into()),
            ..Default::default()
        }
    }

    #[test]
    fn una_che_non_va_non_ferma_le_altre() {
        let (importer, _, data) = scene();
        let jobs = vec![
            job("A", Destination::NewLocal, || Ok(list("Mina - Uno\nBattisti - Due"))),
            job("B", Destination::NewLocal, || Err(Error::NotFound)),
            job("Disco", Destination::Album, || Ok(list("Mina - Uno\nMina - Due"))),
            job("Mancante", Destination::Album, || Ok(list("Mina - Uno"))),
            job("Piacciono", Destination::Liked, || Ok(list("Mina - Tre"))),
        ];
        assert!(importer.start_all(jobs));
        assert!(!importer.start_all(vec![job("X", Destination::NewLocal, || Err(Error::Empty))]));
        wait(&importer);
        let all = importer.reports();
        let steps: Vec<_> = all.iter().map(|r| (r.step == Step::Done, r.found(), r.missing.len())).collect();
        assert_eq!(steps, [(true, 1, 1), (false, 0, 0), (true, 2, 0), (false, 0, 0), (true, 1, 0)]);
        assert_eq!(data.saved_albums(true).unwrap().len(), 1);
        assert!(data.is_liked("tre").unwrap());
        // Il resoconto si ritrova anche dopo aver chiuso l'app.
        assert_eq!(data.get::<Vec<Report>>(REPORTS, "").unwrap().unwrap(), all);
        importer.forget();
        assert!(importer.reports().is_empty());
    }

    #[test]
    fn fermata_a_meta() {
        let (importer, _, data) = scene();
        let stop = importer.clone();
        let jobs = vec![
            job("A", Destination::NewLocal, || Ok(list("Mina - Uno"))),
            job("B", Destination::NewLocal, move || {
                stop.cancel();
                Ok(list("Mina - Due"))
            }),
            job("C", Destination::NewLocal, || Ok(list("Mina - Tre"))),
        ];
        importer.start_all(jobs);
        assert_eq!(wait(&importer), Progress::Failed(Error::Cancelled));
        let steps: Vec<_> = importer.reports().into_iter().map(|r| r.step).collect();
        assert_eq!(steps, [Step::Done, Step::Stopped, Step::Stopped]);
        assert_eq!(data.playlists(true).unwrap().len(), 1);
    }

    #[test]
    fn un_brano_dubbio_si_cambia_e_l_aggiornamento_non_ripete() {
        let (importer, _, data) = scene();
        let first = "Mina - Uno\nMina - Dubbio\nBattisti - Due\nMina - Tre";
        importer.start(list(first), "Estate", Destination::NewLocal);
        let Progress::Done(outcome) = wait(&importer) else { panic!() };
        let id = outcome.playlist.unwrap();
        let ids = || data.playlist_songs(&id).unwrap().into_iter().map(|e| e.song.id).collect::<Vec<_>>();
        assert_eq!(ids(), ["uno", "dubbio (live)", "tre"]);
        let check = &importer.reports()[0].doubtful[0];
        assert_eq!((check.doubt, check.fresh), (Doubt::Live, true));
        // Quello scelto prende il posto dell'altro, e quello non trovato si aggiunge in fondo.
        importer.choose(0, &check.track, &song("Giusto")).unwrap();
        importer.choose(0, &importer.reports()[0].missing[0], &song("Due")).unwrap();
        assert_eq!(ids(), ["uno", "giusto", "tre", "due"]);
        let report = &importer.reports()[0];
        assert_eq!((report.found(), report.missing.len(), report.doubtful.len()), (4, 0, 0));
        // Chi ascolta ne toglie uno; poi la playlist d'origine cresce, e si aggiorna due volte.
        let entry = data.playlist_songs(&id).unwrap()[0].entry;
        data.remove_from_playlist(&id, &[entry]).unwrap();
        assert_eq!(importer.origin(&id).unwrap().from, "https://deezer.com/playlist/1");
        for added in [1, 0] {
            importer.start(list(&format!("{first}\nMina - Nuovo")), "Estate", Destination::Existing(id.clone()));
            let Progress::Done(again) = wait(&importer) else { panic!() };
            assert_eq!((again.added, again.total), (added, added));
            assert!(importer.reports().last().unwrap().update);
            assert_eq!(ids(), ["giusto", "tre", "due", "nuovo"]);
        }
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
