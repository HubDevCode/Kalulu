//! Dal brano di Spotify a quello di YouTube Music, ricordando le risposte.

use kalulu_lang::tr;
use crate::matching::{self, Candidate, Confidence, Query, Step};
use crate::model::{Album, Artist, Track};
use kalulu_data::{Data, now_ms};
use kalulu_youtube::pages::Song;
use kalulu_youtube::{YouTube, pages};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

const SPACE: &str = "abbinamenti";
const NO_MATCH_TTL_MS: i64 = 7 * 24 * 3_600_000;
const PARALLEL: usize = 3;
const MAX_CANDIDATES: usize = 30;

#[derive(Debug, Clone, PartialEq)]
pub enum Match {
    Found {
        song: Box<Song>,
        uncertain: bool,
    },
    /// Su YouTube Music non c'è.
    Missing,
    /// Non si è potuto cercare: si può riprovare.
    Failed(String),
}

/// I brani di una lista su YouTube Music, nel suo ordine e senza doppioni.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    pub songs: Vec<Song>,
    /// Quanti su YouTube Music non ci sono.
    pub missing: usize,
    /// Quanti non si sono potuti cercare: riprovando si possono trovare.
    pub failed: usize,
}

/// Ogni quanti brani si dice a che punto si è.
const BATCH: usize = 10;

impl Match {
    pub fn song(&self) -> Option<&Song> {
        if let Match::Found { song, .. } = self {
            Some(song)
        } else {
            None
        }
    }
}

/// Un abbinamento salvato.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stored {
    pub song: Option<Song>,
    pub score: f64,
    pub confidence: Confidence,
    /// Scelto a mano: non si ricalcola mai.
    pub manual: bool,
    pub version: u32,
    pub query: Query,
    /// Quando è stato trovato la prima volta.
    #[serde(default)]
    pub at: i64,
    /// Spotify non lo fa più ascoltare: va bene da suonare, non da mandare tra i "mi piace" di là.
    #[serde(default)]
    pub gone: bool,
}

impl Stored {
    /// Abbastanza sicuro da fidarsi anche nel verso opposto.
    fn is_trusted(&self) -> bool {
        self.manual || self.confidence == Confidence::High
    }

    fn track(self, id: &str) -> Track {
        let query = self.query;
        let artist = |name| Artist {
            name,
            ..Default::default()
        };
        Track {
            id: id.into(),
            name: query.title,
            artists: query.artists.into_iter().map(artist).collect(),
            album: query.album.map(|name| Album {
                name,
                ..Default::default()
            }),
            duration_ms: query.duration_ms.unwrap_or(0),
            explicit: query.explicit == Some(true),
            isrc: query.isrc,
            playable: self.gone.then_some(false),
        }
    }
}

/// Chi cerca su YouTube Music.
pub trait Finder: Send + Sync {
    fn search(&self, step: &Step) -> Result<Vec<Song>, String>;
    /// Un brano dal suo codice.
    fn song(&self, id: &str) -> Result<Option<Song>, String>;
}

impl Finder for YouTube {
    fn search(&self, step: &Step) -> Result<Vec<Song>, String> {
        let filter = if step.videos {
            pages::Filter::Videos
        } else {
            pages::Filter::Songs
        };
        let found = self
            .search_only(&step.text, filter)
            .map_err(|e| e.to_string())?;
        Ok(found
            .items
            .into_iter()
            .filter_map(|i| {
                if let pages::Item::Song(s) = i {
                    Some(s)
                } else {
                    None
                }
            })
            .collect())
    }

    fn song(&self, id: &str) -> Result<Option<Song>, String> {
        let found = self.songs(&[id]).map_err(|e| e.to_string())?;
        Ok(found.into_iter().find(|s| s.id == id))
    }
}

/// Copiarlo costa poco: le copie condividono ricerche in corso e risposte.
#[derive(Clone)]
pub struct Resolver(Arc<Inner>);

struct Inner {
    finder: Arc<dyn Finder>,
    data: Data,
    /// Brani che qualcuno sta già cercando.
    busy: Mutex<HashSet<String>>,
    done: Condvar,
    slots: Mutex<usize>,
    free: Condvar,
    /// Da ogni brano di YouTube a quelli di Spotify, letto dal disco la prima volta che serve.
    links: Mutex<Option<HashMap<String, Vec<String>>>>,
}

