//! Quello che si può fare con un account: mi piace, iscrizioni, playlist, libreria, cronologia,
//! podcast e brani caricati. La versione audio o video di un brano funziona anche senza.

use kalulu_lang::tr;
use crate::client::WEB_REMIX;
use crate::pages::json::*;
use crate::pages::*;
use crate::player::PlayerResponse;
use crate::{Error, Tracking, YouTube, video_id};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs::File;
use std::path::Path;

/// Chi ha fatto l'accesso, o uno dei canali tra cui può scegliere.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub handle: Option<String>,
    pub email: Option<String>,
    pub thumbnail: Option<String>,
    pub selected: bool,
    /// Da mettere in [`crate::Account::delegated_id`] per usare questo canale.
    pub page_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Vote {
    Like,
    Dislike,
    None,
}

/// Una modifica a una playlist propria.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaylistEdit {
    Add(String),
    /// Aggiunge tutti i brani di un'altra playlist.
    AddPlaylist(String),
    /// `set_video_id` del brano e il suo codice.
    Remove(String, String),
    /// `set_video_id` del brano e di quello davanti a cui va; `None` per metterlo in fondo.
    Move(String, Option<String>),
    Rename(String),
    Describe(String),
    RemoveCover,
}

/// Una parte della libreria di YouTube Music.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shelf {
    Songs,
    Albums,
    Artists,
    Playlists,
    Podcasts,
    Uploads,
}

impl Shelf {
    fn id(self) -> &'static str {
        match self {
            Self::Songs => "FEmusic_liked_videos",
            Self::Albums => "FEmusic_liked_albums",
            Self::Artists => "FEmusic_library_corpus_artists",
            Self::Playlists => "FEmusic_liked_playlists",
            Self::Podcasts => "FEmusic_library_non_music_audio_list",
            Self::Uploads => "FEmusic_library_privately_owned_tracks",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Listened {
    pub song: Song,
    /// "Oggi", "Ieri"… nella lingua di YouTube.
    pub when: String,
    /// Serve per toglierlo dalla cronologia.
    pub token: Option<String>,
}

/// Lo stesso brano in versione video o audio.
#[derive(Debug, Clone, PartialEq)]
pub struct Counterpart {
    pub id: String,
    pub song: Option<Song>,
    pub map: Vec<Segment>,
}

/// Un pezzo del brano: dove comincia di qua, dove di là, quanto dura. In millisecondi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub from: u64,
    pub to: u64,
    pub length: u64,
}

impl Counterpart {
    /// Il punto che corrisponde a `position` nell'altra versione.
    pub fn position(&self, position: u64) -> u64 {
        for part in &self.map {
            if position < part.from + part.length {
                return part.to + position.saturating_sub(part.from);
            }
        }
        self.map.last().map_or(position, |p| p.to + p.length)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PodcastPage {
    pub podcast: Podcast,
    pub description: Option<String>,
    pub episodes: Vec<Song>,
    pub next: Option<String>,
}

const MAX_UPLOAD: u64 = 300 * 1024 * 1024;

fn all<'a>(v: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(map) => map.iter().for_each(|(name, value)| {
            if name == key {
                out.push(value);
            }
            all(value, key, out);
        }),
        Value::Array(items) => items.iter().for_each(|v| all(v, key, out)),
        _ => {}
    }
}

fn every<'a>(v: &'a Value, key: &str) -> Vec<&'a Value> {
    let mut out = Vec::new();
    all(v, key, &mut out);
    out
}

fn signed_out(response: &Value) -> bool {
    every(&response["responseContext"], "params")
        .into_iter()
        .flat_map(list)
        .any(|p| p["key"] == "logged_in" && p["value"] == "0")
}

fn feedback_token(endpoint: &Value) -> Option<&str> {
    str_of(&endpoint["feedbackEndpoint"], "feedbackToken").filter(|t| !t.is_empty())
}

