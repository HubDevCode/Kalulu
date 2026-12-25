//! Nel codice i testi sono in inglese; le altre lingue stanno in `lang/<codice>/LC_MESSAGES/kalulu-app.po`.
//! Lo stesso file serve anche all'interfaccia, che lo legge da sé (`build.rs` di `kalulu-app`).
//! Una lingua nuova è una riga in [`LANGUAGES`] e un file: lo prepara `strumenti/lingue.py`.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Codice, nome e traduzioni. La prima è quella di partenza e non ne ha bisogno.
const LANGUAGES: [(&str, &str, &str); 2] = [("en", "English", ""), ("it", "Italiano", include_str!("../../../lang/it/LC_MESSAGES/kalulu-app.po"))];

static CHOSEN: AtomicUsize = AtomicUsize::new(0);

/// Codice e nome delle lingue che ci sono davvero.
pub fn all() -> impl Iterator<Item = (&'static str, &'static str)> {
    LANGUAGES.iter().map(|l| (l.0, l.1))
}

/// Una lingua che non c'è vale come l'inglese.
pub fn choose(code: &str) {
    CHOSEN.store(LANGUAGES.iter().position(|l| l.0 == code).unwrap_or(0), Ordering::Relaxed);
}

/// Il codice di quella scelta.
pub fn chosen() -> &'static str {
    LANGUAGES[CHOSEN.load(Ordering::Relaxed)].0
}

pub fn is_english() -> bool {
    CHOSEN.load(Ordering::Relaxed) == 0
}

type Table = HashMap<&'static str, &'static str>;

fn table(at: usize) -> &'static Table {
    static TABLES: [OnceLock<Table>; LANGUAGES.len()] = [const { OnceLock::new() }; LANGUAGES.len()];
    TABLES[at].get_or_init(|| read(LANGUAGES[at].2))
}

/// Le coppie di un file `.po`. Vivono quanto il programma.
fn read(po: &str) -> Table {
    let mut all = Table::new();
    let (mut key, mut value, mut in_value) = (String::new(), String::new(), false);
    let mut keep = |key: &mut String, value: &mut String| {
        if !key.is_empty() && !value.is_empty() {
            all.insert(key.clone().leak(), value.clone().leak());
        }
        key.clear();
        value.clear();
    };
    for line in po.lines() {
        let (text, starts) = if let Some(rest) = line.strip_prefix("msgid ") {
            keep(&mut key, &mut value);
            in_value = false;
            (rest, true)
        } else if let Some(rest) = line.strip_prefix("msgstr ") {
            in_value = true;
            (rest, true)
        } else {
            (line, false)
        };
        if starts || line.starts_with('"') {
            let text = text.trim().strip_prefix('"').and_then(|t| t.strip_suffix('"')).unwrap_or_default();
            if in_value { &mut value } else { &mut key }.push_str(&unescape(text));
        }
    }
    keep(&mut key, &mut value);
    all
}

fn unescape(text: &str) -> String {
    let (mut out, mut chars) = (String::new(), text.chars());
    while let Some(c) = chars.next() {
        match (c, if c == '\\' { chars.next() } else { None }) {
            (_, Some('n')) => out.push('\n'),
            (_, Some('t')) => out.push('\t'),
            (_, Some(c)) => out.push(c),
            (c, None) => out.push(c),
        }
    }
    out
}

