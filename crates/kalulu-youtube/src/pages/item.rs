//! Brani, album, artisti e playlist letti dalle righe di YouTube Music.

use super::json::*;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::LazyLock;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtistRef {
    pub id: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlbumRef {
    pub id: Option<String>,
    pub name: String,
}

/// Che cos'è un video per YouTube Music.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoKind {
    /// Il brano dell'etichetta, senza video.
    Song,
    Official,
    User,
    Live,
    Video,
    Podcast,
    Uploaded,
}

impl VideoKind {
    /// Dal nome che usa YouTube, `MUSIC_VIDEO_TYPE_…`.
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim().to_uppercase();
        let kind = raw.trim_start_matches("MUSIC_VIDEO_TYPE_");
        let markers = [
            ("PRIVATELY_OWNED_TRACK", Self::Uploaded),
            ("OMV", Self::Official),
            ("OFFICIAL_SOURCE", Self::Official),
            ("UGC", Self::User),
            ("USER_GENERATED", Self::User),
            ("ATV", Self::Song),
            ("PODCAST", Self::Podcast),
            ("LIVE", Self::Live),
            ("VIDEO", Self::Video),
        ];
        markers
            .iter()
            .find(|(m, _)| kind.contains(m))
            .map(|(_, k)| *k)
    }

    fn of(renderer: &Value, title: &str) -> Option<Self> {
        find_str(renderer, "musicVideoType")
            .and_then(Self::parse)
            .or_else(|| Self::guess(title, has_wide_thumbnail(renderer)))
    }

    /// Dal titolo, quando YouTube non lo dice.
    fn guess(title: &str, has_video: bool) -> Option<Self> {
        static OFFICIAL: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)\bofficial\s+(?:music\s+)?(?:video|mv)\b").unwrap());
        static LIVE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)[(\[][^()\[\]]*\blive\b[^()\[\]]*[)\]]|\blive[ -]?(performance|session|video)\b|\blive\s+(at|from|in|on)\b|[-–—|:~]\s*live\s*$").unwrap()
        });
        if OFFICIAL.is_match(title) {
            Some(Self::Official)
        } else {
            (has_video && LIVE.is_match(title)).then_some(Self::Live)
        }
    }

    pub fn is_video(self) -> bool {
        matches!(self, Self::Official | Self::User | Self::Live | Self::Video)
    }
}

