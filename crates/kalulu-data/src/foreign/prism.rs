//! I file che Prism mette nella copia accanto al database: playlist, album e artisti preferiti.

use super::*;
use serde_json::Value;

const LOCAL: &str = "files/library/prism.json";
const REMOTE: &str = "files/offline/library.json";
const PAGES: &str = "files/offline/pages/";
const ARTISTS: &str = "shared_prefs/artist_prefs.xml";

fn page_name(id: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    id.chars().map(|c| if safe(c) { c } else { '_' }).collect()
}

pub fn is_companion(entry: &str) -> bool {
    let page = entry
        .strip_prefix(PAGES)
        .and_then(|p| p.strip_suffix(".json"));
    [LOCAL, REMOTE, ARTISTS].contains(&entry)
        || page.is_some_and(|p| !p.is_empty() && page_name(p) == p)
}

fn text(v: &Value, key: &str) -> Option<String> {
    match &v[key] {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn yes(v: &Value, key: &str) -> bool {
    v[key] == true
}

fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v[key].as_array().map_or(&[], Vec::as_slice)
}

pub fn artists(v: &Value) -> Option<Vec<ArtistRef>> {
    let artist = |a: &Value| {
        Some(ArtistRef {
            id: channel(text(a, "id")),
            name: full(text(a, "name"))?,
        })
    };
    Some(v.as_array()?.iter().filter_map(artist).collect())
}

fn song(v: &Value) -> Option<ForeignSong> {
    let id = text(v, "id")?;
    Some(ForeignSong {
        title: text(v, "title")?,
        artists: artists(&v["artists"]).unwrap_or_default(),
        album_id: text(&v["album"], "id"),
        album: text(&v["album"], "title"),
        duration: v["durationSec"]
            .as_u64()
            .filter(|d| *d > 0)
            .map(|d| d as u32),
        thumbnail: text(v, "thumbnail"),
        explicit: yes(v, "explicit"),
        local: id.starts_with("local:"),
        live: yes(v, "isLive"),
        video: yes(v, "isVideo"),
        uploaded: yes(v, "isUpload"),
        episode: yes(v, "isEpisode"),
        id,
        ..Default::default()
    })
}

fn bookmark(v: &Value, name: &str, at: i64) -> Option<Bookmark> {
    Some(Bookmark {
        id: text(v, "id")?,
        name: text(v, name)?,
        thumbnail: text(v, "thumbnail"),
        at,
        year: None,
    })
}

/// I brani di una raccolta; quello che il database non sapeva si impara da qui.
fn members(
    v: &Value,
    songs: &mut Vec<ForeignSong>,
    places: &mut HashMap<String, usize>,
) -> Option<Vec<String>> {
    let mut ids = Vec::new();
    for item in list(v, "songs") {
        let new = song(item)?;
        ids.push(new.id.clone());
        let Some(old) = places.get(&new.id).map(|i| &mut songs[*i]) else {
            places.insert(new.id.clone(), songs.len());
            songs.push(new);
            continue;
        };
        if old.title.trim().is_empty() || old.title == old.id {
            old.title = new.title;
        }
        if old.artists.is_empty() {
            old.artists = new.artists;
        }
        old.album_id = full(old.album_id.take()).or(new.album_id);
        old.album = full(old.album.take()).or(new.album);
        old.duration = old.duration.or(new.duration);
        old.thumbnail = full(old.thumbnail.take()).or(new.thumbnail);
        old.explicit |= new.explicit;
        old.local |= new.local;
        old.live |= new.live;
        old.video |= new.video;
        old.uploaded |= new.uploaded;
        old.episode |= new.episode;
    }
    Some(ids)
}

/// `None` se i file sono rovinati: meglio non portare qui mezza libreria.
pub fn complete(mut library: Library, files: &HashMap<String, String>) -> Option<Library> {
    if library.app != ForeignApp::Prism {
        return Some(library);
    }
    let now = now_ms();
    let read = |name: &str| -> Option<Option<Value>> {
        let Some(text) = files.get(name) else {
            return Some(None);
        };
        let value: Value = serde_json::from_str(text).ok()?;
        value.is_object().then_some(Some(value))
    };
    let mut places = library
        .songs
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id.clone(), i))
        .collect();
    if let Some(local) = read(LOCAL)? {
        for item in list(&local, "lists") {
            library.playlists.push(ForeignPlaylist {
                name: text(item, "title")?,
                songs: members(item, &mut library.songs, &mut places)?,
                editable: true,
                source: full(text(item, "id")),
                description: text(item, "description"),
                created: item["createdAt"].as_i64(),
                updated: item["updatedAt"].as_i64(),
                ..Default::default()
            });
        }
        for album in list(&local, "albums") {
            let at = album["savedAt"].as_i64().unwrap_or(now);
            library.albums.push(bookmark(album, "title", at)?);
        }
    }
    if let Some(remote) = read(REMOTE)? {
        let of_kind = |key, kind: &'static str| {
            list(&remote, key)
                .iter()
                .filter(move |v| v["kind"] == *kind)
        };
        let mut seen = HashSet::new();
        for item in of_kind("playlists", "playlist").filter(|p| !yes(p, "isMix")) {
            let source = text(item, "id")?;
            let id = source.strip_prefix("VL").unwrap_or(&source).to_owned();
            if !seen.insert(source.clone()) || id.trim().is_empty() || id == "LM" || id == "SE" {
                continue;
            }
            let page = read(&format!("{PAGES}{}.json", page_name(&source)))?
                .filter(|p| !yes(p, "album"))
                .unwrap_or_default();
            library.playlists.push(ForeignPlaylist {
                name: text(item, "title")?,
                remote: Some(id),
                songs: members(&page, &mut library.songs, &mut places)?,
                editable: yes(&page, "owned"),
                description: text(&page, "description"),
                cover: text(item, "thumbnail"),
                ..Default::default()
            });
        }
        for artist in of_kind("artists", "artist") {
            library.artists.push(bookmark(artist, "title", now)?);
        }
        for album in of_kind("albums", "album") {
            library.albums.push(bookmark(album, "title", now)?);
        }
    }
    if let Some(xml) = files.get(ARTISTS) {
        if xml.to_lowercase().contains("<!doctype") {
            return None;
        }
        // I preferiti sono un di più: se non si leggono, il resto arriva lo stesso.
        let mut favorites = favorites(xml, now).unwrap_or_default();
        favorites.reverse();
        favorites.append(&mut library.artists);
        library.artists = favorites;
    }
    Some(library)
}

pub fn favorites(xml: &str, now: i64) -> Option<Vec<Bookmark>> {
    let document = roxmltree::Document::parse(xml).ok()?;
    let element = document
        .descendants()
        .find(|n| n.has_tag_name("string") && n.attribute("name") == Some("favorites"))?;
    let content: String = element
        .descendants()
        .filter(|n| n.is_text())
        .filter_map(|n| n.text())
        .collect();
    let list: Vec<Value> = serde_json::from_str(&content).ok()?;
    list.iter()
        .map(|a| {
            bookmark(
                a,
                "name",
                a["at"].as_i64().filter(|at| *at > 0).unwrap_or(now),
            )
        })
        .collect()
}
