//! Il catalogo di YouTube Music: home, ricerca, album, artisti, playlist, code e radio.

use kalulu_lang::tr;
mod item;
pub(crate) mod json;

pub use item::*;

use crate::client::WEB_REMIX;
use crate::{Error, YouTube};
use json::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Una fila di elementi con il suo titolo.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Section {
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub thumbnail: Option<String>,
    pub items: Vec<Item>,
    /// La pagina di "Mostra tutto".
    pub browse_id: Option<String>,
    pub params: Option<String>,
    /// La pagina del nome nel titolo, come l'artista di "Simili a…".
    pub title_browse_id: Option<String>,
    /// Elenco verticale invece di una fila.
    pub is_list: bool,
    /// Fila di righe da brano invece che di copertine.
    pub is_grid: bool,
    pub rows: Option<u32>,
    pub personal: bool,
    pub next: Option<String>,
}

/// Un filtro in cima alla home ("Relax", "Allenamento"…).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chip {
    pub title: String,
    pub browse_id: Option<String>,
    pub params: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Page {
    pub title: Option<String>,
    pub chips: Vec<Chip>,
    pub sections: Vec<Section>,
    pub next: Option<String>,
    /// Il visitatore a cui è legato `next`.
    pub visitor: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Filter {
    Songs,
    Videos,
    Albums,
    Artists,
    Playlists,
    CommunityPlaylists,
    Podcasts,
    Episodes,
    Profiles,
}

impl Filter {
    fn params(self) -> &'static str {
        match self {
            Filter::Songs => "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D",
            Filter::Videos => "EgWKAQIQAWoKEAkQChAFEAMQBA%3D%3D",
            Filter::Albums => "EgWKAQIYAWoKEAkQChAFEAMQBA%3D%3D",
            Filter::Artists => "EgWKAQIgAWoKEAkQChAFEAMQBA%3D%3D",
            Filter::Playlists => "EgeKAQQoADgBagwQDhAKEAMQBRAJEAQ%3D",
            Filter::CommunityPlaylists => "EgeKAQQoAEABagoQAxAEEAoQCRAF",
            Filter::Podcasts => "EgWKAQJQAWoKEAkQChAFEAMQBA%3D%3D",
            Filter::Episodes => "EgWKAQJIAWoKEAkQChAFEAMQBA%3D%3D",
            Filter::Profiles => "EgWKAQJYAWoSEAUQCRADEAQQEBAVEAoQDhAR",
        }
    }
}

/// Un gruppo dei risultati di ricerca. `None` è il risultato migliore con quello che lo riguarda.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub kind: Option<Filter>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Items {
    pub items: Vec<Item>,
    pub next: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Suggestions {
    pub queries: Vec<String>,
    pub items: Vec<Item>,
}

/// Una coda generata da YouTube.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Radio {
    pub songs: Vec<Song>,
    pub chips: Vec<RadioChip>,
    pub next: Option<String>,
}

