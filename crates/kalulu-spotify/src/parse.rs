//! Legge le risposte di Spotify. Un elemento che non si capisce si salta, non rompe la pagina.

use crate::model::*;
use regex::{Captures, Regex};
use serde_json::Value;
use std::collections::HashSet;
use std::sync::LazyLock;

pub fn text(v: &Value, key: &str) -> Option<String> {
    v[key].as_str().map(String::from)
}

fn number(v: &Value) -> Option<u32> {
    v.as_u64().and_then(|n| u32::try_from(n).ok())
}

pub fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

const LETTERS: &[u8; 62] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// Lo stesso codice in due modi: 22 lettere negli indirizzi, 32 cifre esadecimali nelle schede dei brani.
pub fn gid(id: &str) -> Option<String> {
    let digit = |c| LETTERS.iter().position(|l| *l == c).map(|d| d as u128);
    let number = id.bytes().try_fold(0u128, |n, c| n.checked_mul(62)?.checked_add(digit(c)?))?;
    (id.len() == 22).then(|| format!("{number:032x}"))
}

fn id_of_gid(gid: &Value) -> Option<String> {
    let mut number = u128::from_str_radix(gid.as_str()?, 16).ok()?;
    let mut id = [b'0'; 22];
    for letter in id.iter_mut().rev() {
        *letter = LETTERS[(number % 62) as usize];
        number /= 62;
    }
    String::from_utf8(id.into()).ok()
}

/// La scheda di un brano, come la dà il servizio dei metadati.
pub fn metadata(v: &Value) -> Option<Track> {
    let artists = |v: &Value| -> Vec<Artist> {
        let artist = |a: &Value| Some(Artist { id: id_of_gid(&a["gid"])?, name: text(a, "name")?, image: None });
        list(v).iter().filter_map(artist).collect()
    };
    let album = &v["album"];
    let images = list(&album["cover_group"]["image"]);
    let image = images.iter().max_by_key(|i| i["width"].as_u64()).and_then(|i| text(i, "file_id"));
    Some(Track {
        id: id_of_gid(&v["gid"])?,
        name: text(v, "name").filter(|n| !n.is_empty())?,
        artists: artists(&v["artist"]),
        album: id_of_gid(&album["gid"]).map(|id| Album {
            id,
            name: text(album, "name").unwrap_or_default(),
            artists: artists(&album["artist"]),
            image: image.map(|i| format!("https://i.scdn.co/image/{i}")),
            ..Default::default()
        }),
        duration_ms: v["duration"].as_u64().unwrap_or(0),
        explicit: v["explicit"].as_bool().unwrap_or(false),
        isrc: list(&v["external_id"]).iter().find(|e| e["type"] == "isrc").and_then(|e| text(e, "id")),
        playable: None,
    })
}

fn id_of(uri: &str) -> String {
    uri.rsplit(':').next().unwrap_or(uri).to_owned()
}

fn image(v: &Value) -> Option<String> {
    // La più grande non serve: la prima è già quella che usa il sito.
    list(&v["sources"]).iter().find_map(|s| text(s, "url"))
}

fn page<T>(
    node: &Value,
    offset: u32,
    limit: u32,
    mut parse: impl FnMut(&Value) -> Option<T>,
) -> Page<T> {
    let raw = list(&node["items"]);
    let total = number(&node["totalCount"]);
    let end = offset + raw.len() as u32;
    let more = !raw.is_empty() && total.map_or(raw.len() as u32 >= limit, |t| end < t);
    Page {
        items: raw.iter().filter_map(&mut parse).collect(),
        total,
        next: more.then_some(end),
    }
}