impl Resolver {
    pub fn new(finder: Arc<dyn Finder>, data: Data) -> Self {
        Self(Arc::new(Inner {
            finder,
            data,
            busy: Mutex::default(),
            done: Condvar::new(),
            slots: Mutex::new(PARALLEL),
            free: Condvar::new(),
            links: Mutex::default(),
        }))
    }

    /// Aspetta la ricerca, se serve: non va chiamato dal thread della grafica.
    pub fn resolve(&self, track: &Track) -> Match {
        loop {
            if let Some(known) = self.known(&track.id) {
                return known;
            }
            let mut busy = self.0.busy.lock().unwrap();
            if busy.insert(track.id.clone()) {
                break;
            }
            // Lo sta già cercando un altro: si aspetta la sua risposta.
            while busy.contains(&track.id) {
                busy = self.0.done.wait(busy).unwrap();
            }
            drop(busy);
            if self.known(&track.id).is_none() {
                return Match::Failed(tr("search failed").into());
            }
        }
        // Può essere finita proprio mentre ci si metteva in fila.
        let result = self
            .known(&track.id)
            .unwrap_or_else(|| self.search_and_store(track));
        self.0.busy.lock().unwrap().remove(&track.id);
        self.0.done.notify_all();
        result
    }

    /// Risolve tanti brani, tre ricerche alla volta, dando ogni risposta appena c'è.
    pub fn resolve_all(&self, tracks: &[Track], each: impl Fn(usize, Match) + Sync) {
        let next = Mutex::new(0..tracks.len());
        std::thread::scope(|scope| {
            for _ in 0..PARALLEL.min(tracks.len()) {
                scope.spawn(|| {
                    loop {
                        let Some(i) = next.lock().unwrap().next() else {
                            return;
                        };
                        each(i, self.resolve(&tracks[i]));
                    }
                });
            }
        });
    }