/// Una variante della radio ("Scopri", "Popolari"…).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RadioChip {
    pub title: String,
    pub playlist_id: String,
    pub params: Option<String>,
    pub selected: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AlbumPage {
    pub album: Album,
    pub description: Option<String>,
    pub songs: Vec<Song>,
    pub next: Option<String>,
    pub other_versions: Vec<Album>,
    pub more_from_artist: Vec<Album>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ArtistPage {
    pub id: String,
    pub name: String,
    pub thumbnail: Option<String>,
    pub banner: Option<String>,
    pub description: Option<String>,
    pub subscribers: Option<String>,
    pub monthly_listeners: Option<String>,
    pub subscribed: bool,
    pub radio: Option<RadioChip>,
    pub latest: Option<Album>,
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PlaylistPage {
    pub playlist: Playlist,
    pub songs: Vec<Song>,
    pub suggestions: Vec<Song>,
    pub next: Option<String>,
}

/// Le schede sotto il brano in ascolto.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SongTabs {
    pub lyrics: Option<String>,
    pub related: Option<String>,
}

pub const MAX_PAGES: usize = 50;

impl YouTube {
    pub(crate) fn browse(
        &self,
        id: &str,
        params: Option<&str>,
        login: bool,
    ) -> Result<Value, Error> {
        let mut body = json!({ "browseId": id });
        if let Some(params) = params {
            body["params"] = params.into();
        }
        self.session.post(&WEB_REMIX, "browse", body, login)
    }

    pub(crate) fn browse_next(&self, token: &str) -> Result<Value, Error> {
        self.session
            .post(&WEB_REMIX, "browse", json!({ "continuation": token }), true)
    }

    /// La home. Con `params` è quella di un filtro.
    pub fn home(&self, params: Option<&str>) -> Result<Page, Error> {
        let response = self.browse("FEmusic_home", params, true)?;
        let mut page = parse_page(&response);
        page.sections
            .iter_mut()
            .for_each(|s| s.personal = s.is_list);
        Ok(page)
    }

    /// Una pagina qualsiasi: novità, classifiche, umori e generi, "Mostra tutto"…
    pub fn page(&self, id: &str, params: Option<&str>) -> Result<Page, Error> {
        let login = ["FEmusic_library", "FEmusic_moods_and_genres"]
            .iter()
            .any(|p| id.starts_with(p))
            || matches!(id, "VLSE" | "VLRDPN");
        Ok(parse_page(&self.browse(id, params, login)?))
    }

    /// Le sezioni che vengono dopo una pagina. Vuota se era l'ultima.
    pub fn more_sections(&self, page: &Page) -> Result<Page, Error> {
        let Some(token) = &page.next else {
            return Ok(Page::default());
        };
        let body = json!({ "continuation": token });
        let response =
            self.session
                .post_as(&WEB_REMIX, "browse", body, true, page.visitor.as_deref())?;
        Ok(Page {
            visitor: page.visitor.clone(),
            ..parse_page(&response)
        })
    }

    /// Gli elementi che vengono dopo in una sezione, un album o una playlist.
    pub fn more_items(&self, token: &str) -> Result<Items, Error> {
        Ok(parse_more(&self.browse_next(token)?))
    }

    pub fn search(&self, query: &str) -> Result<Vec<Group>, Error> {
        let response = self
            .session
            .post(&WEB_REMIX, "search", json!({ "query": query }), false)?;
        let mut groups = parse_search(&response);
        // Il brano migliore arriva senza album: lo si chiede a parte, senza far fallire la ricerca.
        if let Some(Item::Song(song)) = groups
            .first_mut()
            .filter(|g| g.kind.is_none())
            .and_then(|g| g.items.first_mut())
            && song.album.is_none()
            && !song.is_video()
        {
            song.album = self.album_of(&song.id).ok().flatten();
        }
        Ok(groups)
    }

    pub fn search_only(&self, query: &str, filter: Filter) -> Result<Items, Error> {
        let body = json!({ "query": query, "params": filter.params() });
        Ok(parse_search_only(
            &self.session.post(&WEB_REMIX, "search", body, false)?,
            filter,
        ))
    }

    pub fn search_more(&self, token: &str, filter: Filter) -> Result<Items, Error> {
        let response = self.session.post(
            &WEB_REMIX,
            "search",
            json!({ "continuation": token }),
            false,
        )?;
        Ok(parse_search_only(&response, filter))
    }

    pub fn suggestions(&self, query: &str) -> Result<Suggestions, Error> {
        let response = self.session.post(
            &WEB_REMIX,
            "music/get_search_suggestions",
            json!({ "input": query }),
            false,
        )?;
        Ok(parse_suggestions(&response))
    }

    fn next(&self, body: Value) -> Result<Value, Error> {
        let mut body = body;
        body["contentCheckOk"] = true.into();
        body["racyCheckOk"] = true.into();
        body["isAudioOnly"] = true.into();
        self.session.post(&WEB_REMIX, "next", body, true)
    }

    /// La radio di un brano. `classic` segue i consigli di YouTube sul singolo brano invece del mix.
    pub fn radio(&self, video_id: &str, classic: bool) -> Result<Radio, Error> {
        let mix = format!("RDAMVM{video_id}");
        if !classic {
            return self.queue(Some(video_id), Some(&mix), None);
        }
        let first = self.queue(Some(video_id), None, None)?;
        let alone = |r: &Radio| r.next.is_none() && r.songs.iter().all(|s| s.id == video_id);
        if first.songs.is_empty() || !alone(&first) {
            return Ok(first);
        }
        Ok(match self.queue(Some(video_id), Some(&mix), None) {
            Ok(mut radio) if !alone(&radio) => {
                if !radio.songs.iter().any(|s| s.id == video_id) {
                    radio.songs.insert(0, first.songs[0].clone());
                }
                radio
            }
            _ => first,
        })
    }

    /// Una coda da un brano, da una playlist o da tutti e due.
    pub fn queue(
        &self,
        video: Option<&str>,
        playlist: Option<&str>,
        params: Option<&str>,
    ) -> Result<Radio, Error> {
        let mut body = json!({});
        for (key, value) in [
            ("videoId", video),
            ("playlistId", playlist),
            ("params", params),
        ] {
            if let Some(value) = value {
                body[key] = value.into();
            }
        }
        Ok(parse_radio(&self.next(body)?))
    }

    pub fn radio_more(&self, token: &str) -> Result<Radio, Error> {
        Ok(parse_radio(&self.next(json!({ "continuation": token }))?))
    }

    /// I dati aggiornati di alcuni brani, nell'ordine di YouTube.
    pub fn songs(&self, ids: &[&str]) -> Result<Vec<Song>, Error> {
        let mut songs = Vec::new();
        for ids in ids.chunks(50) {
            let response = self.session.post(
                &WEB_REMIX,
                "music/get_queue",
                json!({ "videoIds": ids }),
                true,
            )?;
            songs.extend(
                list(&response["queueDatas"])
                    .iter()
                    .filter_map(|d| queue_song(&d["content"])),
            );
        }
        songs.retain(|s| ids.contains(&s.id.as_str()) && !s.title.trim().is_empty());
        Ok(songs)
    }

    /// L'album di un brano, che molte righe non dicono.
    pub fn album_of(&self, video_id: &str) -> Result<Option<AlbumRef>, Error> {
        let radio = self.queue(Some(video_id), None, None)?;
        let album = radio
            .songs
            .into_iter()
            .next()
            .filter(|s| s.id == video_id)
            .and_then(|s| s.album);
        Ok(album.filter(|a| a.id.as_deref().is_some_and(is_album_id)))
    }

    /// Dove stanno testo e consigli di un brano.
    pub fn song_tabs(&self, video_id: &str) -> Result<SongTabs, Error> {
        let response = self.next(json!({ "videoId": video_id }))?;
        let find = |kind: &str| {
            let tabs = list(&watch_next(&response)["tabs"])
                .iter()
                .map(|t| &t["tabRenderer"]["endpoint"]);
            tabs.filter(|e| page_type(e) == kind)
                .find_map(browse_id)
                .map(String::from)
        };
        Ok(SongTabs {
            lyrics: find("MUSIC_PAGE_TYPE_TRACK_LYRICS"),
            related: find("MUSIC_PAGE_TYPE_TRACK_RELATED"),
        })
    }

    /// Il testo di un brano da YouTube, senza tempi.
    pub fn lyrics(&self, video_id: &str) -> Result<Option<String>, Error> {
        let Some(id) = self.song_tabs(video_id)?.lyrics else {
            return Ok(None);
        };
        let response = self.browse(&id, None, false)?;
        Ok(find(&response, "musicDescriptionShelfRenderer").and_then(|s| text(&s["description"])))
    }

    /// Solo l'anno di un album, senza chiederne i brani.
    pub fn album_year(&self, id: &str) -> Result<Option<i32>, Error> {
        let page = parse_album(&self.browse(id, None, true)?, id);
        Ok(page.and_then(|p| p.album.year?.parse().ok()))
    }

    pub fn album(&self, id: &str) -> Result<AlbumPage, Error> {
        let response = self.browse(id, None, true)?;
        let mut page = parse_album(&response, id)
            .ok_or_else(|| Error::Unexpected(tr("album not found").into()))?;
        // I brani completi stanno nella playlist dell'album.
        let playlist = page
            .album
            .playlist_id
            .clone()
            .filter(|_| !id.starts_with("FEmusic_library_privately_owned"));
        if let Some(tracks) = playlist
            .and_then(|p| self.playlist(&p).ok())
            .filter(|p| !p.songs.is_empty())
        {
            page.songs = tracks.songs;
            page.next = tracks.next;
        }
        complete_album_songs(&page.album, &mut page.songs);
        Ok(page)
    }

    pub fn artist(&self, id: &str) -> Result<ArtistPage, Error> {
        Ok(parse_artist(&self.browse(id, None, true)?, id))
    }

    pub fn playlist(&self, id: &str) -> Result<PlaylistPage, Error> {
        let browse = playlist_browse_id(id);
        let page = parse_playlist(&self.browse(&browse, None, true)?, id);
        page.ok_or_else(|| Error::Unexpected(tr("playlist not found").into()))
    }

    /// Tutti i brani di una playlist, pagina dopo pagina. `seen` riceve ogni pagina e può fermare tutto.
    pub fn playlist_songs(
        &self,
        id: &str,
        mut seen: impl FnMut(&[Song]) -> bool,
    ) -> Result<Vec<Song>, Error> {
        let page = self.playlist(id)?;
        let (mut songs, mut next) = (page.songs, page.next);
        let mut tokens = Vec::new();
        let mut go = seen(&songs);
        while let Some(token) = next
            .take()
            .filter(|t| go && tokens.len() < MAX_PAGES && !tokens.contains(t))
        {
            let more = self.more_items(&token)?;
            let new: Vec<Song> = more.items.into_iter().filter_map(into_song).collect();
            go = seen(&new);
            songs.extend(new);
            tokens.push(token);
            next = more.next;
        }
        Ok(songs)
    }
}

pub(crate) fn into_song(item: Item) -> Option<Song> {
    match item {
        Item::Song(s) | Item::Episode(s) => Some(s),
        _ => None,
    }
}

pub fn playlist_browse_id(id: &str) -> String {
    let ready = ["FEmusic_library_", "VL", "LM:", "MPSP"]
        .iter()
        .any(|p| id.starts_with(p));
    if ready { id.into() } else { format!("VL{id}") }
}

/// I contenitori di sezioni di una risposta: colonna principale, laterale o pagina successiva.
pub(crate) fn section_lists(response: &Value) -> Vec<&Value> {
    let contents = &response["contents"];
    let mut lists = Vec::new();
    for columns in [
        "singleColumnBrowseResultsRenderer",
        "twoColumnBrowseResultsRenderer",
        "tabbedSearchResultsRenderer",
    ] {
        let tabs = list(&contents[columns]["tabs"]);
        let tab = tabs
            .iter()
            .find(|t| t["tabRenderer"]["selected"] == true)
            .or(tabs.first());
        lists.extend(tab.map(|t| &t["tabRenderer"]["content"]["sectionListRenderer"]));
    }
    lists.push(
        &contents["twoColumnBrowseResultsRenderer"]["secondaryContents"]["sectionListRenderer"],
    );
    lists.push(&contents["sectionListRenderer"]);
    lists.push(&response["continuationContents"]["sectionListContinuation"]);
    lists.retain(|l| l.is_object());
    lists
}

/// Le sezioni una per una, aprendo quelle annidate.
pub(crate) fn flat_sections<'a>(lists: &[&'a Value]) -> Vec<&'a Value> {
    let mut out = Vec::new();
    for section in lists.iter().flat_map(|l| list(&l["contents"])) {
        match &section["itemSectionRenderer"]["contents"] {
            Value::Array(inner) => out.extend(inner),
            _ => out.push(section),
        }
    }
    out
}

