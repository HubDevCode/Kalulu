//! Trova il video di un brano, o il brano di un video, quando YouTube non li collega da solo.

use crate::names::{core_title, plain, similarity};
use crate::pages::{Filter, Item, Song, VideoKind};
use crate::{Counterpart, Error, YouTube};
use regex::Regex;
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// Versioni che non sono quella originale.
static VARIANT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(remix|remaster|cover|karaoke|instrumental|acapella|a cappella|reverb|slowed|sped ?up|bass ?boosted|nightcore|tutorial|lyrics?|loop|8d|extended|new ?version|alternate ?version|re ?recorded|remake|re ?mastered|\d{4} ?version|deluxe ?version|ai|live|acoustic|visuali[sz]er|audio ?only|fan ?made|reaction|behind ?the ?scenes|trailer|teaser|from ?the ?album|10 ?hours|1 ?hour|compilation|mashup|mega ?mix|medley)\b").unwrap()
});
const OTHER: &[&str] = &[
    "cover",
    "remix",
    "mashup",
    "medley",
    "karaoke",
    "instrumental",
    "tribute",
    "parody",
    "reaction",
    "tutorial",
    "how to play",
    "lesson",
    "fan made",
    "fanmade",
    "slowed",
    "sped up",
    "speed up",
    "nightcore",
];

fn variants(title: &str) -> BTreeSet<String> {
    VARIANT
        .find_iter(title)
        .map(|m| m.as_str().into())
        .collect()
}

fn artist_names(song: &Song) -> Vec<String> {
    song.artists
        .iter()
        .map(|a| plain(&a.name))
        .filter(|n| !n.is_empty())
        .collect()
}

/// `Artista - Titolo` senza l'artista.
fn strip_artist<'a>(title: &'a str, artists: &[Song]) -> &'a str {
    let names = artists
        .iter()
        .flat_map(|s| &s.artists)
        .map(|a| a.name.trim());
    for name in names.filter(|n| !n.is_empty()) {
        let start = title
            .get(..name.len())
            .filter(|t| t.to_lowercase() == name.to_lowercase());
        let rest = start.map(|_| title[name.len()..].trim_start());
        if let Some(rest) =
            rest.and_then(|r| r.strip_prefix(['-', '–', '—', '~', '|', '/', '•', ':']))
        {
            return rest.trim();
        }
    }
    title
}

fn shares_artist(a: &Song, b: &Song) -> bool {
    a.artists
        .iter()
        .any(|x| x.id.is_some() && b.artists.iter().any(|y| x.id == y.id))
}

fn title_matches(video: &str, core: &str) -> bool {
    let near = |text: &str| {
        let text = core_title(text);
        let rest = text.strip_prefix(core).map(str::trim);
        text == core
            || rest.is_some_and(|r| r.chars().all(|c| c.is_ascii_digit() || c == ' '))
            || (!text.is_empty() && similarity(&text, core) >= 0.85)
    };
    near(video)
        || video
            .split([':', '|', '/', '•'])
            .chain(video.split(" - "))
            .any(near)
}

fn seconds(song: &Song) -> Option<i64> {
    song.duration.filter(|d| *d > 0).map(i64::from)
}

fn best_video(song: &Song, found: Vec<Song>) -> Option<Song> {
    let core = core_title(&song.title);
    let names = artist_names(song);
    let score = |video: &Song| -> Option<i32> {
        let (title, wanted) = (plain(&video.title), plain(&song.title));
        let has = |t: &str, word: &str| format!(" {t} ").contains(&format!(" {word} "));
        if let (Some(a), Some(b)) = (seconds(song), seconds(video))
            && b > a * 2
            && b - a > 90
        {
            return None;
        }
        if !video.is_video()
            || core.chars().count() < 2
            || OTHER.iter().any(|w| has(&title, w) && !has(&wanted, w))
        {
            return None;
        }
        let bare = strip_artist(&video.title, std::slice::from_ref(song));
        if !title_matches(bare, &core) {
            return None;
        }
        let same_artist = if song.artists.iter().any(|a| a.id.is_some()) {
            shares_artist(song, video)
        } else {
            let theirs = artist_names(video);
            names.is_empty()
                || names.iter().any(|n| {
                    theirs
                        .iter()
                        .any(|t| t.contains(n.as_str()) || n.contains(t.as_str()))
                })
        };
        let in_title = names
            .iter()
            .any(|n| n.chars().count() >= 3 && title.contains(n.as_str()));
        let official = video.kind == Some(VideoKind::Official);
        let close = [core_title(&video.title), core_title(bare)]
            .iter()
            .map(|t| similarity(t, &core))
            .fold(0.0, f64::max);
        if !(in_title || (same_artist && (official || close >= 0.85))) {
            return None;
        }
        let mut score = if official { 4 } else { 1 };
        score += if close >= 0.95 {
            3
        } else if close >= 0.8 || title.contains(&wanted) {
            2
        } else {
            1
        };
        if seconds(song)
            .zip(seconds(video))
            .is_some_and(|(a, b)| (a - b).abs() <= 30)
        {
            score += 2;
        }
        if VARIANT.is_match(&core_title(&video.title)) && !VARIANT.is_match(&core) {
            score -= 10;
        }
        (score > 0).then_some(score)
    };
    let scored = found
        .into_iter()
        .enumerate()
        .filter_map(|(i, s)| Some((score(&s)?, std::cmp::Reverse(i), s)));
    scored.max_by_key(|s| (s.0, s.1)).map(|s| s.2)
}

