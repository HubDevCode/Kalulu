//! Le operazioni su Spotify, con le stesse richieste che fa il suo sito.

use kalulu_lang::{tr, trf};
use crate::auth::{APP_VERSION, Auth, Session, Tokens};
use crate::hashes::{self, Hashes};
use crate::model::*;
use crate::net::{Http, Request, Response, Transport};
use crate::parse;
use kalulu_data::now_ms;
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PATHFINDER: &str = "https://api-partner.spotify.com/pathfinder/v2/query";
const PLAYLISTS: &str = "https://spclient.wg.spotify.com/playlist/v2";
const SCANNED: &str = "https://spclient.wg.spotify.com/scannable-id/id";
const METADATA: &str = "https://spclient.wg.spotify.com/metadata/4";
const MUSIC_HUB: &str = "spotify:page:0JQ5DAqbMKFSi39LMRT0Cy";
const ALBUM_PAGE: u32 = 50;
/// Chi ha più uscite di così ne mostra comunque abbastanza.
const MAX_RELEASES: u32 = 300;
const MAX_WAIT_MS: i64 = 5_000;
const MAX_COOLDOWN_MS: i64 = 60_000;
const RETRY: Duration = Duration::from_millis(500);

/// Chi tiene la sessione sul disco. Riceve `None` quando si esce.
pub type Save = Box<dyn Fn(Option<&Session>) + Send + Sync>;

/// Copiarlo costa poco: le copie condividono accesso e attese.
#[derive(Clone)]
pub struct Spotify(Arc<Inner>);

struct Inner {
    net: Box<dyn Transport>,
    auth: Mutex<Auth>,
    hashes: Mutex<Hashes>,
    cooldown_until: AtomicI64,
    /// Spento da chi ascolta: l'accesso resta, ma non si chiede niente.
    off: AtomicBool,
    save: Save,
    save_hashes: Box<dyn Fn(&str) + Send + Sync>,
}

/// Fino a dove si può arrivare in una richiesta di pagina.
#[derive(Debug, Clone, Copy)]
pub struct Range {
    pub offset: u32,
    pub limit: u32,
}

impl Range {
    pub fn first(limit: u32) -> Self {
        Self { offset: 0, limit }
    }
}

impl Spotify {
    pub fn new(
        session: Session,
        save: Save,
        hashes: Option<&str>,
        save_hashes: Box<dyn Fn(&str) + Send + Sync>,
    ) -> Self {
        Self::with(
            Box::new(Http::default()),
            session,
            save,
            hashes,
            save_hashes,
        )
    }

    /// Senza account: serve solo a cercare. La sessione non si salva.
    pub fn anonymous() -> Self {
        let spotify = Self::new(Session::default(), Box::new(|_| {}), None, Box::new(|_| {}));
        spotify.0.auth.lock().unwrap().anonymous = true;
        spotify
    }

    fn with(
        net: Box<dyn Transport>,
        session: Session,
        save: Save,
        hashes: Option<&str>,
        save_hashes: Box<dyn Fn(&str) + Send + Sync>,
    ) -> Self {
        Self(Arc::new(Inner {
            net,
            auth: Mutex::new(Auth::new(session)),
            hashes: Mutex::new(Hashes::new(hashes)),
            cooldown_until: AtomicI64::new(0),
            off: AtomicBool::new(false),
            save,
            save_hashes,
        }))
    }

    /// Se si può usare: c'è l'accesso e non è spento.
    pub fn is_logged_in(&self) -> bool {
        !self.0.off.load(Relaxed) && self.has_account()
    }

    /// Se c'è l'accesso, anche da spento.
    pub fn has_account(&self) -> bool {
        self.0.auth.lock().unwrap().session.is_logged_in()
    }

    /// Spento, con l'accesso ancora qui.
    pub fn is_off(&self) -> bool {
        self.0.off.load(Relaxed) && self.has_account()
    }

    /// Com'è l'interruttore, che ci sia l'accesso o no.
    pub fn is_enabled(&self) -> bool {
        !self.0.off.load(Relaxed)
    }

    /// Spento, ogni richiesta è rifiutata prima di partire; l'accesso non si tocca. Vale per tutte le copie.
    pub fn set_enabled(&self, on: bool) {
        self.0.off.store(!on, Relaxed);
    }

    /// Entra con il cookie `sp_dc` preso dalla pagina di accesso. Se non va, resta la sessione di prima.
    pub fn login(&self, sp_dc: &str) -> Result<User> {
        let cookies = [("sp_dc".to_owned(), sp_dc.trim().to_owned())].into();
        let new = Auth::new(Session {
            cookies,
            ..Default::default()
        });
        let old = std::mem::replace(&mut *self.0.auth.lock().unwrap(), new);
        // Chi entra lo vuole acceso.
        let off = self.0.off.swap(false, Relaxed);
        if let Err(error) = self.tokens() {
            *self.0.auth.lock().unwrap() = old;
            self.0.off.store(off, Relaxed);
            return Err(error);
        }
        self.profile()
    }