const SHELVES: [&str; 7] = [
    "musicShelfRenderer",
    "musicPlaylistShelfRenderer",
    "musicCarouselShelfRenderer",
    "musicImmersiveCarouselShelfRenderer",
    "gridRenderer",
    "musicCategoryListRenderer",
    "musicCardShelfRenderer",
];

pub(crate) fn shelf(section: &Value) -> Option<(&'static str, &Value)> {
    SHELVES
        .iter()
        .map(|k| (*k, &section[*k]))
        .find(|(_, v)| v.is_object())
}

pub(crate) fn shelf_items(shelf: &Value) -> &[Value] {
    let contents = list(&shelf["contents"]);
    if contents.is_empty() {
        list(&shelf["items"])
    } else {
        contents
    }
}

fn parse_section(section: &Value) -> Option<Section> {
    let (kind, shelf) = shelf(section)?;
    let header = &shelf["header"];
    let header = [
        "musicCarouselShelfBasicHeaderRenderer",
        "musicImmersiveCarouselShelfBasicHeaderRenderer",
        "musicImmersiveCarouselShelfHeaderRenderer",
        "gridHeaderRenderer",
        "musicCardShelfHeaderBasicRenderer",
    ]
    .iter()
    .map(|k| &header[*k])
    .find(|h| h.is_object())
    .unwrap_or(&Value::Null);
    let mut items: Vec<Item> = shelf_items(shelf).iter().filter_map(item).collect();
    let title_link = &header["title"]["runs"][0]["navigationEndpoint"];
    let mut endpoint = [
        &header["moreContentButton"]["buttonRenderer"]["navigationEndpoint"],
        &shelf["title"]["runs"][0]["navigationEndpoint"],
        title_link,
        &header["callToActionButton"]["buttonRenderer"]["navigationEndpoint"],
        &shelf["bottomEndpoint"],
    ]
    .into_iter()
    .find(|e| browse_id(e).is_some())
    .unwrap_or(&Value::Null);
    let mut title = text(&shelf["title"]).or_else(|| text(&header["title"]));
    if kind == "musicCardShelfRenderer" {
        endpoint = if shelf["onTap"].is_object() {
            &shelf["onTap"]
        } else {
            endpoint
        };
        title = text(&header["title"]);
        items.splice(0..0, card_item(shelf));
    }
    if items.is_empty() {
        return None;
    }
    // Il numero di righe arriva come testo o come numero.
    let rows = &shelf["numItemsPerColumn"];
    let is_list = matches!(kind, "musicShelfRenderer" | "musicPlaylistShelfRenderer");
    Some(Section {
        title: title.filter(|t| !t.trim().is_empty()),
        subtitle: text(&header["strapline"]),
        thumbnail: thumbnail(header),
        browse_id: browse_id(endpoint).map(Into::into),
        params: browse_params(endpoint).map(Into::into),
        title_browse_id: browse_id(title_link).map(Into::into),
        rows: rows
            .as_str()
            .and_then(|r| r.parse().ok())
            .or(rows.as_u64().map(|r| r as u32))
            .filter(|r| *r > 0),
        next: shelf_next(shelf),
        personal: false,
        is_grid: !is_list
            && shelf_items(shelf)
                .iter()
                .any(|v| v.get("musicResponsiveListItemRenderer").is_some()),
        is_list,
        items,
    })
}