/// Le copertine dei video sono larghe, quelle dei brani quadrate.
fn has_wide_thumbnail(v: &Value) -> bool {
    v.as_object().is_some_and(|o| {
        o.iter().any(|(key, value)| match value {
            Value::Array(items) if key == "thumbnails" => items.iter().any(|t| {
                let (w, h) = (
                    t["width"].as_u64().unwrap_or(0),
                    t["height"].as_u64().unwrap_or(0),
                );
                h > 0 && w > h
            }),
            Value::Object(_) => has_wide_thumbnail(value),
            _ => false,
        })
    })
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Song {
    pub id: String,
    pub title: String,
    pub thumbnail: Option<String>,
    pub artists: Vec<ArtistRef>,
    pub album: Option<AlbumRef>,
    /// Secondi.
    pub duration: Option<u32>,
    pub explicit: bool,
    pub kind: Option<VideoKind>,
    pub plays: Option<String>,
    pub is_new: bool,
    pub unavailable: bool,
    /// Posto nella playlist: serve per toglierlo o spostarlo.
    pub set_video_id: Option<String>,
    pub upload_id: Option<String>,
    pub podcast_id: Option<String>,
    /// Quanto è già stato ascoltato, per gli episodi.
    pub resume_ms: Option<u64>,
    pub played: bool,
    pub date: Option<String>,
    pub description: Option<String>,
}

impl Song {
    pub fn is_video(&self) -> bool {
        self.kind.is_some_and(VideoKind::is_video)
    }

    pub fn is_podcast(&self) -> bool {
        self.podcast_id.is_some() || self.kind == Some(VideoKind::Podcast)
    }

    pub fn is_upload(&self) -> bool {
        self.kind == Some(VideoKind::Uploaded)
    }

    pub fn artist_names(&self) -> String {
        self.artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Album {
    pub id: String,
    pub title: String,
    pub thumbnail: Option<String>,
    pub artists: Vec<ArtistRef>,
    pub year: Option<String>,
    /// Album, singolo, EP… come lo scrive YouTube.
    pub kind: Option<String>,
    pub playlist_id: Option<String>,
    pub song_count: Option<u32>,
    pub explicit: bool,
    pub is_new: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Artist {
    pub id: String,
    pub title: String,
    pub thumbnail: Option<String>,
    /// Il canale di un utente, non un artista.
    pub is_profile: bool,
    pub subtitle: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Playlist {
    pub id: String,
    pub title: String,
    pub thumbnail: Option<String>,
    pub author: Option<ArtistRef>,
    pub count: Option<String>,
    pub duration: Option<String>,
    pub views: Option<String>,
    pub description: Option<String>,
    pub subtitle: Option<String>,
    pub editable: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Podcast {
    pub id: String,
    pub title: String,
    pub thumbnail: Option<String>,
    pub author: Option<String>,
    pub channel_id: Option<String>,
}

/// Un collegamento a un'altra pagina, come un genere o un umore.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Link {
    pub id: String,
    pub title: String,
    pub thumbnail: Option<String>,
    pub params: Option<String>,
    pub subtitle: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Item {
    Song(Song),
    Album(Album),
    Artist(Artist),
    Playlist(Playlist),
    Podcast(Podcast),
    /// Un episodio: si ascolta come un brano.
    Episode(Song),
    Link(Link),
}

impl Item {
    pub fn id(&self) -> &str {
        match self {
            Item::Song(i) | Item::Episode(i) => &i.id,
            Item::Album(i) => &i.id,
            Item::Artist(i) => &i.id,
            Item::Playlist(i) => &i.id,
            Item::Podcast(i) => &i.id,
            Item::Link(i) => &i.id,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Item::Song(i) | Item::Episode(i) => &i.title,
            Item::Album(i) => &i.title,
            Item::Artist(i) => &i.title,
            Item::Playlist(i) => &i.title,
            Item::Podcast(i) => &i.title,
            Item::Link(i) => &i.title,
        }
    }

    pub fn thumbnail(&self) -> Option<&str> {
        match self {
            Item::Song(i) | Item::Episode(i) => i.thumbnail.as_deref(),
            Item::Album(i) => i.thumbnail.as_deref(),
            Item::Artist(i) => i.thumbnail.as_deref(),
            Item::Playlist(i) => i.thumbnail.as_deref(),
            Item::Podcast(i) => i.thumbnail.as_deref(),
            Item::Link(i) => i.thumbnail.as_deref(),
        }
    }

    /// Il brano o l'episodio, se si può ascoltare.
    pub fn song(&self) -> Option<&Song> {
        match self {
            Item::Song(s) | Item::Episode(s) => Some(s),
            _ => None,
        }
    }

    pub fn is_podcast(&self) -> bool {
        match self {
            Item::Podcast(_) | Item::Episode(_) => true,
            Item::Song(s) => s.is_podcast(),
            Item::Playlist(Playlist { id, .. }) | Item::Link(Link { id, .. }) => {
                is_podcast_page(id)
            }
            _ => false,
        }
    }
}

pub fn is_podcast_page(id: &str) -> bool {
    ["FEmusic_podcast", "FEmusic_episode", "MPSP"]
        .iter()
        .any(|p| id.starts_with(p))
}

pub fn is_album_id(id: &str) -> bool {
    id.starts_with("MPREb") || id.contains("release_detail")
}

fn is_playlist_id(id: &str) -> bool {
    ["FEmusic_library_", "VL", "PL", "RD", "LM:"]
        .iter()
        .any(|p| id.starts_with(p))
}

/// Un mix fatto da YouTube, che non ha un autore.
pub fn is_mix_id(id: &str) -> bool {
    let id = id.trim_start_matches("VL");
    id.starts_with("RD") && !id.starts_with("RDCL") && id != "RDPN"
}

#[derive(Default)]
struct Flags {
    explicit: bool,
    is_new: bool,
    episode: bool,
    editable: bool,
}

fn flags(v: &Value) -> Flags {
    let mut f = Flags::default();
    any_text(v, &mut |s| {
        f.explicit |= s.contains("MUSIC_EXPLICIT_BADGE");
        f.is_new |= s.contains("MUSIC_NEW_RELEASE_BADGE");
        f.episode |=
            s.contains("PODCAST_EPISODE") || s == "MUSIC_PAGE_TYPE_NON_MUSIC_AUDIO_TRACK_PAGE";
        f.editable |= s.contains("editPlaylistEndpoint");
        false
    });
    f
}

/// Quello che si ricava dalla riga sotto il titolo.
#[derive(Debug, Default, PartialEq)]
pub struct Metadata {
    pub artists: Vec<ArtistRef>,
    pub album: Option<AlbumRef>,
    pub duration: Option<u32>,
    pub plays: Option<String>,
    pub kind: Option<String>,
    pub podcast_id: Option<String>,
}

/// I tipi che YouTube scrive all'inizio della riga, nelle lingue più comuni.
const KINDS: &[&str] = &[
    "song", "video", "album", "single", "ep", "playlist", "episode", "podcast", "brano", "singolo",
    "episodio", "puntata", "canción", "sencillo", "vídeo", "titre",
];
const AUDIENCE: &[&str] = &[
    "views",
    "plays",
    "listeners",
    "audience",
    "visualizzazioni",
    "riproduzioni",
    "ascoltatori",
    "vistas",
    "reproducciones",
    "vues",
    "aufrufe",
    "wiedergaben",
];

fn is_audience(text: &str) -> bool {
    let lower = text.to_lowercase();
    AUDIENCE.iter().any(|w| lower.contains(w))
}

fn is_separator(text: &str) -> bool {
    matches!(text.trim(), "" | "•" | "&" | "," | "·")
}

fn is_year(text: &str) -> bool {
    text.len() == 4 && text.bytes().all(|b| b.is_ascii_digit())
}

fn is_date(text: &str) -> bool {
    static DATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:today|yesterday|just now|oggi|ieri|\d+\s*(?:minutes?|hours?|days?|weeks?|months?|years?|mo|[smhdwy])\s+ago|\d+\s+\w+\s+fa|(?:jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|jun(?:e)?|jul(?:y)?|aug(?:ust)?|sep(?:t(?:ember)?)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)\.?\s+\d{1,2}(?:,\s*\d{4})?|\d{1,2}\s+(?:gen|feb|mar|apr|mag|giu|lug|ago|set|ott|nov|dic)\w*(?:\s+\d{4})?|\d{1,2}[/-]\d{1,2}[/-]\d{2,4})$").unwrap()
    });
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    is_year(&text) || DATE.is_match(&text)
}

pub fn metadata(runs: &[Value]) -> Metadata {
    let mut m = Metadata::default();
    let mut links: Vec<(&str, String)> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let is_link = |i: usize| {
        runs.get(i)
            .is_some_and(|r| browse_id(&r["navigationEndpoint"]).is_some())
    };
    for (i, run) in runs.iter().enumerate() {
        let text = run["text"].as_str().unwrap_or_default().trim();
        let endpoint = &run["navigationEndpoint"];
        // "Tizio e Caio": quello che sta tra due collegamenti è una congiunzione, in qualsiasi lingua.
        let joins =
            !is_link(i) && i > 0 && is_link(i - 1) && is_link(i + 1) && text.chars().count() <= 3;
        if is_separator(text) || joins {
            continue;
        }
        if let Some(id) = browse_id(endpoint) {
            let page = page_type(endpoint);
            if id.starts_with("MPSP") || page == "MUSIC_PAGE_TYPE_PODCAST_SHOW_DETAIL_PAGE" {
                m.podcast_id.get_or_insert_with(|| id.into());
            }
            if page.contains("ALBUM") || is_album_id(id) {
                m.album = Some(AlbumRef {
                    id: Some(id.into()),
                    name: text.into(),
                });
            } else if page.contains("ARTIST")
                || page.contains("USER_CHANNEL")
                || id.starts_with("UC")
            {
                m.artists.push(ArtistRef {
                    id: Some(id.into()),
                    name: text.into(),
                });
            } else {
                links.push((id, text.into()));
            }
            continue;
        }
        for part in text
            .split(" • ")
            .map(str::trim)
            .filter(|p| !p.is_empty() && !(*p == text && is_date(p)))
        {
            classify(part, &mut m, !links.is_empty(), &mut names);
        }
    }
    names.retain(|n| !is_year(n));
    if m.artists.is_empty() {
        if let Some((id, name)) = links
            .iter()
            .find(|(id, _)| id.starts_with("FEmusic_library_privately_owned_artist"))
            .or(links.first())
            && names.is_empty()
        {
            m.artists.push(ArtistRef {
                id: Some((*id).into()),
                name: name.clone(),
            });
        } else if let Some(name) = names.first() {
            m.artists.push(ArtistRef {
                id: None,
                name: name.clone(),
            });
        }
    }
    if m.album.is_none() {
        let used = links
            .first()
            .is_some_and(|(_, name)| m.artists.iter().any(|a| a.name == *name));
        if let Some((id, name)) = links.get(usize::from(used)) {
            m.album = Some(AlbumRef {
                id: Some((*id).into()),
                name: name.clone(),
            });
        } else {
            let free = |n: &&String| {
                !n.starts_with(|c: char| c.is_numeric()) && !m.artists.iter().any(|a| a.name == **n)
            };
            m.album = names.iter().find(free).map(|name| AlbumRef {
                id: None,
                name: name.clone(),
            });
        }
    }
    m
}

fn classify(text: &str, m: &mut Metadata, has_links: bool, names: &mut Vec<String>) {
    static LOCAL_COUNT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\p{N}+[.,]\p{N}+\s+.+").unwrap());
    let lower = text.to_lowercase();
    if KINDS.contains(&lower.as_str()) {
        m.kind = Some(text.into());
    } else if is_audience(text) {
        m.plays = Some(text.into());
    } else if let Some(seconds) = seconds(text) {
        m.duration = Some(seconds);
    } else if text.starts_with(|c: char| c.is_numeric())
        && (!m.artists.is_empty() || has_links || !names.is_empty() || LOCAL_COUNT.is_match(text))
    {
        m.plays = Some(text.into());
    } else {
        names.push(text.into());
    }
}

/// L'azione di riproduzione, ovunque stia.
fn watch(v: &Value) -> &Value {
    if v["watchEndpoint"].is_object() {
        return &v["watchEndpoint"];
    }
    [
        "innertubeCommand",
        "playNavigationEndpoint",
        "navigationEndpoint",
        "command",
    ]
    .iter()
    .map(|key| &v[*key])
    .filter(|v| v.is_object())
    .map(watch)
    .find(|w| w.is_object())
    .unwrap_or(&Value::Null)
}

fn overlay_watch(item: &Value) -> &Value {
    watch(
        &item["overlay"]["musicItemThumbnailOverlayRenderer"]["content"]["musicPlayButtonRenderer"]
            ["playNavigationEndpoint"],
    )
}

fn flex(item: &Value, index: usize) -> &Value {
    &item["flexColumns"][index]["musicResponsiveListItemFlexColumnRenderer"]["text"]
}

fn fixed_duration(item: &Value) -> Option<u32> {
    seconds(&text(
        &item["fixedColumns"][0]["musicResponsiveListItemFixedColumnRenderer"]["text"],
    )?)
}

fn first_text(v: &Value) -> Option<String> {
    runs(v)
        .first()
        .and_then(|r| r["text"].as_str())
        .or(v["simpleText"].as_str())
        .or(v.as_str())
        .map(Into::into)
}

/// Una riga in grigio senza niente da ascoltare.
fn unavailable(item: &Value, title: &str, duration: Option<u32>) -> bool {
    if item["musicItemRendererDisplayPolicy"] != "MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT" {
        return false;
    }
    if title.trim().is_empty() {
        return true;
    }
    let playable = [
        watch(&item["onTap"]),
        watch(&item["navigationEndpoint"]),
        watch(&item["playNavigationEndpoint"]),
        overlay_watch(item),
        watch(&flex(item, 0)["runs"][0]["navigationEndpoint"]),
    ];
    duration.unwrap_or(0) == 0 && playable.iter().all(|w| str_of(w, "videoId").is_none())
}

const ROWS: [&str; 6] = [
    "musicResponsiveListItemRenderer",
    "musicTwoRowItemRenderer",
    "musicNavigationButtonRenderer",
    "musicCategoryListItemRenderer",
    "musicMultiRowListItemRenderer",
    "playlistPanelVideoRenderer",
];

/// Una riga qualsiasi, con o senza il suo contenitore.
pub fn item(v: &Value) -> Option<Item> {
    if let Some(inner) = ROWS.iter().map(|key| &v[*key]).find(|v| v.is_object()) {
        return item(inner);
    }
    let button = text(&v["buttonText"]).or_else(|| {
        v["text"]["runs"]
            .is_array()
            .then(|| text(&v["text"]))
            .flatten()
    });
    if let Some(title) = button {
        let endpoint = if v["clickCommand"].is_object() {
            &v["clickCommand"]
        } else {
            &v["navigationEndpoint"]
        };
        let params = browse_params(endpoint).map(Into::into);
        return Some(Item::Link(Link {
            id: browse_id(endpoint)?.into(),
            title,
            params,
            ..Default::default()
        }));
    }
    let tapped = str_of(watch(&v["onTap"]), "videoId").is_some() && !v["title"].is_null();
    if (tapped || !v["playbackProgress"].is_null())
        && let Some(found) = multi_row(v)
    {
        return Some(found);
    }
    if v["flexColumns"].is_array() || v["playlistItemData"].is_object() {
        responsive(v)
    } else {
        two_row(v)
    }
}

fn multi_row(v: &Value) -> Option<Item> {
    let title = first_text(&v["title"]).or_else(|| first_text(&v["secondTitle"]))?;
    let endpoint = ["onTap", "navigationEndpoint", "playNavigationEndpoint"]
        .iter()
        .map(|k| watch(&v[*k]))
        .find(|w| w.is_object());
    let endpoint = endpoint.unwrap_or_else(|| overlay_watch(v));
    let progress = &v["playbackProgress"]["musicPlaybackProgressRenderer"];
    let rows = ["secondSubtitle", "secondarySubtitle", "secondTitle"]
        .iter()
        .map(|k| runs(&v[*k]))
        .find(|r| !r.is_empty());
    let mut m = metadata(rows.unwrap_or(&[]));
    let written = text(&progress["durationText"]).unwrap_or_default();
    m.duration = written
        .split(['•', '·'])
        .find_map(|t| seconds(t).or_else(|| spoken_duration(t)))
        .or_else(|| fixed_duration(v))
        .or(m.duration);
    let subtitle = text(&v["subtitle"]).unwrap_or_default();
    let parts = || {
        subtitle
            .split(['•', '·'])
            .map(str::trim)
            .filter(|t| !t.is_empty())
    };
    if m.plays.is_none() {
        m.plays = parts().find(|t| is_audience(t)).map(Into::into);
    }
    let mut song = song(v, str_of(endpoint, "videoId")?.into(), title, m, endpoint);
    song.date = parts().find(|t| is_date(t) && !is_year(t)).map(Into::into);
    song.description = text(&v["description"]).map(|d| d.trim().into());
    Some(playable(v, song))
}

/// `1 hr 5 min`, come sono scritte le durate dei podcast.
fn spoken_duration(text: &str) -> Option<u32> {
    static SPOKEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:(\d+)\s*(?:hrs?|h|hours?|ore|ora))?\s*(?:e\s+)?(?:(\d+)\s*(?:mins?|m|minutes?|minuti|minuto))?\s*(?:(\d+)\s*(?:s|secs?|seconds?|secondi))?$").unwrap()
    });
    let c = SPOKEN.captures(text.trim())?;
    let part = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<u32>().ok());
    if (1..4).all(|i| part(i).is_none()) {
        return None;
    }
    Some(part(1).unwrap_or(0) * 3600 + part(2).unwrap_or(0) * 60 + part(3).unwrap_or(0))
}