fn profile(v: &Value) -> Option<Profile> {
    let tokens =
        &find(v, "selectActiveIdentityEndpoint").unwrap_or(&Value::Null)["supportedTokens"];
    let name = ["accountName", "channelHandle", "accountByline"]
        .iter()
        .find_map(|k| text(&v[*k]))?;
    Some(Profile {
        name,
        handle: text(&v["channelHandle"]),
        email: text(&v["email"]).or_else(|| text(&v["accountByline"])),
        thumbnail: list(&v["accountPhoto"]["thumbnails"])
            .last()
            .and_then(|t| str_of(t, "url"))
            .map(Into::into),
        selected: v["isSelected"] == true,
        page_id: list(tokens)
            .iter()
            .find_map(|t| str_of(&t["pageIdToken"], "pageId"))
            .map(Into::into),
    })
}

fn parse_accounts(response: &Value) -> Vec<Profile> {
    let mut found: Vec<Profile> = Vec::new();
    for key in ["accountItem", "accountItemRenderer"] {
        for account in every(response, key).into_iter().filter_map(profile) {
            if !found
                .iter()
                .any(|p| (&p.page_id, &p.name) == (&account.page_id, &account.name))
            {
                found.push(account);
            }
        }
    }
    found
}

/// Il codice che mette o toglie il brano dalla libreria.
fn library_token(response: &Value, id: &str, saved: bool) -> Option<String> {
    let song = every(response, "playlistPanelVideoRenderer")
        .into_iter()
        .find(|v| {
            str_of(v, "videoId").or(str_of(&v["navigationEndpoint"]["watchEndpoint"], "videoId"))
                == Some(id)
        })?;
    list(&song["menu"]["menuRenderer"]["items"])
        .iter()
        .find_map(|item| {
            let toggle = &item["toggleMenuServiceItemRenderer"];
            let adds = match str_of(&toggle["defaultIcon"], "iconType")? {
                "BOOKMARK_BORDER" | "LIBRARY_ADD" => true,
                "BOOKMARK" | "LIBRARY_SAVED" | "LIBRARY_REMOVE" => false,
                _ => return None,
            };
            let endpoint = if adds == saved {
                "defaultServiceEndpoint"
            } else {
                "toggledServiceEndpoint"
            };
            feedback_token(&toggle[endpoint]).map(Into::into)
        })
}

fn parse_history(response: &Value, inherited: &str) -> (Vec<Listened>, Vec<(String, String)>) {
    let token = |row: &Value| {
        let menu = &find(row, "menuRenderer")?["items"];
        list(menu).iter().find_map(|item| {
            let entry = [
                &item["menuServiceItemRenderer"],
                &item["toggleMenuServiceItemRenderer"],
            ];
            let entry = entry.into_iter().find(|e| e.is_object())?;
            let icon =
                str_of(&entry["icon"], "iconType").or(str_of(&entry["defaultIcon"], "iconType"));
            let endpoints = [
                "serviceEndpoint",
                "defaultServiceEndpoint",
                "toggledServiceEndpoint",
            ];
            let token = endpoints.iter().find_map(|e| feedback_token(&entry[*e]));
            token
                .filter(|_| icon == Some("REMOVE_FROM_HISTORY"))
                .map(String::from)
        })
    };
    let mut shelves: Vec<(&Value, Option<String>)> =
        every(&response["contents"], "musicShelfRenderer")
            .into_iter()
            .map(|s| (s, None))
            .collect();
    let more = &response["continuationContents"]["musicShelfContinuation"];
    if more.is_object() {
        shelves.push((more, Some(inherited.into())));
    }
    let (mut found, mut next) = (Vec::new(), Vec::new());
    for (shelf, before) in shelves {
        let title = text(&shelf["title"]).or_else(|| text(find(&shelf["header"], "title")?));
        let when = title.or(before).unwrap_or_default();
        for row in list(&shelf["contents"]) {
            if let Some(song) = item(row).and_then(into_song) {
                found.push(Listened {
                    song,
                    when: when.clone(),
                    token: token(row),
                });
            }
        }
        next.extend(shelf_next(shelf).map(|t| (t, when)));
    }
    for list_of in section_lists(response) {
        next.extend(continuation(&list_of["continuations"]).map(|t| (t, String::new())));
    }
    (found, next)
}

