//! Le modifiche alle playlist: si vedono subito, si mandano in ordine, e si annullano se Spotify dice di no.

use kalulu_lang::tr;
use super::{Info, Inner, Library, Source};
use crate::api::Range;
use crate::model::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, Weak};

/// Brani in una richiesta sola.
const BATCH: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Add(Box<Track>),
    /// Il posto da togliere, non il brano: può esserci due volte.
    Remove {
        uid: String,
    },
    /// Senza `before` va in fondo.
    Move {
        uid: String,
        before: Option<String>,
    },
    Details {
        name: Option<String>,
        description: Option<String>,
    },
}

/// Modifiche annullate, da riprovare con [`Library::retry`].
#[derive(Debug, Clone)]
pub struct Failure {
    pub error: Error,
    changes: Vec<Change>,
}

pub struct Edit {
    playlist: String,
    change: Change,
    /// Riga messa in lista in attesa di quella vera.
    placeholder: Option<u64>,
    items: Option<Vec<Entry>>,
    appended: i64,
    info: Option<Info>,
    entry: Option<Playlist>,
    /// Annullata perché è fallita una modifica prima di questa.
    dropped: Mutex<Option<Error>>,
    /// La lista era aperta: da lasciare libera alla fine.
    collection: Option<Arc<super::Collection>>,
    answer: Sender<Result<()>>,
}

pub struct Edits {
    outgoing: Sender<Arc<Edit>>,
    unconfirmed: Mutex<HashMap<String, Vec<Arc<Edit>>>>,
    failures: Mutex<HashMap<String, Failure>>,
    serial: AtomicU64,
}

impl Edits {
    pub fn new() -> (Self, Receiver<Arc<Edit>>) {
        let (outgoing, queue) = channel();
        let edits = Self {
            outgoing,
            unconfirmed: Mutex::default(),
            failures: Mutex::default(),
            serial: AtomicU64::new(0),
        };
        (edits, queue)
    }
}

pub fn start(library: Weak<Inner>, queue: Receiver<Arc<Edit>>) {
    std::thread::Builder::new()
        .name("kalulu-playlist".into())
        .spawn(move || {
            for edit in queue {
                let Some(library) = library.upgrade() else {
                    return;
                };
                Library(library).send(&edit);
            }
        })
        .expect("impossibile creare un thread");
}

/// Sposta un posto prima di un altro. Se uno dei due non c'è più non cambia niente.
fn moved(items: &mut Vec<Entry>, uid: &str, before: Option<&str>) {
    let find =
        |items: &[Entry], uid: &str| items.iter().position(|e| e.uid.as_deref() == Some(uid));
    let Some(from) = find(items, uid) else { return };
    let item = items.remove(from);
    let to = before.map_or(Some(items.len()), |b| find(items, b));
    items.insert(to.unwrap_or(from), item);
}

impl Library {
    /// Cambia una playlist. Si vede subito; quello che arriva dal canale è la risposta di Spotify.
    pub fn change(&self, playlist: &str, change: Change) -> Receiver<Result<()>> {
        let (answer, receiver) = channel();
        self.dismiss(playlist);
        // Una alla volta, così l'ordine sullo schermo è quello in cui si mandano.
        let mut unconfirmed = self.0.edits.unconfirmed.lock().unwrap();
        let source = Source::Playlist(playlist.into());
        let collection = self.opened(&source);
        if matches!(change, Change::Move { .. })
            && collection
                .as_ref()
                .is_none_or(|c| !c.tracks.state().complete)
        {
            answer
                .send(Err(Error::Forbidden(
                    tr("the list isn't all here yet").into(),
                )))
                .ok();
            return receiver;
        }
        let edit = Arc::new(self.apply(playlist, change, collection, answer));
        unconfirmed
            .entry(playlist.into())
            .or_default()
            .push(edit.clone());
        self.0.edits.outgoing.send(edit).ok();
        receiver
    }

