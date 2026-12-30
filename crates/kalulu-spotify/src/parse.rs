//! Legge le risposte di Spotify. Un elemento che non si capisce si salta, non rompe la pagina.

use crate::dates::parse_iso;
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
        let artist = |a: &Value| Some(Artist { id: id_of_gid(&a["gid"])?, name: text(a, "name")?, ..Default::default() });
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
        ..Default::default()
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
        ..Default::default()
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

/// Quando una cosa è entrata in libreria e quando è stata ascoltata, se Spotify lo dice.
fn dates(entry: &Value) -> Dates {
    let at = |key: &str| parse_iso(entry[key]["isoString"].as_str()?);
    Dates {
        added: at("addedAt"),
        played: at("playedAt"),
    }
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
                library: dates(entry),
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
                library: dates(entry),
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
    parse: impl Fn(&Value, Option<&str>, Dates) -> Option<T>,
) -> Option<Page<T>> {
    let node = &data["me"]["libraryV3"];
    let item = |entry: &Value| {
        let wrapper = &entry["item"];
        let right = wrapper["__typename"]
            .as_str()?
            .to_lowercase()
            .contains(kind);
        right.then(|| parse(&wrapper["data"], wrapper["_uri"].as_str(), dates(entry)))?
    };
    node.is_object().then(|| page(node, offset, limit, item))
}

pub fn library_artists(data: &Value, offset: u32, limit: u32) -> Option<Page<Artist>> {
    library(data, offset, limit, "artist", |d, uri, library| {
        Some(Artist {
            library,
            ..artist(d, uri)?
        })
    })
}

pub fn library_albums(data: &Value, offset: u32, limit: u32) -> Option<Page<Album>> {
    library(data, offset, limit, "album", |d, uri, library| {
        Some(Album {
            library,
            ..album(d, uri)?
        })
    })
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

/// La biografia: via tutti i tag, ma i paragrafi restano separati.
fn biography(html: &str) -> Option<String> {
    static BLOCK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)<br\s*/?>|</(?:p|div|li|h[1-6])\s*>").unwrap());
    static TAG: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"</?[a-zA-Z][^<>]*>").unwrap());
    static GAP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]*\n[ \t]*").unwrap());
    static HOLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n{3,}").unwrap());
    let out = html.replace("\r\n", "\n");
    let out = BLOCK.replace_all(&out, "\n");
    let out = plain(&TAG.replace_all(&out, ""));
    let out = GAP.replace_all(&out, "\n");
    let out = HOLE.replace_all(&out, "\n\n");
    Some(out.trim().to_owned()).filter(|t| !t.is_empty())
}

/// Le uscite di un gruppo, dalla più recente, con la data intera. Di ognuna c'è una sola edizione: le altre
/// avrebbero lo stesso nome. Salta quelle senza nome e quelle già in `seen`.
fn releases(group: &Value, seen: &mut HashSet<String>) -> Vec<Album> {
    let one = |a: &Value| {
        let found = album(a, None).filter(|a| !a.name.trim().is_empty())?;
        let date = &a["date"];
        let part = |key: &str| number(&date[key]);
        let release_date = match (part("year"), part("month"), part("day")) {
            (Some(y), Some(m), Some(d)) => Some(format!("{y:04}-{m:02}-{d:02}")),
            (Some(y), Some(m), None) => Some(format!("{y:04}-{m:02}")),
            // Dell'ora non importa.
            _ => found.release_date.as_deref().map(|d| d.get(..10).unwrap_or(d).to_owned()),
        };
        Some(Album { release_date, ..found })
    };
    let mut found: Vec<Album> = list(&group["items"])
        .iter()
        .filter_map(|g| list(&g["releases"]["items"]).iter().find_map(one))
        .filter(|a| seen.insert(a.id.clone()))
        .collect();
    newest_first(&mut found);
    found
}

/// Un pezzo di tutta la discografia, senza distinguere i gruppi.
pub fn discography(data: &Value, offset: u32, limit: u32) -> Option<Page<Album>> {
    let all = &data["artistUnion"]["discography"]["all"];
    let next = page(all, offset, limit, |_| Some(()));
    all["items"].is_array().then(|| Page {
        items: releases(all, &mut HashSet::new()),
        total: next.total,
        next: next.next,
    })
}

/// Le playlist di un gruppo, nella loro busta o senza. Quelle non più visibili non hanno un nome.
fn playlists(group: &Value, seen: &mut HashSet<String>) -> Vec<Playlist> {
    list(&group["items"])
        .iter()
        .filter_map(|p| {
            let data = if p["data"].is_object() { &p["data"] } else { p };
            playlist(data, data["uri"].as_str().or(p["_uri"].as_str()))
        })
        .filter(|p| !p.name.trim().is_empty() && seen.insert(p.id.clone()))
        .collect()
}