fn song(v: &Value, id: String, title: String, m: Metadata, endpoint: &Value) -> Song {
    let f = flags(v);
    let menu = list(&v["menu"]["menuRenderer"]["items"]);
    let played = menu
        .iter()
        .map(|i| &i["toggleMenuServiceItemRenderer"])
        .find(|t| t["defaultIcon"]["iconType"] == "CHECK");
    let progress =
        &v["playbackProgress"]["musicPlaybackProgressRenderer"]["playbackProgressPercentage"];
    Song {
        unavailable: unavailable(v, &title, m.duration),
        kind: VideoKind::of(v, &title),
        thumbnail: thumbnail(v),
        set_video_id: str_of(&v["playlistItemData"], "playlistSetVideoId")
            .or(str_of(v, "playlistSetVideoId"))
            .or(str_of(endpoint, "playlistSetVideoId"))
            .map(Into::into),
        resume_ms: endpoint["startTimeSeconds"].as_u64().map(|s| s * 1000),
        played: played.is_some_and(|t| t["isToggled"] == true)
            || progress.as_u64().is_some_and(|p| p >= 100),
        artists: m.artists,
        album: m.album,
        duration: m.duration,
        plays: m.plays,
        podcast_id: m.podcast_id,
        explicit: f.explicit,
        is_new: f.is_new,
        id,
        title,
        ..Default::default()
    }
}