pub(crate) fn shelf_next(shelf: &Value) -> Option<String> {
    continuation(&shelf["continuations"]).or_else(|| {
        shelf_items(shelf)
            .last()
            .and_then(|v| continuation(&v["continuationItemRenderer"]))
    })
}

/// Il risultato grande in cima: la riga è sparsa nella scheda.
fn card_item(card: &Value) -> Option<Item> {
    let mut row = json!({});
    for key in ["title", "thumbnail", "subtitle", "badges", "subtitleBadges"] {
        if !card[key].is_null() {
            row[key] = card[key].clone();
        }
    }
    let tap = if card["onTap"].is_object() {
        &card["onTap"]
    } else {
        &card["title"]["runs"][0]["navigationEndpoint"]
    };
    row["navigationEndpoint"] = tap.clone();
    if find(tap, "watchEndpoint").is_some() {
        // La prima parola è il tipo ("Brano • Artista"): non è un artista, in nessuna lingua.
        let all = runs(&card["subtitle"]);
        let separator = all
            .iter()
            .position(|r| r["text"].as_str().is_some_and(|t| t.contains('•')));
        let head = &all[..separator.map_or(all.len(), |i| i + 1)];
        if !head.is_empty() && head.iter().all(|r| r["navigationEndpoint"].is_null()) {
            let mut kept = Vec::new();
            if let Some(i) = separator {
                let rest = all[i]["text"]
                    .as_str()
                    .and_then(|t| t.split_once('•'))
                    .map(|(_, r)| r.trim())
                    .unwrap_or_default();
                if !rest.is_empty() {
                    kept.push(json!({ "text": rest }));
                }
                kept.extend_from_slice(&all[i + 1..]);
            }
            row["subtitle"] = json!({ "runs": kept });
        }
    }
    item(&row)
}

