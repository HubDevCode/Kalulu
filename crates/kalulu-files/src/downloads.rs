//! Brani scaricati. La coda sopravvive alla chiusura; ogni file ha dentro titolo e artista.

use kalulu_lang::tr;
use kalulu_data::{Data, LocalAudio};
use kalulu_player::library::{Body, OpenError, Opened};
use kalulu_player::{Library, tags};
use kalulu_youtube::pages::Song;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// Quanti brani insieme, come Meld.
const WORKERS: usize = 6;
const ATTEMPTS: u32 = 3;
const QUEUE: &str = "scarichi";
const LISTS: &str = "liste scaricate";

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    None,
    Queued,
    /// Da 0 a 1.
    Running(f32),
    Done,
    Failed(String),
}

#[derive(Clone, Serialize, Deserialize)]
struct Pending {
    song: Song,
    order: u64,
    failed: Option<String>,
}

/// Una playlist o un album che si tiene scaricato.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    pub title: String,
    pub songs: Vec<String>,
}

struct Job {
    song: Song,
    progress: f32,
    /// Serve a riconoscere un lavoro annullato e poi richiesto di nuovo.
    number: u64,
}

#[derive(Default)]
struct Work {
    queue: VecDeque<Song>,
    running: HashMap<String, Job>,
    failed: HashMap<String, (Song, String)>,
    number: u64,
    paused: bool,
    closed: bool,
}

struct Inner {
    library: Arc<dyn Library>,
    data: Data,
    agent: ureq::Agent,
    folder: Mutex<PathBuf>,
    covers: PathBuf,
    work: Mutex<Work>,
    wake: Condvar,
    listeners: Mutex<Vec<Sender<String>>>,
}

pub struct Downloads(Arc<Inner>);

impl Drop for Downloads {
    fn drop(&mut self) {
        self.0.work().closed = true;
        self.0.wake.notify_all();
    }
}

fn is_downloadable(song: &Song) -> bool {
    let id = &song.id;
    let safe = !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b));
    safe && !song.unavailable && !id.starts_with("local_")
}

/// `Titolo by Artista`, senza i segni che un disco può rifiutare.
fn file_name(song: &Song) -> String {
    let title = if song.title.trim().is_empty() {
        &song.id
    } else {
        &song.title
    };
    let artists = crate::artists(song);
    let name = if artists.is_empty() {
        title.clone()
    } else {
        format!("{title} by {artists}")
    };
    let name: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = name[..name.floor_char_boundary(180)].trim_matches(['.', ' ']);
    let name = if name.is_empty() { song.id.clone() } else { name.into() };
    if cfg!(windows) { unreserved(name) } else { name }
}

/// Un nome proposto per un file da salvare.
pub fn disk_name(name: &str) -> String {
    if cfg!(windows) { windows_name(name) } else { name.replace('/', "-") }
}

fn windows_name(name: &str) -> String {
    let name: String = name.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '-' } else { c }).collect();
    let name = name[..name.floor_char_boundary(180)].trim_matches(['.', ' ']);
    if name.is_empty() { "Kalulu".into() } else { unreserved(name.into()) }
}