fn playable(v: &Value, song: Song) -> Item {
    if flags(v).episode {
        Item::Episode(Song {
            album: None,
            ..song
        })
    } else {
        Item::Song(song)
    }
}

fn responsive(v: &Value) -> Option<Item> {
    let kind = find_str(v, "musicVideoType").and_then(VideoKind::parse);
    if kind == Some(VideoKind::Uploaded)
        || find(v, "musicDeletePrivatelyOwnedEntityCommand").is_some()
    {
        return uploaded(v).map(Item::Song);
    }
    let title =
        first_text(flex(v, 0)).or_else(|| v["playlistItemData"].is_object().then(String::new))?;
    let endpoint = if v["navigationEndpoint"].is_object() {
        &v["navigationEndpoint"]
    } else {
        &v["onTap"]
    };
    let watched = [
        &v["playlistItemData"],
        watch(endpoint),
        overlay_watch(v),
        watch(&flex(v, 0)["runs"][0]["navigationEndpoint"]),
    ];
    let page = browse_id(endpoint);
    let is_album = page.is_some_and(|id| page_type(endpoint).contains("ALBUM") || is_album_id(id));
    if let Some(id) = watched.iter().find_map(|w| str_of(w, "videoId"))
        && !is_album
    {
        let columns = list(&v["flexColumns"]);
        let rows: Vec<Value> = (1..columns.len())
            .flat_map(|i| runs(flex(v, i)))
            .cloned()
            .collect();
        let mut m = metadata(&rows);
        m.duration = m.duration.or_else(|| fixed_duration(v));
        return Some(playable(v, song(v, id.into(), title, m, watch(endpoint))));
    }
    let subtitle = if runs(&v["subtitle"]).is_empty() {
        flex(v, 1)
    } else {
        &v["subtitle"]
    };
    Some(page_item(v, page?, title, endpoint, runs(subtitle)))
}