    pub fn logout(&self) {
        *self.0.auth.lock().unwrap() = Auth::default();
        (self.0.save)(None);
    }

    pub fn profile(&self) -> Result<User> {
        self.query("profileAttributes", json!({}), parse::user)
    }

    // ---- Libreria ----

    /// Playlist e cartelle, in cima o dentro a una cartella.
    pub fn library(&self, folder: Option<&str>, at: Range) -> Result<Page<LibraryItem>> {
        self.library_of("Playlists", folder, at, |d| {
            parse::library_node(d, at.offset, at.limit, "libraryV3")
        })
    }

    pub fn library_artists(&self, at: Range) -> Result<Page<Artist>> {
        self.library_of("Artists", None, at, |d| {
            parse::library_artists(d, at.offset, at.limit)
        })
    }

    pub fn library_albums(&self, at: Range) -> Result<Page<Album>> {
        self.library_of("Albums", None, at, |d| {
            parse::library_albums(d, at.offset, at.limit)
        })
    }

    fn library_of<T>(
        &self,
        filter: &str,
        folder: Option<&str>,
        at: Range,
        parse: impl Fn(&Value) -> Option<T>,
    ) -> Result<T> {
        let variables = json!({
            "filters": [filter], "order": null, "textFilter": "",
            "features": ["LIKED_SONGS", "YOUR_EPISODES_V2", "PRERELEASES", "EVENTS"],
            "limit": at.limit, "offset": at.offset, "flatten": false, "expandedFolders": [],
            "folderUri": folder, "includeFoldersWhenFlattening": true,
        });
        self.query("libraryV3", variables, parse)
    }

    pub fn playlist(&self, id: &str, at: Range) -> Result<(Playlist, Page<Entry>)> {
        let uri = format!("spotify:playlist:{id}");
        let variables = json!({
            "uri": uri, "offset": at.offset, "limit": at.limit, "enableWatchFeedEntrypoint": false
        });
        self.query("fetchPlaylist", variables, |d| {
            parse::playlist_page(d, &uri, at.offset, at.limit)
        })
    }

    pub fn liked(&self, at: Range) -> Result<Page<Entry>> {
        let variables = json!({ "offset": at.offset, "limit": at.limit });
        self.query("fetchLibraryTracks", variables, |d| {
            parse::liked(d, at.offset, at.limit)
        })
    }

    /// L'album con tutti i suoi brani.
    pub fn album(&self, id: &str) -> Result<Album> {
        let uri = format!("spotify:album:{id}");
        let (mut album, mut offset) = (None, Some(0));
        let mut tracks: Vec<Track> = Vec::new();
        while let Some(at) = offset {
            let variables = json!({ "uri": uri, "locale": "", "offset": at, "limit": ALBUM_PAGE });
            let (found, page) = self.query("getAlbum", variables, |d| {
                parse::album_page(d, &uri, at, ALBUM_PAGE)
            })?;
            album.get_or_insert(found);
            tracks.extend(page.items);
            offset = page.next;
        }
        let mut seen = HashSet::new();
        tracks.retain(|t| seen.insert(t.id.clone()));
        Ok(Album {
            tracks,
            ..album.unwrap_or_default()
        })
    }

    pub fn artist(&self, id: &str) -> Result<ArtistOverview> {
        let uri = format!("spotify:artist:{id}");
        self.query(
            "queryArtistOverview",
            json!({ "uri": uri, "locale": "" }),
            |d| parse::artist_overview(d, &uri),
        )
    }

    /// Tutte le uscite di un artista: `artist` ne dà solo le prime.
    pub fn discography(&self, id: &str) -> Result<Vec<Album>> {
        let (mut all, mut offset) = (Vec::new(), Some(0));
        while let Some(at) = offset.filter(|at| *at < MAX_RELEASES) {
            let variables = json!({
                "uri": format!("spotify:artist:{id}"), "offset": at, "limit": ALBUM_PAGE, "order": "DATE_DESC",
            });
            let page = self.query("queryArtistDiscographyAll", variables, |d| {
                parse::discography(d, at, ALBUM_PAGE)
            })?;
            all.extend(page.items);
            offset = page.next;
        }
        Ok(all)
    }

    pub fn search(&self, text: &str, at: Range) -> Result<Search> {
        let term: String = text.chars().take(250).collect();
        let variables = json!({
            "searchTerm": term, "offset": at.offset, "limit": at.limit, "numberOfTopResults": 5,
            "includeAudiobooks": false, "includeArtistHasConcertsField": false, "includePreReleases": false,
            "includeLocalConcertsField": false, "includeAuthors": false, "includeAlbumPreReleases": false,
            "includeEpisodeContentRatingsV2": false, "isPrefix": null, "sectionFilters": ["GENERIC"],
        });
        self.query("searchDesktop", variables, |d| {
            parse::search(d, at.offset, at.limit)
        })
    }