pub(crate) fn header(response: &Value) -> &Value {
    let header = &response["header"];
    let editable = &header["musicEditablePlaylistDetailHeaderRenderer"]["header"];
    let tab = &response["contents"]["twoColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]
        ["sectionListRenderer"];
    let tab_header = &tab["contents"][0];
    let nested = &tab_header["musicEditablePlaylistDetailHeaderRenderer"]["header"];
    let places = [header, editable, tab_header, nested];
    let kinds = [
        "musicImmersiveHeaderRenderer",
        "musicVisualHeaderRenderer",
        "musicDetailHeaderRenderer",
        "musicResponsiveHeaderRenderer",
        "musicHeaderRenderer",
    ];
    places
        .iter()
        .flat_map(|p| kinds.iter().map(|k| &p[*k]))
        .find(|h| h.is_object())
        .unwrap_or(&Value::Null)
}

fn parse_page(response: &Value) -> Page {
    let lists = section_lists(response);
    let chip = |v: &Value| {
        let chip = &v["chipCloudChipRenderer"];
        let endpoint = &chip["navigationEndpoint"];
        Some(Chip {
            title: text(&chip["text"])?,
            browse_id: browse_id(endpoint).map(Into::into),
            params: browse_params(endpoint).map(Into::into),
        })
    };
    let mut chips: Vec<Chip> = lists
        .iter()
        .flat_map(|l| list(&l["header"]["chipCloudRenderer"]["chips"]))
        .filter_map(chip)
        .collect();
    let mut sections = Vec::new();
    for section in flat_sections(&lists) {
        let Some(parsed) = parse_section(section) else {
            continue;
        };
        if section["musicCategoryListRenderer"].is_object() {
            chips.extend(parsed.items.into_iter().filter_map(|i| match i {
                Item::Link(l) => Some(Chip {
                    title: l.title,
                    browse_id: Some(l.id),
                    params: l.params,
                }),
                _ => None,
            }));
        } else {
            sections.push(parsed);
        }
    }
    let mut seen = std::collections::HashSet::new();
    chips.retain(|c| seen.insert((c.title.clone(), c.params.clone())));
    let next = lists.iter().find_map(|l| continuation(&l["continuations"]));
    let title = text(&header(response)["title"])
        .or_else(|| text(&response["microformat"]["microformatDataRenderer"]["title"]));
    let visitor = str_of(&response["responseContext"], "visitorData").map(Into::into);
    Page {
        title,
        chips,
        sections,
        next,
        visitor,
    }
}

/// La pagina dopo di un elenco, in una delle tante forme che usa YouTube.
pub(crate) fn parse_more(response: &Value) -> Items {
    let mut out = Items::default();
    let contents = &response["continuationContents"];
    for key in [
        "musicShelfContinuation",
        "musicPlaylistShelfContinuation",
        "gridContinuation",
    ] {
        let shelf = &contents[key];
        out.items.extend(shelf_items(shelf).iter().filter_map(item));
        out.next = out.next.or_else(|| shelf_next(shelf));
    }
    for section in flat_sections(&section_lists(response)) {
        match shelf(section) {
            Some((_, shelf)) => {
                out.items.extend(shelf_items(shelf).iter().filter_map(item));
                out.next = out.next.or_else(|| shelf_next(shelf));
            }
            None => out.items.extend(item(section)),
        }
    }
    for key in [
        "onResponseReceivedActions",
        "onResponseReceivedCommands",
        "onResponseReceivedEndpoints",
    ] {
        for action in list(&response[key]) {
            for kind in [
                "appendContinuationItemsAction",
                "reloadContinuationItemsCommand",
                "appendContinuationItemsCommand",
            ] {
                let rows = list(&action[kind]["continuationItems"]);
                out.items.extend(rows.iter().filter_map(item));
                out.next = out.next.or_else(|| {
                    rows.last()
                        .and_then(|v| continuation(&v["continuationItemRenderer"]))
                });
            }
        }
    }
    out
}

fn kind_of(item: &Item) -> Option<Filter> {
    Some(match item {
        Item::Song(s) if s.is_podcast() => Filter::Episodes,
        Item::Song(s) if s.is_video() => Filter::Videos,
        Item::Song(_) => Filter::Songs,
        Item::Album(_) => Filter::Albums,
        Item::Artist(a) if a.is_profile => return None,
        Item::Artist(_) => Filter::Artists,
        Item::Playlist(_) => Filter::Playlists,
        Item::Podcast(_) => Filter::Podcasts,
        Item::Episode(_) => Filter::Episodes,
        Item::Link(_) => return None,
    })
}

/// I risultati misti, raggruppati per tipo. Il tipo si vede dalla riga, non dal titolo, che cambia con la lingua.
fn parse_search(response: &Value) -> Vec<Group> {
    let mut top = Vec::new();
    let mut rest = Vec::new();
    for section in flat_sections(&section_lists(response)) {
        match shelf(section) {
            Some(("musicCardShelfRenderer", card)) => {
                let best = card_item(card);
                let related = shelf_items(card).iter().filter_map(item).map(|mut i| {
                    if let (Item::Song(song), Some(Item::Artist(artist))) = (&mut i, &best)
                        && song.artists.is_empty()
                    {
                        song.artists.push(ArtistRef {
                            id: Some(artist.id.clone()),
                            name: artist.title.clone(),
                        });
                    }
                    i
                });
                let related: Vec<Item> = related.collect();
                top.extend(best);
                top.extend(related);
            }
            Some((_, shelf)) => rest.extend(shelf_items(shelf).iter().filter_map(item)),
            None => rest.extend(item(section)),
        }
    }
    let mut groups = vec![Group {
        kind: None,
        items: top,
    }];
    let order = [
        Filter::Songs,
        Filter::Videos,
        Filter::Albums,
        Filter::Artists,
        Filter::Playlists,
        Filter::Podcasts,
        Filter::Episodes,
    ];
    groups.extend(order.map(|kind| Group {
        kind: Some(kind),
        items: Vec::new(),
    }));
    for item in rest {
        if let Some(kind) = kind_of(&item)
            && let Some(group) = groups.iter_mut().find(|g| g.kind == Some(kind))
        {
            group.items.push(item);
        }
    }
    groups.iter_mut().for_each(|g| distinct(&mut g.items));
    groups.retain(|g| !g.items.is_empty());
    groups
}

fn distinct(items: &mut Vec<Item>) {
    let mut seen = std::collections::HashSet::new();
    items.retain(|i| seen.insert(i.id().to_owned()));
}

fn parse_search_only(response: &Value, filter: Filter) -> Items {
    let mut out = parse_more(response);
    if out.items.is_empty()
        || matches!(
            filter,
            Filter::Podcasts | Filter::Episodes | Filter::Profiles
        )
    {
        fn nested(v: &Value, out: &mut Vec<Item>) {
            match v {
                Value::Object(o) => {
                    if o.keys().any(|k| k.ends_with("Renderer")) {
                        out.extend(item(v));
                    }
                    o.values().for_each(|v| nested(v, out));
                }
                Value::Array(a) => a.iter().for_each(|v| nested(v, out)),
                _ => {}
            }
        }
        nested(response, &mut out.items);
    }
    if filter == Filter::Episodes {
        out.items.retain(Item::is_podcast);
    }
    distinct(&mut out.items);
    out
}

fn parse_suggestions(response: &Value) -> Suggestions {
    let rows =
        |i: usize| list(&response["contents"][i]["searchSuggestionsSectionRenderer"]["contents"]);
    let queries = rows(0)
        .iter()
        .filter_map(|r| text(&r["searchSuggestionRenderer"]["suggestion"]))
        .collect();
    Suggestions {
        queries,
        items: rows(1).iter().filter_map(item).collect(),
    }
}

pub(crate) fn watch_next(response: &Value) -> &Value {
    &response["contents"]["singleColumnMusicWatchNextResultsRenderer"]["tabbedRenderer"]["watchNextTabbedResultsRenderer"]
}

fn parse_radio(response: &Value) -> Radio {
    let queue = &watch_next(response)["tabs"][0]["tabRenderer"]["content"]["musicQueueRenderer"];
    let mut panel = &queue["content"]["playlistPanelRenderer"];
    if panel.is_null() {
        panel = &response["continuationContents"]["playlistPanelContinuation"];
    }
    let rows = list(&panel["contents"]);
    let radio_next = list(&panel["continuations"])
        .iter()
        .find_map(|c| str_of(&c["nextRadioContinuationData"], "continuation"));
    let chip = |v: &Value| {
        let chip = &v["chipCloudChipRenderer"];
        let watch = &chip["navigationEndpoint"]["queueUpdateCommand"]["fetchContentsCommand"]["watchEndpoint"];
        Some(RadioChip {
            title: text(&chip["text"])?,
            playlist_id: str_of(watch, "playlistId")?.into(),
            params: str_of(watch, "params").map(Into::into),
            selected: chip["isSelected"] == true,
        })
    };
    Radio {
        songs: rows.iter().filter_map(queue_song).collect(),
        chips: list(&queue["subHeaderChipCloud"]["chipCloudRenderer"]["chips"])
            .iter()
            .filter_map(chip)
            .collect(),
        next: radio_next
            .map(Into::into)
            .or_else(|| continuation(&panel["continuations"]))
            .or_else(|| {
                rows.last()
                    .and_then(|v| continuation(&v["continuationItemRenderer"]))
            }),
    }
}

fn parse_album(response: &Value, id: &str) -> Option<AlbumPage> {
    let header = header(response);
    let canonical = response["microformat"]["microformatDataRenderer"]["urlCanonical"]
        .as_str()
        .unwrap_or_default();
    let from_url = canonical
        .split(['?', '&', '#'])
        .find_map(|p| p.strip_prefix("list="))
        .filter(|p| !p.is_empty());
    let playlist_id = from_url
        .or_else(|| find(header, "watchPlaylistEndpoint").and_then(|w| str_of(w, "playlistId")));
    if playlist_id.is_none() && !id.starts_with("FEmusic_library_privately_owned_release") {
        return None;
    }
    let subtitle = runs(&header["subtitle"]);
    let is_artist =
        |id: &str| id.starts_with("UC") || id.starts_with("FEmusic_library_privately_owned_artist");
    let artist = |run: &Value| {
        let name = run["text"].as_str()?.trim();
        let id = browse_id(&run["navigationEndpoint"]);
        let real = !matches!(name, "" | "•" | "&" | ",") && id.is_none_or(is_artist);
        real.then(|| ArtistRef {
            id: id.map(Into::into),
            name: name.into(),
        })
    };
    let strapline = runs(&header["straplineTextOne"]);
    let artists: Vec<ArtistRef> = if strapline.is_empty() {
        let linked = subtitle
            .iter()
            .find(|r| browse_id(&r["navigationEndpoint"]).is_some_and(is_artist));
        linked
            .or(subtitle.get(2))
            .and_then(artist)
            .into_iter()
            .collect()
    } else {
        // I nomi stanno nei posti pari, i separatori in quelli dispari.
        strapline.iter().step_by(2).filter_map(artist).collect()
    };
    let album = Album {
        id: id.into(),
        title: text(&header["title"]).unwrap_or_default(),
        thumbnail: thumbnail(header),
        artists,
        year: subtitle
            .last()
            .and_then(|r| r["text"].as_str())
            .map(|y| y.trim().into()),
        kind: subtitle
            .first()
            .filter(|_| subtitle.len() > 1)
            .and_then(|r| r["text"].as_str())
            .map(Into::into),
        playlist_id: playlist_id.map(Into::into),
        song_count: text(&header["secondSubtitle"]).and_then(|t| count(&t)),
        ..Default::default()
    };
    let mut page = AlbumPage {
        album,
        description: text_with_links(
            &header["description"]["musicDescriptionShelfRenderer"]["description"],
        ),
        ..Default::default()
    };
    for section in flat_sections(&section_lists(response)) {
        let Some((kind, shelf)) = shelf(section) else {
            continue;
        };
        let items = shelf_items(shelf).iter().filter_map(item);
        if kind != "musicCarouselShelfRenderer" {
            page.songs.extend(items.filter_map(into_song));
            continue;
        }
        let albums = items.filter_map(|i| match i {
            Item::Album(a) => Some(a),
            _ => None,
        });
        match shelf["itemSize"].as_str() {
            Some("COLLECTION_STYLE_ITEM_SIZE_MEDIUM") => page.other_versions.extend(albums),
            Some("COLLECTION_STYLE_ITEM_SIZE_SMALL") => page.more_from_artist.extend(albums),
            _ => {}
        }
    }
    Some(page)
}

/// Copertina, artisti e album mancano spesso nelle righe di un album.
pub fn complete_album_songs(album: &Album, songs: &mut [Song]) {
    for song in songs {
        song.album = Some(AlbumRef {
            id: Some(album.id.clone()),
            name: album.title.clone(),
        });
        if song.artists.is_empty() {
            song.artists.clone_from(&album.artists);
        }
        if song.thumbnail.is_none() {
            song.thumbnail.clone_from(&album.thumbnail);
        }
    }
}

fn parse_artist(response: &Value, id: &str) -> ArtistPage {
    let header = header(response);
    let button = &header["subscriptionButton"]["subscribeButtonRenderer"];
    let mut sections: Vec<Section> = flat_sections(&section_lists(response))
        .into_iter()
        .filter_map(parse_section)
        .filter(|s| s.title.is_some())
        .collect();
    let name = text(&header["title"])
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| {
            let items = sections.iter().flat_map(|s| &s.items);
            let credited = items
                .filter_map(|i| i.song())
                .flat_map(|s| &s.artists)
                .find(|a| a.id.as_deref() == Some(id));
            credited.map(|a| a.name.clone()).unwrap_or_default()
        });
    let mut albums: Vec<Album> = Vec::new();
    for item in sections.iter_mut().flat_map(|s| &mut s.items) {
        if let Item::Album(album) = item {
            if album.artists.is_empty() && !name.is_empty() {
                album.artists.push(ArtistRef {
                    id: Some(id.into()),
                    name: name.clone(),
                });
            }
            if album
                .artists
                .iter()
                .any(|a| a.id.as_deref() == Some(id) || a.name == name)
            {
                albums.push(album.clone());
            }
        }
    }
    // Il più recente; a pari anno il primo, che YouTube mette già in ordine.
    let year = |a: &Album| a.year.as_ref().and_then(|y| y.parse::<u32>().ok());
    let latest = albums.into_iter().rev().max_by_key(year);
    let radio = &header["startRadioButton"]["buttonRenderer"];
    let watch = [
        &radio["navigationEndpoint"]["watchEndpoint"],
        &radio["navigationEndpoint"]["watchPlaylistEndpoint"],
    ];
    let radio_id = watch
        .iter()
        .find_map(|w| str_of(w, "playlistId"))
        .filter(|_| radio["isDisabled"] != true);
    let avatar = ["foregroundThumbnail", "thumbnail"]
        .iter()
        .find_map(|k| thumbnail(&json!({ "thumbnail": header[*k] })));
    ArtistPage {
        id: id.into(),
        thumbnail: avatar,
        banner: thumbnail(header),
        description: text_with_links(&header["description"]),
        subscribers: text(&button["subscriberCountText"])
            .or_else(|| text(&button["longSubscriberCountText"]))
            .map(|t| audience(&t)),
        monthly_listeners: text(&header["monthlyListenerCount"]).map(|t| audience(&t)),
        subscribed: button["subscribed"] == true,
        radio: radio_id.map(|p| RadioChip {
            playlist_id: p.into(),
            params: watch
                .iter()
                .find_map(|w| str_of(w, "params"))
                .map(Into::into),
            ..Default::default()
        }),
        latest,
        sections,
        name,
    }
}