fn parse_counterpart(response: &Value, id: &str) -> Option<Counterpart> {
    fn renderer(v: &Value) -> &Value {
        &v["playlistPanelVideoRenderer"]
    }
    for wrapper in every(response, "playlistPanelVideoWrapperRenderer") {
        let primary = renderer(&wrapper["primaryRenderer"]);
        let Some(first) = str_of(primary, "videoId") else {
            continue;
        };
        for other in list(&wrapper["counterpart"]) {
            let holder = &other["counterpartRenderer"];
            let Some(second) = str_of(renderer(holder), "videoId") else {
                continue;
            };
            let forward = id == first;
            if (!forward && id != second) || first == second {
                continue;
            }
            let number = |v: &Value| v.as_u64().or_else(|| v.as_str()?.parse().ok());
            let segment = |v: &Value| {
                let here = number(&v["primaryVideoStartTimeMilliseconds"])?;
                let there = number(&v["counterpartVideoStartTimeMilliseconds"])?;
                let length = number(&v["durationMilliseconds"])?;
                let (from, to) = if forward {
                    (here, there)
                } else {
                    (there, here)
                };
                Some(Segment { from, to, length })
            };
            let mut map: Vec<Segment> = list(&other["segmentMap"]["segment"])
                .iter()
                .filter_map(segment)
                .collect();
            map.sort_by_key(|s| s.from);
            let (id, holder) = if forward {
                (second, holder)
            } else {
                (first, &wrapper["primaryRenderer"])
            };
            return Some(Counterpart {
                id: id.into(),
                song: queue_song(holder).filter(|s| s.id == id),
                map,
            });
        }
    }
    None
}

fn parse_podcast(response: &Value, id: &str) -> PodcastPage {
    let header = header(response);
    let strapline = runs(&header["straplineTextOne"]).first();
    let author = strapline.and_then(|r| str_of(r, "text")).map(String::from);
    let title = text(&header["title"])
        .or_else(|| text(&response["microformat"]["microformatDataRenderer"]["title"]));
    let podcast = Podcast {
        id: id.into(),
        title: title.unwrap_or_else(|| "Podcast".into()),
        thumbnail: thumbnail(header)
            .or_else(|| largest(find(find(header, "straplineThumbnail")?, "thumbnails")?)),
        author,
        channel_id: strapline
            .and_then(|r| browse_id(&r["navigationEndpoint"]))
            .map(Into::into),
    };
    let more = parse_more(response);
    let mut page = PodcastPage {
        description: find(header, "musicDescriptionShelfRenderer")
            .and_then(|d| text(&d["description"])),
        episodes: more.items.into_iter().filter_map(into_song).collect(),
        next: more.next,
        podcast,
    };
    complete_episodes(&mut page.episodes, &page.podcast);
    page
}

/// Gli episodi della pagina di un podcast non ripetono di chi sono.
pub fn complete_episodes(episodes: &mut Vec<Song>, podcast: &Podcast) {
    let mut seen = std::collections::HashSet::new();
    episodes.retain(|e| seen.insert(e.id.clone()));
    for episode in episodes {
        episode.podcast_id = Some(podcast.id.clone());
        episode.kind = Some(VideoKind::Podcast);
        if let Some(name) = podcast
            .author
            .clone()
            .filter(|_| episode.artists.is_empty())
        {
            episode.artists.push(ArtistRef {
                id: podcast.channel_id.clone(),
                name,
            });
        }
    }
}

fn plain_playlist(id: &str) -> &str {
    id.trim_start_matches("VL").trim_start_matches("MPSP")
}

impl PlaylistEdit {
    fn action(&self) -> Value {
        match self {
            Self::Add(id) => json!({ "action": "ACTION_ADD_VIDEO", "addedVideoId": id }),
            Self::AddPlaylist(id) => {
                json!({ "action": "ACTION_ADD_PLAYLIST", "addedFullListId": plain_playlist(id) })
            }
            Self::Remove(place, id) => {
                json!({ "action": "ACTION_REMOVE_VIDEO", "setVideoId": place, "removedVideoId": id })
            }
            Self::Move(place, before) => {
                json!({ "action": "ACTION_MOVE_VIDEO_BEFORE", "setVideoId": place, "movedSetVideoIdSuccessor": before })
            }
            Self::Rename(name) => {
                json!({ "action": "ACTION_SET_PLAYLIST_NAME", "playlistName": name })
            }
            Self::Describe(text) => {
                json!({ "action": "ACTION_SET_PLAYLIST_DESCRIPTION", "playlistDescription": text })
            }
            Self::RemoveCover => json!({ "action": "ACTION_REMOVE_CUSTOM_THUMBNAIL" }),
        }
    }
}