    fn apply(
        &self,
        playlist: &str,
        change: Change,
        collection: Option<Arc<super::Collection>>,
        answer: Sender<Result<()>>,
    ) -> Edit {
        let mut placeholder = None;
        let mut appended = 0;
        let count = match change {
            Change::Add(_) => 1,
            Change::Remove { .. } => -1,
            _ => 0,
        };
        let info = collection.as_ref().and_then(|c| c.info());
        let mut items = None;
        if let Some(open) = &collection {
            open.tracks.hold();
            // Se stava leggendo una pagina, prima deve finire.
            open.tracks.edit(0, |_| {});
            let state = open.tracks.state();
            items = Some(state.items.clone());
            match &change {
                Change::Add(track) if state.complete => {
                    let mark = self.0.edits.serial.fetch_add(1, Relaxed) + 1;
                    placeholder = Some(mark);
                    let new = Entry {
                        uri: Some(track.uri()),
                        track: Some(Track::clone(track)),
                        waiting: Some(mark),
                        ..Default::default()
                    };
                    open.tracks.edit(0, |list| list.push(new));
                }
                Change::Add(_) => {
                    appended = 1;
                    open.tracks.edit(1, |_| {});
                }
                Change::Remove { uid } => open
                    .tracks
                    .edit(0, |list| list.retain(|e| e.uid.as_ref() != Some(uid))),
                Change::Move { uid, before } => open
                    .tracks
                    .edit(0, |list| moved(list, uid, before.as_deref())),
                Change::Details { .. } => {}
            }
            if let Some(info) = open.info.lock().unwrap().as_mut() {
                info.track_count = info.track_count.map(|c| c.saturating_add_signed(count));
                if let Change::Details { name, description } = &change {
                    info.title = name.clone().unwrap_or(std::mem::take(&mut info.title));
                    info.description = description.clone().or(info.description.take());
                }
            }
        }
        let entry = self.edit_card(playlist, |p| {
            p.track_count = p.track_count.map(|c| c.saturating_add_signed(count));
            if let Change::Details { name, description } = &change {
                p.name = name.clone().unwrap_or(std::mem::take(&mut p.name));
                p.description = description.clone().or(p.description.take());
            }
        });
        let playlist = playlist.into();
        let dropped = Mutex::default();
        Edit {
            playlist,
            change,
            placeholder,
            items,
            appended,
            info,
            entry,
            dropped,
            collection,
            answer,
        }
    }

    /// Cambia la playlist negli elenchi già letti e dà com'era.
    fn edit_card(&self, id: &str, change: impl Fn(&mut Playlist)) -> Option<Playlist> {
        let lists: Vec<Arc<super::List<LibraryItem>>> = {
            let lists = self.0.lists.lock().unwrap();
            let folders = lists
                .iter()
                .filter(|(key, _)| key.starts_with("playlists:"));
            folders
                .filter_map(|(_, l)| l.clone().downcast().ok())
                .collect()
        };
        let mut before = None;
        for list in lists {
            list.edit(0, |items| {
                for item in items {
                    if let LibraryItem::Playlist(p) = item
                        && p.id == id
                    {
                        before = Some(p.clone());
                        change(p);
                    }
                }
            });
        }
        before
    }

    fn undo(&self, edit: &Edit) {
        if let Some(open) = &edit.collection {
            if let Some(items) = &edit.items {
                open.tracks
                    .edit(-edit.appended, |list| *list = items.clone());
            }
            *open.info.lock().unwrap() = edit.info.clone();
        }
        if let Some(entry) = &edit.entry {
            self.edit_card(&edit.playlist, |p| *p = entry.clone());
        }
    }

    fn send(&self, edit: &Arc<Edit>) {
        let dropped = edit.dropped.lock().unwrap().clone();
        let result = match dropped {
            Some(error) => Err(error),
            None => {
                let result = self.request(edit);
                match &result {
                    Ok(()) => {
                        let mut unconfirmed = self.0.edits.unconfirmed.lock().unwrap();
                        if let Some(edits) = unconfirmed.get_mut(&edit.playlist) {
                            edits.retain(|e| !Arc::ptr_eq(e, edit));
                        }
                        drop(unconfirmed);
                        self.confirm(edit);
                    }
                    Err(error) => self.fail(edit, error),
                }
                result
            }
        };
        if let Some(open) = &edit.collection {
            open.tracks.release();
        }
        // Forse la modifica è arrivata lo stesso: si guarda com'è davvero.
        if let (Err(Error::Offline(_) | Error::Unavailable(_)), Some(open)) =
            (&result, &edit.collection)
        {
            // In un altro thread: aspetta le modifiche annullate, che libera questo.
            let open = open.clone();
            std::thread::spawn(move || open.tracks.refresh(open.tracks.state().complete));
        }
        edit.answer.send(result).ok();
    }

