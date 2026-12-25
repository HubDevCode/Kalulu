//! Le modifiche alle playlist, qui e su YouTube Music. Quello che si aggiunge senza rete parte quando torna.

use kalulu_lang::{tr, trf};
use kalulu_data::{Data, Playlist, PlaylistEntry};
use kalulu_youtube::pages::{MAX_PAGES, Song};
use kalulu_youtube::{Account, Error as RemoteError, PlaylistEdit, YouTube};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

const PENDING: &str = "brani da aggiungere";
const DELETED: &str = "playlist tolte";
/// Per questo tempo YouTube può elencare ancora una playlist cancellata.
const DELETION_SETTLES_MS: i64 = 10 * 60_000;
const RETRY: Duration = Duration::from_secs(5 * 60);
const CHUNK: usize = 100;

#[derive(Debug, thiserror::Error)]
pub enum PlaylistError {
    #[error("{}", tr("the playlist is gone"))]
    Missing,
    #[error("{}", tr("this playlist can't be edited"))]
    ReadOnly,
    #[error("{}", tr("this playlist needs a YouTube Music sign-in"))]
    SignedOut,
    #[error("{}", tr("only songs from YouTube Music can go to YouTube Music"))]
    LocalSong,
    #[error("{}", tr("the playlist changed on YouTube Music: try again"))]
    OutOfDate,
    #[error(transparent)]
    YouTube(#[from] RemoteError),
    #[error("{}", trf!("storage: {}", _0))]
    Data(#[from] kalulu_data::Error),
}

type Result<T, E = PlaylistError> = std::result::Result<T, E>;

/// Che cosa fare con i brani che ci sono già.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Duplicates {
    Add,
    Skip,
}

/// Come tornare indietro da una modifica, con [`Playlists::undo`].
#[derive(Debug, Clone, PartialEq)]
pub enum Undo {
    Added {
        playlist: String,
        entries: Vec<i64>,
    },
    /// I brani tolti e il posto che avevano, dal primo.
    Removed {
        playlist: String,
        songs: Vec<(usize, Song)>,
    },
    Moved {
        playlist: String,
        from: usize,
        to: usize,
    },
    Renamed {
        playlist: String,
        name: String,
    },
    Described {
        playlist: String,
        text: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Added {
    pub playlist: String,
    pub entries: Vec<i64>,
    /// Quanti aspettano ancora di arrivare su YouTube.
    pub waiting: usize,
}

impl Added {
    pub fn undo(&self) -> Undo {
        Undo::Added {
            playlist: self.playlist.clone(),
            entries: self.entries.clone(),
        }
    }
}

/// Un brano salvato qui che su YouTube forse non c'è ancora.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Pending {
    playlist: String,
    song: String,
    /// L'account a cui era destinato: a un altro non si manda.
    account: String,
    /// Quante copie del brano ci devono essere: se ci sono già, era arrivato.
    copies: usize,
}

trait Remote: Send + Sync {
    fn account(&self) -> Option<String>;
    fn songs(&self, id: &str) -> Result<Vec<Song>, RemoteError>;
    fn create(&self, title: &str) -> Result<String, RemoteError>;
    fn edit(&self, id: &str, edits: &[PlaylistEdit]) -> Result<Vec<(String, String)>, RemoteError>;
    fn delete(&self, id: &str, own: bool) -> Result<(), RemoteError>;
    fn set_cover(&self, id: &str, image: &[u8]) -> Result<(), RemoteError>;
}

impl Remote for YouTube {
    fn account(&self) -> Option<String> {
        (**self).account().as_ref().and_then(Account::key)
    }
    fn songs(&self, id: &str) -> Result<Vec<Song>, RemoteError> {
        let mut pages = 0;
        let songs = self.playlist_songs(id, |_| {
            pages += 1;
            true
        })?;
        // Una lista tronca farebbe sparire i brani che mancano.
        if pages > MAX_PAGES {
            return Err(RemoteError::Unexpected(tr("playlist too long").into()));
        }
        Ok(songs)
    }
    fn create(&self, title: &str) -> Result<String, RemoteError> {
        self.create_playlist(title, &[])
    }
    fn edit(&self, id: &str, edits: &[PlaylistEdit]) -> Result<Vec<(String, String)>, RemoteError> {
        self.edit_playlist(id, edits)
    }
    fn delete(&self, id: &str, own: bool) -> Result<(), RemoteError> {
        if own {
            self.delete_playlist(id)
        } else {
            self.save(id, false)
        }
    }
    fn set_cover(&self, id: &str, image: &[u8]) -> Result<(), RemoteError> {
        self.set_playlist_cover(id, image)
    }
}

/// Copiarlo costa poco: le copie sono la stessa cosa.
#[derive(Clone)]
pub struct Playlists(Arc<Inner>);

struct Inner {
    remote: Box<dyn Remote>,
    data: Data,
    /// Una modifica alla volta.
    busy: Mutex<()>,
}

fn is_local(song: &Song) -> bool {
    kalulu_youtube::elsewhere::is_unknown(&song.id)
}

fn counts(songs: &[Song]) -> HashMap<&str, usize> {
    let mut counts = HashMap::new();
    for song in songs {
        *counts.entry(song.id.as_str()).or_default() += 1;
    }
    counts
}

impl Playlists {
    /// Ogni cinque minuti riprova a mandare quello che è rimasto indietro.
    pub fn new(youtube: YouTube, data: Data) -> Self {
        let this = Self::with(Box::new(youtube), data);
        let weak: Weak<Inner> = Arc::downgrade(&this.0);
        std::thread::spawn(move || {
            while let Some(inner) = weak.upgrade() {
                Playlists(inner).flush().ok();
                std::thread::sleep(RETRY);
            }
        });
        this
    }

