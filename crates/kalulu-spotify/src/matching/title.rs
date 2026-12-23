//! Divide un titolo in nome del brano, ospiti e versione.

use super::text::{fold_width, normalize};
use regex::{Regex, RegexBuilder};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// Parole che dicono che versione è.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Marker {
    Remaster,
    Mono,
    Stereo,
    Edit,
    Extended,
    Live,
    Remix,
    Acoustic,
    Demo,
    Rerecorded,
    Instrumental,
    Karaoke,
    Cover,
    SpedUp,
    Slowed,
    EightD,
}

const SAME_RECORDING: f64 = 0.03;
const OTHER_EDIT: f64 = 0.10;
const OTHER_RECORDING: f64 = 0.25;
const NOT_THE_SONG: f64 = 0.45;

const MARKERS: &[(Marker, f64, &str)] = &[
    (Marker::Remaster, SAME_RECORDING, r"remaster\S*"),
    (Marker::Mono, SAME_RECORDING, "mono"),
    (Marker::Stereo, SAME_RECORDING, "stereo"),
    (
        Marker::Edit,
        OTHER_EDIT,
        "radio edit|radio version|single version|single edit|album version|edit",
    ),
    (Marker::Extended, OTHER_EDIT, "extended|long version"),
    (
        Marker::Live,
        OTHER_RECORDING,
        "live|en vivo|en directo|ao vivo|unplugged|ライブ|라이브",
    ),
    (Marker::Remix, OTHER_RECORDING, "remix|rmx|bootleg|mashup"),
    (
        Marker::Acoustic,
        OTHER_RECORDING,
        "acoustic|acustic[oa]|acoustique|akustik|stripped",
    ),
    (Marker::Demo, OTHER_RECORDING, "demo"),
    (
        Marker::Rerecorded,
        OTHER_RECORDING,
        "re recorded|rerecorded|taylors version",
    ),
    (Marker::Instrumental, NOT_THE_SONG, "instrumental"),
    (
        Marker::Karaoke,
        NOT_THE_SONG,
        "karaoke|backing track|カラオケ",
    ),
    (
        Marker::Cover,
        NOT_THE_SONG,
        "cover|tribute|originally performed by|made famous by|in the style of",
    ),
    (
        Marker::SpedUp,
        NOT_THE_SONG,
        "sped up|spedup|speed up|nightcore",
    ),
    (Marker::Slowed, NOT_THE_SONG, "slowed|chopped|screwed"),
    (Marker::EightD, NOT_THE_SONG, "8d"),
];

impl Marker {
    /// Quanto toglie se ce l'ha uno solo dei due.
    pub fn penalty(self) -> f64 {
        MARKERS[self as usize].1
    }
}

// Nei testi normalizzati ci sono solo parole e spazi: `\b` è la fine di una parola.
static MARKER_REGEX: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    MARKERS
        .iter()
        .map(|(_, _, p)| Regex::new(&format!(r"(?:^| )(?:{p})\b")).unwrap())
        .collect()
});

fn lazy(pattern: &str) -> Regex {
    RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .unwrap()
}

static BRACKETS: LazyLock<Regex> = LazyLock::new(|| lazy(r"[(\[【]([^()\[\]【】]*)[)\]】]"));
static DASH: LazyLock<Regex> = LazyLock::new(|| lazy(r"\s+[-–—]\s+"));
static FEAT: LazyLock<Regex> = LazyLock::new(|| lazy(r"^(?:feat\.?|ft\.?|featuring|with)\s+(.+)$"));
static FEAT_INLINE: LazyLock<Regex> =
    LazyLock::new(|| lazy(r"\s(?:feat\.?|ft\.?|featuring)\s+(.+)$"));
static SEPARATORS: LazyLock<Regex> =
    LazyLock::new(|| lazy(r"\s*[,&+/;、]\s*|\s+(?:x|and|feat\.?|ft\.?|featuring|with|vs\.?)\s+"));
static NOISE: LazyLock<Regex> = LazyLock::new(|| {
    lazy(
        r"(?:^| )(?:official|audio|video|videoclip|lyrics?|visuali[sz]er|hd|hq|4k|mv|bonus|deluxe|explicit|clean|from|original mix|original version)\b",
    )
});
const FILLER: &[&str] = &[
    "a", "at", "in", "on", "of", "from", "the", "version", "mix", "edit",
];