    /// A che cosa porta un codice a barre di Spotify, come `spotify:track:…`. `None` se quel codice non esiste.
    pub fn scanned(&self, number: u64) -> Result<Option<String>> {
        let response = self.look(format!("{SCANNED}/{number}?format=json"))?;
        if response.status == 404 {
            return Ok(None);
        }
        Ok(parse::text(&read("scannable-id", &response)?, "target"))
    }

    /// La scheda di un brano. Va bene anche senza account.
    pub fn track(&self, id: &str) -> Result<Track> {
        let changed = || Error::Changed(trf!("{what}: unreadable answer", what = "metadata"));
        let gid = parse::gid(id).ok_or_else(changed)?;
        let response = self.look(format!("{METADATA}/track/{gid}?market=from_token"))?;
        parse::metadata(&read("metadata", &response)?).ok_or_else(changed)
    }

    fn look(&self, url: String) -> Result<Response> {
        self.execute(true, MAX_WAIT_MS, |tokens| Request {
            url: url.clone(),
            headers: headers(tokens, true, "application/json"),
            body: None,
        })
    }

    /// Il filmato breve che Spotify mostra dietro al brano. Senza account non lo dà.
    pub fn canvas(&self, track: &str) -> Result<Option<String>> {
        let variables = json!({ "trackUri": format!("spotify:track:{track}") });
        self.query("canvas", variables, |d| {
            Some(parse::text(&d["trackUnion"]["canvas"], "url"))
        })
    }

    /// `time_zone` è un nome come `Europe/Rome`: decide il saluto e le playlist del momento.
    pub fn home(&self, time_zone: &str, items: u32) -> Result<Home> {
        let variables = json!({
            "homeEndUserIntegration": "INTEGRATION_WEB_PLAYER", "timeZone": time_zone, "sp_t": "", "facet": "",
            "sectionItemsLimit": items, "includeEpisodeContentRatingsV2": false,
        });
        self.query("home", variables, parse::home)
    }

    pub fn categories(&self) -> Result<Vec<Category>> {
        self.query("browsePage", browse(MUSIC_HUB, 99), parse::categories)
    }

    pub fn browse_page(&self, uri: &str, items: u32) -> Result<Home> {
        self.query("browsePage", browse(uri, items), parse::browse_page)
    }

    pub fn new_releases(&self, at: Range) -> Result<Page<Album>> {
        let variables = json!({
            "offset": at.offset, "limit": at.limit, "onlyUnPlayedItems": false, "includedContentTypes": ["ALBUM"]
        });
        self.query("queryWhatsNewFeed", variables, |d| {
            parse::new_releases(d, at.offset, at.limit)
        })
    }

    /// `range`: `short_term`, `medium_term` o `long_term`.
    pub fn top_tracks(&self, range: &str, at: Range) -> Result<Page<Track>> {
        Ok(parse::rest_page(
            &self.rest("me/top/tracks", range, at)?,
            at.offset,
            parse::rest_track,
        ))
    }

    pub fn top_artists(&self, range: &str, at: Range) -> Result<Page<Artist>> {
        Ok(parse::rest_page(
            &self.rest("me/top/artists", range, at)?,
            at.offset,
            parse::rest_artist,
        ))
    }

    // ---- Modifiche ----

    /// Le playlist in cui si può aggiungere un brano, dicendo se c'è già.
    pub fn editable_playlists(
        &self,
        track_uri: &str,
        folder: Option<&str>,
        at: Range,
    ) -> Result<Page<LibraryItem>> {
        let mut variables = json!({ "offset": at.offset, "limit": at.limit, "textFilter": "", "uris": [track_uri] });
        if let Some(folder) = folder {
            variables["folderUri"] = folder.into();
        }
        self.query("editablePlaylists", variables, |d| {
            parse::library_node(d, at.offset, at.limit, "editablePlaylists")
        })
    }

    pub fn add_to_playlist(&self, id: &str, track_uris: &[String]) -> Result<()> {
        let variables = json!({
            "playlistUri": format!("spotify:playlist:{id}"), "playlistItemUris": track_uris,
            "newPosition": { "moveType": "BOTTOM_OF_PLAYLIST", "fromUid": null },
        });
        self.gql("addToPlaylist", variables, true).map(drop)
    }

    pub fn remove_from_playlist(&self, id: &str, uids: &[String]) -> Result<()> {
        let variables = json!({ "playlistUri": format!("spotify:playlist:{id}"), "uids": uids });
        self.gql("removeFromPlaylist", variables, true).map(drop)
    }

    /// Sposta prima di `before`, o in fondo.
    pub fn move_in_playlist(&self, id: &str, uids: &[String], before: Option<&str>) -> Result<()> {
        let kind = if before.is_some() {
            "BEFORE_UID"
        } else {
            "BOTTOM_OF_PLAYLIST"
        };
        let variables = json!({
            "playlistUri": format!("spotify:playlist:{id}"), "uids": uids,
            "newPosition": { "moveType": kind, "fromUid": before },
        });
        self.gql("moveItemsInPlaylist", variables, true).map(drop)
    }

    pub fn add_to_library(&self, uris: &[String]) -> Result<()> {
        self.gql("addToLibrary", json!({ "libraryItemUris": uris }), true)
            .map(drop)
    }

