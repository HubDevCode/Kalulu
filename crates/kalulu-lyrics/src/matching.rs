//! Riconosce se un risultato delle fonti è davvero il brano cercato.

use crate::sources::Request;
use regex::Regex;
use std::sync::LazyLock;

macro_rules! regex {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).unwrap());
    };
}
const DECORATORS: &str = r"official\s+music\s+video|official\s+video|official\s+lyric\s+video|official\s+audio|official\s+4k\s+video|official\s+hd\s+video|official\s+visualizer|official\s+visualiser|music\s+video|lyric\s+video|lyrics\s+video|full\s+video|clip\s+officiel|video\s+oficial|video\s+clip|videoclip|visualizer|visualiser|sing[- ]?along|singalong|audio\s+only|official";
static BRACKETED_DECORATOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)[\(\[\{{]\s*(?:{DECORATORS}|audio|video|mv|m/v|hd|hq|4k|1080p)\s*[\)\]\}}]"
    ))
    .unwrap()
});
static DECORATOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?i)\b(?:{DECORATORS}|mv|m/v|hd|hq|4k|1080p)\b")).unwrap()
});
regex!(NON_WORD, r"[^\p{L}\p{M}\p{N}]+");
regex!(
    FEATURED,
    r"(?i)[\(\[](?:feat\.?|ft\.?|featuring|with)[^\)\]]*[\)\]]|\b(?:feat\.?|ft\.?|featuring)\s+.*$"
);
regex!(
    ARTISTS,
    r"(?i)[,&/;、]|\b(?:feat\.?|ft\.?|featuring|with|x|and)\b"
);
regex!(SPACES, r"\s+");

/// Versioni diverse del brano, che hanno altri tempi o altre parole.
const VARIANTS: &[&str] = &[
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
    "reverb",
    "8d",
    "bass boosted",
    "live",
    "acoustic",
    "acapella",
];

pub fn plain(text: &str) -> String {
    NON_WORD
        .replace_all(&text.to_lowercase(), " ")
        .trim()
        .into()
}

fn core_title(text: &str) -> String {
    let bare = FEATURED.replace_all(text, " ");
    let bare = if bare.trim().is_empty() {
        text.into()
    } else {
        bare
    };
    let without = BRACKETED_DECORATOR.replace_all(&bare, " ").into_owned();
    let cleaned = plain(&DECORATOR.replace_all(&without, " "));
    if cleaned.is_empty() {
        plain(&bare)
    } else {
        cleaned
    }
}

/// Il titolo da cercare quando quello intero non trova niente.
pub fn short_title(text: &str) -> String {
    let bare = BRACKETED_DECORATOR.replace_all(text, " ").into_owned();
    let bare = SPACES
        .replace_all(FEATURED.replace_all(&bare, " ").trim(), " ")
        .into_owned();
    if bare.is_empty() { text.into() } else { bare }
}

fn has(text: &str, variant: &str) -> bool {
    format!(" {text} ").contains(&format!(" {variant} "))
}

pub fn title_matches(wanted: &str, found: &str) -> bool {
    let (a, b) = (plain(wanted), plain(found));
    if b.is_empty() || a == b {
        return !b.is_empty();
    }
    !VARIANTS.iter().any(|v| has(&a, v) != has(&b, v)) && core_title(wanted) == core_title(found)
}

fn artists(text: &str) -> Vec<String> {
    ARTISTS
        .split(text)
        .map(plain)
        .filter(|a| !a.is_empty())
        .collect()
}

pub fn artist_matches(wanted: &str, found: &str) -> bool {
    let (a, b) = (plain(wanted), plain(found));
    if a.is_empty() || a == b {
        return true;
    }
    let (wanted, found) = (artists(wanted), artists(found));
    wanted.iter().any(|a| {
        found.iter().any(|b| {
            a == b
                || (a.chars().count() >= 4
                    && b.chars().count() >= 4
                    && (a.contains(b.as_str()) || b.contains(a.as_str())))
        })
    })
}

/// Un risultato di lrc.red.
#[derive(Debug, Clone, Default)]
pub struct Candidate {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub seconds: f64,
    pub single: bool,
    pub timing: String,
}

regex!(
    RED_TITLE,
    r"(?i)[\(\[](?:feat\.?|ft\.?|with|prod\.?|bonus track|remaster(?:ed)?|official|music video|video|audio|lyrics?|visualizer|album version|explicit)[^\)\]]*[\)\]]|\b(?:feat\.?|ft\.?|with)\s+.*$"
);
regex!(RED_ARTISTS, r"(?i)[,&/]|\b(?:feat\.?|ft\.?|with|x)\b");
const MODIFIERS: &[&str] = &[
    "slowed",
    "reverb",
    "remix",
    "mixed",
    "dj mix",
    "mashup",
    "cover",
    "tribute",
    "karaoke",
    "instrumental",
    "acoustic",
    "sped up",
    "speed up",
    "live",
    "edit",
    "versión",
    "version",
    "bpm",
    "guitar",
    "piano",
    "lofi",
    "lo-fi",
    "nightcore",
    "club mix",
    "extended mix",
    "radio edit",
];

