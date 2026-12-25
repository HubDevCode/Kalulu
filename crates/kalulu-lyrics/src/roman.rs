//! Scrive in lettere latine i testi in altri alfabeti, senza rete.

use kalulu_lang::tr;
use crate::model::*;
use pinyin::ToPinyin;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Script {
    Japanese,
    Korean,
    Chinese,
    Arabic,
    Hindi,
    Punjabi,
    Russian,
    Ukrainian,
    Serbian,
    Bulgarian,
    Belarusian,
    Kyrgyz,
    Macedonian,
}

impl Script {
    pub const ALL: [Self; 13] = [
        Self::Japanese,
        Self::Korean,
        Self::Chinese,
        Self::Arabic,
        Self::Hindi,
        Self::Punjabi,
        Self::Russian,
        Self::Ukrainian,
        Self::Serbian,
        Self::Bulgarian,
        Self::Belarusian,
        Self::Kyrgyz,
        Self::Macedonian,
    ];
}

fn is_kana(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}')
}
fn is_han(c: char) -> bool {
    matches!(c, '\u{4e00}'..='\u{9fff}' | '\u{3400}'..='\u{4dbf}' | '々')
}
fn is_hangul(c: char) -> bool {
    matches!(c, '\u{ac00}'..='\u{d7a3}')
}
fn is_cyrillic(c: char) -> bool {
    matches!(c, '\u{400}'..='\u{4ff}')
}

fn cyrillic(text: &str) -> Script {
    let has = |letters: &str| text.chars().any(|c| letters.contains(c));
    if has("өүңӨҮҢ") {
        Script::Kyrgyz
    } else if has("ўЎ") {
        Script::Belarusian
    } else if has("їєґЇЄҐ") || (has("іІ") && !has("ыэЫЭ")) {
        Script::Ukrainian
    } else if has("ѓќѕЃЌЅ") {
        Script::Macedonian
    } else if has("ђћЂЋ") || has("љњџјЉЊЏЈ") {
        Script::Serbian
    } else if has("ъЪ") && !has("ыэёЫЭЁ") {
        Script::Bulgarian
    } else {
        Script::Russian
    }
}

/// `song` è tutto il testo: i soli ideogrammi sono giapponesi se altrove ci sono i kana.
pub fn detect(line: &str, song: &str) -> Option<Script> {
    let has = |test: fn(char) -> bool| line.chars().any(test);
    if has(is_hangul) {
        Some(Script::Korean)
    } else if has(is_kana) || (has(is_han) && song.chars().any(is_kana)) {
        Some(Script::Japanese)
    } else if has(is_han) {
        Some(Script::Chinese)
    } else if has(|c| matches!(c, '\u{900}'..='\u{97f}')) {
        Some(Script::Hindi)
    } else if has(|c| matches!(c, '\u{a00}'..='\u{a7f}')) {
        Some(Script::Punjabi)
    } else if has(|c| matches!(c, '\u{600}'..='\u{6ff}')) {
        Some(Script::Arabic)
    } else if has(is_cyrillic) {
        Some(cyrillic(song))
    } else {
        None
    }
}