    pub fn remove_from_library(&self, uris: &[String]) -> Result<()> {
        self.gql(
            "removeFromLibrary",
            json!({ "libraryItemUris": uris }),
            true,
        )
        .map(drop)
    }

    /// Una descrizione vuota la toglie.
    pub fn edit_playlist(
        &self,
        id: &str,
        name: Option<&str>,
        description: Option<&str>,
    ) -> Result<()> {
        let mut values = Map::new();
        if let Some(name) = name.map(str::trim).filter(|n| !n.is_empty()) {
            values.insert("name".into(), name.into());
        }
        if let Some(text) = description.filter(|d| !d.is_empty()) {
            values.insert("description".into(), text.into());
        }
        let mut attributes = json!({ "values": values });
        if description == Some("") {
            attributes["noValue"] = json!(["LIST_DESCRIPTION"]);
        } else if values.is_empty() {
            return Ok(());
        }
        self.playlist_v2(
            "modifica playlist",
            &format!("playlist/{id}/changes"),
            &changes(attributes_op(attributes)),
        )
        .map(drop)
    }

    /// Crea una playlist e la mette in cima alla libreria. Dà il suo codice.
    pub fn create_playlist(&self, name: &str) -> Result<String> {
        let username = self.profile()?.username;
        let body = json!({ "ops": [attributes_op(json!({ "values": { "name": name } }))] });
        let response = self.playlist_v2("nuova playlist", "playlist", &body)?;
        let created: Value = serde_json::from_str(&response.body).unwrap_or_default();
        let id = created["uri"]
            .as_str()
            .and_then(|u| u.strip_prefix("spotify:playlist:"));
        let id = id.ok_or_else(|| Error::Changed(tr("the created playlist has no code").into()))?;
        self.add_to_root(&username, id)?;
        Ok(id.into())
    }

    pub fn follow_playlist(&self, id: &str) -> Result<()> {
        self.add_to_root(&self.profile()?.username, id)
    }

    fn add_to_root(&self, username: &str, id: &str) -> Result<()> {
        let item = json!({ "uri": format!("spotify:playlist:{id}"), "attributes": { "timestamp": now_ms().to_string() } });
        self.change_root(
            username,
            json!({ "kind": "ADD", "add": { "items": [item], "addFirst": true } }),
        )
    }

    /// Toglie la playlist dalla libreria; se è di chi ascolta, è così che Spotify la elimina.
    pub fn delete_playlist(&self, id: &str) -> Result<()> {
        let item = json!({ "uri": format!("spotify:playlist:{id}") });
        self.change_root(
            &self.profile()?.username,
            json!({ "kind": "REM", "rem": { "items": [item], "itemsAsKey": true } }),
        )
    }

    fn change_root(&self, username: &str, op: Value) -> Result<()> {
        let user: String = url::form_urlencoded::byte_serialize(username.as_bytes()).collect();
        let path = format!("user/{}/rootlist/changes", user.replace('+', "%20"));
        self.playlist_v2("libreria", &path, &changes(op)).map(drop)
    }

    // ---- Richieste ----

    fn playlist_v2(&self, what: &str, path: &str, body: &Value) -> Result<Response> {
        let response = self.execute(false, MAX_WAIT_MS, |tokens| Request {
            url: format!("{PLAYLISTS}/{path}"),
            headers: headers(tokens, true, "application/json;charset=UTF-8"),
            body: Some(body.to_string()),
        })?;
        check(what, &response)?;
        Ok(response)
    }

    fn rest(&self, path: &str, range: &str, at: Range) -> Result<Value> {
        let query = format!("time_range={range}&limit={}&offset={}", at.limit, at.offset);
        let response = self.execute(true, 0, |tokens| Request {
            url: format!("https://api.spotify.com/v1/{path}?{query}"),
            headers: headers(tokens, false, "application/json"),
            body: None,
        })?;
        read(path, &response)
    }

    fn query<T>(
        &self,
        operation: &str,
        variables: Value,
        parse: impl Fn(&Value) -> Option<T>,
    ) -> Result<T> {
        let (data, errors) = self.gql(operation, variables, false)?;
        parse(&data).ok_or_else(|| {
            service_failure(&errors).unwrap_or_else(|| {
                Error::Changed(trf!("{operation}: different answer {}", operation = operation, errors.join("; ")))
            })
        })
    }

    fn gql(
        &self,
        operation: &str,
        variables: Value,
        mutation: bool,
    ) -> Result<(Value, Vec<String>)> {
        let mut tried = HashSet::new();
        let mut refreshed = false;
        loop {
            let candidates = self.0.hashes.lock().unwrap().candidates(operation);
            let Some(hash) = candidates.into_iter().find(|h| !tried.contains(h)) else {
                if refreshed {
                    return Err(Error::Changed(trf!("{operation}: no known code is accepted", operation = operation)));
                }
                refreshed = true;
                self.refresh_hashes();
                continue;
            };
            let body = json!({
                "variables": variables, "operationName": operation,
                "extensions": { "persistedQuery": { "version": 1, "sha256Hash": hash } },
            });
            let response = self.execute(!mutation, MAX_WAIT_MS, |tokens| Request {
                url: PATHFINDER.into(),
                headers: headers(tokens, true, "application/json"),
                body: Some(body.to_string()),
            })?;
            if let Some(result) = read_gql(operation, &response, mutation)? {
                self.0.hashes.lock().unwrap().accept(operation, &hash);
                return Ok(result);
            }
            tried.insert(hash);
        }
    }