impl YouTube {
    /// Una richiesta che ha senso solo con un account.
    fn as_user(&self, endpoint: &str, body: Value) -> Result<Value, Error> {
        if !self.is_authenticated() {
            return Err(Error::SignedOut);
        }
        match self.session.post(&WEB_REMIX, endpoint, body, true) {
            Err(Error::Http(ureq::Error::StatusCode(401))) => Err(Error::SignedOut),
            Ok(response) if signed_out(&response) => Err(Error::SignedOut),
            other => other,
        }
    }

    /// Chi ha fatto l'accesso. Serve anche a controllare che i cookie funzionino.
    pub fn who(&self) -> Result<Profile, Error> {
        let response = self.as_user("account/account_menu", json!({}))?;
        let header = find(&response, "activeAccountHeaderRenderer").and_then(profile);
        header
            .map(|p| Profile {
                selected: true,
                ..p
            })
            .ok_or(Error::SignedOut)
    }

    /// Tutti i canali dell'account.
    pub fn profiles(&self) -> Result<Vec<Profile>, Error> {
        Ok(parse_accounts(
            &self.as_user("account/accounts_list", json!({}))?,
        ))
    }

    pub fn vote(&self, id: &str, vote: Vote) -> Result<(), Error> {
        let endpoint = match vote {
            Vote::Like => "like/like",
            Vote::Dislike => "like/dislike",
            Vote::None => "like/removelike",
        };
        self.as_user(endpoint, json!({ "target": { "videoId": video_id(id)? } }))
            .map(drop)
    }

    /// Mette o toglie dalla libreria una playlist, un album (con il suo `playlist_id`) o un podcast.
    pub fn save(&self, playlist_id: &str, saved: bool) -> Result<(), Error> {
        let endpoint = if saved {
            "like/like"
        } else {
            "like/removelike"
        };
        self.as_user(
            endpoint,
            json!({ "target": { "playlistId": plain_playlist(playlist_id) } }),
        )
        .map(drop)
    }

    pub fn save_song(&self, id: &str, saved: bool) -> Result<(), Error> {
        let response = self.as_user("next", json!({ "videoId": video_id(id)? }))?;
        let token = library_token(&response, id, saved);
        let token = token.ok_or_else(|| {
            Error::Unexpected(tr("YouTube doesn't allow saving this song").into())
        })?;
        self.send_feedback(&[token])
    }

    pub fn subscribe(&self, channel_id: &str, subscribed: bool) -> Result<(), Error> {
        let endpoint = if subscribed {
            "subscription/subscribe"
        } else {
            "subscription/unsubscribe"
        };
        self.as_user(endpoint, json!({ "channelIds": [channel_id] }))
            .map(drop)
    }

    /// I codici che accompagnano gli elementi: togli dalla cronologia, segna come ascoltato…
    pub fn send_feedback(&self, tokens: &[String]) -> Result<(), Error> {
        for tokens in tokens.chunks(50) {
            let response = self.as_user("feedback", json!({ "feedbackTokens": tokens }))?;
            let results = list(&response["feedbackResponses"]);
            if results.iter().any(|r| r["isProcessed"] == false) {
                return Err(Error::Unexpected(
                    tr("YouTube refused the request").into(),
                ));
            }
        }
        Ok(())
    }

    // --- Playlist ---

    /// Crea una playlist privata e ne restituisce il codice.
    pub fn create_playlist(&self, title: &str, songs: &[&str]) -> Result<String, Error> {
        let body = json!({ "title": title, "privacyStatus": "PRIVATE", "videoIds": songs });
        let response = self.as_user("playlist/create", body)?;
        let id = str_of(&response, "playlistId").map(String::from);
        id.ok_or_else(|| Error::Unexpected(tr("YouTube didn't create the playlist").into()))
    }