fn korean(text: &str) -> String {
    const INITIAL: [&str; 19] = [
        "g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t",
        "p", "h",
    ];
    const VOWEL: [&str; 21] = [
        "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo",
        "we", "wi", "yu", "eu", "ui", "i",
    ];
    // Come suona la consonante finale da sola, e cosa passa alla vocale che segue.
    const FINAL: [(&str, &str); 28] = [
        ("", ""),
        ("k", "g"),
        ("k", "kk"),
        ("k", "ks"),
        ("n", "n"),
        ("n", "nj"),
        ("n", "n"),
        ("t", "d"),
        ("l", "r"),
        ("k", "lg"),
        ("m", "lm"),
        ("l", "lb"),
        ("l", "ls"),
        ("l", "lt"),
        ("p", "lp"),
        ("l", "r"),
        ("m", "m"),
        ("p", "b"),
        ("p", "ps"),
        ("t", "s"),
        ("t", "ss"),
        ("ng", "ng"),
        ("t", "j"),
        ("t", "ch"),
        ("k", "k"),
        ("t", "t"),
        ("p", "p"),
        ("", ""),
    ];
    let parts = |c: char| {
        let n = c as usize - 0xac00;
        (n / 588, n % 588 / 28, n % 28)
    };
    let mut out = String::new();
    let mut before: Option<usize> = None;
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if !is_hangul(c) {
            out.push(c);
            before = None;
            continue;
        }
        let (initial, vowel, last) = parts(c);
        let sound = before
            .map(|f| FINAL[f].0)
            .map(|s| if s == "n" && initial == 5 { "l" } else { s });
        out += match (sound, INITIAL[initial]) {
            (Some("l"), "r" | "n") => "l",
            (Some("k" | "t" | "p" | "m" | "ng"), "r") => "n",
            (Some(_), "h") if matches!(before, Some(1 | 7 | 17 | 22)) => "",
            (_, letter) => letter,
        };
        out += VOWEL[vowel];
        let next = chars
            .get(i + 1)
            .filter(|c| is_hangul(**c))
            .map(|c| parts(*c).0);
        out += match next {
            Some(11) => FINAL[last].1,
            Some(18) if matches!(last, 1 | 7 | 17 | 22) => {
                ["k", "t", "p", "ch"][[1, 7, 17, 22].iter().position(|l| *l == last).unwrap_or(0)]
            }
            Some(5) if FINAL[last].0 == "n" => "l",
            // Davanti a una nasale la consonante diventa nasale anche lei.
            Some(2 | 5 | 6) => match FINAL[last].0 {
                "k" => "ng",
                "t" => "n",
                "p" => "m",
                sound => sound,
            },
            _ => FINAL[last].0,
        };
        before = Some(last);
    }
    out
}

fn chinese(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c.to_pinyin() {
            Some(sound) => {
                if out.ends_with(|c: char| c.is_alphanumeric()) {
                    out.push(' ');
                }
                out += sound.with_tone();
            }
            None => {
                if c.is_alphanumeric()
                    && out.ends_with(|c: char| c.is_alphabetic() && !c.is_ascii())
                {
                    out.push(' ');
                }
                out.push(c);
            }
        }
    }
    out
}

fn slavic(text: &str, script: Script) -> String {
    use Script::*;
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        let small = c.to_lowercase().next().unwrap_or(c);
        let start = i == 0 || !is_cyrillic(chars[i - 1]);
        let after_vowel =
            i > 0 && "аеёиоуыэюяіїєьъ".contains(chars[i - 1].to_lowercase().next().unwrap_or(' '));
        let latin = match (small, script) {
            ('а', _) => "a",
            ('б', _) => "b",
            ('в', _) => "v",
            ('г', Ukrainian | Belarusian) => "h",
            ('г' | 'ґ', _) => "g",
            ('д', _) => "d",
            ('ѓ', _) => "gj",
            ('ђ', _) => "đ",
            ('е', Russian | Belarusian) if start || after_vowel => "ye",
            ('е' | 'э', _) => "e",
            ('ё', _) => "yo",
            ('є', _) if start => "ye",
            ('є', _) => "ie",
            ('ж', Serbian) => "ž",
            ('ж', _) if script == Kyrgyz => "j",
            ('ж', _) => "zh",
            ('з', _) => "z",
            ('ѕ', _) => "dz",
            ('и', Ukrainian) => "y",
            ('и' | 'і', _) => "i",
            ('ї', _) if start => "yi",
            ('ї', _) => "i",
            ('й', _) => "y",
            ('ј', _) => "j",
            ('к', _) => "k",
            ('ќ', _) => "kj",
            ('л', _) => "l",
            ('љ', _) => "lj",
            ('м', _) => "m",
            ('н', _) => "n",
            ('њ', _) => "nj",
            ('ң', _) => "ng",
            ('о', _) => "o",
            ('ө', _) => "ö",
            ('п', _) => "p",
            ('р', _) => "r",
            ('с', _) => "s",
            ('т', _) => "t",
            ('ћ', _) => "ć",
            ('у', _) => "u",
            ('ү', _) => "ü",
            ('ў', _) => "w",
            ('ф', _) => "f",
            ('х', Serbian | Macedonian | Bulgarian) => "h",
            ('х', _) => "kh",
            ('ц', Serbian) => "c",
            ('ц', _) => "ts",
            ('ч', Serbian) => "č",
            ('ч', _) => "ch",
            ('џ', Serbian) => "dž",
            ('џ', _) => "dj",
            ('ш', Serbian) => "š",
            ('ш', _) => "sh",
            ('щ', Bulgarian) => "sht",
            ('щ', _) => "shch",
            ('ъ', Bulgarian) => "a",
            ('ъ' | 'ь', _) => "",
            ('ы', _) => "y",
            ('ю', _) => "yu",
            ('я', _) => "ya",
            _ => {
                out.push(c);
                continue;
            }
        };
        if small == c {
            out += latin;
        } else {
            let mut letters = latin.chars();
            out.extend(letters.next().into_iter().flat_map(char::to_uppercase));
            out += letters.as_str();
        }
    }
    out
}