fn best_song(video: &Song, found: Vec<Song>) -> Option<Song> {
    let core = core_title(strip_artist(&video.title, std::slice::from_ref(video)));
    if video.kind == Some(VideoKind::Live) || core.is_empty() || VARIANT.is_match(&core) {
        return None;
    }
    let names = artist_names(video);
    let good = |song: &Song| {
        let length = match (seconds(video), seconds(song)) {
            (Some(video), Some(song)) => {
                song - video <= 30 && (video <= song * 2 || video - song <= 90)
            }
            _ => true,
        };
        let artist =
            shares_artist(video, song) || artist_names(song).iter().any(|n| names.contains(n));
        !song.is_video()
            && song.id != video.id
            && core_title(&song.title) == core
            && length
            && artist
    };
    let rank = |song: &Song| {
        let off = seconds(video)
            .zip(seconds(song))
            .map_or(i64::MAX, |(a, b)| (a - b).abs());
        (
            !shares_artist(video, song),
            song.kind != Some(VideoKind::Song),
            off,
        )
    };
    found.into_iter().filter(good).min_by_key(rank)
}

impl YouTube {
    /// Il video di un brano o il brano di un video, prima come li collega YouTube e poi cercandoli.
    pub fn other_version(&self, song: &Song) -> Result<Option<Counterpart>, Error> {
        if let Ok(Some(found)) = self.counterpart(&song.id) {
            let same = found.song.as_ref().is_none_or(|other| {
                !song.is_video()
                    || variants(&core_title(&other.title)) == variants(&core_title(&song.title))
            });
            if same {
                return Ok(Some(found));
            }
        }
        let artists: Vec<&str> = song
            .artists
            .iter()
            .map(|a| a.name.trim())
            .filter(|n| !n.is_empty())
            .take(2)
            .collect();
        let songs = |query: &str, filter| -> Result<Vec<Song>, Error> {
            let items = self.search_only(query.trim(), filter)?.items;
            Ok(items
                .into_iter()
                .filter_map(|i| if let Item::Song(s) = i { Some(s) } else { None })
                .collect())
        };
        let found = if song.is_video() {
            let query = format!("{} {}", song.title.trim(), artists.first().unwrap_or(&""));
            best_song(song, songs(&query, Filter::Songs)?)
        } else {
            let query = format!("{} {}", song.title.trim(), artists.join(" "));
            let first = best_video(
                song,
                songs(&format!("{query} official video"), Filter::Videos)?,
            );
            match first {
                Some(video) if video.kind == Some(VideoKind::Official) => Some(video),
                first => {
                    let wide = best_video(song, songs(&query, Filter::Videos)?);
                    wide.filter(|v| first.is_none() || v.kind == Some(VideoKind::Official))
                        .or(first)
                }
            }
        };
        Ok(found.map(|song| Counterpart {
            id: song.id.clone(),
            song: Some(song),
            map: Vec::new(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::ArtistRef;

    fn song(id: &str, title: &str, artist: &str, kind: VideoKind, duration: u32) -> Song {
        let artists = vec![ArtistRef {
            id: None,
            name: artist.into(),
        }];
        Song {
            id: id.into(),
            title: title.into(),
            artists,
            kind: Some(kind),
            duration: Some(duration),
            ..Default::default()
        }
    }

    #[test]
    fn brano_e_video() {
        use VideoKind::*;
        let track = song("t", "Hello", "Adele", Song, 296);
        let videos = vec![
            song("1", "Hello (Karaoke)", "Adele", User, 296),
            song("2", "Hello (Live)", "Adele", Live, 300),
            song(
                "3",
                "Adele - Hello (Official Music Video)",
                "Adele",
                Official,
                367,
            ),
            song("4", "Hello from the other side", "Adele", User, 296),
        ];
        assert_eq!(best_video(&track, videos.clone()).unwrap().id, "3");
        assert!(best_video(&song("t", "Skyfall", "Adele", Song, 280), videos).is_none());
        let tracks = vec![
            song("a", "Hello", "Lionel Richie", Song, 296),
            song("b", "Hello (Remix)", "Adele", Song, 296),
            song("c", "Hello", "Adele", Song, 296),
        ];
        let video = song(
            "v",
            "Adele - Hello (Official Music Video)",
            "Adele",
            Official,
            367,
        );
        assert_eq!(best_song(&video, tracks.clone()).unwrap().id, "c");
        assert!(best_song(&song("v", "Hello (Live)", "Adele", Live, 300), tracks).is_none());
    }
}
