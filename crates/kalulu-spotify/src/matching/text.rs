//! Testi confrontabili in ogni alfabeto.

use regex::Regex;
use std::collections::HashSet;
use std::hash::Hash;
use std::sync::LazyLock;

const FOLDS: &[(&str, &str)] = &[
    ("a", "àáâãäåāăąǎạảấầẩẫậắằẳẵặ"),
    ("ae", "æ"),
    ("c", "çćĉċč"),
    ("d", "ďđð"),
    ("e", "èéêëēĕėęěẹẻẽếềểễệ"),
    ("g", "ĝğġģ"),
    ("h", "ĥħ"),
    ("i", "ìíîïĩīĭįıỉị"),
    ("j", "ĵ"),
    ("k", "ķ"),
    ("l", "ĺļľŀł"),
    ("n", "ñńņňŉ"),
    ("o", "òóôõöøōŏőơọỏốồổỗộớờởỡợ"),
    ("oe", "œ"),
    ("r", "ŕŗř"),
    ("s", "śŝşšș"),
    ("ss", "ß"),
    ("t", "ţťŧț"),
    ("th", "þ"),
    ("u", "ùúûüũūŭůűųưụủứừửữự"),
    ("w", "ŵ"),
    ("y", "ýÿŷỳỵỷỹ"),
    ("z", "źżž"),
    ("α", "ά"),
    ("ε", "έ"),
    ("η", "ή"),
    ("ι", "ίϊΐ"),
    ("ο", "ό"),
    ("υ", "ύϋΰ"),
    ("ω", "ώ"),
    ("σ", "ς"),
    ("е", "ё"),
];

static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\p{Mn}\p{Mc}]$").unwrap());

fn fold(c: char) -> Option<&'static str> {
    FOLDS
        .iter()
        .find(|(_, variants)| variants.contains(c))
        .map(|(base, _)| *base)
}

/// Accenti e vocali brevi arabe, che c'è chi scrive e chi no.
fn is_optional_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{64b}'..='\u{652}' | '\u{640}' | '\u{670}')
}

/// Le forme larghe dei titoli asiatici diventano normali: parentesi comprese.
pub fn fold_width(text: &str) -> String {
    let narrow = |c| {
        if ('！'..='～').contains(&c) {
            char::from_u32(c as u32 - 0xfee0).unwrap_or(c)
        } else {
            c
        }
    };
    text.chars().map(narrow).collect()
}

fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Solo lettere, cifre e segni, in minuscolo e con uno spazio alla volta. Vuoto solo se lo era già.
pub fn normalize(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in fold_width(raw).to_lowercase().chars() {
        if "'’‘ʼ`´".contains(c) || is_optional_mark(c) {
            continue;
        }
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if c == '&' {
            out.push_str(" and ");
        } else if let Some(base) = fold(c) {
            out.push_str(base);
        } else if c.is_alphanumeric() || !c.is_ascii() && MARK.is_match(c.encode_utf8(&mut [0; 4]))
        {
            out.push(c);
        } else {
            out.push(' ');
        }
    }
    let out = squeeze(&out);
    if out.is_empty() {
        squeeze(&raw.to_lowercase())
    } else {
        out
    }
}

/// Quanto si somigliano due testi già normalizzati, da 0 a 1: coppie di lettere e parole in comune.
pub fn similarity(a: &str, b: &str) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    let words = |s: &'_ str| -> HashSet<String> { s.split(' ').map(String::from).collect() };
    let pairs = |s: &str| -> HashSet<(char, char)> { s.chars().zip(s.chars().skip(1)).collect() };
    let numbers = |w: &HashSet<String>| -> HashSet<String> {
        w.iter()
            .filter(|w| w.chars().all(char::is_numeric))
            .cloned()
            .collect()
    };
    let (wa, wb) = (words(a), words(b));
    let score = (dice(&pairs(a), &pairs(b)) + dice(&wa, &wb)) / 2.0;
    let (na, nb) = (numbers(&wa), numbers(&wb));
    if !na.is_empty() && !nb.is_empty() && na != nb {
        score / 2.0
    } else {
        score
    }
}

fn dice<T: Hash + Eq>(a: &HashSet<T>, b: &HashSet<T>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    2.0 * a.intersection(b).count() as f64 / (a.len() + b.len()) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ogni_alfabeto_resta_leggibile() {
        for (raw, expected) in [
            ("夜に駆ける", "夜に駆ける"),
            ("Группа крови", "группа крови"),
            ("حَبيبي يا نور العين", "حبيبي يا نور العين"),
            ("तुम ही हो", "तुम ही हो"),
            ("Beyoncé", "beyonce"),
            ("Beyonce\u{301}", "beyonce"),
            ("ROSALÍA – MOTOMAMI", "rosalia motomami"),
            ("ＡＢＣ　１２３", "abc 123"),
            ("Don’t Stop Believin'", "dont stop believin"),
            (" ÷ ", "÷"),
            ("  ", ""),
        ] {
            assert_eq!(normalize(raw), expected);
        }
        assert_eq!(similarity("", ""), 0.0);
    }
}