fn two_row(v: &Value) -> Option<Item> {
    let title = first_text(&v["title"])?;
    let endpoint = ["navigationEndpoint", "onTap", "playNavigationEndpoint"]
        .iter()
        .map(|k| &v[*k])
        .find(|e| e.is_object())?;
    let subtitle = runs(&v["subtitle"]);
    if let Some(id) = str_of(watch(endpoint), "videoId") {
        return Some(playable(
            v,
            song(v, id.into(), title, metadata(subtitle), watch(endpoint)),
        ));
    }
    Some(page_item(
        v,
        browse_id(endpoint)?,
        title,
        endpoint,
        subtitle,
    ))
}

fn page_item(v: &Value, id: &str, title: String, endpoint: &Value, subtitle: &[Value]) -> Item {
    let page = page_type(endpoint);
    let m = metadata(subtitle);
    let f = flags(v);
    let thumbnail = thumbnail(v);
    let line: String = subtitle.iter().filter_map(|r| r["text"].as_str()).collect();
    let line = Some(
        line.trim()
            .replace(" • ", " •\u{a0}")
            .replace(" · ", " ·\u{a0}"),
    )
    .filter(|l| !l.is_empty());
    // L'ultima parte della riga, se è una quantità di brani e non di ascolti.
    let last = subtitle
        .last()
        .filter(|r| r["navigationEndpoint"].is_null())
        .and_then(|r| r["text"].as_str());
    let count_text = last
        .and_then(|t| t.rsplit(" • ").next())
        .map(str::trim)
        .filter(|t| {
            t.starts_with(|c: char| c.is_ascii_digit())
                && t.contains(char::is_whitespace)
                && t.contains(char::is_alphabetic)
                && !is_audience(t)
        });
    let id = id.to_owned();
    if id.starts_with("MPED")
        || page == "MUSIC_PAGE_TYPE_NON_MUSIC_AUDIO_TRACK_PAGE"
        || page.contains("PODCAST_EPISODE")
    {
        let video = id.trim_start_matches("MPED").to_owned();
        return Item::Episode(Song {
            album: None,
            kind: Some(VideoKind::Podcast),
            ..song(v, video, title, m, &Value::Null)
        });
    }
    if page.contains("PODCAST") || id.starts_with("MPSP") {
        let channel_id = m
            .artists
            .into_iter()
            .filter_map(|a| a.id)
            .find(|id| id.starts_with("UC"));
        return Item::Podcast(Podcast {
            id,
            title,
            thumbnail,
            // "Podcast • Autore"
            author: line.map(|l| l.rsplit('•').next().unwrap_or_default().trim().into()),
            channel_id,
        });
    }
    if page.contains("ARTIST") || page.contains("USER_CHANNEL") || id.starts_with("UC") {
        return Item::Artist(Artist {
            id,
            title,
            thumbnail,
            is_profile: page.contains("USER_CHANNEL"),
            subtitle: line,
        });
    }
    if page.contains("ALBUM") || page.contains("AUDIOBOOK") || is_album_id(&id) {
        let year = subtitle
            .iter()
            .filter_map(|r| r["text"].as_str())
            .map(str::trim)
            .find(|t| is_year(t))
            .map(Into::into);
        let playlist_id = find_str(&v["thumbnailOverlay"], "playlistId")
            .or(find_str(&v["overlay"], "playlistId"))
            .map(Into::into);
        return Item::Album(Album {
            song_count: count_text.and_then(count),
            kind: m.kind,
            artists: m.artists,
            explicit: f.explicit,
            is_new: f.is_new,
            id,
            title,
            thumbnail,
            year,
            playlist_id,
        });
    }
    if page.contains("PLAYLIST") || is_playlist_id(&id) {
        let author = m.artists.into_iter().next().filter(|_| !is_mix_id(&id));
        let count = count_text.map(Into::into);
        return Item::Playlist(Playlist {
            id,
            title,
            thumbnail,
            author,
            count,
            subtitle: line,
            editable: f.editable,
            ..Default::default()
        });
    }
    Item::Link(Link {
        id,
        title,
        thumbnail,
        params: browse_params(endpoint).map(Into::into),
        subtitle: line,
    })
}