    fn with(remote: Box<dyn Remote>, data: Data) -> Self {
        Self(Arc::new(Inner {
            remote,
            data,
            busy: Mutex::new(()),
        }))
    }

    /// Una playlist nuova, anche su YouTube Music se `on_youtube`.
    pub fn create(&self, name: &str, songs: &[Song], on_youtube: bool) -> Result<Added> {
        let inner = &self.0;
        let mut playlist = Playlist {
            name: name.trim().into(),
            editable: true,
            ..Default::default()
        };
        if on_youtube {
            if inner.remote.account().is_none() {
                return Err(PlaylistError::SignedOut);
            }
            if songs.iter().any(is_local) {
                return Err(PlaylistError::LocalSong);
            }
            playlist.remote_id = Some(inner.remote.create(&playlist.name)?);
        }
        let id = inner.data.put_playlist(&playlist, Some(&[]))?;
        self.add(&id, songs, Duplicates::Add, |_, _| true)
    }

    fn find(&self, id: &str) -> Result<Playlist> {
        self.0.data.playlist(id)?.ok_or(PlaylistError::Missing)
    }

    /// La playlist e il suo codice su YouTube, se si può modificare con l'account di adesso.
    fn editable(&self, id: &str) -> Result<(Playlist, Option<String>)> {
        let playlist = self.find(id)?;
        if !playlist.editable {
            return Err(PlaylistError::ReadOnly);
        }
        let remote = playlist.remote_id.clone();
        if remote.is_some() && self.0.remote.account().is_none() {
            return Err(PlaylistError::SignedOut);
        }
        Ok((playlist, remote))
    }

    /// Quelli di `songs` che nella playlist ci sono già, o che si ripetono: per chiedere che cosa farne.
    pub fn duplicates(&self, id: &str, songs: &[Song]) -> Result<Vec<Song>> {
        let playlist = self.find(id)?;
        let there = self.0.data.playlist_songs(&playlist.id)?;
        let mut seen: HashSet<String> = there.into_iter().map(|e| e.song.id).collect();
        Ok(songs
            .iter()
            .filter(|s| !seen.insert(s.id.clone()))
            .cloned()
            .collect())
    }