    /// Restituisce i `set_video_id` dei brani aggiunti.
    pub fn edit_playlist(
        &self,
        id: &str,
        edits: &[PlaylistEdit],
    ) -> Result<Vec<(String, String)>, Error> {
        let mut added = Vec::new();
        for edits in edits.chunks(50) {
            let actions: Vec<Value> = edits.iter().map(PlaylistEdit::action).collect();
            added.extend(self.edit(id, json!(actions))?);
        }
        Ok(added)
    }

    fn edit(&self, id: &str, actions: Value) -> Result<Vec<(String, String)>, Error> {
        let body = json!({ "playlistId": plain_playlist(id), "actions": actions });
        let response = self.as_user("browse/edit_playlist", body)?;
        if str_of(&response, "status") != Some("STATUS_SUCCEEDED") {
            return Err(Error::Unexpected(tr("YouTube refused the change").into()));
        }
        let new = |v: &Value| {
            let v = &v["playlistEditVideoAddedResultData"];
            Some((
                str_of(v, "videoId")?.to_string(),
                str_of(v, "setVideoId")?.to_string(),
            ))
        };
        Ok(list(&response["playlistEditResults"])
            .iter()
            .filter_map(new)
            .collect())
    }

    pub fn delete_playlist(&self, id: &str) -> Result<(), Error> {
        self.as_user(
            "playlist/delete",
            json!({ "playlistId": plain_playlist(id) }),
        )
        .map(drop)
    }