/// Devanagari e Gurmukhi hanno la stessa disposizione: cambia solo l'inizio del blocco.
fn indic(text: &str, base: u32) -> String {
    let chars: Vec<u32> = text.chars().map(|c| c as u32).collect();
    let inside = |c: u32| (base..base + 0x80).contains(&c).then(|| c - base);
    let consonant = |c: u32| {
        Some(match inside(c)? {
            0x15 | 0x58 => "k",
            0x16 | 0x59 => "kh",
            0x17 | 0x5a => "g",
            0x18 => "gh",
            0x19 => "ng",
            0x1a => "ch",
            0x1b => "chh",
            0x1c => "j",
            0x5b => "z",
            0x1d => "jh",
            0x1e => "ny",
            0x1f | 0x24 => "t",
            0x20 | 0x25 => "th",
            0x21 | 0x26 => "d",
            0x5c => "r",
            0x22 | 0x27 => "dh",
            0x5d => "rh",
            0x23 | 0x28 | 0x29 => "n",
            0x2a => "p",
            0x2b => "ph",
            0x5e => "f",
            0x2c => "b",
            0x2d => "bh",
            0x2e => "m",
            0x2f | 0x5f => "y",
            0x30 | 0x31 => "r",
            0x32..=0x34 => "l",
            0x35 => "v",
            0x36 | 0x37 => "sh",
            0x38 => "s",
            0x39 => "h",
            _ => return None,
        })
    };
    let vowel_sign = |c: u32| {
        Some(match inside(c)? {
            0x3e => "aa",
            0x3f => "i",
            0x40 => "ee",
            0x41 => "u",
            0x42 => "oo",
            0x43 => "ri",
            0x45 | 0x47 => "e",
            0x48 => "ai",
            0x49 | 0x4b => "o",
            0x4c => "au",
            0x4d => "",
            _ => return None,
        })
    };
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        if let Some(sound) = consonant(c) {
            let dotted = chars.get(i).and_then(|n| inside(*n)) == Some(0x3c);
            i += usize::from(dotted);
            out += match sound {
                "j" if dotted => "z",
                "ph" if dotted => "f",
                "d" | "dh" if dotted => "r",
                sound => sound,
            };
            let next = chars.get(i).copied();
            if let Some(sign) = next.and_then(vowel_sign) {
                out += sign;
                i += 1;
            } else if next.and_then(inside).is_some_and(|n| n < 0x66) {
                // L'ultima "a" di una parola non si pronuncia.
                out.push('a');
            }
            continue;
        }
        let Some(place) = inside(c) else {
            out.extend(char::from_u32(c));
            continue;
        };
        let latin = match place {
            0x05 => "a",
            0x06 => "aa",
            0x07 => "i",
            0x08 => "ee",
            0x09 => "u",
            0x0a => "oo",
            0x0b => "ri",
            0x0d | 0x0f => "e",
            0x10 => "ai",
            0x11 | 0x13 => "o",
            0x14 => "au",
            0x01 | 0x02 | 0x70 => "n",
            0x03 => "h",
            0x3e..=0x4c => vowel_sign(c).unwrap_or(""),
            0x64 | 0x65 => ".",
            0x66..=0x6f => {
                out.push((b'0' + (place - 0x66) as u8) as char);
                ""
            }
            _ => "",
        };
        out += latin;
    }
    out
}