/// Le descrizioni arrivano con dentro dell'HTML.
pub fn plain(html: &str) -> String {
    static BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<br\s*/?>").unwrap());
    static MARKUP: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)</?(?:a|b|i|u|em|strong|p|span)(?:\s[^<>]*)?>").unwrap());
    static ENTITY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new("&(#[0-9]{1,7}|#[xX][0-9a-fA-F]{1,6}|amp|lt|gt|quot|apos|nbsp);").unwrap()
    });
    let out = BREAK.replace_all(html, "\n");
    let out = MARKUP.replace_all(&out, "");
    let out = ENTITY.replace_all(&out, |c: &Captures| {
        let code = |n: Option<u32>| {
            n.filter(|n| *n >= 0x20 || *n == 10)
                .and_then(char::from_u32)
                .map(String::from)
        };
        let found = match &c[1] {
            "amp" => Some("&".into()),
            "lt" => Some("<".into()),
            "gt" => Some(">".into()),
            "quot" => Some("\"".into()),
            "apos" => Some("'".into()),
            "nbsp" => Some(" ".into()),
            name => match name[1..].strip_prefix(['x', 'X']) {
                Some(hex) => code(u32::from_str_radix(hex, 16).ok()),
                None => code(name[1..].parse().ok()),
            },
        };
        found.unwrap_or_else(|| c[0].to_owned())
    });
    out.trim().to_owned()
}

pub fn user(data: &Value) -> Option<User> {
    let profile = &data["me"]["profile"];
    let id = id_of(profile["uri"].as_str()?);
    Some(User {
        name: text(profile, "name"),
        image: image(&profile["avatar"]),
        username: text(profile, "username").unwrap_or_else(|| id.clone()),
        id,
    })
}

fn typed_uri(data: &Value, uri: Option<&str>, kind: &str) -> Option<String> {
    let uri = uri.or(data["uri"].as_str())?;
    uri.starts_with(&format!("spotify:{kind}:"))
        .then(|| id_of(uri))
}

fn artist(data: &Value, uri: Option<&str>) -> Option<Artist> {
    Some(Artist {
        id: typed_uri(data, uri, "artist")?,
        name: text(&data["profile"], "name").or_else(|| text(data, "name"))?,
        image: image(&data["visuals"]["avatarImage"]),
    })
}

fn artists(data: &Value) -> Vec<Artist> {
    list(&data["artists"]["items"])
        .iter()
        .filter_map(|a| artist(a, None))
        .collect()
}

fn album(data: &Value, uri: Option<&str>) -> Option<Album> {
    let date = &data["date"];
    Some(Album {
        id: typed_uri(data, uri, "album")?,
        name: text(data, "name").unwrap_or_default(),
        kind: text(data, "type")
            .or_else(|| text(data, "albumType"))
            .map(|k| k.to_lowercase()),
        artists: artists(data),
        image: image(&data["coverArt"]),
        release_date: text(date, "isoString")
            .or_else(|| number(&date["year"]).map(|y| y.to_string())),
        ..Default::default()
    })
}

fn playlist(data: &Value, uri: Option<&str>) -> Option<Playlist> {
    let owner = &data["ownerV2"]["data"];
    let can = &data["currentUserCapabilities"];
    Some(Playlist {
        id: typed_uri(data, uri, "playlist")?,
        name: text(data, "name").unwrap_or_default(),
        description: data["description"].as_str().map(plain),
        image: list(&data["images"]["items"]).iter().find_map(image),
        owner_id: owner["uri"]
            .as_str()
            .map(id_of)
            .or_else(|| text(owner, "id")),
        owner_name: text(owner, "name"),
        track_count: number(&data["content"]["totalCount"]),
        // Chi collabora con un invito può aggiungere ma non modificare.
        can_edit_items: can["canEditItems"]
            .as_bool()
            .map(|c| c && data["basePermission"] != "CONTRIBUTOR"),
        can_edit_details: can["canEditMetadata"].as_bool(),
        contains_item: None,
    })
}