/// Windows tiene per sé alcuni nomi, anche con un'estensione dietro.
fn unreserved(name: String) -> String {
    let start = name.split('.').next().unwrap_or_default().trim_end().to_uppercase();
    let numbered = |s: &str| start.strip_prefix(s).is_some_and(|n| matches!(n, "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"));
    let taken = matches!(start.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || numbered("COM") || numbered("LPT");
    if taken { format!("_{name}") } else { name }
}

/// Un nome libero, già occupato da un file vuoto.
fn reserve(folder: &Path, song: &Song, extension: &str) -> io::Result<PathBuf> {
    let (name, id) = (file_name(song), &song.id[..song.id.len().min(8)]);
    for attempt in 0..100 {
        let suffix = match attempt {
            0 => String::new(),
            1 => format!(" [{id}]"),
            n => format!(" [{id}-{n}]"),
        };
        let path = folder.join(format!("{name}{suffix}.{extension}"));
        match File::create_new(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other(tr("no free name")))
}

enum Stop {
    Cancelled,
    Failed(String),
}

impl From<io::Error> for Stop {
    fn from(e: io::Error) -> Self {
        Self::Failed(e.to_string())
    }
}

impl Inner {
    fn work(&self) -> MutexGuard<'_, Work> {
        self.work.lock().unwrap()
    }

    fn changed(&self, id: &str) {
        self.listeners
            .lock()
            .unwrap()
            .retain(|l| l.send(id.into()).is_ok());
    }

    fn is_done(&self, id: &str) -> bool {
        self.data.local_audio(id).ok().flatten().is_some()
    }

    fn save(&self, song: &Song, order: u64, failed: Option<String>) {
        self.data
            .put(
                QUEUE,
                &song.id,
                &Pending {
                    song: song.clone(),
                    order,
                    failed,
                },
            )
            .ok();
    }

    fn run(&self) {
        loop {
            let (song, number) = {
                let mut work = self.work();
                loop {
                    if work.closed {
                        return;
                    }
                    if !work.paused
                        && let Some(song) = work.queue.pop_front()
                    {
                        work.number += 1;
                        let number = work.number;
                        work.running.insert(
                            song.id.clone(),
                            Job {
                                song: song.clone(),
                                progress: 0.0,
                                number,
                            },
                        );
                        break (song, number);
                    }
                    work = self.wake.wait(work).unwrap();
                }
            };
            self.changed(&song.id);
            let result = self.download(&song, number);
            {
                let mut work = self.work();
                if work
                    .running
                    .get(&song.id)
                    .is_some_and(|j| j.number == number)
                {
                    work.running.remove(&song.id);
                    match result {
                        Ok(()) => drop(self.data.delete(QUEUE, Some(&song.id))),
                        Err(Stop::Failed(why)) => {
                            self.save(&song, 0, Some(why.clone()));
                            work.failed.insert(song.id.clone(), (song.clone(), why));
                        }
                        Err(Stop::Cancelled) => {}
                    }
                }
            }
            self.changed(&song.id);
        }
    }

    /// Aggiorna la percentuale; sbaglia se nel frattempo il lavoro è stato annullato.
    fn progress(&self, id: &str, number: u64, progress: f32) -> Result<(), Stop> {
        let changed = {
            let mut work = self.work();
            if work.closed {
                return Err(Stop::Cancelled);
            }
            let job = work
                .running
                .get_mut(id)
                .filter(|j| j.number == number)
                .ok_or(Stop::Cancelled)?;
            let changed = progress - job.progress >= 0.01;
            if changed {
                job.progress = progress;
            }
            changed
        };
        if changed {
            self.changed(id);
        }
        Ok(())
    }

    fn download(&self, song: &Song, number: u64) -> Result<(), Stop> {
        let folder = self.folder.lock().unwrap().clone();
        fs::create_dir_all(&folder)?;
        let part = folder.join(format!(".{}.{number}.parte", song.id));
        let result = self
            .fetch(song, number, &part)
            .and_then(|opened| self.finish(song, number, &folder, &part, &opened));
        fs::remove_file(&part).ok();
        result?;
        // La copertina non è indispensabile.
        if let Some(url) = &song.thumbnail {
            self.save_cover(&song.id, url).ok();
        }
        Ok(())
    }

    fn fetch(&self, song: &Song, number: u64, part: &Path) -> Result<Opened, Stop> {
        let mut excluded = HashSet::new();
        let mut attempt = 0;
        loop {
            attempt += 1;
            let failed = match self.library.open(song, &excluded) {
                Ok(opened) => match self.pour(song, number, &opened, part) {
                    Ok(()) => return Ok(opened),
                    Err(Stop::Cancelled) => return Err(Stop::Cancelled),
                    Err(Stop::Failed(why)) => {
                        self.library
                            .failed(song, &opened, opened.failure().as_ref());
                        excluded.extend(opened.profile().map(String::from));
                        why
                    }
                },
                Err(OpenError::Network) => OpenError::Network.to_string(),
                Err(OpenError::Refused(why)) => why,
            };
            if attempt >= ATTEMPTS {
                return Err(Stop::Failed(failed));
            }
            std::thread::sleep(Duration::from_secs(attempt.into()));
        }
    }

    fn pour(&self, song: &Song, number: u64, opened: &Opened, part: &Path) -> Result<(), Stop> {
        let mut from = match &opened.body {
            Body::File(path) => Box::new(File::open(path)?) as Box<dyn Read>,
            Body::Stream(audio) => Box::new(audio.download.reader()),
            Body::Live(_) => return Err(Stop::Failed(tr("it's a live stream").into())),
        };
        let mut to = File::create(part)?;
        let mut buffer = vec![0; 64 * 1024];
        let mut written = 0;
        loop {
            let n = from.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            to.write_all(&buffer[..n])?;
            written += n as u64;
            self.progress(
                &song.id,
                number,
                written as f32 / opened.meta.len.max(1) as f32 * 0.95,
            )?;
        }
        if written < 1024 || (opened.meta.len > 0 && written < opened.meta.len) {
            return Err(Stop::Failed(tr("incomplete audio").into()));
        }
        Ok(())
    }

    fn finish(
        &self,
        song: &Song,
        number: u64,
        folder: &Path,
        part: &Path,
        opened: &Opened,
    ) -> Result<(), Stop> {
        let kind = tags::container(part);
        let (extension, mime) = kind.unwrap_or(("webm", opened.meta.mime_type.as_str()));
        let to = reserve(folder, song, extension)?;
        let made = self.make(song, number, part, &to, kind.is_some(), mime, opened);
        if made.is_err() {
            fs::remove_file(&to).ok();
        }
        made
    }

    #[allow(clippy::too_many_arguments)]
    fn make(
        &self,
        song: &Song,
        number: u64,
        part: &Path,
        to: &Path,
        copy: bool,
        mime: &str,
        opened: &Opened,
    ) -> Result<(), Stop> {
        // La copia nuova si fa di lato: un file con il nome giusto è sempre intero.
        let side = part.with_extension(to.extension().unwrap_or_default());
        let source = kalulu_youtube::elsewhere::song_page(&song.id).unwrap_or_default();
        let mut info = vec![
            ("title", song.title.clone()),
            ("artist", crate::artists(song)),
            ("comment", source.clone()),
            ("purl", source),
        ];
        info.extend(song.album.as_ref().map(|a| ("album", a.name.clone())));
        info.retain(|i| !i.1.is_empty());
        let copied = copy && tags::copy(part, &side, &info).is_ok();
        let ready = if copied { &side } else { part };
        let saved = self
            .progress(&song.id, number, 0.99)
            .and_then(|()| Ok(fs::rename(ready, to)?));
        fs::remove_file(&side).ok();
        saved?;
        let audio = LocalAudio {
            path: to.into(),
            mime_type: mime.into(),
            bitrate: opened.meta.bitrate,
            duration_ms: opened.meta.duration_ms,
            loudness_db: opened.meta.loudness_db,
        };
        self.data
            .set_downloaded(song, &audio)
            .map_err(|e| Stop::Failed(e.to_string()))
    }

    fn cover(&self, id: &str) -> PathBuf {
        self.covers.join(format!("{id}.jpg"))
    }

    fn save_cover(&self, id: &str, url: &str) -> Result<(), ureq::Error> {
        let bytes = self
            .agent
            .get(url)
            .call()?
            .body_mut()
            .with_config()
            .limit(10 << 20)
            .read_to_vec()?;
        fs::create_dir_all(&self.covers)?;
        kalulu_player::cache::write_whole(&self.cover(id), &bytes)?;
        Ok(())
    }

    fn remove(&self, id: &str) {
        {
            let mut work = self.work();
            work.queue.retain(|s| s.id != id);
            work.running.remove(id);
            work.failed.remove(id);
            self.data.delete(QUEUE, Some(id)).ok();
        }
        if let Ok(Some(audio)) = self.data.local_audio(id) {
            fs::remove_file(&audio.path).ok();
        }
        self.data.forget_file(id).ok();
        fs::remove_file(self.cover(id)).ok();
        self.changed(id);
    }
}

impl Downloads {
    /// Riprende da solo quello che era rimasto a metà. Le copertine vanno in `covers`.
    pub fn new(library: Arc<dyn Library>, data: Data, folder: PathBuf, covers: PathBuf) -> Self {
        let mut saved: Vec<(String, Pending)> = data.all(QUEUE).unwrap_or_default();
        saved.sort_by_key(|(_, p)| p.order);
        let mut work = Work::default();
        for (_, pending) in saved {
            match pending.failed {
                Some(why) => drop(
                    work.failed
                        .insert(pending.song.id.clone(), (pending.song, why)),
                ),
                None => work.queue.push_back(pending.song),
            }
        }
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .build()
            .into();
        let inner = Arc::new(Inner {
            library,
            data,
            agent,
            folder: Mutex::new(folder),
            covers,
            work: Mutex::new(work),
            wake: Condvar::new(),
            listeners: Mutex::default(),
        });
        for _ in 0..WORKERS {
            let inner = inner.clone();
            std::thread::spawn(move || inner.run());
        }
        Self(inner)
    }

    /// I codici dei brani di cui cambia lo stato.
    pub fn subscribe(&self) -> Receiver<String> {
        let (sender, receiver) = channel();
        self.0.listeners.lock().unwrap().push(sender);
        receiver
    }

    /// Dove vanno i prossimi: quelli già scaricati restano dove sono.
    pub fn set_folder(&self, folder: PathBuf) {
        *self.0.folder.lock().unwrap() = folder;
    }

    pub fn state(&self, id: &str) -> State {
        let work = self.0.work();
        if let Some(job) = work.running.get(id) {
            return State::Running(job.progress);
        }
        if work.queue.iter().any(|s| s.id == id) {
            return State::Queued;
        }
        if let Some((_, why)) = work.failed.get(id) {
            return State::Failed(why.clone());
        }
        drop(work);
        if self.0.is_done(id) {
            State::Done
        } else {
            State::None
        }
    }

    /// Quelli in corso, in attesa e falliti.
    pub fn active(&self) -> Vec<(Song, State)> {
        let work = self.0.work();
        let mut running: Vec<&Job> = work.running.values().collect();
        running.sort_by_key(|j| j.number);
        let running = running
            .into_iter()
            .map(|j| (j.song.clone(), State::Running(j.progress)));
        let queued = work.queue.iter().map(|s| (s.clone(), State::Queued));
        let failed = work
            .failed
            .values()
            .map(|(s, why)| (s.clone(), State::Failed(why.clone())));
        running.chain(queued).chain(failed).collect()
    }

    /// Quanto manca a una lista, da 0 a 1.
    pub fn progress_of(&self, songs: &[Song]) -> f32 {
        let of = |song: &Song| match self.state(&song.id) {
            State::Done => 1.0,
            State::Running(p) => p,
            _ => 0.0,
        };
        let songs: Vec<&Song> = songs.iter().filter(|s| is_downloadable(s)).collect();
        if songs.is_empty() {
            0.0
        } else {
            songs.iter().map(|s| of(s)).sum::<f32>() / songs.len() as f32
        }
    }

    pub fn add(&self, songs: &[Song]) {
        for song in songs
            .iter()
            .filter(|s| is_downloadable(s) && !self.0.is_done(&s.id))
        {
            {
                let mut work = self.0.work();
                if work.running.contains_key(&song.id) || work.queue.iter().any(|s| s.id == song.id)
                {
                    continue;
                }
                work.failed.remove(&song.id);
                work.number += 1;
                self.0.save(song, work.number, None);
                work.queue.push_back(song.clone());
            }
            self.0.wake.notify_one();
            self.0.changed(&song.id);
        }
    }

    /// Ripete quelli falliti, per esempio quando torna la rete.
    pub fn retry(&self, id: Option<&str>) {
        let songs: Vec<Song> = {
            let work = self.0.work();
            work.failed
                .values()
                .filter(|(s, _)| id.is_none_or(|id| s.id == id))
                .map(|f| f.0.clone())
                .collect()
        };
        self.add(&songs);
    }

    pub fn pause(&self, paused: bool) {
        self.0.work().paused = paused;
        self.0.wake.notify_all();
    }

    /// Annulla lo scarico o cancella il file.
    pub fn remove(&self, id: &str) {
        self.0.remove(id);
    }

    pub fn clear(&self) {
        let mut ids: Vec<String> = self.active().into_iter().map(|(s, _)| s.id).collect();
        ids.extend(
            self.0
                .data
                .downloaded_songs(Default::default())
                .unwrap_or_default()
                .into_iter()
                .map(|s| s.song.id),
        );
        ids.iter().for_each(|id| self.0.remove(id));
        self.0.data.delete(LISTS, None).ok();
    }

    /// La copertina da mostrare senza rete.
    pub fn cover(&self, id: &str) -> Option<PathBuf> {
        Some(self.0.cover(id)).filter(|p| p.is_file())
    }

    pub fn size(&self) -> u64 {
        let songs = self
            .0
            .data
            .downloaded_songs(Default::default())
            .unwrap_or_default();
        let files = songs
            .iter()
            .filter_map(|s| self.0.data.local_audio(&s.song.id).ok()?);
        files
            .filter_map(|a| a.path.metadata().ok())
            .map(|m| m.len())
            .sum()
    }

    // --- Liste ---

    /// Scarica una lista e si ricorda che la si vuole tenere. Richiamato con la lista nuova scarica le aggiunte.
    pub fn keep_list(&self, id: &str, title: &str, songs: &[Song]) {
        let kept = Kept {
            title: title.into(),
            songs: songs.iter().map(|s| s.id.clone()).collect(),
        };
        self.0.data.put(LISTS, id, &kept).ok();
        self.add(songs);
    }

    /// Le liste tenute scaricate, da aggiornare quando cambiano.
    pub fn kept_lists(&self) -> Vec<(String, Kept)> {
        self.0.data.all(LISTS).unwrap_or_default()
    }

    pub fn is_kept(&self, id: &str) -> bool {
        self.0.data.get::<Kept>(LISTS, id).ok().flatten().is_some()
    }

    /// Non tiene più aggiornata la lista, ma i suoi brani restano.
    pub fn forget_list(&self, id: &str) {
        self.0.data.delete(LISTS, Some(id)).ok();
    }

    /// Cancella i brani di una lista, tranne quelli che stanno anche in un'altra.
    pub fn drop_list(&self, id: &str) {
        let mut lists = self.kept_lists();
        let Some(at) = lists.iter().position(|l| l.0 == id) else {
            return;
        };
        let (_, dropped) = lists.remove(at);
        self.0.data.delete(LISTS, Some(id)).ok();
        let wanted: HashSet<&String> = lists.iter().flat_map(|l| &l.1.songs).collect();
        dropped
            .songs
            .iter()
            .filter(|s| !wanted.contains(s))
            .for_each(|s| self.0.remove(s));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalulu_player::More;
    use kalulu_player::cache::Meta;
    use std::time::Instant;

    #[test]
    fn names_windows_accepts() {
        for (from, to) in [
            ("AC/DC: Live?", "AC-DC- Live-"),
            ("CON", "_CON"),
            ("nul.mp3", "_nul.mp3"),
            ("Com1 .x", "_Com1 .x"),
            ("Contro", "Contro"),
            ("LPT12", "LPT12"),
            ("...", "Kalulu"),
            ("Fine. ", "Fine"),
        ] {
            assert_eq!(windows_name(from), to);
        }
        assert_eq!(windows_name(&"è".repeat(200)).len(), 180);
    }

    /// Una libreria finta che legge da un file, dopo qualche errore.
    struct Fake {
        file: PathBuf,
        errors: Mutex<u32>,
    }

    impl Library for Fake {
        fn open(&self, _: &Song, _: &HashSet<String>) -> Result<Opened, OpenError> {
            let mut errors = self.errors.lock().unwrap();
            if *errors > 0 {
                *errors -= 1;
                return Err(OpenError::Refused("no".into()));
            }
            let len = self.file.metadata().unwrap().len();
            Ok(Opened {
                meta: Meta {
                    len,
                    duration_ms: 1000,
                    ..Default::default()
                },
                body: Body::File(self.file.clone()),
            })
        }
        fn radio(&self, _: &Song) -> Result<More, OpenError> {
            Err(OpenError::Network)
        }
        fn radio_more(&self, _: &str) -> Result<More, OpenError> {
            Err(OpenError::Network)
        }
        fn list_more(&self, _: &str) -> Result<More, OpenError> {
            Err(OpenError::Network)
        }
    }

    fn song(id: &str) -> Song {
        Song {
            id: id.into(),
            title: "A/B: prova".into(),
            ..Default::default()
        }
    }

    fn wait(downloads: &Downloads, id: &str, good: impl Fn(&State) -> bool) {
        let start = Instant::now();
        while !good(&downloads.state(id)) {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "{:?}",
                downloads.state(id)
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn scarica_riprova_e_cancella() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sorgente");
        fs::write(&file, vec![7; 200_000]).unwrap();
        let data = Data::in_memory().unwrap();
        let library = Arc::new(Fake {
            file,
            errors: Mutex::new(1),
        });
        let folder = dir.path().join("musica");
        let open = || {
            Downloads::new(
                library.clone(),
                data.clone(),
                folder.clone(),
                dir.path().join("copertine"),
            )
        };
        let downloads = open();
        downloads.keep_list("PL1", "Lista", &[song("uno"), song("due")]);
        downloads.keep_list("PL2", "Altra", &[song("due"), song("local_3")]);
        for id in ["uno", "due"] {
            wait(&downloads, id, |s| *s == State::Done);
        }
        assert_eq!(downloads.state("local_3"), State::None);
        assert_eq!(
            (
                downloads.size(),
                downloads.progress_of(&[song("uno"), song("tre")])
            ),
            (400_000, 0.5)
        );
        let mut names: Vec<String> = fs::read_dir(&folder)
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names.len(), 2, "{names:?}");
        assert!(names.contains(&"A_B_ prova.webm".to_string()), "{names:?}");
        let (meta, path) = crate::find(&data, &song("uno")).unwrap();
        assert!(meta.len == 200_000 && path.is_file());
        downloads.drop_list("PL1");
        assert_eq!(
            (downloads.state("uno"), downloads.state("due")),
            (State::None, State::Done)
        );
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);

        *library.errors.lock().unwrap() = 3;
        downloads.add(&[song("tre")]);
        wait(
            &downloads,
            "tre",
            |s| matches!(s, State::Failed(why) if why == "no"),
        );
        drop(downloads);
        // Gli errori restano anche dopo la chiusura.
        let downloads = open();
        assert!(matches!(downloads.state("tre"), State::Failed(_)));
        downloads.retry(None);
        wait(&downloads, "tre", |s| *s == State::Done);
        downloads.clear();
        assert_eq!(
            (
                downloads.state("due"),
                fs::read_dir(&folder).unwrap().count()
            ),
            (State::None, 0)
        );
    }

    #[test]
    fn nomi() {
        let long = Song {
            title: "è".repeat(300),
            ..song("x")
        };
        assert!(file_name(&long).len() <= 180);
        assert_eq!(
            file_name(&Song {
                title: " ..".into(),
                ..song("x")
            }),
            "x"
        );
        assert!(!is_downloadable(&song("../x")));
    }

    /// `cargo test -p kalulu-files dal_vivo -- --ignored --nocapture`
    #[test]
    #[ignore = "usa la rete"]
    fn dal_vivo() {
        use kalulu_player::{Online, cache::AudioCache};
        use kalulu_youtube::{Locale, YouTube, pages::Filter, pages::Item};
        let dir = tempfile::tempdir().unwrap();
        let youtube = YouTube::new(Locale::system(), None);
        let found = youtube
            .search_only("bee gees stayin alive", Filter::Songs)
            .unwrap()
            .items;
        let Some(Item::Song(song)) = found.into_iter().next() else {
            panic!("nessun brano")
        };
        let library = Online::new(
            youtube,
            AudioCache::new(dir.path().join("cache")),
            Box::new(|_| None),
            Box::new(|s| s),
        );
        let data = Data::in_memory().unwrap();
        let downloads = Downloads::new(
            library,
            data.clone(),
            dir.path().join("musica"),
            dir.path().join("copertine"),
        );
        let start = Instant::now();
        downloads.add(std::slice::from_ref(&song));
        wait(&downloads, &song.id, |s| {
            matches!(s, State::Done | State::Failed(_))
        });
        let path = crate::find(&data, &song).map(|f| f.1);
        println!(
            "{:?} in {:?}: {path:?} {:?}",
            downloads.state(&song.id),
            start.elapsed(),
            path.as_deref().and_then(tags::read)
        );
        std::thread::sleep(Duration::from_secs(1));
        println!(
            "copertina: {:?}, {} byte",
            downloads.cover(&song.id).is_some(),
            downloads.size()
        );
    }
}
