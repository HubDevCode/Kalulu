//! Titoli, artisti e album ripuliti per riconoscere lo stesso disco su Apple Music.

use regex::Regex;
use std::sync::LazyLock;

const EXTRA: &str = "official|video|music|audio|lyrics|lyric|visualizer|hd|hq|4k|remaster|live|acoustic|version|edit|extended|radio|clean|explicit";
static CLEANUP: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        format!(r"(?i)\s*\([^)]*?({EXTRA})[^)]*\)"),
        format!(r"(?i)\s*\[[^\]]*?({EXTRA})[^\]]*\]"),
        r"\s*【.*?】".into(),
        r"\s*\|\s*.*$".into(),
        format!(r"(?i)\s*-\s*({EXTRA}).*$"),
        r"\s*\([^)]*\d{4}[^)]*\)".into(),
    ]
    .iter()
    .map(|p| Regex::new(p).unwrap())
    .collect()
});

/// Minuscole, spazi singoli e apostrofi uguali.
pub fn title(text: &str) -> String {
    let text = text.replace(['\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}'], "'");
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

/// Senza "(Official Video)", "- Remaster" e simili.
pub fn clean_title(text: &str) -> String {
    let cleaned = CLEANUP
        .iter()
        .fold(title(text), |t, p| p.replace_all(&t, "").into_owned());
    cleaned.trim().into()
}

pub fn track_title(text: &str) -> String {
    title(text).replace('[', "(").replace(']', ")")
}

/// Il primo artista.
pub fn artist(name: &str) -> String {
    let name = name.trim().to_lowercase();
    let name = [
        " & ",
        " and ",
        " feat. ",
        " ft. ",
        " featuring ",
        " with ",
        " x ",
    ]
    .iter()
    .fold(name, |n, sep| n.replace(sep, ", "));
    name.split(',').next().unwrap_or_default().trim().into()
}

/// L'ultima aggiunta al nome: dove comincia e cosa dice. `+` sta per "+ altro".
fn suffix(album: &str) -> Option<(usize, String)> {
    let text = album.trim_end();
    let (start, label) = if let Some(closing) = text.chars().last().filter(|c| ")]".contains(*c)) {
        let opening = if closing == ')' { '(' } else { '[' };
        let mut depth = 0;
        let (start, _) = text.char_indices().rev().find(|(_, c)| {
            depth += i32::from(*c == closing) - i32::from(*c == opening);
            depth == 0
        })?;
        let inside = text[start + 1..text.len() - 1].trim();
        let label = if inside.starts_with('+') { "+" } else { inside };
        (start, label.to_lowercase())
    } else {
        let before = text.trim_end_matches(char::is_alphabetic);
        let label = &text[before.len()..];
        let base = before.trim_end();
        let dash = base.chars().last().filter(|c| "-–—".contains(*c))?;
        (base.len() - dash.len_utf8(), label.to_lowercase())
    };
    ["+", "explicit", "clean", "cleaned", "single", "ep"]
        .contains(&label.as_str())
        .then(|| (text[..start].trim_end().len(), label))
}

/// Senza "- Single" ed "EP" in fondo.
pub fn without_release(album: &str) -> &str {
    let mut name = album;
    while let Some((start, label)) = suffix(name) {
        if label != "single" && label != "ep" {
            break;
        }
        name = &name[..start];
    }
    name.trim_end()
}

/// Senza "(+ altro)", tenendo le altre aggiunte.
fn without_notes(album: &str) -> String {
    let mut name = album;
    let mut kept = Vec::new();
    while let Some((start, label)) = suffix(name) {
        if label != "+" {
            kept.push(&name[start..]);
        }
        name = &name[..start];
    }
    kept.reverse();
    format!("{name}{}", kept.concat()).trim().into()
}

/// Senza "(Explicit)" o "(Clean)", tenendo "- Single".
pub fn without_edition(album: &str) -> String {
    let name = album.trim();
    let base = without_release(name);
    let start = match suffix(base) {
        Some((start, label)) if ["explicit", "clean", "cleaned"].contains(&label.as_str()) => start,
        _ => base.len(),
    };
    format!("{}{}", &base[..start], &name[base.len()..])
        .trim()
        .into()
}

/// L'edizione che dice il nome dell'album. Senza album vale quella del brano.
pub fn explicitness(album: Option<&str>, track: Option<bool>) -> Option<bool> {
    let notes = without_notes(album.unwrap_or_default());
    let name = without_release(&notes);
    if name.is_empty() {
        return track;
    }
    match suffix(name)?.1.as_str() {
        "explicit" => Some(true),
        "clean" | "cleaned" => Some(false),
        _ => None,
    }
}

pub fn album(name: &str) -> String {
    without_notes(&title(name))
        .replace('[', "(")
        .replace(']', ")")
}

pub fn same_album(a: &str, b: &str) -> bool {
    let base = |n: &str| without_release(&without_edition(&album(n))).to_string();
    base(a) == base(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggiunte_agli_album() {
        assert_eq!(without_release("Hello - Single"), "Hello");
        assert_eq!(without_release("Hello (EP) - Single"), "Hello");
        assert_eq!(without_release("Deep"), "Deep");
        assert_eq!(without_edition("Scorpion [Explicit]"), "Scorpion");
        assert_eq!(without_edition("Uno (Clean) - Single"), "Uno - Single");
        assert_eq!(album("Album (+ video) (Explicit)"), "album (explicit)");
        assert!(same_album("Hello (Explicit) - Single", "hello"));
        assert!(!same_album("Hello (Deluxe)", "Hello"));
        // Parentesi annidate, accenti e nomi tutti di lettere.
        assert_eq!(without_release("Così (è) – EP"), "Così (è)");
        assert_eq!(without_release("- Single"), "");
    }

    #[test]
    fn edizioni() {
        assert_eq!(explicitness(Some("X (Explicit)"), Some(false)), Some(true));
        assert_eq!(explicitness(Some("X (Clean) - Single"), None), Some(false));
        assert_eq!(explicitness(Some("X"), Some(true)), None);
        assert_eq!(explicitness(None, Some(true)), Some(true));
    }

    #[test]
    fn titoli_e_artisti() {
        assert_eq!(clean_title("Hello (Official Video)"), "hello");
        assert_eq!(clean_title("Don’t Stop - Remastered 2004"), "don't stop");
        assert_eq!(clean_title("1979 (2012)"), "1979");
        assert_eq!(artist("Simon & Garfunkel"), "simon");
        assert_eq!(artist("A feat. B, C"), "a");
    }
}