    fn refresh_hashes(&self) {
        if !self.0.hashes.lock().unwrap().should_refresh(now_ms()) {
            return;
        }
        let request = Request {
            url: hashes::URL.into(),
            headers: Vec::new(),
            body: None,
        };
        let Ok(response) = self.0.net.send(&request) else {
            return;
        };
        if response.status == 200 && self.0.hashes.lock().unwrap().update(&response.body) {
            (self.0.save_hashes)(&response.body);
        }
    }

    fn tokens(&self) -> Result<Tokens> {
        let mut auth = self.0.auth.lock().unwrap();
        // Si passa di qui prima di ogni richiesta, anche tra una prova e l'altra.
        if self.0.off.load(Relaxed) && auth.session.is_logged_in() {
            return Err(Error::Off);
        }
        let result = auth.tokens(self.0.net.as_ref(), now_ms());
        match result {
            Ok((tokens, changed)) => {
                if changed {
                    (self.0.save)(Some(&auth.session));
                }
                Ok(tokens)
            }
            Err(error) => Err(error),
        }
    }

    /// Manda una richiesta con pazienza: rinnova i gettoni, aspetta se Spotify lo chiede, riprova una volta.
    fn execute(
        &self,
        retry: bool,
        max_wait: i64,
        request: impl Fn(&Tokens) -> Request,
    ) -> Result<Response> {
        let (mut refreshed, mut limited, mut retried) = (false, false, !retry);
        loop {
            let pending = self.0.cooldown_until.load(Relaxed) - now_ms();
            if pending > max_wait {
                return Err(Error::RateLimited(pending as u64 / 1000 + 1));
            }
            std::thread::sleep(Duration::from_millis(pending.max(0) as u64));
            let tokens = self.tokens()?;
            let response = match self.0.net.send(&request(&tokens)) {
                Ok(response) if response.status < 500 => response,
                failed => {
                    if retried {
                        return Err(
                            failed.map_or_else(Error::Offline, |r| Error::Unavailable(r.status))
                        );
                    }
                    retried = true;
                    std::thread::sleep(RETRY);
                    continue;
                }
            };
            match response.status {
                401 if refreshed => return Err(Error::Expired),
                401 => {
                    refreshed = true;
                    self.0.auth.lock().unwrap().invalidate(&tokens);
                }
                429 => {
                    let wait = response.retry_after.unwrap_or(2) as i64 * 1000;
                    self.0
                        .cooldown_until
                        .store(now_ms() + wait.min(MAX_COOLDOWN_MS), Relaxed);
                    if limited || wait > max_wait {
                        return Err(Error::RateLimited(wait as u64 / 1000));
                    }
                    limited = true;
                }
                _ => return Ok(response),
            }
        }
    }
}

fn browse(uri: &str, items: u32) -> Value {
    json!({
        "pagePagination": { "offset": 0, "limit": 10 }, "sectionPagination": { "offset": 0, "limit": items },
        "uri": uri, "browseEndUserIntegration": "INTEGRATION_WEB_PLAYER", "includeEpisodeContentRatingsV2": false,
    })
}

fn attributes_op(attributes: Value) -> Value {
    json!({ "kind": "UPDATE_LIST_ATTRIBUTES", "updateListAttributes": { "newAttributes": attributes } })
}

fn changes(op: Value) -> Value {
    json!({ "deltas": [{ "ops": [op], "info": { "source": { "client": "WEBPLAYER" } } }] })
}

fn headers(tokens: &Tokens, app: bool, content: &str) -> Vec<(&'static str, String)> {
    let mut headers = vec![
        ("Accept", "application/json".into()),
        ("Origin", "https://open.spotify.com".into()),
        ("Referer", "https://open.spotify.com/".into()),
        ("app-platform", "WebPlayer".into()),
        ("Authorization", format!("Bearer {}", tokens.access)),
    ];
    if app {
        headers.extend([
            ("spotify-app-version", APP_VERSION.into()),
            ("client-token", tokens.client.clone()),
            ("Content-Type", content.into()),
        ]);
    }
    headers
}

fn check(what: &str, response: &Response) -> Result<()> {
    match response.status {
        200..=299 => Ok(()),
        403 => Err(Error::Forbidden(what.into())),
        status => Err(Error::Changed(trf!("{what}: error {status}", what = what, status = status))),
    }
}

fn read(what: &str, response: &Response) -> Result<Value> {
    check(what, response)?;
    serde_json::from_str(&response.body)
        .map_err(|_| Error::Changed(trf!("{what}: unreadable answer", what = what)))
}