/// Solo il numero di "1,2 Mln di ascoltatori mensili".
fn audience(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let Some(start) = words
        .iter()
        .position(|w| w.starts_with(|c: char| c.is_numeric()))
    else {
        return text.trim().into();
    };
    let unit = words.get(start + 1).filter(|w| {
        matches!(
            w.trim_end_matches('.'),
            "Mln" | "Mrd" | "Mio" | "mil" | "mila" | "M" | "K" | "k"
        )
    });
    unit.map_or_else(
        || words[start].into(),
        |unit| format!("{} {unit}", words[start]),
    )
}

fn parse_playlist(response: &Value, id: &str) -> Option<PlaylistPage> {
    let header = header(response);
    let microformat = &response["microformat"]["microformatDataRenderer"];
    let mut page = PlaylistPage::default();
    for section in flat_sections(&section_lists(response)) {
        let Some((kind, shelf)) = shelf(section) else {
            continue;
        };
        let items = shelf_items(shelf)
            .iter()
            .filter_map(item)
            .filter_map(into_song);
        let is_suggestion = kind != "musicPlaylistShelfRenderer"
            && find(&shelf["continuations"], "reloadContinuationData").is_some();
        if is_suggestion {
            page.suggestions.extend(items);
        } else if kind != "musicCarouselShelfRenderer" && kind != "musicCardShelfRenderer" {
            page.songs.extend(items);
            page.next = page.next.or_else(|| shelf_next(shelf));
        }
    }
    // Alcune playlist mettono il codice della pagina dopo nel contenitore.
    page.next = page.next.or_else(|| {
        section_lists(response)
            .iter()
            .find_map(|l| continuation(&l["continuations"]))
    });
    let title = text(&header["title"]).or_else(|| text(&microformat["title"]));
    if title.is_none() && page.songs.is_empty() && page.next.is_none() {
        return None;
    }
    let facepile = &header["facepile"]["avatarStackViewModel"];
    let owner = text(&facepile["text"])
        .or_else(|| text(&header["straplineTextOne"]))
        .or_else(|| {
            runs(&header["subtitle"])
                .iter()
                .find(|r| browse_id(&r["navigationEndpoint"]).is_some())
                .and_then(|r| text(&r["text"]))
        });
    let owner_id = [facepile, &header["straplineTextOne"], &header["subtitle"]]
        .iter()
        .find_map(|v| find(v, "browseEndpoint").and_then(|e| str_of(e, "browseId")))
        .map(Into::into);
    let facts = text(&header["secondSubtitle"]).unwrap_or_default();
    let facts: Vec<String> = facts
        .split(['•', '·'])
        .map(|p| p.trim().to_owned())
        .filter(|p| !p.is_empty())
        .collect();
    // In ordine: visualizzazioni, brani, durata; le prime possono mancare.
    let from_end = |n: usize| facts.len().checked_sub(n).map(|i| facts[i].clone());
    let description = &header["description"];
    page.playlist = Playlist {
        id: id.into(),
        title: title.unwrap_or_default(),
        thumbnail: thumbnail(header).or_else(|| largest(&microformat["thumbnail"]["thumbnails"])),
        author: owner
            .filter(|_| !is_mix_id(id))
            .map(|name| ArtistRef { id: owner_id, name }),
        count: if facts.len() > 1 {
            from_end(2)
        } else {
            from_end(1)
        },
        duration: from_end(1).filter(|_| facts.len() > 1),
        views: from_end(3),
        description: text(&description["musicDescriptionShelfRenderer"]["description"])
            .or_else(|| text(description)),
        subtitle: None,
        editable: response["header"]["musicEditablePlaylistDetailHeaderRenderer"].is_object()
            || any_text(response, &mut |s| {
                [
                    "musicEditablePlaylistDetailHeaderRenderer",
                    "editPlaylistEndpoint",
                    "ACTION_MOVE_VIDEO_BEFORE",
                    "ACTION_REMOVE_VIDEO",
                ]
                .iter()
                .any(|w| s.contains(w))
            }),
    };
    Some(page)
}

#[cfg(test)]
mod tests;
