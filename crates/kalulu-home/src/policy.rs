//! Come si riconoscono le righe di YouTube Music e come si uniscono quelle doppie.

use crate::filter::is_other_video;
use kalulu_youtube::pages::{Item, Section, Song};
use std::collections::{HashMap, HashSet};

/// Il codice con cui si confrontano gli elementi: la stessa cosa può arrivare con prefissi diversi.
pub fn key(item: &Item) -> String {
    if let Item::Playlist(p) = item
        && let Some(own) = own_playlist(&p.id)
    {
        return own.into();
    }
    if let Item::Link(link) = item
        && let Some(params) = link.params.as_ref().filter(|p| !p.trim().is_empty())
    {
        return format!("{}_{params}", link.id);
    }
    let id = item.id();
    let id = id.strip_prefix("VL").unwrap_or(id);
    id.strip_prefix("MPREb_").unwrap_or(id).into()
}

/// Le raccolte che esistono sia qui sia su YouTube.
fn own_playlist(id: &str) -> Option<&'static str> {
    Some(match id.strip_prefix("VL").unwrap_or(id) {
        "LM" | "liked" | "auto:liked" => "auto:liked",
        id if id.starts_with("LM:") => "auto:liked",
        "RDPN" | "podcasts" | "auto:podcasts" => "auto:podcasts",
        "SE" | "auto:SE" => "auto:SE",
        _ => return None,
    })
}

pub fn unique(items: impl IntoIterator<Item = Item>) -> Vec<Item> {
    let mut seen = HashSet::new();
    items.into_iter().filter(|i| seen.insert(key(i))).collect()
}

pub fn from(section: &Section, prefix: &str) -> bool {
    section
        .browse_id
        .as_ref()
        .is_some_and(|id| id.starts_with(prefix))
}

pub fn is_library(section: &Section, own_playlists: &HashSet<String>) -> bool {
    let id = section
        .browse_id
        .as_deref()
        .unwrap_or_default()
        .to_lowercase();
    let library = id == "vlse"
        || id.contains("library")
        || id.starts_with("femusic_liked")
        || id.starts_with("femusic_history");
    if library {
        return true;
    }
    if section.items.is_empty() || !section.items.iter().all(|i| matches!(i, Item::Playlist(_))) {
        return false;
    }
    let public = [
        "community",
        "charts",
        "new_releases",
        "listening_review",
        "immersive",
    ];
    if section.personal {
        return true;
    }
    if public.iter().any(|p| {
        id.strip_prefix("femusic_")
            .is_some_and(|rest| rest.starts_with(p))
    }) {
        return false;
    }
    let mine =
        |i: &Item| matches!(i, Item::Playlist(p) if p.editable) || own_playlists.contains(&key(i));
    section.items.iter().any(mine)
}

/// "Ascoltati in Shorts": brani scelti dai video, che non vanno nelle scelte rapide.
pub fn is_shorts(section: &Section) -> bool {
    let id = section.browse_id.as_deref().unwrap_or_default().trim();
    if from(section, "FEmusic_similar")
        || section
            .title_browse_id
            .as_ref()
            .is_some_and(|id| id.starts_with("UC"))
    {
        return false;
    }
    let id = id.strip_prefix("VL").unwrap_or(id).to_lowercase();
    if id == "ss" || id.contains("shorts") {
        return true;
    }
    let Some(title) = &section.title else {
        return false;
    };
    section.items.iter().any(|i| matches!(i, Item::Song(_))) && mentions_shorts(title)
}

fn mentions_shorts(title: &str) -> bool {
    let lower = title.to_lowercase();
    let latin = |c: Option<char>| c.is_some_and(|c| (c as u32) < 0x250 && c.is_alphanumeric());
    let word = lower.match_indices("shorts").any(|(at, word)| {
        !latin(lower[..at].chars().next_back()) && !latin(lower[at + word.len()..].chars().next())
    });
    word || ["ショート", "쇼츠", "शॉर्ट्स"]
        .iter()
        .any(|w| title.contains(w))
}

pub fn is_quick_picks(section: &Section) -> bool {
    from(section, "FEmusic_quickpicks") && !is_shorts(section)
}

pub fn is_moods(section: &Section) -> bool {
    from(section, "FEmusic_moods_and_genres")
        && section.items.iter().any(|i| matches!(i, Item::Link(_)))
}

pub fn shorts_keys(sections: &[Section]) -> HashSet<String> {
    sections
        .iter()
        .filter(|s| is_shorts(s))
        .flat_map(|s| &s.items)
        .map(key)
        .collect()
}