/// Il testo nella lingua scelta, o in inglese se manca.
pub fn tr(english: &'static str) -> &'static str {
    match CHOSEN.load(Ordering::Relaxed) {
        0 => english,
        at => table(at).get(english).copied().unwrap_or(english),
    }
}

/// Un testo da tradurre che sta in una costante: si traduce con [`tr`] quando si mostra.
pub const fn mark(english: &'static str) -> &'static str {
    english
}

/// Come `format!`, nella lingua scelta. I segnaposto sono `{}`, `{0}` e `{name}`: ogni lingua li mette dove vuole.
#[macro_export]
macro_rules! trf {
    (@add $all:ident) => {};
    (@add $all:ident, ) => {};
    (@add $all:ident, $name:ident = $value:expr $(, $($rest:tt)*)?) => {
        $all.push((stringify!($name), ::std::string::ToString::to_string(&$value)));
        $crate::trf!(@add $all $(, $($rest)*)?);
    };
    (@add $all:ident, $value:expr $(, $($rest:tt)*)?) => {
        $all.push(("", ::std::string::ToString::to_string(&$value)));
        $crate::trf!(@add $all $(, $($rest)*)?);
    };
    ($english:literal $($rest:tt)*) => {{
        #[allow(unused_mut)]
        let mut all: ::std::vec::Vec<(&str, ::std::string::String)> = ::std::vec::Vec::new();
        $crate::trf!(@add all $($rest)*);
        $crate::fill($crate::tr($english), &all)
    }};
}

/// Mette i valori al posto dei segnaposto.
pub fn fill(text: &str, values: &[(&str, impl Display)]) -> String {
    let (mut out, mut rest, mut next) = (String::with_capacity(text.len() + 16), text, 0);
    let unnamed = |at: usize| values.iter().filter(|v| v.0.is_empty()).nth(at);
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some(after) = rest.strip_prefix("{{").or_else(|| rest.strip_prefix("}}")) {
            out.push_str(&rest[..1]);
            rest = after;
            continue;
        }
        let Some(end) = rest.find('}') else { break };
        let name = &rest[1..end.max(1)];
        let value = match name.parse::<usize>() {
            Ok(at) => unnamed(at),
            Err(_) if name.is_empty() => {
                next += 1;
                unnamed(next - 1)
            }
            Err(_) => values.iter().find(|v| v.0 == name),
        };
        match value {
            Some((_, value)) => out.push_str(&value.to_string()),
            None => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out + rest
}

/// Migliaia separate come si usa nella lingua scelta.
pub fn thousands(n: u64) -> String {
    let (digits, mark) = (n.to_string(), if is_english() { ',' } else { '.' });
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(mark);
        }
        out.push(c);
    }
    out
}

/// Un numero con la virgola, scritto da Rust col punto.
pub fn decimal(number: String) -> String {
    if is_english() { number } else { number.replace('.', ",") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segnaposto() {
        assert_eq!(fill("{} of {}", &[("", 1), ("", 2)]), "1 of 2");
        assert_eq!(fill("{1}, {0}: {name} {{x}}", &[("", "a"), ("name", "n"), ("", "b")]), "b, a: n {x}");
        assert_eq!(fill("{missing} {", &[("", 1)]), "{missing} {");
        let n = 3;
        assert_eq!(trf!("{n} zzz {}", format_args!("{:02}", 7), n = n), "3 zzz 07");
        assert_eq!(trf!("zzz"), "zzz");
    }

    #[test]
    fn legge_i_po() {
        let all = read("# nota\nmsgid \"\"\nmsgstr \"Language: it\\n\"\n\nmsgid \"One \\\"two\\\"\"\nmsgstr \"\"\n\"Uno \"\n\"due\\n\"\n\nmsgid \"Three\"\nmsgstr \"\"\n");
        assert_eq!(all.len(), 1);
        assert_eq!(all["One \"two\""], "Uno due\n");
    }

    /// Ogni traduzione ha gli stessi segnaposto e gli stessi spazi ai bordi dell'inglese.
    #[test]
    fn traduzioni_coerenti() {
        let holes = |text: &str| {
            let mut all: Vec<_> = text.split('{').skip(1).filter_map(|p| p.split('}').next()).map(String::from).collect();
            // {0} e {} dicono la stessa cosa in un altro ordine.
            all.iter_mut().filter(|h| h.parse::<usize>().is_ok()).for_each(String::clear);
            all.sort();
            all
        };
        for (at, language) in LANGUAGES.iter().enumerate().skip(1) {
            assert!(!table(at).is_empty(), "{}", language.0);
            for (english, text) in table(at) {
                assert_eq!(holes(english), holes(text), "{}: {english}", language.0);
                assert_eq!((english.starts_with(' '), english.ends_with(' ')), (text.starts_with(' '), text.ends_with(' ')), "{}: {english}", language.0);
            }
        }
    }
}
