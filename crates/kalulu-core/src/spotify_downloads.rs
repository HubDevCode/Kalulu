//! Scaricare le liste di Spotify, e tenerle scaricate quando cambiano.

use kalulu_files::downloads::{Downloads, State};
use kalulu_spotify::model::{Result, Track};
use kalulu_spotify::{Resolver, Source};
use kalulu_youtube::pages::Song;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Come è andata: `queued` sono i brani che non c'erano ancora.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Queued {
    pub queued: usize,
    pub found: usize,
    pub missing: usize,
    pub failed: usize,
}

/// All'avvio c'è altro da fare prima di controllare le liste.
const START_DELAY: Duration = Duration::from_secs(20);

pub struct SpotifyDownloads {
    resolver: Resolver,
    downloads: Arc<Downloads>,
    tracks: Box<dyn Fn(&Source) -> Result<Vec<Track>> + Send + Sync>,
    /// Una lista alla volta.
    busy: Mutex<()>,
}

fn key(source: &Source) -> String {
    format!("spotify:{source}")
}

impl SpotifyDownloads {
    /// `tracks` legge tutti i brani di una lista, come `Library::content`.
    pub fn new(
        resolver: Resolver,
        downloads: Arc<Downloads>,
        tracks: impl Fn(&Source) -> Result<Vec<Track>> + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            resolver,
            downloads,
            tracks: Box::new(tracks),
            busy: Mutex::default(),
        })
    }

    /// Cerca i brani e li mette in coda. Vuoto se `progress` ha detto di smettere.
    pub fn download(
        &self,
        tracks: &[Track],
        progress: impl FnMut(usize, usize) -> bool,
    ) -> Option<Queued> {
        let found = self.resolver.resolve_list(tracks, progress)?;
        let new = |s: &&Song| matches!(self.downloads.state(&s.id), State::None | State::Failed(_));
        let queued = found.songs.iter().filter(new).count();
        self.downloads.add(&found.songs);
        Some(Queued {
            queued,
            found: found.songs.len(),
            missing: found.missing,
            failed: found.failed,
        })
    }

    pub fn is_kept(&self, source: &Source) -> bool {
        self.downloads.is_kept(&key(source))
    }

    /// Da adesso la lista si tiene scaricata. Aspetta che i brani siano in coda.
    pub fn keep(&self, source: &Source, title: &str) -> Result<()> {
        self.downloads.keep_list(&key(source), title, &[]);
        self.update(source)
    }

    /// Smette di tenerla aggiornata; con `delete` cancella anche i brani che non servono ad altre liste.
    pub fn release(&self, source: &Source, delete: bool) {
        if delete {
            self.downloads.drop_list(&key(source));
        } else {
            self.downloads.forget_list(&key(source));
        }
    }

    /// Scarica quello che c'è di nuovo, se la lista è tra quelle tenute. Va chiamato quando la si apre.
    pub fn update(&self, source: &Source) -> Result<()> {
        let _one = self.busy.lock().unwrap();
        let key = key(source);
        let title = |key: &str| {
            self.downloads
                .kept_lists()
                .into_iter()
                .find(|l| l.0 == key)
                .map(|l| l.1.title)
        };
        if title(&key).is_none() {
            return Ok(());
        }
        let tracks = (self.tracks)(source)?;
        // Nel frattempo si può aver deciso di non tenerla più.
        let found = self
            .resolver
            .resolve_list(&tracks, |_, _| self.downloads.is_kept(&key));
        if let (Some(found), Some(title)) = (found, title(&key)) {
            self.downloads.keep_list(&key, &title, &found.songs);
        }
        Ok(())
    }

    /// Controlla tutte le liste tenute. Quelle che non si leggono si riprovano la prossima volta.
    pub fn update_all(&self) {
        for (key, _) in self.downloads.kept_lists() {
            if let Some(source) = key.strip_prefix("spotify:").and_then(|k| k.parse().ok()) {
                self.update(&source).ok();
            }
        }
    }

    /// Da chiamare quando Spotify è collegato: controlla le liste dopo un po', senza bloccare.
    pub fn start(self: &Arc<Self>) {
        let this = Arc::downgrade(self);
        std::thread::spawn(move || {
            std::thread::sleep(START_DELAY);
            if let Some(this) = this.upgrade() {
                this.update_all();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalulu_data::Data;
    use kalulu_player::library::{Library, More, OpenError, Opened};
    use kalulu_spotify::Finder;
    use kalulu_spotify::matching::Step;
    use kalulu_spotify::model::Artist;
    use std::collections::HashSet;

    struct Fake;

    impl Finder for Fake {
        fn search(&self, step: &Step) -> std::result::Result<Vec<Song>, String> {
            let title = step
                .text
                .split(' ')
                .next_back()
                .unwrap_or_default()
                .to_string();
            let artists = vec![kalulu_youtube::pages::ArtistRef {
                id: None,
                name: "Mina".into(),
            }];
            Ok(vec![Song {
                id: format!("yt{title}"),
                title,
                artists,
                duration: Some(200),
                ..Default::default()
            }])
        }
        fn song(&self, _: &str) -> std::result::Result<Option<Song>, String> {
            Ok(None)
        }
    }

    impl Library for Fake {
        fn open(&self, _: &Song, _: &HashSet<String>) -> std::result::Result<Opened, OpenError> {
            Err(OpenError::Network)
        }
        fn radio(&self, _: &Song) -> std::result::Result<More, OpenError> {
            Err(OpenError::Network)
        }
        fn radio_more(&self, _: &str) -> std::result::Result<More, OpenError> {
            Err(OpenError::Network)
        }
        fn list_more(&self, _: &str) -> std::result::Result<More, OpenError> {
            Err(OpenError::Network)
        }
    }

    fn track(name: &str) -> Track {
        let artists = vec![Artist {
            name: "Mina".into(),
            ..Default::default()
        }];
        Track {
            id: name.into(),
            name: name.into(),
            artists,
            duration_ms: 200_000,
            ..Default::default()
        }
    }

    #[test]
    fn una_lista_tenuta_prende_le_novita() {
        let dir = tempfile::tempdir().unwrap();
        let data = Data::in_memory().unwrap();
        let downloads = Arc::new(Downloads::new(
            Arc::new(Fake),
            data.clone(),
            dir.path().into(),
            dir.path().join("copertine"),
        ));
        downloads.pause(true);
        let list = Arc::new(Mutex::new(vec![track("Uno"), track("Due")]));
        let tracks = list.clone();
        let spotify = SpotifyDownloads::new(
            Resolver::new(Arc::new(Fake), data),
            downloads.clone(),
            move |_| Ok(tracks.lock().unwrap().clone()),
        );
        let source = Source::Playlist("p".into());
        spotify.update(&source).unwrap();
        assert!(downloads.active().is_empty());

        spotify.keep(&source, "Mia").unwrap();
        assert_eq!(downloads.state("ytUno"), State::Queued);
        list.lock().unwrap().push(track("Tre"));
        spotify.update_all();
        assert_eq!(downloads.active().len(), 3);
        assert_eq!(downloads.kept_lists()[0].1.title, "Mia");

        let again = spotify
            .download(&[track("Uno"), track("Quattro")], |_, _| true)
            .unwrap();
        assert_eq!(
            again,
            Queued {
                queued: 1,
                found: 2,
                ..Default::default()
            }
        );
        spotify.release(&source, true);
        assert!(!spotify.is_kept(&source));
        assert_eq!(downloads.active().len(), 1);
    }
}