pub fn artist_overview(data: &Value, uri: &str) -> Option<ArtistOverview> {
    let root = &data["artistUnion"];
    let (discography, around, profile) =
        (&root["discography"], &root["relatedContent"], &root["profile"]);
    let (mut own, mut lists) = (HashSet::new(), HashSet::new());
    let mut seen = HashSet::new();
    let albums = list(&discography["albums"]["items"])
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
        albums: albums
            .filter_map(|a| album(a, None))
            .filter(|a| seen.insert(a.id.clone()))
            .collect(),
        newest_albums: releases(&discography["albums"], &mut own),
        singles: releases(&discography["singles"], &mut own),
        compilations: releases(&discography["compilations"], &mut own),
        appears_on: releases(&around["appearsOn"], &mut own),
        playlists: playlists(&profile["playlistsV2"], &mut lists),
        featured_on: [&around["featuringV2"], &around["discoveredOnV2"]]
            .into_iter()
            .flat_map(|group| playlists(group, &mut lists))
            .collect(),
        biography: profile["biography"]["text"].as_str().and_then(biography),
        monthly_listeners: root["stats"]["monthlyListeners"].as_u64().filter(|n| *n > 0),
        more_releases: ["albums", "singles", "compilations"].iter().any(|key| {
            let group = &discography[*key];
            group["totalCount"].as_u64() > Some(list(&group["items"]).len() as u64)
        }),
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
        ..Default::default()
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const URI: &str = "spotify:artist:mare";

    fn release(id: &str, name: &str, date: Value) -> Value {
        json!({ "releases": { "items": [{ "uri": format!("spotify:album:{id}"), "name": name, "type": "ALBUM", "date": date }] } })
    }

    fn list_card(id: &str, name: &str) -> Value {
        json!({ "data": { "__typename": "Playlist", "uri": format!("spotify:playlist:{id}"), "name": name, "ownerV2": { "data": { "name": "Vera Nova" } } } })
    }

    fn ids(albums: &[Album]) -> Vec<&str> {
        albums.iter().map(|a| a.id.as_str()).collect()
    }

    fn lists(playlists: &[Playlist]) -> Vec<&str> {
        playlists.iter().map(|p| p.id.as_str()).collect()
    }

    #[test]
    fn the_whole_page_of_an_artist() {
        let day = |y: u32, m: u32, d: u32| json!({ "year": y, "month": m, "day": d });
        let data = json!({ "artistUnion": {
            "uri": URI,
            "profile": {
                "name": "Vera Nova",
                "biography": { "text": "<p>Nata a <a href=\"spotify:artist:x\">Porto</a> &amp; cresciuta in mare.</p><p>Canta <em>piano</em>,<br/>&#39;sempre&#39;.</p>" },
                "playlistsV2": { "items": [list_card("sue", "Le mie"), list_card("sue", "Le mie"), { "data": { "__typename": "NotFound" } }] },
            },
            "stats": { "monthlyListeners": 1_234_567, "followers": 9 },
            "discography": {
                "topTracks": { "items": [{ "track": { "uri": "spotify:track:onda", "name": "Onda" } }] },
                "albums": { "items": [release("vecchio", "Vecchio", day(2019, 5, 1)), release("maggio", "Maggio", day(2024, 5, 1)), release("giugno", "Giugno", day(2024, 6, 1))] },
                "singles": { "items": [release("solo", "Solo", json!({ "year": 2020 })), { "releases": { "items": [{ "uri": "spotify:album:iso", "name": "Iso", "date": { "isoString": "2023-01-02T00:00:00Z" } }, { "uri": "spotify:album:iso2", "name": "Iso" }] } }, release("giugno", "Giugno", day(2024, 6, 1)), release("vuoto", " ", day(2025, 1, 1))], "totalCount": 4 },
                "compilations": { "items": [release("meglio", "Il meglio", day(2022, 1, 1))] },
            },
            "relatedContent": {
                "relatedArtists": { "items": [{ "uri": "spotify:artist:altro", "profile": { "name": "Altro" } }] },
                "appearsOn": { "items": [release("meglio", "Il meglio", day(2022, 1, 1)), release("ospite", "Ospite", day(2021, 1, 1))] },
                "featuringV2": { "items": [list_card("onde", "Onde"), list_card("sue", "Le mie")] },
                "discoveredOnV2": { "items": [list_card("onde", "Onde"), list_card("sera", "Sera")] },
            },
        } });
        let page = artist_overview(&data, URI).unwrap();
        assert_eq!(page.top_tracks.len(), 1);
        assert_eq!(ids(&page.albums), ["vecchio", "maggio", "giugno"], "la home li vuole come prima");
        assert_eq!(ids(&page.newest_albums), ["giugno", "maggio", "vecchio"]);
        assert_eq!(ids(&page.singles), ["iso", "solo"]);
        assert_eq!(ids(&page.compilations), ["meglio"]);
        assert_eq!(ids(&page.appears_on), ["ospite"]);
        assert_eq!(lists(&page.playlists), ["sue"]);
        assert_eq!(page.playlists[0].owner_name.as_deref(), Some("Vera Nova"));
        assert_eq!(lists(&page.featured_on), ["onde", "sera"]);
        assert_eq!(page.related.len(), 1);
        assert_eq!(page.monthly_listeners, Some(1_234_567));
        assert_eq!(page.biography.as_deref(), Some("Nata a Porto & cresciuta in mare.\nCanta piano,\n'sempre'."));
        assert!(!page.more_releases);
    }

    #[test]
    fn the_rest_of_the_discography_goes_in_its_groups() {
        let one = |id: &str, kind: &str, year: u32| json!({ "releases": { "items": [{ "uri": format!("spotify:album:{id}"), "name": id, "type": kind, "date": { "year": year, "month": 1, "day": 1 } }] } });
        let overview = json!({ "artistUnion": { "profile": { "name": "Vera Nova" }, "discography": {
            "albums": { "items": [one("nuovo", "ALBUM", 2024)], "totalCount": 2 },
            "singles": { "items": [one("solo", "SINGLE", 2020)], "totalCount": 1 },
        }, "relatedContent": { "appearsOn": { "items": [one("raccolta", "COMPILATION", 2001), one("ospite", "ALBUM", 2002)] } } } });
        let page = artist_overview(&overview, URI).unwrap();
        assert!(page.more_releases);
        let all = json!({ "artistUnion": { "discography": { "all": { "totalCount": 9, "items": [
            one("nuovo", "ALBUM", 2024), one("ep", "EP", 2022), one("solo", "SINGLE", 2020), one("primo", "ALBUM", 2010), one("raccolta", "COMPILATION", 2001), one("altro", "AUDIOBOOK", 2000),
        ] } } } });
        let rest = discography(&all, 0, 50).unwrap();
        assert_eq!((rest.items.len(), rest.next), (6, Some(6)));
        let page = page.with_releases(rest.items);
        assert_eq!((ids(&page.newest_albums), ids(&page.singles), ids(&page.compilations)), (vec!["nuovo", "primo"], vec!["ep", "solo"], vec!["raccolta"]));
        assert_eq!((ids(&page.albums), ids(&page.appears_on)), (vec!["nuovo"], vec!["ospite"]));
        assert!(!page.more_releases && discography(&json!({}), 0, 50).is_none());
    }

    #[test]
    fn a_missing_branch_takes_nothing_else_away() {
        let data = json!({ "artistUnion": {
            "profile": { "name": "Vera Nova", "biography": { "text": "<p> </p>" }, "playlistsV2": null },
            "stats": { "monthlyListeners": 0 },
            "discography": { "albums": null, "singles": { "items": [null, {}, release("solo", "Solo", Value::Null)] }, "topTracks": {} },
            "relatedContent": { "discoveredOnV2": { "items": [list_card("sera", "Sera")] } },
        } });
        let page = artist_overview(&data, URI).unwrap();
        assert_eq!((page.artist.id.as_str(), page.artist.name.as_str()), ("mare", "Vera Nova"));
        assert_eq!((ids(&page.singles), lists(&page.featured_on)), (vec!["solo"], vec!["sera"]));
        let empty = page.newest_albums.is_empty() && page.compilations.is_empty() && page.appears_on.is_empty() && page.playlists.is_empty();
        assert!(empty && page.biography.is_none() && page.monthly_listeners.is_none());
        let bare = json!({ "artistUnion": { "profile": { "name": "Vera Nova" } } });
        assert_eq!(artist_overview(&bare, URI).unwrap().artist.name, "Vera Nova");
        assert!(artist_overview(&json!({}), URI).is_none());
    }

    #[test]
    #[ignore = "usa la rete"]
    fn a_real_artist_page() {
        let (spotify, id) = (crate::Spotify::anonymous(), "4tZwfgrHOc3mvqYlEYSvVi");
        let page = spotify.artist(id).unwrap().with_releases(spotify.discography(id).unwrap());
        let count = [page.newest_albums.len(), page.singles.len(), page.compilations.len(), page.appears_on.len(), page.playlists.len(), page.featured_on.len(), page.related.len()];
        println!("{:#?}", page.newest_albums.iter().chain(&page.singles).map(|a| (&a.name, &a.kind, &a.release_date)).collect::<Vec<_>>());
        println!("{count:?} {:?}", page.monthly_listeners);
        assert!(page.singles.len() > 10 && page.monthly_listeners.is_some() && page.biography.is_some());
    }
}