fn track(data: &Value, uri: Option<&str>, on: Option<Album>) -> Option<Track> {
    let kind = data["__typename"].as_str();
    if kind.is_some_and(|k| k != "Track") {
        return None;
    }
    let duration = |key: &str| data[key]["totalMilliseconds"].as_u64();
    Some(Track {
        id: typed_uri(
            data,
            uri.or(data["uri"].as_str()).or(data["_uri"].as_str()),
            "track",
        )?,
        name: text(data, "name").filter(|n| !n.trim().is_empty())?,
        artists: artists(data),
        album: on.or_else(|| album(&data["albumOfTrack"], None)),
        duration_ms: duration("duration")
            .or(duration("trackDuration"))
            .or(data["durationMs"].as_u64())
            .unwrap_or(0),
        explicit: data["contentRating"]["label"] == "EXPLICIT",
        isrc: None,
        playable: data["playability"]["playable"].as_bool(),
    })
}

fn entry(raw: &Value, key: &str) -> Entry {
    let wrapper = &raw[key];
    let data = &wrapper["data"];
    let uri = text(wrapper, "_uri")
        .or_else(|| text(wrapper, "uri"))
        .or_else(|| text(data, "uri"));
    Entry {
        uid: text(raw, "uid").or_else(|| text(wrapper, "uid")),
        added_at: text(&raw["addedAt"], "isoString"),
        track: track(data, uri.as_deref(), None),
        uri,
        waiting: None,
    }
}

pub fn playlist_page(
    data: &Value,
    uri: &str,
    offset: u32,
    limit: u32,
) -> Option<(Playlist, Page<Entry>)> {
    let root = &data["playlistV2"];
    let entries = page(&root["content"], offset, limit, |e| {
        Some(entry(e, "itemV2"))
    });
    Some((
        playlist(root.is_object().then_some(root)?, Some(uri))?,
        entries,
    ))
}

pub fn liked(data: &Value, offset: u32, limit: u32) -> Option<Page<Entry>> {
    let tracks = &data["me"]["library"]["tracks"];
    tracks
        .is_object()
        .then(|| page(tracks, offset, limit, |e| Some(entry(e, "track"))))
}

/// `list_name` è `libraryV3`, o `editablePlaylists` quando si sceglie dove aggiungere un brano.
pub fn library_node(
    data: &Value,
    offset: u32,
    limit: u32,
    list_name: &str,
) -> Option<Page<LibraryItem>> {
    let node = &data["me"][list_name];
    let item = |entry: &Value| {
        let wrapper = &entry["item"];
        let data = &wrapper["data"];
        let kind = wrapper["__typename"].as_str().unwrap_or("").to_lowercase();
        let uri = wrapper["_uri"].as_str().or(data["uri"].as_str());
        if kind.contains("playlist") {
            let found = (data["__typename"] == "Playlist").then(|| playlist(data, uri))??;
            Some(LibraryItem::Playlist(Playlist {
                contains_item: entry["curates"].as_bool(),
                ..found
            }))
        } else if kind.contains("folder") {
            let counts = [&data["folderCount"], &data["playlistCount"]].map(number);
            let counted = counts
                .iter()
                .any(Option::is_some)
                .then(|| counts.iter().flatten().sum());
            let others = [
                &data["totalLength"],
                &data["numberOfItems"],
                &wrapper["totalLength"],
            ];
            Some(LibraryItem::Folder(Folder {
                uri: uri?.to_owned(),
                name: text(data, "name").or_else(|| text(wrapper, "name"))?,
                children: counted
                    .or_else(|| others.into_iter().find_map(number))
                    .unwrap_or(0),
            }))
        } else {
            None
        }
    };
    node.is_object().then(|| page(node, offset, limit, item))
}

fn library<T>(
    data: &Value,
    offset: u32,
    limit: u32,
    kind: &str,
    parse: impl Fn(&Value, Option<&str>) -> Option<T>,
) -> Option<Page<T>> {
    let node = &data["me"]["libraryV3"];
    let item = |entry: &Value| {
        let wrapper = &entry["item"];
        let right = wrapper["__typename"]
            .as_str()?
            .to_lowercase()
            .contains(kind);
        right.then(|| parse(&wrapper["data"], wrapper["_uri"].as_str()))?
    };
    node.is_object().then(|| page(node, offset, limit, item))
}