    /// Trova i brani di una lista intera, da scaricare o da mettere in una playlist del computer.
    /// `progress` riceve quanti ne ha già cercati e quanti sono: se risponde `false` si smette.
    pub fn resolve_list(
        &self,
        tracks: &[Track],
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> Option<Found> {
        let mut seen = HashSet::new();
        let wanted: Vec<Track> = tracks
            .iter()
            .filter(|t| seen.insert(&t.id))
            .cloned()
            .collect();
        let (mut found, mut songs) = (Found::default(), HashSet::new());
        for (i, batch) in wanted.chunks(BATCH).enumerate() {
            if !progress(i * BATCH, wanted.len()) {
                return None;
            }
            let results = Mutex::new(vec![None; batch.len()]);
            self.resolve_all(batch, |i, m| results.lock().unwrap()[i] = Some(m));
            for result in results.into_inner().unwrap().into_iter().flatten() {
                match result {
                    Match::Found { song, .. } if songs.insert(song.id.clone()) => {
                        found.songs.push(*song)
                    }
                    Match::Found { .. } => {}
                    Match::Missing => found.missing += 1,
                    Match::Failed(_) => found.failed += 1,
                }
            }
        }
        progress(wanted.len(), wanted.len()).then_some(found)
    }

    fn stored(&self, id: &str) -> Option<(Stored, i64)> {
        self.0.data.get_with_age::<Stored>(SPACE, id).ok().flatten()
    }

    /// Quello che si sa già, senza chiedere niente alla rete.
    pub fn known(&self, id: &str) -> Option<Match> {
        let (stored, age) = self
            .stored(id)
            .filter(|(s, _)| s.manual || s.version == matching::VERSION)?;
        match stored.song {
            Some(song) => Some(Match::Found {
                song: song.into(),
                uncertain: stored.confidence == Confidence::Low,
            }),
            None => (stored.manual || age < NO_MATCH_TTL_MS).then_some(Match::Missing),
        }
    }

    fn search_and_store(&self, track: &Track) -> Match {
        let query = track.query();
        let mut best = None;
        for step in matching::plan(&query, false) {
            let songs = match self.search(&step) {
                Ok(songs) => songs,
                Err(error) => return Match::Failed(error),
            };
            if let Some((candidate, score)) =
                matching::best(&query, songs.iter().map(Candidate::from).collect())
            {
                best = songs
                    .into_iter()
                    .find(|s| s.id == candidate.id)
                    .map(|song| (song, score));
                break;
            }
        }
        let stored = Stored {
            score: best.as_ref().map_or(0.0, |b| b.1.total),
            confidence: best.as_ref().map_or(Confidence::None, |b| b.1.confidence),
            song: best.map(|b| b.0),
            manual: false,
            version: matching::VERSION,
            query,
            at: now_ms(),
            gone: track.playable == Some(false),
        };
        // Mentre si cercava si può aver scelto a mano: quella vince.
        if self.is_manual(&track.id)
            && let Some(chosen) = self.known(&track.id)
        {
            return chosen;
        }
        self.save(&track.id, &stored);
        match stored.song {
            Some(song) => Match::Found {
                song: song.into(),
                uncertain: stored.confidence == Confidence::Low,
            },
            None => Match::Missing,
        }
    }

    fn search(&self, step: &Step) -> Result<Vec<Song>, String> {
        let once = || {
            let mut slots = self
                .0
                .free
                .wait_while(self.0.slots.lock().unwrap(), |s| *s == 0)
                .unwrap();
            *slots -= 1;
            drop(slots);
            let result = self.0.finder.search(step);
            *self.0.slots.lock().unwrap() += 1;
            self.0.free.notify_one();
            result
        };
        let songs = once().or_else(|_| {
            std::thread::sleep(Duration::from_secs(1));
            once()
        });
        songs.map(|s| s.into_iter().filter(|s| !s.unavailable).collect())
    }

    fn save(&self, id: &str, stored: &Stored) {
        // Se il disco non va si perde solo il ricordo della ricerca.
        self.0.data.put(SPACE, id, stored).ok();
        self.unlink(id);
        if let (Some(links), Some(song)) = (&mut *self.0.links.lock().unwrap(), &stored.song) {
            links.entry(song.id.clone()).or_default().push(id.into());
        }
    }

    fn unlink(&self, id: &str) {
        if let Some(links) = &mut *self.0.links.lock().unwrap() {
            links.values_mut().for_each(|ids| ids.retain(|i| i != id));
        }
    }

    /// I brani di Spotify abbinati a uno di YouTube, dall'ultimo.
    fn linked(&self, video_id: &str) -> Vec<(String, Stored)> {
        let ids = {
            let mut links = self.0.links.lock().unwrap();
            let links = links.get_or_insert_with(|| {
                let mut links: HashMap<String, Vec<String>> = HashMap::new();
                for (id, stored) in self.0.data.all::<Stored>(SPACE).unwrap_or_default() {
                    if let Some(song) = stored.song {
                        links.entry(song.id).or_default().push(id);
                    }
                }
                links
            });
            links.get(video_id).cloned().unwrap_or_default()
        };
        ids.into_iter()
            .rev()
            .filter_map(|id| Some((id.clone(), self.stored(&id)?.0)))
            .collect()
    }

    /// Come [`Resolver::track_of`], ma solo abbinamenti sicuri. Il primo è il migliore.
    pub fn trusted_tracks_of(&self, video_id: &str) -> Vec<Track> {
        let trusted = self
            .linked(video_id)
            .into_iter()
            .filter(|(_, s)| s.is_trusted());
        trusted.map(|(id, stored)| stored.track(&id)).collect()
    }

    /// Il brano di YouTube e il momento in cui è stato trovato, anche se l'abbinamento non è sicuro.
    pub(crate) fn matched_at(&self, id: &str) -> Option<(String, i64)> {
        let stored = self.stored(id)?.0;
        Some((stored.song?.id, stored.at))
    }

    /// Ricorda un abbinamento trovato partendo da YouTube, se non ce n'è già uno.
    pub(crate) fn remember(&self, track: &Track, song: &Song, score: f64) {
        if self.stored(&track.id).is_none() {
            let stored = Stored {
                song: Some(song.clone()),
                score,
                confidence: Confidence::High,
                manual: false,
                version: matching::VERSION,
                query: track.query(),
                at: now_ms(),
                gone: track.playable == Some(false),
            };
            self.save(&track.id, &stored);
        }
    }

    /// Un brano arrivato senza durata o artisti non si può cercare: si completa da YouTube.
    pub(crate) fn complete(&self, song: &Song) -> Song {
        if song.duration.is_some() && !song.artists.is_empty() {
            return song.clone();
        }
        self.0
            .finder
            .song(&song.id)
            .ok()
            .flatten()
            .unwrap_or_else(|| song.clone())
    }

    /// Tutte le versioni trovate, per scegliere a mano. Le migliori per prime.
    pub fn versions(&self, track: &Track) -> Result<Vec<Song>, String> {
        let query = track.query();
        let mut found: HashMap<String, Song> = HashMap::new();
        let mut candidates = Vec::new();
        for step in matching::plan(&query, false) {
            for song in self.search(&step)? {
                if candidates.len() < MAX_CANDIDATES && !found.contains_key(&song.id) {
                    candidates.push(Candidate::from(&song));
                    found.insert(song.id.clone(), song);
                }
            }
        }
        Ok(matching::rank(&query, candidates)
            .into_iter()
            .filter_map(|(c, _)| found.remove(&c.id))
            .collect())
    }

    /// Da adesso questo brano di Spotify è sempre `song`; con `None` non si suona.
    pub fn choose(&self, track: &Track, song: Option<Song>) {
        let stored = Stored {
            song,
            score: 1.0,
            confidence: Confidence::High,
            manual: true,
            version: matching::VERSION,
            query: track.query(),
            at: now_ms(),
            gone: track.playable == Some(false),
        };
        self.save(&track.id, &stored);
    }

    /// Come [`Resolver::choose`], con un link o un codice di YouTube. `None` se non porta a un brano.
    pub fn choose_link(&self, track: &Track, link: &str) -> Result<Option<Song>, String> {
        let Ok(id) = kalulu_youtube::video_id(link) else {
            return Ok(None);
        };
        let song = self.0.finder.song(id)?.filter(|s| !s.unavailable);
        if let Some(song) = &song {
            self.choose(track, Some(song.clone()));
        }
        Ok(song)
    }

    /// Quanto è sicuro l'abbinamento salvato.
    pub(crate) fn stored_confidence(&self, id: &str) -> Option<Confidence> {
        Some(self.stored(id)?.0.confidence)
    }

    pub fn is_manual(&self, id: &str) -> bool {
        self.stored(id).is_some_and(|(s, _)| s.manual)
    }

    /// Dimentica la scelta: la prossima volta si cerca di nuovo.
    pub fn forget(&self, id: &str) {
        self.0.data.delete(SPACE, Some(id)).ok();
        self.unlink(id);
    }

    /// Il brano di Spotify che corrisponde a uno di YouTube già abbinato.
    pub fn track_of(&self, video_id: &str) -> Option<Track> {
        self.linked(video_id)
            .into_iter()
            .next()
            .map(|(id, stored)| stored.track(&id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalulu_youtube::pages::ArtistRef;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    struct Fake {
        calls: AtomicUsize,
        fail: usize,
    }

    impl Finder for Fake {
        fn search(&self, step: &Step) -> Result<Vec<Song>, String> {
            if self.calls.fetch_add(1, SeqCst) < self.fail {
                return Err("rete".into());
            }
            std::thread::sleep(Duration::from_millis(20));
            if step.videos || !step.text.contains("Uno") {
                return Ok(vec![]);
            }
            let song = |id: &str, title: &str| Song {
                id: id.into(),
                title: title.into(),
                artists: vec![ArtistRef {
                    id: None,
                    name: "Mina".into(),
                }],
                duration: Some(200),
                ..Default::default()
            };
            Ok(vec![song("live", "Uno (Live)"), song("giusto", "Uno")])
        }

        fn song(&self, id: &str) -> Result<Option<Song>, String> {
            Ok(Some(Song {
                id: id.into(),
                unavailable: id == "chiusochius",
                ..Default::default()
            }))
        }
    }

    fn resolver(fail: usize) -> (Resolver, Arc<Fake>) {
        let fake = Arc::new(Fake {
            calls: AtomicUsize::new(0),
            fail,
        });
        (
            Resolver::new(fake.clone(), Data::in_memory().unwrap()),
            fake,
        )
    }

    fn track(id: &str, name: &str) -> Track {
        let artists = vec![Artist {
            name: "Mina".into(),
            ..Default::default()
        }];
        Track {
            id: id.into(),
            name: name.into(),
            artists,
            duration_ms: 200_000,
            ..Default::default()
        }
    }

    #[test]
    fn sceglie_da_un_link() {
        let (r, _) = resolver(0);
        let one = track("1", "Uno");
        assert_eq!(r.choose_link(&one, "ciao").unwrap(), None);
        assert_eq!(
            r.choose_link(&one, "https://youtu.be/abcdefghijk")
                .unwrap()
                .unwrap()
                .id,
            "abcdefghijk"
        );
        assert_eq!(r.resolve(&one).song().unwrap().id, "abcdefghijk");
        // Un video che non si può sentire non prende il posto di quello buono.
        assert_eq!(r.choose_link(&one, "https://youtu.be/chiusochius").unwrap(), None);
        assert_eq!(r.resolve(&one).song().unwrap().id, "abcdefghijk");
    }

    #[test]
    fn scegliere_mentre_si_cerca() {
        let (r, _) = resolver(0);
        let one = track("1", "Uno");
        let chosen = Song { id: "mio".into(), ..Default::default() };
        r.choose(&one, Some(chosen));
        assert_eq!(r.search_and_store(&one).song().unwrap().id, "mio");
        assert_eq!(r.resolve(&one).song().unwrap().id, "mio");
    }

    #[test]
    fn cerca_una_volta_sola() {
        let (r, fake) = resolver(0);
        let tracks = vec![track("1", "Uno"); 6];
        let found = Mutex::new(Vec::new());
        r.resolve_all(&tracks, |_, m| found.lock().unwrap().push(m));
        let found = found.into_inner().unwrap();
        assert_eq!(found.len(), 6);
        assert!(
            found
                .iter()
                .all(|m| m.song().is_some_and(|s| s.id == "giusto")),
            "{found:?}"
        );
        assert_eq!(fake.calls.load(SeqCst), 1);
        assert_eq!(r.track_of("giusto").unwrap().name, "Uno");
    }

    #[test]
    fn una_lista_intera() {
        let (r, _) = resolver(0);
        let list = [
            track("1", "Uno"),
            track("2", "Due"),
            track("1", "Uno"),
            track("3", "Uno"),
        ];
        let mut steps = Vec::new();
        let found = r.resolve_list(&list, |done, total| {
            steps.push((done, total));
            true
        });
        let found = found.unwrap();
        assert_eq!(
            found
                .songs
                .iter()
                .map(|s| s.id.as_str())
                .collect::<Vec<_>>(),
            ["giusto"]
        );
        assert_eq!((found.missing, found.failed), (1, 0));
        assert_eq!(steps, [(0, 3), (3, 3)]);
        assert_eq!(r.resolve_list(&list, |done, _| done == 0), None);

        let (r, _) = resolver(9);
        assert_eq!(r.resolve_list(&list[..1], |_, _| true).unwrap().failed, 1);
    }

    #[test]
    fn quello_che_non_c_e_si_ricorda() {
        let (r, fake) = resolver(0);
        assert_eq!(r.resolve(&track("2", "Due")), Match::Missing);
        let calls = fake.calls.load(SeqCst);
        assert_eq!(r.resolve(&track("2", "Due")), Match::Missing);
        assert_eq!(fake.calls.load(SeqCst), calls);
    }

    #[test]
    fn un_errore_di_rete_non_si_ricorda() {
        let (r, _) = resolver(2);
        assert!(matches!(r.resolve(&track("1", "Uno")), Match::Failed(_)));
        assert!(r.resolve(&track("1", "Uno")).song().is_some());
    }

    #[test]
    fn la_scelta_a_mano_vince() {
        let (r, _) = resolver(0);
        let one = track("1", "Uno");
        let versions = r.versions(&one).unwrap();
        assert_eq!(
            versions.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            ["giusto", "live"]
        );
        r.choose(&one, Some(versions[1].clone()));
        assert!(r.is_manual("1"));
        assert_eq!(r.resolve(&one).song().unwrap().id, "live");
        r.forget("1");
        assert_eq!(r.resolve(&one).song().unwrap().id, "giusto");
    }
}