/// Un guasto dei server di Spotify raccontato dentro a una risposta "riuscita".
fn service_failure(errors: &[String]) -> Option<Error> {
    errors.iter().find_map(|e| {
        let status = e
            .split("with status '5")
            .nth(1)
            .and_then(|r| format!("5{}", r.get(..2)?).parse().ok());
        let named = [("DEADLINE_EXCEEDED", 504), ("UNAVAILABLE:", 503)]
            .iter()
            .find(|(name, _)| e.contains(name));
        status.or(named.map(|n| n.1)).map(Error::Unavailable)
    })
}

/// `None` se il codice della richiesta non è più accettato.
fn read_gql(
    operation: &str,
    response: &Response,
    mutation: bool,
) -> Result<Option<(Value, Vec<String>)>> {
    if response.status == 412 {
        return Ok(None);
    }
    let mut root = read(operation, response)?;
    let errors: Vec<String> = parse::list(&root["errors"])
        .iter()
        .map(|e| parse::text(e, "message").unwrap_or_default())
        .collect();
    if errors
        .iter()
        .any(|e| e.to_lowercase().contains("persistedquerynotfound"))
    {
        return Ok(None);
    }
    let data = root["data"].take();
    let empty = data
        .as_object()
        .is_none_or(|d| d.values().all(Value::is_null));
    if !errors.is_empty() && (mutation || empty) {
        return Err(service_failure(&errors)
            .unwrap_or_else(|| Error::Changed(format!("{operation}: {}", errors.join("; ")))));
    }
    Ok(Some((data, errors)))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::library::Card;
    use std::collections::VecDeque;

    /// Risposte già pronte, in ordine; tiene le richieste per guardarle dopo.
    #[derive(Default)]
    pub struct Script {
        pub answers: Mutex<VecDeque<std::result::Result<Response, String>>>,
        pub seen: Mutex<Vec<(String, String)>>,
    }

    struct Net(Arc<Script>);

    impl Transport for Net {
        fn send(&self, r: &Request) -> std::result::Result<Response, String> {
            if r.url.contains("/api/token") {
                assert!(
                    r.headers
                        .iter()
                        .any(|(k, v)| *k == "Cookie" && v.contains("sp_dc=finto"))
                );
                return Ok(ok(
                    r#"{"accessToken":"A","isAnonymous":false,"accessTokenExpirationTimestampMs":9999999999999}"#,
                ));
            }
            if r.url.contains("clienttoken") {
                return Ok(ok(r#"{"granted_token":{"token":"C"}}"#));
            }
            self.0
                .seen
                .lock()
                .unwrap()
                .push((r.url.clone(), r.body.clone().unwrap_or_default()));
            self.0
                .answers
                .lock()
                .unwrap()
                .pop_front()
                .expect("richiesta non prevista")
        }
    }

    pub fn ok(body: &str) -> Response {
        status(200, body)
    }

    fn status(status: u16, body: &str) -> Response {
        Response {
            status,
            body: body.into(),
            ..Default::default()
        }
    }

    pub fn spotify(answers: Vec<Response>) -> (Spotify, Arc<Script>) {
        let script = Arc::new(Script {
            answers: Mutex::new(answers.into_iter().map(Ok).collect()),
            ..Default::default()
        });
        let session = Session {
            cookies: [("sp_dc".into(), "finto".into())].into(),
            ..Default::default()
        };
        (
            Spotify::with(
                Box::new(Net(script.clone())),
                session,
                Box::new(|_| {}),
                None,
                Box::new(|_| {}),
            ),
            script,
        )
    }

    const LIKED: &str = r#"{"data":{"me":{"library":{"tracks":{"totalCount":3,"items":[
        {"addedAt":{"isoString":"2026-01-01T00:00:00Z"},"track":{"_uri":"spotify:track:t1","data":{"__typename":"Track","name":"Uno",
         "duration":{"totalMilliseconds":1000},"contentRating":{"label":"EXPLICIT"},
         "artists":{"items":[{"uri":"spotify:artist:a","profile":{"name":"Mina"}}]},
         "albumOfTrack":{"uri":"spotify:album:b","name":"Disco","coverArt":{"sources":[{"url":"u"}]}}}}},
        {"track":{"_uri":"spotify:local:x","data":{"__typename":"LocalTrack","name":"File"}}}]}}}}}"#;

    #[test]
    fn legge_i_brani_piaciuti() {
        let (s, _) = spotify(vec![ok(LIKED)]);
        let page = s.liked(Range::first(50)).unwrap();
        assert_eq!(
            (page.items.len(), page.total, page.next),
            (2, Some(3), Some(2))
        );
        let track = page.items[0].track.as_ref().unwrap();
        assert_eq!(
            (track.id.as_str(), track.duration_ms, track.explicit),
            ("t1", 1000, true)
        );
        assert_eq!(track.album.as_ref().unwrap().image.as_deref(), Some("u"));
        assert!(page.items[1].track.is_none());
        assert_eq!(track.query().artists, ["Mina"]);
    }

    #[test]
    fn cambia_codice_se_spotify_lo_rifiuta() {
        let (s, script) = spotify(vec![
            status(412, ""),
            ok(r#"{"errors":[{"message":"PersistedQueryNotFound"}]}"#),
            status(404, ""),
        ]);
        assert!(matches!(s.home("Europe/Rome", 10), Err(Error::Changed(_))));
        let seen = script.seen.lock().unwrap();
        assert_eq!(seen.len(), 3);
        assert_eq!(seen[2].0, hashes::URL);
        assert_ne!(seen[0].1, seen[1].1);
    }

    #[test]
    fn rinnova_il_gettone_e_aspetta() {
        let limited = Response {
            status: 429,
            retry_after: Some(0),
            ..Default::default()
        };
        let (s, _) = spotify(vec![status(401, ""), limited, status(503, ""), ok(LIKED)]);
        assert_eq!(s.liked(Range::first(50)).unwrap().items.len(), 2);
        let (s, _) = spotify(vec![status(401, ""), status(401, "")]);
        assert_eq!(s.liked(Range::first(50)), Err(Error::Expired));
        let (s, script) = spotify(vec![Response {
            status: 429,
            retry_after: Some(30),
            ..Default::default()
        }]);
        assert_eq!(s.liked(Range::first(50)), Err(Error::RateLimited(30)));
        assert!(matches!(
            s.liked(Range::first(50)),
            Err(Error::RateLimited(_))
        ));
        assert_eq!(
            script.seen.lock().unwrap().len(),
            1,
            "no requests while waiting"
        );
    }

    #[test]
    fn le_modifiche_non_si_ripetono() {
        let (s, _) = spotify(vec![status(500, "")]);
        assert_eq!(
            s.add_to_library(&["spotify:track:x".into()]),
            Err(Error::Unavailable(500))
        );
        let (s, _) = spotify(vec![ok(
            r#"{"data":{},"errors":[{"message":"failed with status '502'"}]}"#,
        )]);
        assert_eq!(s.add_to_library(&[]), Err(Error::Unavailable(502)));
        let (s, _) = spotify(vec![status(403, "")]);
        assert!(matches!(
            s.remove_from_playlist("p", &[]),
            Err(Error::Forbidden(_))
        ));
    }

    #[test]
    fn crea_una_playlist() {
        let me =
            ok(r#"{"data":{"me":{"profile":{"uri":"spotify:user:id","username":"nome utente"}}}}"#);
        let (s, script) = spotify(vec![
            me,
            ok(r#"{"uri":"spotify:playlist:nuova"}"#),
            ok("{}"),
        ]);
        assert_eq!(s.create_playlist("Estate").unwrap(), "nuova");
        let seen = script.seen.lock().unwrap();
        assert!(seen[1].1.contains(r#""name":"Estate""#));
        assert!(
            seen[2].0.ends_with("user/nome%20utente/rootlist/changes")
                && seen[2].1.contains("spotify:playlist:nuova")
        );
    }

    #[test]
    fn legge_libreria_home_e_ricerca() {
        let playlist = r#"{"__typename":"Playlist","uri":"spotify:playlist:p","name":"Mix","description":"<a href=x>Ciao</a> &amp; via"}"#;
        let (s, _) = spotify(vec![
            ok(&format!(
                r#"{{"data":{{"me":{{"libraryV3":{{"totalCount":2,"items":[
                {{"item":{{"__typename":"PlaylistResponseWrapper","_uri":"spotify:playlist:p","data":{playlist}}}}},
                {{"item":{{"__typename":"LibraryFolderResponseWrapper","_uri":"spotify:folder:f","data":{{"name":"Mia","playlistCount":2,"folderCount":1}}}}}}]}}}}}}}}"#
            )),
            ok(&format!(
                r#"{{"data":{{"home":{{"greeting":{{"transformedLabel":"Buonasera"}},"sectionContainer":{{"sections":{{"items":[
                {{"uri":"s","data":{{"__typename":"HomeGenericSectionData","title":{{"transformedLabel":"Per te"}}}},
                  "sectionItems":{{"totalCount":1,"items":[{{"content":{{"__typename":"PlaylistResponseWrapper","data":{playlist}}}}}]}}}},
                {{"uri":"vuota","data":{{"__typename":"X"}},"sectionItems":{{"items":[]}}}}]}}}}}}}}}}"#
            )),
            ok(
                r#"{"data":{"searchV2":{"tracksV2":{"totalCount":1,"items":[{"item":{"__typename":"TrackResponseWrapper","data":
                {"__typename":"Track","uri":"spotify:track:t","name":"Uno"}}}]}}}}"#,
            ),
        ]);
        let library = s.library(None, Range::first(50)).unwrap();
        let [LibraryItem::Playlist(p), LibraryItem::Folder(f)] = &library.items[..] else {
            panic!("{library:?}")
        };
        assert_eq!(
            (p.description.as_deref(), f.children, library.next),
            (Some("Ciao & via"), 3, None)
        );
        let home = s.home("Europe/Rome", 10).unwrap();
        assert_eq!(
            (home.greeting.as_deref(), home.sections.len()),
            (Some("Buonasera"), 1)
        );
        assert_eq!(
            s.search("uno", Range::first(20)).unwrap().tracks.items[0].id,
            "t"
        );
    }

    #[test]
    fn senza_accesso_non_chiede_niente() {
        let (s, script) = spotify(vec![]);
        s.logout();
        assert_eq!(s.profile(), Err(Error::NotLoggedIn));
        assert!(script.seen.lock().unwrap().is_empty());
    }

    #[test]
    fn turned_off_it_asks_nothing_and_keeps_the_account() {
        let (s, script) = spotify(vec![ok(LIKED)]);
        let copy = s.clone();
        s.set_enabled(false);
        assert_eq!((copy.is_logged_in(), copy.has_account(), copy.is_off()), (false, true, true));
        assert_eq!(copy.liked(Range::first(50)), Err(Error::Off));
        assert_eq!(copy.scanned(1), Err(Error::Off));
        assert_eq!(copy.add_to_library(&[]), Err(Error::Off));
        assert!(script.seen.lock().unwrap().is_empty());
        s.set_enabled(true);
        assert!(copy.is_logged_in() && !copy.is_off());
        assert_eq!(copy.liked(Range::first(50)).unwrap().items.len(), 2);
        // Senza accesso non c'è niente di spento.
        s.set_enabled(false);
        s.logout();
        assert!(!s.is_off() && !s.has_account());
        assert_eq!(s.profile(), Err(Error::NotLoggedIn));
    }

    #[test]
    fn dates_of_what_is_in_the_library() {
        let (s, _) = spotify(vec![
            ok(r#"{"data":{"me":{"libraryV3":{"totalCount":2,"items":[
                {"addedAt":{"isoString":"1970-01-02T00:00:00Z"},"playedAt":{"isoString":"1970-01-03T00:00:00Z"},"item":
                 {"__typename":"AlbumResponseWrapper","_uri":"spotify:album:a","data":{"__typename":"Album","name":"Disco","date":{"year":1999}}}},
                {"addedAt":null,"item":{"__typename":"AlbumResponseWrapper","_uri":"spotify:album:b","data":{"__typename":"Album","name":"Altro"}}}]}}}}"#),
            ok(r#"{"data":{"me":{"libraryV3":{"totalCount":1,"items":[
                {"addedAt":{"isoString":"1970-01-02T00:00:00Z"},"item":
                 {"__typename":"PlaylistResponseWrapper","_uri":"spotify:playlist:p","data":{"__typename":"Playlist","name":"Mia"}}}]}}}}"#),
        ]);
        let day = 24 * 3_600_000;
        let albums: Vec<Card> = s.library_albums(Range::first(50)).unwrap().items.iter().map(Card::from).collect();
        assert_eq!((albums[0].added, albums[0].played, albums[0].year), (Some(day), Some(2 * day), Some(1999)));
        assert_eq!((albums[1].added, albums[1].played, albums[1].year), (None, None, None));
        let lists: Vec<Card> = s.library(None, Range::first(50)).unwrap().items.iter().map(Card::from).collect();
        assert_eq!((lists[0].added, lists[0].played, lists[0].count), (Some(day), None, None));
    }

    #[test]
    fn from_a_scanned_code_to_its_song() {
        let song = r#"{"gid":"330cc1d7632c48fab3153aef35334cf9","name":"These Are the Days","album":{"gid":"72fa81c0bc4e455b82adb0dbc2104397",
            "name":"Joker Presents","cover_group":{"image":[{"file_id":"piccola","width":64},{"file_id":"grande","width":640}]}},
            "artist":[{"gid":"db92184c2bb84ecbb52f687220c273c6","name":"Zak Abel"}],"duration":205714,
            "external_id":[{"type":"isrc","id":"GBAHS1400503"}]}"#;
        let (s, script) = spotify(vec![ok(r#"{"target":"spotify:track:1ykrctzPhcSS9GS3aHdtMt"}"#), status(404, ""), ok(song)]);
        assert_eq!(s.scanned(26560102031).unwrap().as_deref(), Some("spotify:track:1ykrctzPhcSS9GS3aHdtMt"));
        assert_eq!(s.scanned(1), Ok(None));
        let track = s.track("1ykrctzPhcSS9GS3aHdtMt").unwrap();
        assert_eq!((track.id.as_str(), track.name.as_str(), track.duration_ms), ("1ykrctzPhcSS9GS3aHdtMt", "These Are the Days", 205714));
        assert_eq!((track.artists[0].id.as_str(), track.isrc.as_deref()), ("6Gk5hoM7eW8NSCYhICMDHw", Some("GBAHS1400503")));
        assert_eq!(track.album.unwrap().image.as_deref(), Some("https://i.scdn.co/image/grande"));
        assert!(script.seen.lock().unwrap()[2].0.contains("/track/330cc1d7632c48fab3153aef35334cf9?"));
        assert!(s.track("corto").is_err());
    }
}