/// Quanto somiglia al brano; `None` se è sicuramente un altro.
pub fn score(request: &Request, item: &Candidate) -> Option<f64> {
    let near = |a: &str, b: &str| a.contains(b) || b.contains(a);
    let wanted = request.seconds().map_or(0.0, |s| s as f64);
    let known_length = wanted > 0.0 && item.seconds > 0.0;
    let difference = (item.seconds - wanted).abs();
    if known_length && difference > 2.0 {
        return None;
    }
    let mut score = 0.0;
    let (title, found) = (plain(&request.title), plain(&item.title));
    let base = |t: &str| plain(&RED_TITLE.replace_all(&t.to_lowercase(), ""));
    let (short, short_found) = (base(&request.title), base(&item.title));
    if !title.is_empty() && title == found {
        score += 50.0;
    } else if !short.is_empty() && !short_found.is_empty() {
        score += if short == short_found {
            35.0
        } else if near(&short, &short_found) {
            15.0
        } else {
            -40.0
        };
    }
    let (artist, found) = (plain(&request.artist), plain(&item.artist));
    if !artist.is_empty() && !found.is_empty() {
        let split = |t: &str| -> Vec<String> {
            RED_ARTISTS
                .split(t)
                .map(plain)
                .filter(|a| !a.is_empty())
                .collect()
        };
        score += if artist == found {
            30.0
        } else if near(&artist, &found) {
            15.0
        } else if split(&request.artist)
            .iter()
            .any(|a| split(&item.artist).iter().any(|b| near(a, b)))
        {
            10.0
        } else {
            return None;
        };
    }
    let (album, found) = (
        plain(request.album.as_deref().unwrap_or_default()),
        plain(&item.album),
    );
    if !album.is_empty() && !found.is_empty() {
        score += if album == found {
            35.0
        } else if near(&album, &found) {
            20.0
        } else {
            0.0
        };
        let single = album.contains("single");
        score += match (single, item.single) {
            (false, true) => -15.0,
            (true, true) => 10.0,
            _ => 0.0,
        };
    }
    if known_length {
        score += if difference == 0.0 {
            25.0
        } else if difference <= 1.0 {
            20.0
        } else {
            15.0
        };
    }
    score += match item.timing.as_str() {
        "word" => 15.0,
        "line" => 8.0,
        _ => -10.0,
    };
    let modifiers = |title: &str, album: &str| -> Vec<&str> {
        let (title, album) = (title.to_lowercase(), album.to_lowercase());
        MODIFIERS
            .iter()
            .copied()
            .filter(|m| title.contains(m) || album.contains(m))
            .collect()
    };
    let own = modifiers(&request.title, request.album.as_deref().unwrap_or_default());
    let extra = modifiers(&item.title, &item.album)
        .iter()
        .filter(|m| !own.contains(m))
        .count();
    Some(score - 30.0 * extra as f64)
}

// --- Apple Music, da cui arrivano i testi di Paxsenix ---

regex!(APPLE_BRACKETS, r"\(.*?\)|\[.*?\]|【.*?】");
regex!(APPLE_FEATURED, r"\bfeat\.?.*$|\bft\.?.*$");
regex!(APPLE_OTHER, r"[^a-z0-9]+");
regex!(
    APPLE_ARTISTS,
    r"(?i),|&|\+|/|\bx\b|\bvs\.?\b|\band\b|\bfeat\.?\b|\bft\.?\b|\bfeaturing\b|\bwith\b"
);
regex!(MIXED, r"\bmixed\b");
regex!(REMIX, r"\bremix\b");
const TAGS: &str = r"\b(?:ver\.?|version|remix|acoustic|live|instrumental|extended|radio\s*edit|remaster(?:ed)?|clean|explicit|english|japanese|korean|chinese|mandarin|cantonese|spanish|thai|vietnamese|german|french|italian|portuguese|russian|hindi|indonesian|malay|arabic|filipino|tagalog)\b";
static APPLE_TAGS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)\((?:[^()]*{TAGS}[^()]*)\)|\[(?:[^\[\]]*{TAGS}[^\[\]]*)\]"
    ))
    .unwrap()
});

fn apple_plain(text: &str) -> String {
    let text: String = text.to_lowercase().chars().take(1024).collect();
    let text = APPLE_BRACKETS.replace_all(&text, " ");
    let text = APPLE_FEATURED.replace_all(&text, " ");
    APPLE_OTHER.replace_all(&text, " ").trim().into()
}

pub fn similarity(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 1.0;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = if x == y {
                corner
            } else {
                1 + corner.min(row[j]).min(row[j + 1])
            };
            corner = std::mem::replace(&mut row[j + 1], next);
        }
    }
    1.0 - row[b.len()] as f64 / longest as f64
}