pub fn markers_in(normalized: &str) -> BTreeSet<Marker> {
    MARKERS
        .iter()
        .zip(MARKER_REGEX.iter())
        .filter(|(_, r)| r.is_match(normalized))
        .map(|(m, _)| m.0)
        .collect()
}

#[derive(Debug, Default)]
pub struct Title {
    /// La parte che dà il nome al brano.
    pub primary: String,
    /// Parentesi che non si sa cosa siano ("Part 2").
    pub extras: String,
    pub featured: Vec<String>,
    /// Ogni versione con il resto della sua parentesi: "Live at Wembley" dà `Live` e "wembley".
    pub markers: BTreeMap<Marker, BTreeSet<String>>,
}

/// `leading` sono gli artisti che un video può mettere davanti al titolo ("Oasis - Live Forever").
pub fn parse(raw: &str, leading: &[String]) -> Title {
    let folded = fold_width(raw);
    let mut out = Title::default();
    let (mut primary, mut extras) = (Vec::new(), Vec::new());

    let outside = BRACKETS.replace_all(&folded, " ").into_owned();
    let mut segments: Vec<&str> = DASH.split(&outside).collect();
    let prefix = split_artists(segments[0]);
    if segments.len() > 1 && !prefix.is_empty() && prefix.iter().all(|p| leading.contains(p)) {
        out.featured.extend(prefix);
        segments.remove(0);
    }
    match FEAT_INLINE.captures(segments[0]) {
        Some(found) => {
            primary.push(segments[0][..found.get(0).unwrap().start()].to_owned());
            out.featured.extend(split_artists(&found[1]));
        }
        None => primary.push(segments[0].to_owned()),
    }
    let brackets = BRACKETS
        .captures_iter(&folded)
        .map(|c| (c[1].to_owned(), true));
    let suffixes = segments[1..].iter().map(|s| ((*s).to_owned(), false));
    for (text, bracket) in brackets.chain(suffixes) {
        let normalized = normalize(&text);
        let found = markers_in(&normalized);
        if let Some(feat) = FEAT.captures(text.trim()) {
            out.featured.extend(split_artists(&feat[1]));
        } else if !found.is_empty() {
            let mut rest = NOISE.replace_all(&normalized, " ").into_owned();
            for marker in &found {
                rest = MARKER_REGEX[*marker as usize]
                    .replace_all(&rest, " ")
                    .into_owned();
            }
            let detail: BTreeSet<String> = rest
                .split_whitespace()
                .filter(|w| !FILLER.contains(w))
                .map(String::from)
                .collect();
            for marker in found {
                out.markers
                    .entry(marker)
                    .or_default()
                    .extend(detail.iter().cloned());
            }
        } else if NOISE.is_match(&normalized) {
        } else if bracket {
            extras.push(normalized);
        } else {
            primary.push(text);
        }
    }
    extras.retain(|e| !e.is_empty());
    out.primary = normalize(&primary.join(" "));
    out.extras = extras.join(" ");
    out
}

/// I nomi dentro a un credito solo: "A & B", "A feat. B", "A, B".
pub fn split_artists(credit: &str) -> Vec<String> {
    let folded = fold_width(credit);
    let names = SEPARATORS.split(&folded).map(|name| {
        let normalized = normalize(name);
        let mut name = normalized.as_str();
        name = name.strip_prefix("the ").unwrap_or(name);
        for suffix in [" topic", " official", "vevo"] {
            name = name.strip_suffix(suffix).unwrap_or(name);
        }
        let name = name.trim();
        if name.is_empty() {
            normalized.clone()
        } else {
            name.to_owned()
        }
    });
    names.filter(|n| !n.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i_suffissi_di_spotify_sono_versioni() {
        let markers = |t: &str| parse(t, &[]).markers.into_keys().collect::<Vec<_>>();
        assert_eq!(markers("Blue Monday - Radio Edit"), [Marker::Edit]);
        assert_eq!(
            parse("Blue Monday - Radio Edit", &[]).primary,
            "blue monday"
        );
        assert_eq!(markers("Heroes - 2017 Remaster"), [Marker::Remaster]);
        assert_eq!(markers("Layla - Acoustic"), [Marker::Acoustic]);
        assert_eq!(
            markers("Love Story (Taylor’s Version)"),
            [Marker::Rerecorded]
        );
        assert_eq!(
            parse("Symphony No. 5 - Allegro", &[]).primary,
            "symphony no 5 allegro"
        );
    }
}