pub fn library_artists(data: &Value, offset: u32, limit: u32) -> Option<Page<Artist>> {
    library(data, offset, limit, "artist", artist)
}

pub fn library_albums(data: &Value, offset: u32, limit: u32) -> Option<Page<Album>> {
    library(data, offset, limit, "album", album)
}

pub fn album_page(
    data: &Value,
    uri: &str,
    offset: u32,
    limit: u32,
) -> Option<(Album, Page<Track>)> {
    let root = &data["albumUnion"];
    let tracks = &root["tracksV2"];
    let album = Album {
        total_tracks: number(&tracks["totalCount"]),
        ..album(root, Some(uri))?
    };
    let page = page(tracks, offset, limit, |e| {
        track(&e["track"], None, Some(album.clone()))
    });
    Some((album, page))
}

pub fn artist_overview(data: &Value, uri: &str) -> Option<ArtistOverview> {
    let root = &data["artistUnion"];
    let discography = &root["discography"];
    let mut seen = HashSet::new();
    let releases = list(&discography["albums"]["items"])
        .iter()
        .flat_map(|g| list(&g["releases"]["items"]));
    Some(ArtistOverview {
        artist: artist(root, Some(uri))?,
        top_tracks: list(&discography["topTracks"]["items"])
            .iter()
            .filter_map(|e| track(&e["track"], None, None))
            .collect(),
        related: list(&root["relatedContent"]["relatedArtists"]["items"])
            .iter()
            .filter_map(|a| artist(a, None))
            .collect(),
        albums: releases
            .filter_map(|a| album(a, None))
            .filter(|a| seen.insert(a.id.clone()))
            .collect(),
    })
}

/// Il contenuto di una busta come `AlbumResponseWrapper`, se dentro c'è quello che dice.
fn unwrap<'a>(v: &'a Value, kind: &str) -> Option<&'a Value> {
    let right = v["__typename"].as_str()? == format!("{kind}ResponseWrapper")
        && v["data"]["__typename"] == kind;
    right.then(|| &v["data"])
}

pub fn search(data: &Value, offset: u32, limit: u32) -> Option<Search> {
    let root = &data["searchV2"];
    root.is_object().then(|| Search {
        tracks: page(&root["tracksV2"], offset, limit, |e| {
            let wrapper = &e["item"];
            track(
                unwrap(wrapper, "Track")?,
                wrapper["_uri"].as_str().or(wrapper["uri"].as_str()),
                None,
            )
        }),
        albums: page(&root["albumsV2"], offset, limit, |e| {
            album(unwrap(e, "Album")?, None)
        }),
        artists: page(&root["artists"], offset, limit, |e| {
            artist(unwrap(e, "Artist")?, None)
        }),
        playlists: page(&root["playlists"], offset, limit, |e| {
            playlist(unwrap(e, "Playlist")?, None)
        }),
    })
}

pub fn new_releases(data: &Value, offset: u32, limit: u32) -> Option<Page<Album>> {
    let feed = &data["whatsNewFeedItems"];
    feed.is_object().then(|| {
        page(feed, offset, limit, |e| {
            album(unwrap(&e["content"], "Album")?, None)
        })
    })
}

pub fn home(data: &Value) -> Option<Home> {
    let home = &data["home"];
    home.is_object().then(|| Home {
        greeting: text(&home["greeting"], "transformedLabel"),
        sections: list(&home["sectionContainer"]["sections"]["items"])
            .iter()
            .filter_map(section)
            .collect(),
    })
}

pub fn browse_page(data: &Value) -> Option<Home> {
    let browse = &data["browse"];
    browse.is_object().then(|| Home {
        greeting: text(&browse["header"]["title"], "transformedLabel"),
        sections: list(&browse["sections"]["items"])
            .iter()
            .filter_map(section)
            .collect(),
    })
}