/// Punteggio di un brano di Apple Music; sotto 40 non va bene.
pub fn apple_score(
    request: &Request,
    title: &str,
    artist: &str,
    album: Option<&str>,
    length: Option<u64>,
) -> f64 {
    let mut score = 0.0;
    if let (Some(wanted), Some(length)) = (request.duration_ms.filter(|d| *d > 0), length) {
        score += match wanted.abs_diff(length) {
            0..=2_000 => 30.0,
            2_001..=5_000 => 20.0,
            5_001..=10_000 => 5.0,
            _ => -30.0,
        };
    }
    let near = |a: &str, b: &str| a.contains(b) || b.contains(a);
    let bare = |t: &str| apple_plain(&APPLE_TAGS.replace_all(t, " "));
    let (wanted, found) = (bare(&request.title), bare(title));
    let likeness = similarity(&wanted, &found);
    score += if wanted == found {
        90.0
    } else if near(&wanted, &found) {
        60.0 + likeness * 20.0
    } else if likeness >= 0.75 {
        likeness * 70.0
    } else {
        likeness * 30.0
    };
    let same = |a: &str, b: &str| near(a, b) || similarity(a, b) >= 0.82;
    let tags = |t: &str| -> Vec<String> {
        // Senza parentesi, altrimenti sparirebbero insieme al loro contenuto.
        let inside = APPLE_TAGS
            .find_iter(t)
            .map(|m| apple_plain(m.as_str().trim_matches(['(', ')', '[', ']'])));
        inside.filter(|t| !t.is_empty()).collect()
    };
    let (own, theirs) = (tags(&request.title), tags(title));
    score += match (own.is_empty(), theirs.is_empty()) {
        (true, true) => 0.0,
        (false, false) if own.iter().any(|a| theirs.iter().any(|b| same(a, b))) => 25.0,
        (false, false) => -70.0,
        (false, true) => -50.0,
        (true, false) => -35.0,
    };
    let only_theirs =
        |r: &Regex| r.is_match(&title.to_lowercase()) && !r.is_match(&request.title.to_lowercase());
    score -= if only_theirs(&MIXED) { 60.0 } else { 0.0 };
    score -= if only_theirs(&REMIX) { 40.0 } else { 0.0 };
    let split = |t: &str| -> Vec<String> {
        APPLE_ARTISTS
            .split(t)
            .map(apple_plain)
            .filter(|a| !a.is_empty())
            .collect()
    };
    let (own, theirs) = (split(&request.artist), split(artist));
    let share = |a: &[String], b: &[String]| {
        a.iter().filter(|x| b.iter().any(|y| same(x, y))).count() as f64 / a.len().max(1) as f64
    };
    let overlap = share(&own, &theirs).max(share(&theirs, &own));
    score += if overlap == 0.0 {
        -40.0
    } else {
        overlap * 60.0
    };
    let album_matches = |a: &str| {
        album.is_some_and(|b| !b.is_empty() && similarity(&apple_plain(a), &apple_plain(b)) >= 0.8)
    };
    if request
        .album
        .as_deref()
        .filter(|a| !a.trim().is_empty())
        .is_some_and(album_matches)
    {
        score += 15.0;
    }
    score
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(title: &str, artist: &str, ms: u64) -> Request {
        Request {
            title: title.into(),
            artist: artist.into(),
            duration_ms: Some(ms),
            ..Default::default()
        }
    }

    #[test]
    fn titoli_e_artisti() {
        assert!(title_matches("Hello (Official Video)", "hello"));
        assert!(title_matches("Hello (feat. Bob)", "Hello"));
        assert!(!title_matches("Hello", "Hello (Remix)") && !title_matches("Hello", "Hello World"));
        assert!(title_matches("Hello (Remix)", "Hello - Remix"));
        assert!(
            artist_matches("Muse & Bob", "MUSE")
                && artist_matches("", "x")
                && !artist_matches("Muse", "Queen")
        );
        assert_eq!(short_title("Hello (feat. Bob) [Official Video]"), "Hello");
    }

    #[test]
    fn punteggi() {
        let r = request("Hello", "Adele", 200_000);
        let item = |title: &str, artist: &str, seconds| {
            score(
                &r,
                &Candidate {
                    title: title.into(),
                    artist: artist.into(),
                    seconds,
                    timing: "word".into(),
                    ..Default::default()
                },
            )
        };
        assert_eq!(item("Hello", "Adele", 200.0), Some(120.0));
        assert_eq!(
            (item("Hello", "Adele", 203.0), item("Hello", "Queen", 200.0)),
            (None, None)
        );
        assert_eq!(
            item("Hello (Live)", "Adele", 200.0),
            Some(15.0 + 30.0 + 25.0 + 15.0 - 30.0)
        );
        let apple = |title, artist, ms| apple_score(&r, title, artist, None, Some(ms));
        assert_eq!(apple("Hello", "Adele", 200_500), 180.0);
        assert!(
            apple("Hello (Remix)", "Adele", 200_500) < 110.0
                && apple("Other", "Queen", 100_000) < 40.0
        );
        assert!((similarity("kitten", "sitting") - (1.0 - 3.0 / 7.0)).abs() < 1e-9);
    }
}