/// Un file caricato dall'utente: le colonne sono fisse, senza niente da indovinare.
fn uploaded(v: &Value) -> Option<Song> {
    let id = find(v, "queueAddEndpoint")
        .and_then(|e| str_of(&e["queueTarget"], "videoId"))
        .or(str_of(&v["playlistItemData"], "videoId"))
        .or_else(|| str_of(find(v, "watchEndpoint")?, "videoId"))?;
    let named = |i: usize| {
        let runs = runs(flex(v, i))
            .iter()
            .filter(|r| !is_separator(r["text"].as_str().unwrap_or_default()));
        runs.map(|r| {
            (
                browse_id(&r["navigationEndpoint"]).map(String::from),
                r["text"].as_str().unwrap_or_default().trim().to_owned(),
            )
        })
    };
    Some(Song {
        id: id.into(),
        title: text(flex(v, 0))?,
        thumbnail: thumbnail(v),
        artists: named(1).map(|(id, name)| ArtistRef { id, name }).collect(),
        album: named(2).map(|(id, name)| AlbumRef { id, name }).next(),
        duration: fixed_duration(v),
        explicit: flags(v).explicit,
        kind: Some(VideoKind::Uploaded),
        set_video_id: str_of(&v["playlistItemData"], "playlistSetVideoId").map(Into::into),
        upload_id: find(v, "musicDeletePrivatelyOwnedEntityCommand")
            .and_then(|c| str_of(c, "entityId"))
            .map(Into::into),
        ..Default::default()
    })
}

/// Una riga della coda di riproduzione.
pub fn queue_song(v: &Value) -> Option<Song> {
    let wrapped =
        &v["playlistPanelVideoWrapperRenderer"]["primaryRenderer"]["playlistPanelVideoRenderer"];
    let row = if wrapped.is_object() {
        wrapped
    } else {
        &v["playlistPanelVideoRenderer"]
    };
    let id = str_of(row, "videoId")?;
    let title = first_text(&row["title"])?;
    let mut m = metadata(runs(&row["longBylineText"]));
    if m.artists.is_empty() {
        let short = metadata(runs(&row["shortBylineText"]));
        m.artists = short.artists;
        m.album = m.album.or(short.album);
    }
    m.duration = first_text(&row["lengthText"]).and_then(|t| seconds(&t));
    let mut song = song(
        row,
        id.into(),
        title,
        m,
        &row["navigationEndpoint"]["watchEndpoint"],
    );
    song.unavailable = false;
    Some(song)
}
