//! La libreria di Spotify tenuta in memoria: liste, pagine aperte e modifiche.

mod arrange;
mod edit;
mod home;
mod list;
mod listening;

pub use arrange::{Order, Sort, UserOrder, arranged};
pub use edit::{Change, Failure};
pub use home::Shelf;
pub use list::{List, ListState};

use crate::api::{Range, Spotify};
use crate::model::*;
use crate::resolver::Resolver;
use kalulu_data::Data;
use list::Notify;
use serde::{Deserialize, Serialize};
use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

const PAGE: u32 = 50;
const TRACKS: u32 = 100;

/// Una lista di brani che si può aprire. Si scrive e si rilegge come testo: `playlist:37i9…`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    Liked,
    Playlist(String),
    Album(String),
    Artist(String),
    /// Fatta da Kalulu con quello che si ascolta.
    Mix(String),
}

impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Source::Liked => write!(f, "liked:"),
            Source::Playlist(id) => write!(f, "playlist:{id}"),
            Source::Album(id) => write!(f, "album:{id}"),
            Source::Artist(id) => write!(f, "artist:{id}"),
            Source::Mix(id) => write!(f, "mix:{id}"),
        }
    }
}

impl std::str::FromStr for Source {
    type Err = ();

    fn from_str(text: &str) -> std::result::Result<Self, ()> {
        let (kind, id) = text.split_once(':').ok_or(())?;
        Ok(match kind {
            "liked" => Source::Liked,
            "playlist" => Source::Playlist(id.into()),
            "album" => Source::Album(id.into()),
            "artist" => Source::Artist(id.into()),
            "mix" => Source::Mix(id.into()),
            _ => return Err(()),
        })
    }
}

/// Che cosa c'è dietro a un indirizzo di Spotify.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Track(String),
    List(Source),
    /// Podcast, persone e tutto ciò che Kalulu non apre.
    Other,
}

impl Target {
    /// Legge `spotify:track:…`. Le playlist possono avere davanti chi le ha fatte.
    pub fn parse(uri: &str) -> Self {
        let parts: Vec<&str> = uri.split(':').collect();
        let id = |id: &str| (id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric())).then(|| id.to_owned());
        let found = match parts[..] {
            ["spotify", "track", one] => id(one).map(Target::Track),
            ["spotify", "album", one] => id(one).map(|id| Target::List(Source::Album(id))),
            ["spotify", "artist", one] => id(one).map(|id| Target::List(Source::Artist(id))),
            ["spotify", "playlist", one] | ["spotify", "user", _, "playlist", one] => id(one).map(|id| Target::List(Source::Playlist(id))),
            _ => None,
        };
        found.unwrap_or(Target::Other)
    }
}

/// L'intestazione di una lista aperta.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Info {
    pub title: String,
    pub owner: Option<String>,
    pub owner_id: Option<String>,
    pub image: Option<String>,
    pub track_count: Option<u32>,
    pub description: Option<String>,
    pub albums: Vec<Album>,
    pub related: Vec<Artist>,
    // Solo per un artista, come in `ArtistOverview`; la biografia è in `description`.
    pub singles: Vec<Album>,
    pub compilations: Vec<Album>,
    pub appears_on: Vec<Album>,
    pub playlists: Vec<Playlist>,
    pub featured_on: Vec<Playlist>,
    pub monthly_listeners: Option<u64>,
    pub can_edit_items: Option<bool>,
    pub can_edit_details: Option<bool>,
}

pub struct Collection {
    info: Mutex<Option<Info>>,
    pub tracks: List<Entry>,
}

impl Collection {
    /// C'è dopo la prima pagina.
    pub fn info(&self) -> Option<Info> {
        self.info.lock().unwrap().clone()
    }
}

/// Una scheda da mostrare in home, libreria o ricerca.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    pub kind: CardKind,
    pub id: String,
    pub name: String,
    pub detail: Option<String>,
    pub count: Option<u32>,
    pub image: Option<String>,
    /// `album`, `single` o `ep`.
    pub album_kind: Option<String>,
    pub year: Option<i64>,
    /// Quando è entrata in libreria e quando è stata ascoltata su Spotify: solo per le cose in libreria.
    pub added: Option<i64>,
    pub played: Option<i64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardKind {
    #[default]
    Playlist,
    Liked,
    Folder,
    Album,
    Artist,
    Mix,
}