fn title(v: &Value) -> Option<String> {
    text(v, "transformedLabel").or_else(|| text(v, "translatedBaseText"))
}

pub fn categories(data: &Value) -> Option<Vec<Category>> {
    let sections = data["browse"]["sections"]["items"].as_array()?;
    let mut seen = HashSet::new();
    let items = sections
        .iter()
        .filter(|s| s["data"]["__typename"] == "BrowseGridSectionData")
        .flat_map(|s| list(&s["sectionItems"]["items"]))
        .filter_map(|item| {
            let uri = text(item, "uri").filter(|u| u.starts_with("spotify:page:"))?;
            let title = title(&item["content"]["data"]["data"]["cardRepresentation"]["title"])?;
            (!title.trim().is_empty()).then_some(Category { uri, title })
        })
        .filter(|c| seen.insert(c.uri.clone()));
    Some(items.collect())
}

fn section(raw: &Value) -> Option<HomeSection> {
    let head = &raw["data"]["title"];
    let items: Vec<_> = list(&raw["sectionItems"]["items"])
        .iter()
        .filter_map(|i| home_item(&i["content"]))
        .collect();
    (!items.is_empty()).then_some(HomeSection {
        uri: text(raw, "uri").unwrap_or_default(),
        title: title(head).or_else(|| text(head, "text")),
        kind: text(&raw["data"], "__typename")?,
        total: number(&raw["sectionItems"]["totalCount"]).unwrap_or(0),
        items,
    })
}

fn home_item(content: &Value) -> Option<HomeItem> {
    let data = &content["data"];
    match content["__typename"].as_str()? {
        "PlaylistResponseWrapper" => Some(HomeItem::Playlist {
            playlist: playlist(data, None)?,
            format: text(data, "format"),
            color: text(
                &data["images"]["items"][0]["extractedColors"]["colorDark"],
                "hex",
            ),
            made_for: list(&data["attributes"])
                .iter()
                .find(|a| a["key"] == "madeFor.username")
                .and_then(|a| text(a, "value")),
        }),
        "AlbumResponseWrapper" => album(data, None).map(HomeItem::Album),
        "ArtistResponseWrapper" => artist(data, None).map(HomeItem::Artist),
        _ => None,
    }
}

fn rest_image(v: &Value) -> Option<String> {
    list(&v["images"]).iter().find_map(|i| text(i, "url"))
}

pub fn rest_page<T>(body: &Value, offset: u32, parse: impl Fn(&Value) -> Option<T>) -> Page<T> {
    let raw = list(&body["items"]);
    let more = !raw.is_empty() && body["next"].is_string();
    Page {
        items: raw.iter().filter_map(parse).collect(),
        total: number(&body["total"]),
        next: more.then_some(offset + raw.len() as u32),
    }
}

pub fn rest_artist(v: &Value) -> Option<Artist> {
    Some(Artist {
        id: text(v, "id")?,
        name: text(v, "name").unwrap_or_default(),
        image: rest_image(v),
    })
}

pub fn rest_track(v: &Value) -> Option<Track> {
    let on = &v["album"];
    Some(Track {
        id: text(v, "id")?,
        name: text(v, "name").filter(|n| !n.trim().is_empty())?,
        artists: list(&v["artists"]).iter().filter_map(rest_artist).collect(),
        album: text(on, "id").map(|id| Album {
            id,
            name: text(on, "name").unwrap_or_default(),
            kind: text(on, "album_type"),
            image: rest_image(on),
            release_date: text(on, "release_date"),
            ..Default::default()
        }),
        duration_ms: v["duration_ms"].as_u64().unwrap_or(0),
        explicit: v["explicit"].as_bool().unwrap_or(false),
        isrc: text(&v["external_ids"], "isrc"),
        playable: None,
    })
}