    pub fn set_playlist_cover(&self, id: &str, image: &[u8]) -> Result<(), Error> {
        const URL: &str =
            "https://music.youtube.com/playlist_image_upload/playlist_custom_thumbnail";
        let start = [
            ("X-Goog-Upload-Command", "start".into()),
            ("X-Goog-Upload-Protocol", "resumable".into()),
            (
                "X-Goog-Upload-Header-Content-Length",
                image.len().to_string(),
            ),
        ];
        let response = self.session.upload(URL, &start, ureq::SendBody::none())?;
        let headers = response.headers();
        let upload = headers
            .get("X-Goog-Upload-Id")
            .or(headers.get("X-Guploader-Uploadid"));
        let upload = upload
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| Error::Unexpected(tr("cover not accepted").into()))?;
        let send = [
            ("X-Goog-Upload-Command", "upload, finalize".into()),
            ("X-Goog-Upload-Offset", "0".into()),
        ];
        let url = format!("{URL}?upload_id={upload}&upload_protocol=resumable");
        let response: Value = self
            .session
            .upload(&url, &send, image)?
            .body_mut()
            .read_json()?;
        let blob = str_of(&response, "encryptedBlobId")
            .ok_or_else(|| Error::Unexpected(tr("cover not accepted").into()))?;
        let action = json!([{ "action": "ACTION_SET_CUSTOM_THUMBNAIL", "addedCustomThumbnail": { "playlistScottyEncryptedBlobId": blob } }]);
        self.edit(id, action).map(drop)
    }

    // --- Libreria e cronologia ---

    /// Tutta una parte della libreria. `seen` riceve ogni pagina e può fermarsi.
    pub fn library(
        &self,
        shelf: Shelf,
        mut seen: impl FnMut(&[Item]) -> bool,
    ) -> Result<Vec<Item>, Error> {
        let mut page = parse_more(&self.as_user("browse", json!({ "browseId": shelf.id() }))?);
        let mut items: Vec<Item> = Vec::new();
        let mut tokens = Vec::new();
        loop {
            page.items
                .retain(|i| !i.id().is_empty() && !items.iter().any(|old| old.id() == i.id()));
            let go = seen(&page.items);
            items.append(&mut page.items);
            let Some(token) = page.next.take().filter(|t| go && !tokens.contains(t)) else {
                return Ok(items);
            };
            page = parse_more(&self.as_user("browse", json!({ "continuation": token }))?);
            tokens.push(token);
        }
    }

    pub fn history(&self) -> Result<Vec<Listened>, Error> {
        let (mut found, mut next) = parse_history(
            &self.as_user("browse", json!({ "browseId": "FEmusic_history" }))?,
            "",
        );
        let mut tokens: Vec<String> = Vec::new();
        while let Some((token, when)) = next.pop() {
            if tokens.contains(&token) || tokens.len() >= 50 {
                continue;
            }
            let (more, others) = parse_history(
                &self.as_user("browse", json!({ "continuation": token }))?,
                &when,
            );
            found.extend(more);
            next.extend(others);
            tokens.push(token);
        }
        Ok(found)
    }

    /// Gli indirizzi per dire a YouTube che si ascolta un brano. Vanno chiesti con l'account: quelli arrivati
    /// con l'audio di solito sono di nessuno, e l'ascolto non finisce nella cronologia.
    pub fn tracking(&self, id: &str) -> Result<Tracking, Error> {
        if !self.is_authenticated() {
            return Err(Error::SignedOut);
        }
        self.ask_tracking(id)
    }

    fn ask_tracking(&self, id: &str) -> Result<Tracking, Error> {
        video_id(id)?;
        let mut body = json!({ "videoId": id, "contentCheckOk": true, "racyCheckOk": true });
        let config = self.session.watch_config(id)?;
        if let Ok(timestamp) = self.cipher.timestamp(&config.player) {
            body["playbackContext"] = json!({ "contentPlaybackContext": { "signatureTimestamp": timestamp } });
        }
        let response = self.session.post(&WEB_REMIX, "player", body, true)?;
        if self.is_authenticated() && signed_out(&response) {
            return Err(Error::SignedOut);
        }
        serde_json::from_value::<PlayerResponse>(response)
            .ok()
            .and_then(|r| r.playback_tracking)
            .filter(|t| t.playback.is_some())
            .ok_or_else(|| Error::Unexpected(tr("YouTube's answer can't be read").into()))
    }

    // --- Podcast ---

    pub fn podcast(&self, id: &str) -> Result<PodcastPage, Error> {
        Ok(parse_podcast(&self.browse(id, None, true)?, id))
    }

    pub fn more_episodes(&self, page: &PodcastPage) -> Result<PodcastPage, Error> {
        let Some(token) = &page.next else {
            return Ok(PodcastPage::default());
        };
        let more = parse_more(&self.browse_next(token)?);
        let mut episodes = more.items.into_iter().filter_map(into_song).collect();
        complete_episodes(&mut episodes, &page.podcast);
        Ok(PodcastPage {
            podcast: page.podcast.clone(),
            description: None,
            episodes,
            next: more.next,
        })
    }

    /// Gli episodi nuovi dei podcast seguiti.
    pub fn new_episodes(&self) -> Result<Vec<Song>, Error> {
        let page = parse_more(&self.as_user("browse", json!({ "browseId": "VLRDPN" }))?);
        Ok(page.items.into_iter().filter_map(into_song).collect())
    }

    pub fn saved_episodes(&self) -> Result<Vec<Song>, Error> {
        if !self.is_authenticated() {
            return Err(Error::SignedOut);
        }
        self.playlist_songs("SE", |_| true)
    }

    pub fn save_episode(&self, id: &str, saved: bool) -> Result<(), Error> {
        let id = id.trim_start_matches("MPED");
        let edit = if saved {
            PlaylistEdit::Add(id.into())
        } else {
            let saved = self.saved_episodes()?;
            let place = saved
                .into_iter()
                .find(|e| e.id == id)
                .and_then(|e| e.set_video_id);
            PlaylistEdit::Remove(
                place.ok_or_else(|| Error::Unexpected(tr("episode not saved").into()))?,
                id.into(),
            )
        };
        self.edit_playlist("SE", &[edit]).map(drop)
    }

    // --- Brani caricati ---

    pub fn upload(&self, path: &Path) -> Result<(), Error> {
        let refused = |why: &str| Error::Unexpected(why.into());
        let file = File::open(path).map_err(|e| refused(&e.to_string()))?;
        let size = file.metadata().map_err(|e| refused(&e.to_string()))?.len();
        if size == 0 || size >= MAX_UPLOAD {
            return Err(refused(tr("the file must be under 300 MB")));
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let user = self.account().map_or(0, |a| a.auth_user);
        let start = [
            ("X-Goog-Upload-Command", "start".into()),
            ("X-Goog-Upload-Header-Content-Length", size.to_string()),
            ("X-Goog-Upload-Protocol", "resumable".into()),
            ("Content-Type", "application/x-www-form-urlencoded".into()),
        ];
        let url = format!("https://upload.youtube.com/upload/usermusic/http?authuser={user}");
        let form = format!("filename={}", escape(&name));
        let response = self.session.upload(&url, &start, form)?;
        let url = response
            .headers()
            .get("X-Goog-Upload-URL")
            .and_then(|v| v.to_str().ok());
        let url = url
            .filter(|u| u.starts_with("https://upload.youtube.com/"))
            .ok_or_else(|| refused(tr("upload not accepted")))?;
        let send = [
            ("X-Goog-Upload-Command", "upload, finalize".into()),
            ("X-Goog-Upload-Offset", "0".into()),
            ("Content-Length", size.to_string()),
            ("Content-Type", "application/x-www-form-urlencoded".into()),
        ];
        match self.session.upload(url, &send, &file) {
            Err(Error::Http(ureq::Error::StatusCode(409))) => {
                Err(refused(tr("this song has already been uploaded")))
            }
            other => other.map(drop),
        }
    }

    pub fn delete_upload(&self, upload_id: &str) -> Result<(), Error> {
        self.as_user(
            "music/delete_privately_owned_entity",
            json!({ "entityId": upload_id }),
        )
        .map(drop)
    }

    /// Il video ufficiale di un brano, o il brano di un video.
    pub fn counterpart(&self, id: &str) -> Result<Option<Counterpart>, Error> {
        let body = json!({ "videoId": video_id(id)?, "isAudioOnly": true });
        Ok(parse_counterpart(
            &self.session.post(&WEB_REMIX, "next", body, true)?,
            id,
        ))
    }
}