/// Le vocali brevi in arabo non si scrivono, quindi il risultato è approssimato.
fn arabic(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let last = out.chars().last();
        let latin = match c {
            'ا' | 'آ' | 'ى' => "a",
            'أ' | 'إ' | 'ء' | 'ئ' | 'ؤ' => "a",
            'ب' => "b",
            'پ' => "p",
            'ت' | 'ط' => "t",
            'ث' => "th",
            'ج' => "j",
            'چ' => "ch",
            'ح' | 'ه' => "h",
            'خ' => "kh",
            'د' | 'ض' => "d",
            'ذ' => "dh",
            'ر' => "r",
            'ز' | 'ظ' => "z",
            'ژ' => "zh",
            'س' | 'ص' => "s",
            'ش' => "sh",
            'ع' => "'",
            'غ' => "gh",
            'ف' => "f",
            'ق' => "q",
            'ك' | 'ک' => "k",
            'گ' => "g",
            'ل' => "l",
            'م' => "m",
            'ن' => "n",
            'ة' => "a",
            'و' if last.is_some_and(char::is_alphabetic) => "u",
            'و' => "w",
            'ي' | 'ی' if last.is_some_and(char::is_alphabetic) => "i",
            'ي' | 'ی' => "y",
            '\u{64e}' => "a",
            '\u{64f}' => "u",
            '\u{650}' => "i",
            '\u{64b}' => "an",
            '\u{64c}' => tr("more"),
            '\u{64d}' => "in",
            '،' => ",",
            '؟' => "?",
            '؛' => ";",
            '٠'..='٩' => {
                out.push((b'0' + (c as u32 - '٠' as u32) as u8) as char);
                ""
            }
            // Il segno che raddoppia la consonante.
            '\u{651}' => {
                out.extend(last);
                ""
            }
            '\u{652}' | '\u{640}' => "",
            other => {
                out.push(other);
                ""
            }
        };
        out += latin;
    }
    out
}

fn japanese(text: &str) -> String {
    let out = kakasi::convert(text).romaji;
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn romanize(text: &str, script: Script) -> String {
    match script {
        Script::Japanese => japanese(text),
        Script::Korean => korean(text),
        Script::Chinese => chinese(text),
        Script::Arabic => arabic(text),
        Script::Hindi => indic(text, 0x900),
        Script::Punjabi => indic(text, 0xa00),
        _ => slavic(text, script),
    }
}

/// Aggiunge la versione in lettere latine alle righe che non ce l'hanno.
/// `by_line`: in cirillico la lingua si riconosce riga per riga e non da tutto il testo.
pub fn add(lyrics: &mut Lyrics, languages: &[Script], by_line: bool) {
    let song = lyrics.plain_text();
    for line in &mut lyrics.lines {
        let context = if by_line && line.text.chars().any(is_cyrillic) {
            &line.text
        } else {
            &song
        };
        let Some(script) = detect(&line.text, context).filter(|s| languages.contains(s)) else {
            continue;
        };
        if line.romanized.is_none() {
            line.romanized = Some(romanize(&line.text, script));
        }
        if line.romanized_words.is_empty() && !line.words.is_empty() {
            let word = |w: &Word| Word {
                text: romanize(&w.text, script).trim().into(),
                ..w.clone()
            };
            line.romanized_words = line.words.iter().map(word).collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alfabeti() {
        let show = |text: &str| romanize(text, detect(text, text).unwrap());
        assert_eq!(show("안녕하세요"), "annyeonghaseyo");
        assert_eq!(
            (show("사랑해"), show("독립문"), show("신라"), show("한국말")),
            (
                "saranghae".into(),
                "dongnimmun".into(),
                "silla".into(),
                "hangungmal".into()
            )
        );
        assert_eq!(show("你好 world"), "nǐ hǎo world");
        assert_eq!(show("Привет, мир"), "Privet, mir");
        assert_eq!(
            (show("Її єдність"), show("Љубав ђак")),
            ("Yii yednist".into(), "Ljubav đak".into())
        );
        assert_eq!(
            (show("नमस्ते"), show("ਸਤਿ")),
            ("namaste".into(), "sati".into())
        );
        assert_eq!(show("こんにちは"), "konnichiha");
        assert_eq!(detect("東京", "東京で"), Some(Script::Japanese));
        assert_eq!(
            (detect("東京", "東京"), detect("hello", "東京")),
            (Some(Script::Chinese), None)
        );
    }

    #[test]
    fn solo_le_lingue_scelte() {
        let mut lyrics = crate::text::parse("[00:01.00]<00:01.00>사랑 <00:02.00>해\n[00:03.00]мир");
        add(&mut lyrics, &[Script::Korean], false);
        assert_eq!(
            (
                lyrics.lines[0].romanized.as_deref(),
                lyrics.lines[1].romanized.as_deref()
            ),
            (Some("sarang hae"), None)
        );
        assert_eq!(lyrics.lines[0].romanized_words[1].text, "hae");
    }
}