impl Card {
    pub fn key(&self) -> (CardKind, &str) {
        (self.kind, &self.id)
    }

    /// La lista che si apre toccandola. Una cartella non è una lista di brani.
    pub fn source(&self) -> Option<Source> {
        let id = self.id.clone();
        Some(match self.kind {
            CardKind::Liked => Source::Liked,
            CardKind::Playlist => Source::Playlist(id),
            CardKind::Album => Source::Album(id),
            CardKind::Artist => Source::Artist(id),
            CardKind::Mix => Source::Mix(id),
            CardKind::Folder => return None,
        })
    }
}

fn names(artists: &[Artist]) -> Option<String> {
    let names: Vec<&str> = artists.iter().map(|a| a.name.as_str()).collect();
    (!names.is_empty()).then(|| names.join(", "))
}

impl From<&LibraryItem> for Card {
    fn from(item: &LibraryItem) -> Self {
        match item {
            LibraryItem::Playlist(p) => p.into(),
            LibraryItem::Folder(f) => Card {
                kind: CardKind::Folder,
                id: f.uri.clone(),
                name: f.name.clone(),
                count: Some(f.children),
                added: f.library.added,
                played: f.library.played,
                ..Default::default()
            },
        }
    }
}

impl From<&Playlist> for Card {
    fn from(p: &Playlist) -> Self {
        Card {
            kind: CardKind::Playlist,
            id: p.id.clone(),
            name: p.name.clone(),
            detail: p.owner_name.clone(),
            count: p.track_count,
            image: p.image.clone(),
            added: p.library.added,
            played: p.library.played,
            ..Default::default()
        }
    }
}

impl From<&Album> for Card {
    fn from(a: &Album) -> Self {
        Card {
            kind: CardKind::Album,
            id: a.id.clone(),
            name: a.name.clone(),
            detail: names(&a.artists),
            count: a.total_tracks,
            image: a.image.clone(),
            album_kind: a.kind.clone(),
            year: a.release_date.as_ref().and_then(|d| d.get(..4)?.parse().ok()),
            added: a.library.added,
            played: a.library.played,
        }
    }
}

impl From<&Artist> for Card {
    fn from(a: &Artist) -> Self {
        Card {
            kind: CardKind::Artist,
            id: a.id.clone(),
            name: a.name.clone(),
            image: a.image.clone(),
            added: a.library.added,
            played: a.library.played,
            ..Default::default()
        }
    }
}

/// Toglie le schede doppie tenendo la prima.
pub fn unique(cards: impl IntoIterator<Item = Card>) -> Vec<Card> {
    let mut seen = HashSet::new();
    cards
        .into_iter()
        .filter(|c| seen.insert((c.kind, c.id.clone())))
        .collect()
}

/// Copiarla costa poco. Le chiamate aspettano la rete: non vanno fatte dal thread della grafica.
#[derive(Clone)]
pub struct Library(Arc<Inner>);

struct Inner {
    spotify: Spotify,
    /// Senza account si leggono lo stesso le pagine pubbliche: ci portano i codici a barre.
    guest: Spotify,
    data: Data,
    resolver: Resolver,
    lists: Mutex<HashMap<String, Arc<dyn Any + Send + Sync>>>,
    listening: listening::Memory,
    edits: edit::Edits,
    listeners: Arc<Mutex<Vec<Sender<()>>>>,
}

fn whole(tracks: Vec<Track>) -> Page<Entry> {
    let total = Some(tracks.len() as u32);
    let entry = |t: Track| Entry {
        uri: Some(t.uri()),
        track: Some(t),
        ..Default::default()
    };
    Page {
        items: tracks.into_iter().map(entry).collect(),
        total,
        next: None,
    }
}

impl Library {
    pub fn new(spotify: Spotify, data: Data, resolver: Resolver) -> Self {
        let (edits, queue) = edit::Edits::new();
        let library = Self(Arc::new(Inner {
            spotify,
            guest: Spotify::anonymous(),
            data,
            resolver,
            lists: Mutex::default(),
            listening: Default::default(),
            edits,
            listeners: Arc::default(),
        }));
        edit::start(Arc::downgrade(&library.0), queue);
        library
    }