    fn request(&self, edit: &Edit) -> Result<()> {
        let (spotify, id) = (&self.0.spotify, &edit.playlist);
        match &edit.change {
            Change::Add(track) => spotify.add_to_playlist(id, &[track.uri()]),
            Change::Remove { uid } => spotify.remove_from_playlist(id, std::slice::from_ref(uid)),
            Change::Move { uid, before } => {
                spotify.move_in_playlist(id, std::slice::from_ref(uid), before.as_deref())
            }
            Change::Details { name, description } => {
                spotify.edit_playlist(id, name.as_deref(), description.as_deref())
            }
        }
    }

    /// Il brano aggiunto prende il codice vero del suo posto, che serve per spostarlo o toglierlo.
    fn confirm(&self, edit: &Edit) {
        let (Some(mark), Some(open)) = (edit.placeholder, &edit.collection) else {
            return;
        };
        let items = open.tracks.state();
        let Some(offset) = items.items.iter().position(|e| e.waiting == Some(mark)) else {
            return;
        };
        let at = Range {
            offset: offset as u32,
            limit: 1,
        };
        let Ok((_, page)) = self.0.spotify.playlist(&edit.playlist, at) else {
            return;
        };
        let Some(real) = page.items.into_iter().next().filter(|e| e.uid.is_some()) else {
            return;
        };
        open.tracks.edit(0, |list| {
            let place = list
                .iter_mut()
                .find(|e| e.waiting == Some(mark) && e.uri == real.uri);
            if let Some(place) = place {
                *place = real;
            }
        });
    }

    fn fail(&self, edit: &Edit, error: &Error) {
        // Quelle dopo contavano su questa: si annullano tutte, dall'ultima.
        let undone = self
            .0
            .edits
            .unconfirmed
            .lock()
            .unwrap()
            .remove(&edit.playlist)
            .unwrap_or_default();
        for edit in undone.iter().rev() {
            *edit.dropped.lock().unwrap() = Some(error.clone());
            self.undo(edit);
        }
        let changes = undone.iter().map(|e| e.change.clone()).collect();
        let failure = Failure {
            error: error.clone(),
            changes,
        };
        self.0
            .edits
            .failures
            .lock()
            .unwrap()
            .insert(edit.playlist.clone(), failure);
        (self.notify())();
    }

    pub fn failure(&self, playlist: &str) -> Option<Failure> {
        self.0.edits.failures.lock().unwrap().get(playlist).cloned()
    }

    pub fn dismiss(&self, playlist: &str) {
        self.0.edits.failures.lock().unwrap().remove(playlist);
    }

    pub fn retry(&self, playlist: &str) {
        if let Some(failure) = self.failure(playlist) {
            for change in failure.changes {
                self.change(playlist, change);
            }
        }
    }

    /// Aggiunge tanti brani insieme.
    pub fn add_all(&self, playlist: &str, tracks: &[Track]) -> Result<()> {
        let uris: Vec<String> = tracks.iter().map(Track::uri).collect();
        let result = uris
            .chunks(BATCH)
            .try_for_each(|some| self.0.spotify.add_to_playlist(playlist, some));
        if let Some(open) = self.opened(&Source::Playlist(playlist.into())) {
            open.tracks.refresh(true).ok();
        }
        result
    }

    /// Crea una playlist con dentro questi brani e dà il suo codice.
    pub fn create(&self, name: &str, tracks: &[Track]) -> Result<String> {
        let id = self.0.spotify.create_playlist(name)?;
        self.playlists(None).refresh(false).ok();
        if !tracks.is_empty() {
            self.add_all(&id, tracks)?;
        }
        Ok(id)
    }