/// Unisce le righe che portano nello stesso posto e quelle della libreria, senza elementi doppi.
pub fn merge(sections: Vec<Section>, own_playlists: &HashSet<String>) -> Vec<Section> {
    type Place = (String, Option<String>);
    let mut merged: Vec<Section> = Vec::new();
    let mut library = None;
    let mut places: HashMap<Place, usize> = HashMap::new();
    let mut titles: HashMap<String, usize> = HashMap::new();
    let full = |s: &Option<String>| s.clone().filter(|s| !s.trim().is_empty());
    let place = |s: &Section| -> Option<Place> { Some((full(&s.browse_id)?, full(&s.params))) };
    for mut section in sections {
        section.items = unique(section.items);
        if section.items.is_empty() {
            continue;
        }
        let here = place(&section);
        let title = full(&section.title).map(|t| t.trim().to_lowercase());
        let title = title.filter(|_| here.as_ref().is_none_or(|(_, params)| params.is_none()));
        let of_library =
            is_library(&section, own_playlists) && !section.items.iter().any(Item::is_podcast);
        let same = if of_library {
            library
        } else {
            let by_title = |i: &usize| {
                let there = place(&merged[*i]);
                here.is_none() || there.is_none() || here == there
            };
            let by_place = here.as_ref().and_then(|p| places.get(p)).copied();
            by_place.or_else(|| titles.get(title.as_ref()?).copied().filter(by_title))
        };
        let index = match same {
            Some(index) => {
                let items = std::mem::take(&mut merged[index].items);
                merged[index].items = unique(items.into_iter().chain(section.items));
                index
            }
            None => {
                merged.push(section);
                merged.len() - 1
            }
        };
        if of_library {
            library = Some(index);
        }
        if of_library || same.is_none() {
            if let Some(here) = here {
                places.insert(here, index);
            }
            if let Some(title) = title {
                if of_library {
                    titles.insert(title, index);
                } else {
                    titles.entry(title).or_insert(index);
                }
            }
        }
    }
    merged
}

/// Senza account le classifiche sono quelle del paese, non di chi ascolta.
pub fn without_regional_charts(mut sections: Vec<Section>, signed_in: bool) -> Vec<Section> {
    sections.retain(|s| signed_in || !from(s, "FEmusic_charts"));
    sections
}

pub fn without_other_videos(sections: Vec<Section>) -> Vec<Section> {
    let clean = |mut section: Section| {
        section
            .items
            .retain(|i| !matches!(i, Item::Song(s) if is_other_video(s)));
        (!section.items.is_empty()).then_some(section)
    };
    sections.into_iter().filter_map(clean).collect()
}

/// Quello che resta tolto ciò che ha già una riga sua.
pub fn uncategorized(sections: &[Section]) -> Vec<Section> {
    let rest = |section: &Section| {
        let mut section = section.clone();
        let podcasts = from(&section, "FEmusic_library_non_music_audio")
            || from(&section, "FEmusic_library_podcast");
        let library = from(&section, "FEmusic_library");
        let has = |p: &str| from(&section, p);
        let taken: fn(&Item) -> bool = if has("FEmusic_charts") {
            |i| matches!(i, Item::Song(_))
        } else if has("FEmusic_new_releases") {
            |i| matches!(i, Item::Album(_))
        } else if has("FEmusic_listening_review") || has("FEmusic_community") {
            |i| matches!(i, Item::Playlist(_))
        } else if has("FEmusic_immersive") {
            |i| matches!(i, Item::Podcast(_))
        } else if is_moods(&section) {
            |i| matches!(i, Item::Link(_))
        } else if is_quick_picks(&section)
            || has("FEmusic_listen_again")
            || has("FEmusic_forgotten_favorites")
        {
            |i| matches!(i, Item::Song(_))
        } else if has("FEmusic_similar") {
            |_| true
        } else {
            |_| false
        };
        let kept = |i: &Item| match (library, podcasts) {
            (true, true) => i.is_podcast(),
            (true, false) => matches!(i, Item::Album(_)),
            _ => !taken(i),
        };
        section.items = unique(std::mem::take(&mut section.items).into_iter().filter(kept));
        (!section.items.is_empty()).then_some(section)
    };
    sections.iter().filter_map(rest).collect()
}

/// I brani delle righe che portano a questa pagina.
pub fn songs_of(sections: &[Section], prefix: &str) -> Vec<Song> {
    let songs = sections
        .iter()
        .filter(|s| from(s, prefix))
        .flat_map(|s| &s.items);
    songs
        .filter_map(|i| {
            if let Item::Song(s) = i {
                Some(s.clone())
            } else {
                None
            }
        })
        .collect()
}

pub fn quick_picks_of(sections: &[Section]) -> Vec<Song> {
    let shorts = shorts_keys(sections);
    let songs = sections
        .iter()
        .filter(|s| is_quick_picks(s))
        .flat_map(|s| &s.items);
    let songs = songs.filter(|i| !shorts.contains(&key(i)));
    songs
        .filter_map(|i| {
            if let Item::Song(s) = i {
                Some(s.clone())
            } else {
                None
            }
        })
        .collect()
}