    /// Un segnale ogni volta che cambia qualcosa: poi si rilegge lo stato di quello che si mostra.
    pub fn subscribe(&self) -> Receiver<()> {
        let (sender, receiver) = channel();
        self.0.listeners.lock().unwrap().push(sender);
        receiver
    }

    fn notify(&self) -> Notify {
        let listeners = self.0.listeners.clone();
        Arc::new(move || listeners.lock().unwrap().retain(|l| l.send(()).is_ok()))
    }

    /// Da chiamare quando cambia l'account.
    pub fn reset(&self) {
        self.0.lists.lock().unwrap().clear();
        (self.notify())();
    }

    fn cached<T: Send + Sync + 'static>(&self, key: String, create: impl FnOnce() -> T) -> Arc<T> {
        let mut lists = self.0.lists.lock().unwrap();
        let entry = lists.entry(key).or_insert_with(|| Arc::new(create()));
        entry
            .clone()
            .downcast()
            .expect("ogni chiave ha sempre lo stesso tipo")
    }

    fn list<T: Clone + Send + Sync + 'static>(
        &self,
        key: String,
        fetch: impl Fn(&Spotify, Range) -> Result<Page<T>> + Send + Sync + 'static,
    ) -> Arc<List<T>> {
        let spotify = self.0.spotify.clone();
        let fetch = Box::new(move |offset| {
            fetch(
                &spotify,
                Range {
                    offset,
                    limit: PAGE,
                },
            )
        });
        self.cached(key, || List::new(self.notify(), fetch))
    }

    /// Playlist e cartelle, in cima o dentro a una cartella.
    pub fn playlists(&self, folder: Option<&str>) -> Arc<List<LibraryItem>> {
        let folder = folder.map(String::from);
        let key = format!("playlists:{}", folder.as_deref().unwrap_or(""));
        self.list(key, move |s, at| s.library(folder.as_deref(), at))
    }

    pub fn albums(&self) -> Arc<List<Album>> {
        self.list("albums".into(), |s, at| s.library_albums(at))
    }

    pub fn artists(&self) -> Arc<List<Artist>> {
        self.list("artists".into(), |s, at| s.library_artists(at))
    }

    pub fn new_releases(&self) -> Arc<List<Album>> {
        self.list("new-releases".into(), |s, at| s.new_releases(at))
    }

    pub fn open(&self, source: &Source) -> Arc<Collection> {
        let mut lists = self.0.lists.lock().unwrap();
        let key = source.to_string();
        if let Some(open) = lists.get(&key) {
            return open
                .clone()
                .downcast()
                .expect("ogni chiave ha sempre lo stesso tipo");
        }
        let (library, source) = (Arc::downgrade(&self.0), source.clone());
        let collection = Arc::new_cyclic(|this: &std::sync::Weak<Collection>| {
            let this = this.clone();
            let fetch = move |offset| {
                let library = Library(library.upgrade().ok_or(Error::NotLoggedIn)?);
                let (info, page) = library.page(&source, offset)?;
                if let (Some(this), Some(info)) = (this.upgrade(), info) {
                    *this.info.lock().unwrap() = Some(info);
                }
                Ok(page)
            };
            Collection {
                info: Mutex::default(),
                tracks: List::new(self.notify(), Box::new(fetch)),
            }
        });
        lists.insert(key, collection.clone());
        collection
    }

    /// Per ciò che possono vedere tutti: con l'account se c'è, senza altrimenti.
    /// Da spento si passa dall'account, che rifiuta: non si chiede niente nemmeno da ospiti.
    fn public(&self) -> &Spotify {
        if self.0.spotify.has_account() { &self.0.spotify } else { &self.0.guest }
    }

    /// A che cosa porta un codice a barre. `None` se Spotify non lo conosce.
    pub fn scanned(&self, number: u64) -> Result<Option<Target>> {
        Ok(self.public().scanned(number)?.map(|uri| Target::parse(&uri)))
    }

    pub fn track(&self, id: &str) -> Result<Track> {
        self.public().track(id)
    }

    /// La lista, solo se è già stata aperta.
    fn opened(&self, source: &Source) -> Option<Arc<Collection>> {
        self.0
            .lists
            .lock()
            .unwrap()
            .get(&source.to_string())?
            .clone()
            .downcast()
            .ok()
    }

    fn page(&self, source: &Source, offset: u32) -> Result<(Option<Info>, Page<Entry>)> {
        let spotify = match source {
            Source::Playlist(_) | Source::Album(_) | Source::Artist(_) => self.public(),
            Source::Liked | Source::Mix(_) => &self.0.spotify,
        };
        let at = Range {
            offset,
            limit: TRACKS,
        };
        Ok(match source {
            Source::Liked => (
                None,
                spotify.liked(Range {
                    offset,
                    limit: PAGE,
                })?,
            ),
            Source::Playlist(id) => {
                let (p, page) = spotify.playlist(id, at)?;
                let info = Info {
                    title: p.name,
                    owner: p.owner_name,
                    owner_id: p.owner_id,
                    image: p.image,
                    track_count: p.track_count.or(page.total),
                    description: p.description,
                    can_edit_items: p.can_edit_items,
                    can_edit_details: p.can_edit_details,
                    ..Default::default()
                };
                (Some(info), page)
            }
            Source::Album(id) => {
                let album = spotify.album(id)?;
                let info = Info {
                    title: album.name,
                    owner: names(&album.artists),
                    image: album.image,
                    track_count: Some(album.tracks.len() as u32),
                    ..Default::default()
                };
                (Some(info), whole(album.tracks))
            }
            Source::Artist(id) => {
                let mut found = spotify.artist(id)?;
                if found.more_releases
                    && let Ok(all) = spotify.discography(id)
                {
                    found = found.with_releases(all);
                }
                let info = Info {
                    title: found.artist.name,
                    image: found.artist.image,
                    description: found.biography,
                    albums: found.newest_albums,
                    related: found.related,
                    singles: found.singles,
                    compilations: found.compilations,
                    appears_on: found.appears_on,
                    playlists: found.playlists,
                    featured_on: found.featured_on,
                    monthly_listeners: found.monthly_listeners,
                    ..Default::default()
                };
                (Some(info), whole(found.top_tracks))
            }
            Source::Mix(id) => {
                let mix = self.mix(id)?.unwrap_or_default();
                let track_count = Some(mix.tracks.len() as u32);
                let info = Info {
                    title: mix.title,
                    image: mix.image,
                    track_count,
                    ..Default::default()
                };
                (Some(info), whole(mix.tracks))
            }
        })
    }

    /// Tutti i brani, anche quelli che Spotify non fa più ascoltare, e quelli di questo computer aggiunti alla playlist.
    pub fn content(
        &self,
        source: &Source,
    ) -> Result<(Vec<Track>, Vec<kalulu_youtube::pages::Song>)> {
        let entries = self.open(source).tracks.load_all()?;
        let tracks = entries.into_iter().filter_map(|e| e.track).collect();
        let local = if let Source::Playlist(id) = source {
            self.local_songs(id)
        } else {
            Vec::new()
        };
        Ok((tracks, local))
    }

    /// Un "mi piace" cambiato si vede subito, senza rileggere la lista.
    pub fn liked_changed(&self, added: &[Track], removed: &[String]) {
        let Some(liked) = self.opened(&Source::Liked) else {
            return;
        };
        liked.tracks.edit(0, |items| {
            let gone = |id: &String| removed.contains(id) || added.iter().any(|t| t.id == *id);
            items.retain(|e| e.track.as_ref().is_none_or(|t| !gone(&t.id)));
            items.splice(0..0, whole(added.to_vec()).items);
        });
    }

    // ---- File di questo computer nelle playlist di Spotify ----

    pub fn local_songs(&self, playlist: &str) -> Vec<kalulu_youtube::pages::Song> {
        self.0
            .data
            .get(LOCAL, playlist)
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    /// Spotify non li accetta: restano solo qui, in fondo alla playlist.
    pub fn set_local_songs(
        &self,
        playlist: &str,
        songs: &[kalulu_youtube::pages::Song],
    ) -> kalulu_data::Result<()> {
        if songs.is_empty() {
            self.0.data.delete(LOCAL, Some(playlist))?;
        } else {
            self.0.data.put(LOCAL, playlist, &songs)?;
        }
        (self.notify())();
        Ok(())
    }

    // ---- Dove aggiungere un brano ----

    /// Tutte, anche quelle dentro alle cartelle.
    pub fn all_playlists(&self, folder: Option<&str>) -> Result<Vec<Playlist>> {
        let mut found = Vec::new();
        for item in self.playlists(folder).load_all()? {
            match item {
                LibraryItem::Playlist(p) => found.push(p),
                LibraryItem::Folder(f) => found.extend(self.all_playlists(Some(&f.uri))?),
            }
        }
        Ok(found)
    }

    /// Le playlist in cui si possono aggiungere questi brani. `contains_item` dice se il brano c'è già (se è uno solo).
    pub fn playlists_for(&self, tracks: &[Track], my_id: &str) -> Result<Vec<Playlist>> {
        let mut shared: HashMap<String, bool> = HashMap::new();
        if let Some(track) = tracks.first() {
            self.editable(&track.uri(), None, &mut shared);
        }
        let mut seen = HashSet::new();
        let mut all = self.all_playlists(None)?;
        all.retain(|p| {
            let mine = p.owner_id.as_deref() == Some(my_id);
            seen.insert(p.id.clone()) && (mine || shared.contains_key(&p.id))
        });
        for playlist in &mut all {
            let listed = |t: &Track| {
                let open = self.opened(&Source::Playlist(playlist.id.clone()));
                open.is_some_and(|c| {
                    c.tracks
                        .state()
                        .items
                        .iter()
                        .any(|e| e.uri.as_ref() == Some(&t.uri()))
                })
            };
            let inside = |t: &Track| shared.get(&playlist.id) == Some(&true) || listed(t);
            playlist.contains_item = Some(tracks.len() == 1 && inside(&tracks[0]));
        }
        Ok(all)
    }

    /// Se Spotify non risponde bastano le playlist di chi ascolta.
    fn editable(&self, uri: &str, folder: Option<&str>, found: &mut HashMap<String, bool>) {
        let mut next = Some(0);
        while let Some(offset) = next {
            let Ok(page) = self.0.spotify.editable_playlists(
                uri,
                folder,
                Range {
                    offset,
                    limit: PAGE,
                },
            ) else {
                return;
            };
            for item in page.items {
                match item {
                    LibraryItem::Playlist(p) => {
                        *found.entry(p.id).or_default() |= p.contains_item == Some(true);
                    }
                    LibraryItem::Folder(f) => self.editable(uri, Some(&f.uri), found),
                }
            }
            next = page.next;
        }
    }
}

