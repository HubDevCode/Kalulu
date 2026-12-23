//! Confronto tra titoli scritti in modi diversi.

use regex::Regex;
use std::sync::LazyLock;

const DECORATORS: &str = r"official\s+music\s+video|official\s+video|official\s+lyric\s+video|official\s+audio|official\s+4k\s+video|official\s+hd\s+video|official\s+visualizer|official\s+visualiser|music\s+video|lyric\s+video|lyrics\s+video|full\s+video|clip\s+officiel|video\s+oficial|video\s+clip|videoclip|visualizer|visualiser|sing[- ]?along|singalong|audio\s+only|official";
/// Le scritte tra parentesi che non fanno parte del titolo.
pub static BRACKETED_DECORATOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)[\(\[\{{]\s*(?:{DECORATORS}|audio|video|mv|m/v|hd|hq|4k|1080p)\s*[\)\]\}}]"
    ))
    .unwrap()
});
static DECORATOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?i)\b(?:{DECORATORS}|mv|m/v|hd|hq|4k|1080p)\b")).unwrap()
});
static NON_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{L}\p{M}\p{N}]+").unwrap());

/// Solo lettere e numeri, in minuscolo.
pub fn plain(text: &str) -> String {
    NON_WORD
        .replace_all(&text.to_lowercase(), " ")
        .trim()
        .into()
}

/// Il titolo senza "Official Video" e simili.
pub fn core_title(text: &str) -> String {
    let without = BRACKETED_DECORATOR.replace_all(text, " ").into_owned();
    let cleaned = plain(&DECORATOR.replace_all(&without, " "));
    if !cleaned.is_empty() {
        return cleaned;
    }
    let without = plain(&without);
    if without.is_empty() {
        plain(text)
    } else {
        without
    }
}

/// Quanto si somigliano due testi, da 0 a 1.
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