    /// Se è nella libreria. `None` per le liste che non ci possono stare.
    pub fn is_saved(&self, source: &Source) -> Result<Option<bool>> {
        Ok(Some(match source {
            Source::Playlist(id) => self.all_playlists(None)?.iter().any(|p| p.id == *id),
            Source::Album(id) => self.albums().load_all()?.iter().any(|a| a.id == *id),
            Source::Artist(id) => self.artists().load_all()?.iter().any(|a| a.id == *id),
            _ => return Ok(None),
        }))
    }

    /// Mette o toglie dalla libreria. Togliere una playlist propria la elimina.
    pub fn set_saved(&self, source: &Source, saved: bool) -> Result<()> {
        let spotify = &self.0.spotify;
        let set = |uri: String| {
            if saved {
                spotify.add_to_library(&[uri])
            } else {
                spotify.remove_from_library(&[uri])
            }
        };
        match source {
            Source::Playlist(id) => {
                if saved {
                    spotify.follow_playlist(id)
                } else {
                    spotify.delete_playlist(id)
                }?;
                self.playlists(None).refresh(false).ok();
            }
            Source::Album(id) => {
                set(format!("spotify:album:{id}"))?;
                self.albums().refresh(false).ok();
            }
            Source::Artist(id) => {
                set(format!("spotify:artist:{id}"))?;
                self.artists().refresh(false).ok();
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{entries, library, playlist};
    use super::*;
    use crate::api::tests::ok;
    use crate::net::Response;

    fn uids(library: &Library) -> String {
        let open = library.open(&Source::Playlist("p".into()));
        open.tracks
            .state()
            .items
            .iter()
            .map(|e| e.uid.clone().unwrap_or("?".into()))
            .collect()
    }

    fn track(id: &str) -> Track {
        Track {
            id: id.into(),
            name: id.into(),
            ..Default::default()
        }
    }

    #[test]
    fn si_vede_subito_e_poi_si_conferma() {
        let done = || ok(r#"{"data":{"x":{}}}"#);
        let (library, script) = library(vec![
            playlist("a b c", 3),
            done(),
            done(),
            done(),
            playlist("d", 3),
        ]);
        let open = library.open(&Source::Playlist("p".into()));
        open.tracks.load_all().unwrap();
        let first = library.change("p", Change::Remove { uid: "b".into() });
        let second = library.change(
            "p",
            Change::Move {
                uid: "c".into(),
                before: Some("a".into()),
            },
        );
        let third = library.change("p", Change::Add(Box::new(track("d"))));
        assert!(uids(&library).starts_with("ca"));
        assert_eq!(open.info().unwrap().track_count, Some(3));
        for answer in [first, second, third] {
            answer.recv().unwrap().unwrap();
        }
        assert_eq!(uids(&library), "cad");
        assert!(script.seen.lock().unwrap()[2].1.contains("BEFORE_UID"));
    }

    #[test]
    fn se_fallisce_torna_tutto_com_era() {
        let refused = Response {
            status: 403,
            ..Default::default()
        };
        let done = || ok(r#"{"data":{"x":{}}}"#);
        let (library, _) = library(vec![playlist("a b c", 3), refused, done(), done()]);
        library
            .open(&Source::Playlist("p".into()))
            .tracks
            .load_all()
            .unwrap();
        // Le due modifiche partono insieme: la seconda si appoggia alla prima.
        let hold = library.0.edits.unconfirmed.lock().unwrap();
        drop(hold);
        let first = library.change("p", Change::Remove { uid: "a".into() });
        assert!(matches!(first.recv().unwrap(), Err(Error::Forbidden(_))));
        assert_eq!(uids(&library), "abc");
        assert!(library.failure("p").is_some());
        library.retry("p");
        let second = library.change("p", Change::Remove { uid: "b".into() });
        second.recv().unwrap().unwrap();
        assert_eq!(uids(&library), "c");
        assert!(library.failure("p").is_none());
    }

    #[test]
    fn sposta() {
        let mut list = entries("a b c d");
        let text = |l: &[Entry]| l.iter().map(|e| e.uid.clone().unwrap()).collect::<String>();
        moved(&mut list, "a", Some("d"));
        assert_eq!(text(&list), "bcad");
        moved(&mut list, "b", None);
        assert_eq!(text(&list), "cadb");
        moved(&mut list, "x", None);
        moved(&mut list, "c", Some("via"));
        assert_eq!(text(&list), "cadb");
    }
}