const LOCAL: &str = "spotify-file-locali";

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::api::tests::{Script, ok, spotify};
    use crate::net::Response;
    use kalulu_youtube::YouTube;

    pub fn library(answers: Vec<Response>) -> (Library, Arc<Script>) {
        let (spotify, script) = spotify(answers);
        let data = Data::in_memory().unwrap();
        let youtube = YouTube::new(kalulu_youtube::Locale::system(), None);
        let resolver = Resolver::new(Arc::new(youtube), data.clone());
        (Library::new(spotify, data, resolver), script)
    }

    pub fn entries(uids: &str) -> Vec<Entry> {
        uids.split(' ')
            .map(|u| Entry {
                uid: Some(u.into()),
                ..Default::default()
            })
            .collect()
    }

    /// Una pagina di playlist: ogni lettera è insieme posto e brano.
    pub fn playlist(uids: &str, total: usize) -> Response {
        let item = |u: &str| {
            format!(
                r#"{{"uid":"{u}","itemV2":{{"_uri":"spotify:track:{u}","data":{{"__typename":"Track","name":"{u}"}}}}}}"#
            )
        };
        let items: Vec<String> = uids.split(' ').map(item).collect();
        ok(&format!(
            r#"{{"data":{{"playlistV2":{{"__typename":"Playlist","name":"Mia","ownerV2":{{"data":{{"uri":"spotify:user:io"}}}},
                "content":{{"totalCount":{total},"items":[{}]}}}}}}}}"#,
            items.join(",")
        ))
    }

    #[test]
    fn apre_una_playlist_una_volta_sola() {
        let (library, script) = library(vec![playlist("a b", 3), playlist("c", 3)]);
        let source: Source = "playlist:p".parse().unwrap();
        assert_eq!(source.to_string(), "playlist:p");
        let (tracks, local) = library.content(&source).unwrap();
        assert_eq!((tracks.len(), local.len()), (3, 0));
        let info = library.open(&source).info().unwrap();
        assert_eq!(
            (
                info.title.as_str(),
                info.track_count,
                info.owner_id.as_deref()
            ),
            ("Mia", Some(3), Some("io"))
        );
        library.content(&source).unwrap();
        assert_eq!(script.seen.lock().unwrap().len(), 2);
        library.reset();
        assert!(library.opened(&source).is_none());
    }

    #[test]
    fn i_brani_tolti_da_spotify_restano_nella_lista() {
        let gone = r#"{"data":{"playlistV2":{"__typename":"Playlist","name":"Mia","content":{"totalCount":1,"items":[
            {"uid":"a","itemV2":{"_uri":"spotify:track:a","data":{"__typename":"Track","name":"Se telefonando",
                "artists":{"items":[{"uri":"spotify:artist:m","profile":{"name":"Mina"}}]},
                "albumOfTrack":null,"playability":{"playable":false,"reason":"COUNTRY_RESTRICTED"}}}}]}}}}"#;
        let (library, _) = library(vec![ok(gone)]);
        let (tracks, _) = library.content(&"playlist:p".parse().unwrap()).unwrap();
        let track = &tracks[0];
        assert_eq!((track.name.as_str(), track.artists[0].name.as_str()), ("Se telefonando", "Mina"));
        assert_eq!(track.playable, Some(false));
    }

    #[test]
    fn un_mi_piace_entra_in_cima_alla_lista() {
        let liked = r#"{"data":{"me":{"library":{"tracks":{"totalCount":1,"items":[
            {"track":{"_uri":"spotify:track:a","data":{"__typename":"Track","name":"A"}}}]}}}}}"#;
        let (library, _) = library(vec![ok(liked)]);
        library.open(&Source::Liked).tracks.load_all().unwrap();
        library.liked_changed(
            &[Track {
                id: "b".into(),
                ..Default::default()
            }],
            &[],
        );
        let ids = || -> String {
            let state = library.open(&Source::Liked).tracks.state();
            state
                .items
                .iter()
                .map(|e| e.track.as_ref().unwrap().id.clone())
                .collect()
        };
        assert_eq!(ids(), "ba");
        library.liked_changed(&[], &["a".into()]);
        assert_eq!(ids(), "b");
    }

    #[test]
    fn dice_dove_si_puo_aggiungere() {
        let item = |id: &str, owner: &str, extra: &str| {
            format!(
                r#"{{"item":{{"__typename":"PlaylistResponseWrapper","_uri":"spotify:playlist:{id}","data":{{"__typename":"Playlist","name":"{id}","ownerV2":{{"data":{{"uri":"spotify:user:{owner}"}}}}}}}}{extra}}}"#
            )
        };
        let page = |list: &str, items: &[String]| {
            ok(&format!(
                r#"{{"data":{{"me":{{"{list}":{{"totalCount":{},"items":[{}]}}}}}}}}"#,
                items.len(),
                items.join(",")
            ))
        };
        let (library, _) = library(vec![
            page(
                "editablePlaylists",
                &[item("condivisa", "altri", r#","curates":true"#)],
            ),
            page(
                "libraryV3",
                &[
                    item("mia", "io", ""),
                    item("altrui", "altri", ""),
                    item("condivisa", "altri", ""),
                ],
            ),
        ]);
        let track = Track {
            id: "t".into(),
            ..Default::default()
        };
        let found = library.playlists_for(&[track], "io").unwrap();
        let names: Vec<_> = found
            .iter()
            .map(|p| (p.id.as_str(), p.contains_item.unwrap()))
            .collect();
        assert_eq!(names, [("mia", false), ("condivisa", true)]);
    }

    #[test]
    fn where_an_address_leads() {
        let id = "37i9dQZF1DWZq91oLsHZvy".to_owned();
        let playlist = Target::List(Source::Playlist(id.clone()));
        assert_eq!(Target::parse(&format!("spotify:playlist:{id}")), playlist);
        assert_eq!(Target::parse(&format!("spotify:user:spotify:playlist:{id}")), playlist);
        assert_eq!(Target::parse(&format!("spotify:track:{id}")), Target::Track(id.clone()));
        assert_eq!(Target::parse(&format!("spotify:album:{id}")), Target::List(Source::Album(id.clone())));
        for other in ["spotify:user:spotify", "spotify:track:corto", "spotify:track:../../../../../../etc", "", &format!("spotify:episode:{id}")] {
            assert_eq!(Target::parse(other), Target::Other, "{other}");
        }
    }
}