    /// Aggiunge in fondo. `progress` riceve quanti sono arrivati e quanti sono: con `false` si smette,
    /// e quelli non ancora mandati si tolgono. Senza rete restano qui e partono dopo.
    pub fn add(
        &self,
        id: &str,
        songs: &[Song],
        duplicates: Duplicates,
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<Added> {
        let _busy = self.0.busy.lock().unwrap();
        let (playlist, remote) = self.editable(id)?;
        let data = &self.0.data;
        if remote.is_some() && songs.iter().any(is_local) {
            return Err(PlaylistError::LocalSong);
        }
        // I posti sono di un'altra playlist.
        let songs: Vec<Song> = songs
            .iter()
            .map(|s| Song {
                set_video_id: None,
                ..s.clone()
            })
            .collect();
        let entries = data.add_to_playlist(&playlist.id, &songs, duplicates == Duplicates::Skip)?;
        let mut added = Added {
            playlist: playlist.id.clone(),
            entries,
            waiting: 0,
        };
        let (Some(remote), Some(account)) = (remote, self.0.remote.account()) else {
            progress(added.entries.len(), added.entries.len());
            return Ok(added);
        };
        let new: HashSet<i64> = added.entries.iter().copied().collect();
        let mut copies: HashMap<String, usize> = HashMap::new();
        for e in data.playlist_songs(&playlist.id)? {
            let copies = copies.entry(e.song.id.clone()).or_default();
            *copies += 1;
            if new.contains(&e.entry) {
                let pending = Pending {
                    playlist: playlist.id.clone(),
                    song: e.song.id,
                    account: account.clone(),
                    copies: *copies,
                };
                data.put(PENDING, &e.entry.to_string(), &pending)?;
            }
        }
        let sent = self.send(&playlist.id, &remote, &account, &mut progress);
        match sent {
            Err(PlaylistError::YouTube(e)) if e.is_network() => {}
            Err(e) => {
                self.drop_pending(&playlist.id, &added.entries)?;
                return Err(e);
            }
            Ok(true) => {}
            Ok(false) => self.drop_pending(&playlist.id, &added.entries)?,
        }
        let left: HashSet<i64> = self
            .pending(&playlist.id)?
            .into_iter()
            .map(|p| p.0)
            .collect();
        let kept: HashSet<i64> = data
            .playlist_songs(&playlist.id)?
            .into_iter()
            .map(|e| e.entry)
            .collect();
        added.entries.retain(|e| kept.contains(e));
        added.waiting = added.entries.iter().filter(|e| left.contains(e)).count();
        Ok(added)
    }

    /// Come [`Playlists::add`], in più playlist: una che non va non ferma le altre.
    pub fn add_to_many(
        &self,
        playlists: &[String],
        songs: &[Song],
        duplicates: Duplicates,
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> Vec<(String, Result<Added>)> {
        let total = playlists.len() * songs.len();
        let mut results = Vec::new();
        for (i, id) in playlists.iter().enumerate() {
            let mut go = true;
            let result = self.add(id, songs, duplicates, |done, _| {
                go = progress(i * songs.len() + done, total);
                go
            });
            results.push((id.clone(), result));
            if !go {
                break;
            }
        }
        results
    }

    /// Mette in fondo a `into` i brani delle altre playlist, nell'ordine dato.
    pub fn merge(&self, from: &[String], into: &str, duplicates: Duplicates) -> Result<Added> {
        let mut songs = Vec::new();
        for id in from {
            let playlist = self.find(id)?;
            songs.extend(
                self.0
                    .data
                    .playlist_songs(&playlist.id)?
                    .into_iter()
                    .map(|e| e.song),
            );
        }
        self.add(into, &songs, duplicates, |_, _| true)
    }

    /// Toglie le ripetizioni, tenendo la prima copia di ogni brano.
    pub fn remove_duplicates(&self, id: &str) -> Result<Undo> {
        let mut seen = HashSet::new();
        let entries = self.0.data.playlist_songs(&self.find(id)?.id)?;
        let again: Vec<i64> = entries
            .into_iter()
            .filter(|e| !seen.insert(e.song.id.clone()))
            .map(|e| e.entry)
            .collect();
        self.remove(id, &again)
    }

    /// Toglie dei posti dalla playlist.
    pub fn remove(&self, id: &str, entries: &[i64]) -> Result<Undo> {
        let _busy = self.0.busy.lock().unwrap();
        let (playlist, remote) = self.editable(id)?;
        self.remove_locked(&playlist.id, remote.as_deref(), entries)
    }

    fn remove_locked(&self, id: &str, remote: Option<&str>, entries: &[i64]) -> Result<Undo> {
        let data = &self.0.data;
        let gone: Vec<(usize, PlaylistEntry)> = self.places(id, remote, |all, pending| {
            let sure =
                |e: &PlaylistEntry| e.song.set_video_id.is_some() || pending.contains(&e.entry);
            let gone = all
                .into_iter()
                .enumerate()
                .filter(|(_, e)| entries.contains(&e.entry));
            let gone: Vec<_> = gone.collect();
            (remote.is_none() || gone.iter().all(|(_, e)| sure(e))).then_some(gone)
        })?;
        if let Some(remote) = remote {
            let edits: Vec<PlaylistEdit> = gone
                .iter()
                .filter_map(|(_, e)| {
                    Some(PlaylistEdit::Remove(
                        e.song.set_video_id.clone()?,
                        e.song.id.clone(),
                    ))
                })
                .collect();
            if !edits.is_empty() {
                self.0.remote.edit(remote, &edits)?;
            }
        }
        let entries: Vec<i64> = gone.iter().map(|(_, e)| e.entry).collect();
        self.drop_pending(id, &entries)?;
        data.remove_from_playlist(id, &entries)?;
        Ok(Undo::Removed {
            playlist: id.into(),
            songs: gone.into_iter().map(|(at, e)| (at, e.song)).collect(),
        })
    }

    /// Quello che serve dai posti della playlist. Se qui mancano i codici di YouTube li chiede e riprova.
    fn places<T>(
        &self,
        id: &str,
        remote: Option<&str>,
        get: impl Fn(Vec<PlaylistEntry>, HashSet<i64>) -> Option<T>,
    ) -> Result<T> {
        for refresh in [false, true] {
            if let (true, Some(remote)) = (refresh, remote) {
                self.refresh_locked(id, remote)?;
            }
            let pending = self.pending(id)?.into_iter().map(|p| p.0).collect();
            if let Some(found) = get(self.0.data.playlist_songs(id)?, pending) {
                return Ok(found);
            }
        }
        Err(PlaylistError::OutOfDate)
    }

    /// Sposta il brano al posto `from` al posto `to`.
    pub fn move_song(&self, id: &str, from: usize, to: usize) -> Result<Undo> {
        let _busy = self.0.busy.lock().unwrap();
        let (playlist, remote) = self.editable(id)?;
        self.move_locked(&playlist.id, remote.as_deref(), from, to)?;
        Ok(Undo::Moved {
            playlist: playlist.id,
            from: to,
            to: from,
        })
    }

    fn move_locked(&self, id: &str, remote: Option<&str>, from: usize, to: usize) -> Result<()> {
        let moved = self.0.data.playlist_songs(id)?.get(from).map(|e| e.entry);
        let edit = self.places(id, remote, |mut all, _| {
            if from >= all.len() || to >= all.len() || Some(all[from].entry) != moved {
                return None;
            }
            let song = all.remove(from).song;
            let next = all.get(to).map(|e| e.song.set_video_id.clone());
            match (remote, song.set_video_id, next) {
                (None, ..) => Some(None),
                (_, Some(place), None) => Some(Some(PlaylistEdit::Move(place, None))),
                (_, Some(place), Some(Some(next))) => {
                    Some(Some(PlaylistEdit::Move(place, Some(next))))
                }
                _ => None,
            }
        })?;
        if from == to {
            return Ok(());
        }
        if let (Some(remote), Some(edit)) = (remote, edit) {
            self.0.remote.edit(remote, &[edit])?;
        }
        Ok(self.0.data.move_in_playlist(id, from, to)?)
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<Undo> {
        let _busy = self.0.busy.lock().unwrap();
        let (mut playlist, remote) = self.editable(id)?;
        if let Some(remote) = remote {
            self.0
                .remote
                .edit(&remote, &[PlaylistEdit::Rename(name.trim().into())])?;
        }
        let name = std::mem::replace(&mut playlist.name, name.trim().into());
        self.store(playlist)
            .map(|playlist| Undo::Renamed { playlist, name })
    }

    pub fn describe(&self, id: &str, text: &str) -> Result<Undo> {
        let _busy = self.0.busy.lock().unwrap();
        let (mut playlist, remote) = self.editable(id)?;
        if let Some(remote) = remote {
            self.0
                .remote
                .edit(&remote, &[PlaylistEdit::Describe(text.trim().into())])?;
        }
        let text = Some(text.trim().to_string()).filter(|t| !t.is_empty());
        let old = std::mem::replace(&mut playlist.description, text).unwrap_or_default();
        self.store(playlist).map(|playlist| Undo::Described {
            playlist,
            text: old,
        })
    }

    fn store(&self, playlist: Playlist) -> Result<String> {
        Ok(self.0.data.put_playlist(
            &Playlist {
                updated_at: 0,
                ..playlist
            },
            None,
        )?)
    }

    /// `cover` è dove sta l'immagine per la grafica, `image` è il suo contenuto. Con `None` torna quella dei brani.
    pub fn set_cover(&self, id: &str, cover: Option<(&str, &[u8])>) -> Result<()> {
        let _busy = self.0.busy.lock().unwrap();
        let (mut playlist, remote) = self.editable(id)?;
        if let Some(remote) = remote {
            match cover {
                Some((_, image)) => self.0.remote.set_cover(&remote, image)?,
                None => {
                    self.0.remote.edit(&remote, &[PlaylistEdit::RemoveCover])?;
                }
            }
        }
        playlist.cover = cover.map(|c| c.0.into());
        self.store(playlist).map(drop)
    }

    /// Cancella una playlist propria, o smette di seguire quella di un altro.
    pub fn delete(&self, id: &str) -> Result<()> {
        let _busy = self.0.busy.lock().unwrap();
        let playlist = self.find(id)?;
        if let Some(remote) = &playlist.remote_id {
            if self.0.remote.account().is_none() {
                return Err(PlaylistError::SignedOut);
            }
            match self.0.remote.delete(remote, playlist.editable) {
                Err(e) if !e.is_not_found() => return Err(e.into()),
                _ => self.0.data.put(DELETED, remote, &kalulu_data::now_ms())?,
            }
        }
        let entries: Vec<i64> = self
            .pending(&playlist.id)?
            .into_iter()
            .map(|p| p.0)
            .collect();
        self.forget(&entries)?;
        Ok(self.0.data.delete_playlist(&playlist.id)?)
    }

    /// Appena cancellata: se YouTube la elenca ancora non va mostrata.
    pub fn is_deleted(&self, remote_id: &str) -> bool {
        let id = remote_id.strip_prefix("VL").unwrap_or(remote_id);
        let at: Option<i64> = self.0.data.get(DELETED, id).ok().flatten();
        at.is_some_and(|at| kalulu_data::now_ms() - at < DELETION_SETTLES_MS)
    }

    /// Le playlist in cui ci sono già tutti questi brani.
    pub fn containing(&self, songs: &[Song]) -> Result<HashSet<String>> {
        let mut all: Option<HashSet<String>> = None;
        for song in songs {
            let with = self.0.data.playlists_with(&song.id)?;
            all = Some(match all {
                Some(all) => &all & &with,
                None => with,
            });
        }
        Ok(all.unwrap_or_default())
    }

    /// Senza accesso le playlist restano solo su questo computer.
    pub fn is_signed_in(&self) -> bool {
        self.0.remote.account().is_some()
    }

    /// Torna indietro da una modifica.
    pub fn undo(&self, undo: &Undo) -> Result<()> {
        match undo {
            Undo::Added { playlist, entries } => self.remove(playlist, entries).map(drop),
            Undo::Moved { playlist, from, to } => self.move_song(playlist, *from, *to).map(drop),
            Undo::Renamed { playlist, name } => self.rename(playlist, name).map(drop),
            Undo::Described { playlist, text } => self.describe(playlist, text).map(drop),
            Undo::Removed { playlist, songs } => {
                let _busy = self.0.busy.lock().unwrap();
                let (playlist, remote) = self.editable(playlist)?;
                let Some(remote) = remote else {
                    for (at, song) in songs {
                        self.0.data.insert_in_playlist(&playlist.id, *at, song)?;
                    }
                    return Ok(());
                };
                let adds: Vec<PlaylistEdit> = songs
                    .iter()
                    .map(|(_, s)| PlaylistEdit::Add(s.id.clone()))
                    .collect();
                self.0.remote.edit(&remote, &adds)?;
                self.refresh_locked(&playlist.id, &remote)?;
                // Adesso sono in fondo, nell'ordine: ognuno torna al suo posto.
                for (i, (at, _)) in songs.iter().enumerate() {
                    let waiting = self.pending(&playlist.id)?.len();
                    let count = self.0.data.playlist_songs(&playlist.id)?.len() - waiting;
                    let from = count.saturating_sub(songs.len() - i);
                    self.move_locked(&playlist.id, Some(&remote), from, (*at).min(from))?;
                }
                Ok(())
            }
        }
    }

    /// Rilegge la playlist da YouTube.
    pub fn refresh(&self, id: &str) -> Result<()> {
        let _busy = self.0.busy.lock().unwrap();
        let playlist = self.find(id)?;
        match &playlist.remote_id {
            Some(remote) => self.refresh_locked(&playlist.id, remote),
            None => Ok(()),
        }
    }

    fn refresh_locked(&self, id: &str, remote: &str) -> Result<()> {
        let songs = self.0.remote.songs(remote)?;
        let counts = counts(&songs);
        let (arrived, waiting): (Vec<_>, Vec<_>) = self
            .pending(id)?
            .into_iter()
            .partition(|(_, p)| counts.get(p.song.as_str()).is_some_and(|n| *n >= p.copies));
        let entries = |all: Vec<(i64, Pending)>| all.into_iter().map(|p| p.0).collect::<Vec<_>>();
        self.forget(&entries(arrived))?;
        Ok(self
            .0
            .data
            .follow_remote_playlist(id, &songs, &entries(waiting))?)
    }

    /// I posti in attesa di una playlist, nell'ordine in cui sono stati aggiunti.
    fn pending(&self, id: &str) -> Result<Vec<(i64, Pending)>> {
        let mut all: Vec<(i64, Pending)> = self
            .0
            .data
            .all::<Pending>(PENDING)?
            .into_iter()
            .filter(|(_, p)| p.playlist == id)
            .filter_map(|(entry, p)| Some((entry.parse().ok()?, p)))
            .collect();
        all.sort_by_key(|p| p.0);
        Ok(all)
    }

    fn forget(&self, entries: &[i64]) -> Result<()> {
        for entry in entries {
            self.0.data.delete(PENDING, Some(&entry.to_string()))?;
        }
        Ok(())
    }

    /// Toglie quelli tra `entries` che su YouTube non sono arrivati.
    fn drop_pending(&self, id: &str, entries: &[i64]) -> Result<()> {
        let mut waiting: Vec<i64> = self.pending(id)?.into_iter().map(|p| p.0).collect();
        waiting.retain(|e| entries.contains(e));
        self.forget(&waiting)?;
        Ok(self.0.data.remove_from_playlist(id, &waiting)?)
    }

    /// Manda quello che aspetta. Falso se `progress` ha chiesto di smettere.
    fn send(
        &self,
        id: &str,
        remote: &str,
        account: &str,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<bool> {
        if self.pending(id)?.is_empty() {
            return Ok(true);
        }
        // Un invio di prima può essere arrivato anche se la risposta si è persa.
        self.refresh_locked(id, remote)?;
        let waiting: Vec<_> = self
            .pending(id)?
            .into_iter()
            .filter(|p| p.1.account == account)
            .collect();
        let mut done = 0;
        for chunk in waiting.chunks(CHUNK) {
            if !progress(done, waiting.len()) {
                return Ok(false);
            }
            let edits: Vec<PlaylistEdit> = chunk
                .iter()
                .map(|(_, p)| PlaylistEdit::Add(p.song.clone()))
                .collect();
            let mut added = self.0.remote.edit(remote, &edits)?;
            let mut places = Vec::new();
            for (entry, p) in chunk {
                if let Some(i) = added.iter().position(|a| a.0 == p.song) {
                    places.push((*entry, added.remove(i).1));
                }
            }
            self.0.data.set_playlist_places(&places)?;
            self.forget(&chunk.iter().map(|p| p.0).collect::<Vec<_>>())?;
            done += chunk.len();
        }
        progress(done, done);
        Ok(true)
    }

    /// Manda i brani rimasti indietro. Si richiama quando torna la rete o si fa l'accesso.
    pub fn flush(&self) -> Result<()> {
        let _busy = self.0.busy.lock().unwrap();
        let Some(account) = self.0.remote.account() else {
            return Ok(());
        };
        let waiting = self.0.data.all::<Pending>(PENDING)?;
        let ids: HashSet<String> = waiting
            .into_iter()
            .filter(|(_, p)| p.account == account)
            .map(|(_, p)| p.playlist)
            .collect();
        for id in ids {
            let Some(remote) = self.0.data.playlist(&id)?.and_then(|p| p.remote_id) else {
                self.forget(&self.pending(&id)?.iter().map(|p| p.0).collect::<Vec<_>>())?;
                continue;
            };
            match self.send(&id, &remote, &account, &mut |_, _| true) {
                Err(PlaylistError::YouTube(e)) if e.is_network() => return Err(e.into()),
                // Una playlist rifiutata non ferma le altre.
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// YouTube Music in miniatura: una playlist di posti numerati.
    #[derive(Default)]
    struct Fake {
        list: Mutex<Vec<(String, String)>>,
        next: Mutex<u32>,
        account: Mutex<String>,
        /// Che cosa succede alla prossima modifica.
        fault: Mutex<Option<Fault>>,
    }

    enum Fault {
        Offline,
        /// Arriva, ma la risposta si perde.
        LostReply,
    }

    fn offline() -> RemoteError {
        RemoteError::Http(ureq::Error::ConnectionFailed)
    }

    impl Remote for Arc<Fake> {
        fn account(&self) -> Option<String> {
            Some(self.account.lock().unwrap().clone())
        }
        fn songs(&self, _: &str) -> Result<Vec<Song>, RemoteError> {
            if matches!(*self.fault.lock().unwrap(), Some(Fault::Offline)) {
                return Err(offline());
            }
            let list = self.list.lock().unwrap();
            Ok(list
                .iter()
                .map(|(place, id)| Song {
                    set_video_id: Some(place.clone()),
                    ..song(id)
                })
                .collect())
        }
        fn create(&self, _: &str) -> Result<String, RemoteError> {
            Ok("PL1".into())
        }
        fn edit(
            &self,
            _: &str,
            edits: &[PlaylistEdit],
        ) -> Result<Vec<(String, String)>, RemoteError> {
            let fault = self.fault.lock().unwrap().take();
            if matches!(fault, Some(Fault::Offline)) {
                return Err(offline());
            }
            let mut list = self.list.lock().unwrap();
            let mut added = Vec::new();
            for edit in edits {
                match edit {
                    PlaylistEdit::Add(id) => {
                        let mut next = self.next.lock().unwrap();
                        *next += 1;
                        list.push((format!("p{next}"), id.clone()));
                        added.push((id.clone(), format!("p{next}")));
                    }
                    PlaylistEdit::Remove(place, _) => list.retain(|e| e.0 != *place),
                    PlaylistEdit::Move(place, before) => {
                        let from = list.iter().position(|e| e.0 == *place).unwrap();
                        let entry = list.remove(from);
                        let to = before
                            .as_ref()
                            .map_or(list.len(), |b| list.iter().position(|e| e.0 == *b).unwrap());
                        list.insert(to, entry);
                    }
                    _ => {}
                }
            }
            match fault {
                Some(Fault::LostReply) => Err(offline()),
                _ => Ok(added),
            }
        }
        fn delete(&self, _: &str, _: bool) -> Result<(), RemoteError> {
            Err(RemoteError::Http(ureq::Error::StatusCode(404)))
        }
        fn set_cover(&self, _: &str, _: &[u8]) -> Result<(), RemoteError> {
            Ok(())
        }
    }

    fn song(id: &str) -> Song {
        Song {
            id: id.into(),
            title: id.into(),
            ..Default::default()
        }
    }

    fn songs(ids: &str) -> Vec<Song> {
        ids.chars().map(|c| song(&c.to_string())).collect()
    }

    fn scene() -> (Playlists, Arc<Fake>) {
        let fake = Arc::new(Fake::default());
        (
            Playlists::with(Box::new(fake.clone()), Data::in_memory().unwrap()),
            fake,
        )
    }

    fn here(lists: &Playlists, id: &str) -> String {
        let all = lists.0.data.playlist_songs(id).unwrap();
        all.iter().map(|e| e.song.id.as_str()).collect()
    }

    fn there(fake: &Fake) -> String {
        fake.list
            .lock()
            .unwrap()
            .iter()
            .map(|e| e.1.as_str())
            .collect()
    }

    fn entries(lists: &Playlists, id: &str, at: &[usize]) -> Vec<i64> {
        let all = lists.0.data.playlist_songs(id).unwrap();
        at.iter().map(|i| all[*i].entry).collect()
    }

    #[test]
    fn ogni_modifica_si_annulla_qui_e_su_youtube() {
        for on_youtube in [false, true] {
            let (lists, fake) = scene();
            let id = lists
                .create("Estate", &songs("abcab"), on_youtube)
                .unwrap()
                .playlist;
            let check = |expected: &str| {
                assert_eq!(here(&lists, &id), expected);
                if on_youtube {
                    assert_eq!(there(&fake), expected);
                }
            };
            check("abcab");
            let moved = lists.move_song(&id, 0, 3).unwrap();
            check("bcaab");
            lists.undo(&moved).unwrap();
            check("abcab");
            let removed = lists
                .remove(&id, &entries(&lists, &id, &[0, 2, 4]))
                .unwrap();
            check("ba");
            lists.undo(&removed).unwrap();
            check("abcab");
            let once = lists.remove_duplicates(&id).unwrap();
            check("abc");
            lists.undo(&once).unwrap();
            check("abcab");
            let added = lists
                .add(&id, &songs("axx"), Duplicates::Skip, |_, _| true)
                .unwrap();
            check("abcabx");
            lists.undo(&added.undo()).unwrap();
            check("abcab");
            let undo = lists.rename(&id, "Mare").unwrap();
            assert_eq!(lists.find(&id).unwrap().name, "Mare");
            lists.undo(&undo).unwrap();
            assert_eq!(lists.find(&id).unwrap().name, "Estate");
            assert_eq!(lists.duplicates(&id, &songs("axx")).unwrap().len(), 2);
        }
    }

    #[test]
    fn senza_rete_i_brani_aspettano_e_non_si_ripetono() {
        let (lists, fake) = scene();
        let id = lists.create("Estate", &songs("ab"), true).unwrap().playlist;
        *fake.fault.lock().unwrap() = Some(Fault::Offline);
        let added = lists
            .add(&id, &songs("ac"), Duplicates::Add, |_, _| true)
            .unwrap();
        assert_eq!((added.waiting, here(&lists, &id).as_str()), (2, "abac"));
        // Un altro account non riceve quello che non è suo.
        *fake.fault.lock().unwrap() = None;
        *fake.account.lock().unwrap() = "altro".into();
        lists.flush().unwrap();
        assert_eq!(there(&fake), "ab");
        *fake.account.lock().unwrap() = String::new();
        // La prima volta arriva ma la risposta si perde.
        *fake.fault.lock().unwrap() = Some(Fault::LostReply);
        assert!(lists.flush().is_err());
        assert_eq!(lists.pending(&id).unwrap().len(), 2);
        lists.flush().unwrap();
        assert_eq!(
            (there(&fake).as_str(), here(&lists, &id).as_str()),
            ("abac", "abac")
        );
        assert!(lists.pending(&id).unwrap().is_empty());
        lists.delete("PL1").unwrap();
        assert!(lists.is_deleted("VLPL1") && lists.find(&id).is_err());
    }

    #[test]
    fn piu_playlist_e_unione() {
        let (lists, _) = scene();
        let make = |name, ids| lists.create(name, &songs(ids), false).unwrap().playlist;
        let (a, b, c) = (make("A", "ab"), make("B", "bc"), make("C", "a"));
        lists
            .merge(&[a.clone(), b.clone()], &c, Duplicates::Skip)
            .unwrap();
        assert_eq!(here(&lists, &c), "abc");
        assert_eq!(
            lists.containing(&songs("ab")).unwrap(),
            HashSet::from([a.clone(), c.clone()])
        );
        let results = lists.add_to_many(
            &[a.clone(), "x".into(), b],
            &songs("d"),
            Duplicates::Add,
            |_, _| true,
        );
        assert!(results[0].1.is_ok() && results[1].1.is_err() && results[2].1.is_ok());
        let stopped = lists.add_to_many(&[a, c], &songs("e"), Duplicates::Add, |_, _| false);
        assert_eq!(stopped.len(), 1);
    }
}