fn escape(text: &str) -> String {
    let byte = |b: u8| match b {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
            (b as char).to_string()
        }
        _ => format!("%{b:02X}"),
    };
    text.bytes().map(byte).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(icon: &str, endpoint: &str, token: &str) -> Value {
        json!({ "menuRenderer": { "items": [{ "toggleMenuServiceItemRenderer": {
            "defaultIcon": { "iconType": icon }, endpoint: { "feedbackEndpoint": { "feedbackToken": token } } } }] } })
    }

    /// Senza account gli indirizzi ci sono lo stesso, ma non sono di nessuno: basta a vedere che si chiedono bene.
    #[test]
    #[ignore = "usa la rete"]
    fn indirizzi_per_la_cronologia() {
        let youtube = YouTube::new(crate::Locale::system(), None);
        let tracking = youtube.ask_tracking("dQw4w9WgXcQ").unwrap();
        assert!(tracking.playback.unwrap().contains("/api/stats/playback"));
        assert!(tracking.watchtime.unwrap().contains("/api/stats/watchtime"));
        assert!(matches!(youtube.tracking("dQw4w9WgXcQ"), Err(Error::SignedOut)));
    }

    #[test]
    fn libreria_e_cronologia() {
        let page = |icon, endpoint| json!({ "x": { "playlistPanelVideoRenderer": { "videoId": "a", "menu": menu(icon, endpoint, "t") } } });
        let border = page("BOOKMARK_BORDER", "defaultServiceEndpoint");
        assert_eq!(
            (
                library_token(&border, "a", true).as_deref(),
                library_token(&border, "a", false)
            ),
            (Some("t"), None)
        );
        assert_eq!(
            library_token(&page("LIBRARY_SAVED", "defaultServiceEndpoint"), "a", false).as_deref(),
            Some("t")
        );

        let row = json!({ "musicResponsiveListItemRenderer": {
            "playlistItemData": { "videoId": "aaaaaaaaaaa" },
            "flexColumns": [
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Song", "navigationEndpoint": { "watchEndpoint": { "videoId": "aaaaaaaaaaa" } } }] } } },
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Artist" }] } } },
            ],
            "menu": menu("REMOVE_FROM_HISTORY", "defaultServiceEndpoint", "via"),
        }});
        let page = json!({ "contents": { "singleColumnBrowseResultsRenderer": { "tabs": [{ "tabRenderer": { "content": { "sectionListRenderer": {
            "contents": [{ "musicShelfRenderer": { "title": { "runs": [{ "text": "Today" }] }, "contents": [row] } }],
            "continuations": [{ "nextContinuationData": { "continuation": "c" } }],
        } } } }] } } });
        let (found, next) = parse_history(&page, "");
        assert_eq!(
            (
                found[0].song.title.as_str(),
                found[0].when.as_str(),
                found[0].token.as_deref()
            ),
            ("Song", "Today", Some("via"))
        );
        assert_eq!(next[0].0, "c");
    }

    #[test]
    fn versione_video() {
        let panel = |id: &str| json!({ "playlistPanelVideoRenderer": { "videoId": id, "title": { "runs": [{ "text": id }] } } });
        let response = json!({ "a": [{ "playlistPanelVideoWrapperRenderer": {
            "primaryRenderer": panel("audio"),
            "counterpart": [{ "counterpartRenderer": panel("video"), "segmentMap": { "segment": [
                { "primaryVideoStartTimeMilliseconds": "10000", "counterpartVideoStartTimeMilliseconds": "25000", "durationMilliseconds": "5000" },
                { "primaryVideoStartTimeMilliseconds": "0", "counterpartVideoStartTimeMilliseconds": "10000", "durationMilliseconds": "10000" },
            ] } }],
        } }] });
        let video = parse_counterpart(&response, "audio").unwrap();
        assert_eq!(
            (
                video.id.as_str(),
                video.position(3000),
                video.position(12_000),
                video.position(99_000)
            ),
            ("video", 13_000, 27_000, 30_000)
        );
        let audio = parse_counterpart(&response, "video").unwrap();
        assert_eq!(
            (
                audio.id.as_str(),
                audio.position(5000),
                audio.position(26_000)
            ),
            ("audio", 0, 11_000)
        );
        assert!(parse_counterpart(&response, "altro").is_none());
    }

    #[test]
    fn account_e_modifiche() {
        let response = json!({ "x": [{ "accountItem": {
            "accountName": { "simpleText": "Channel" }, "isSelected": true,
            "serviceEndpoint": { "selectActiveIdentityEndpoint": { "supportedTokens": [{ "pageIdToken": { "pageId": "12" } }] } },
        } }] });
        let found = &parse_accounts(&response)[0];
        assert_eq!(
            (
                found.name.as_str(),
                found.selected,
                found.page_id.as_deref()
            ),
            ("Channel", true, Some("12"))
        );
        assert_eq!(
            PlaylistEdit::Move("a".into(), None).action()["movedSetVideoIdSuccessor"],
            Value::Null
        );
        assert_eq!(
            (
                plain_playlist("VLPL1"),
                plain_playlist("MPSPPL1"),
                escape("è a.mp3").as_str()
            ),
            ("PL1", "PL1", "%C3%A8%20a.mp3")
        );
        let youtube = YouTube::new(crate::Locale::system(), None);
        assert!(matches!(
            youtube.vote("aaaaaaaaaaa", Vote::Like),
            Err(Error::SignedOut)
        ));
        assert!(signed_out(
            &json!({ "responseContext": { "serviceTrackingParams": [{ "params": [{ "key": "logged_in", "value": "0" }] }] } })
        ));
    }

    /// `cargo test -p kalulu-youtube dal_vivo_podcast -- --ignored --nocapture`
    #[test]
    #[ignore = "usa la rete"]
    fn dal_vivo_podcast() {
        let youtube = YouTube::new(crate::Locale::system(), None);
        for song in youtube
            .search_only("bohemian rhapsody queen", Filter::Songs)
            .unwrap()
            .items
            .iter()
            .take(1)
        {
            let other = youtube.other_version(song.song().unwrap()).unwrap();
            println!(
                "{} -> {:?}",
                song.id(),
                other.map(|o| (o.id, o.song.map(|s| (s.title, s.kind)), o.map))
            );
        }
        let groups = youtube.search("podcast storia barbero").unwrap();
        let podcast = groups
            .iter()
            .flat_map(|g| &g.items)
            .find(|i| matches!(i, Item::Podcast(_)));
        println!("{podcast:?}");
        if let Some(podcast) = podcast {
            let page = youtube.podcast(podcast.id()).unwrap();
            println!(
                "{:?} {} episodi, altri: {}",
                page.podcast,
                page.episodes.len(),
                page.next.is_some()
            );
            println!("{:?}", page.episodes.first());
            println!("{}", youtube.more_episodes(&page).unwrap().episodes.len());
        }
    }
}
