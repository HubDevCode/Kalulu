//! Lettura delle risposte di InnerTube: `Value` dà `Null` per quello che manca, quindi si naviga senza controlli.

use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

pub fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v[key].as_str().filter(|s| !s.is_empty())
}

pub fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

pub fn runs(v: &Value) -> &[Value] {
    list(&v["runs"])
}

/// Il testo di un campo, comunque sia fatto.
pub fn text(v: &Value) -> Option<String> {
    if let Some(s) = v.as_str().or(v["simpleText"].as_str()) {
        return Some(s.into());
    }
    let joined: String = runs(v).iter().filter_map(|r| r["text"].as_str()).collect();
    if !joined.trim().is_empty() {
        return Some(joined);
    }
    v["text"].as_str().or(v["content"].as_str()).map(Into::into)
}

/// Un testo con dentro anche gli indirizzi dei link.
pub fn text_with_links(v: &Value) -> Option<String> {
    static EMPTY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\(\s*\)").unwrap());
    static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\S\n]{2,}").unwrap());
    let raw: String = runs(v)
        .iter()
        .map(|run| {
            let text = run["text"].as_str().unwrap_or_default();
            match run["navigationEndpoint"]["urlEndpoint"]["url"].as_str() {
                Some(url) if text.trim().is_empty() || text.contains("://") => url.to_owned(),
                Some(url) => format!("{text} {url}"),
                None => text.to_owned(),
            }
        })
        .collect();
    let clean = EMPTY.replace_all(&raw, "");
    let clean = SPACES.replace_all(&clean, " ").trim().to_owned();
    (!clean.is_empty()).then_some(clean)
}

fn children(v: &Value) -> Box<dyn Iterator<Item = &Value> + '_> {
    match v {
        Value::Object(o) => Box::new(o.values()),
        Value::Array(a) => Box::new(a.iter()),
        _ => Box::new(std::iter::empty()),
    }
}

/// Il primo oggetto con quel nome, a qualsiasi profondità.
pub fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.get(key)
        .filter(|v| v.is_object())
        .or_else(|| children(v).find_map(|c| find(c, key)))
}

pub fn find_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)
        .and_then(Value::as_str)
        .or_else(|| children(v).find_map(|c| find_str(c, key)))
}

/// Vero se una chiave o un testo qualsiasi soddisfa la condizione.
pub fn any_text(v: &Value, test: &mut impl FnMut(&str) -> bool) -> bool {
    match v {
        Value::Object(o) => o.iter().any(|(k, v)| test(k) || any_text(v, test)),
        Value::Array(a) => a.iter().any(|v| any_text(v, test)),
        Value::String(s) => test(s),
        _ => false,
    }
}

/// Tutti i codici per avere la pagina dopo, senza doppioni.
pub fn continuations(v: &Value) -> Vec<String> {
    fn collect(v: &Value, out: &mut Vec<String>) {
        let own = [
            &v["nextContinuationData"]["continuation"],
            &v["continuationCommand"]["token"],
        ];
        for token in own
            .iter()
            .filter_map(|t| t.as_str())
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            if !out.iter().any(|t| t == token) {
                out.push(token.into());
            }
        }
        children(v).for_each(|c| collect(c, out));
    }
    let mut out = Vec::new();
    collect(v, &mut out);
    out
}

/// Il codice della pagina dopo, solo se ce n'è uno: con più di uno non si sa quale sia.
pub fn continuation(v: &Value) -> Option<String> {
    let mut all = continuations(v);
    if all.len() == 1 { all.pop() } else { None }
}

pub fn browse_id(endpoint: &Value) -> Option<&str> {
    str_of(&endpoint["browseEndpoint"], "browseId")
}

pub fn browse_params(endpoint: &Value) -> Option<&str> {
    str_of(&endpoint["browseEndpoint"], "params")
}

pub fn page_type(endpoint: &Value) -> &str {
    endpoint["browseEndpoint"]["browseEndpointContextSupportedConfigs"]["browseEndpointContextMusicConfig"]["pageType"]
        .as_str()
        .unwrap_or_default()
}

/// L'indirizzo di un'immagine alla misura originale.
pub fn full_size(url: &str) -> String {
    static SIZE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"=w\d+-h\d+.*$").unwrap());
    SIZE.replace(url, "=s0").into_owned()
}

/// L'immagine più grande tra quelle di `thumbnails`.
pub fn largest(thumbnails: &Value) -> Option<String> {
    let side = |t: &Value, key: &str| t[key].as_u64().unwrap_or(0);
    let area = |t: &Value| {
        let (w, h) = (side(t, "width"), side(t, "height"));
        if w > 0 && h > 0 { w * h } else { w.max(h) }
    };
    let best = list(thumbnails)
        .iter()
        .filter(|t| t["url"].is_string())
        .max_by_key(|t| area(t))?;
    Some(full_size(best["url"].as_str()?))
}

/// L'immagine di una riga o di un'intestazione.
pub fn thumbnail(v: &Value) -> Option<String> {
    [
        "thumbnailRenderer",
        "thumbnail",
        "foregroundThumbnail",
        "backgroundImage",
    ]
    .iter()
    .find_map(|key| {
        let v = &v[*key];
        ["musicThumbnailRenderer", "croppedSquareThumbnailRenderer"]
            .iter()
            .find_map(|r| largest(&v[*r]["thumbnail"]["thumbnails"]))
            .or_else(|| largest(&v["thumbnails"]))
    })
}

/// `3:45` o `1:02:03` in secondi.
pub fn seconds(text: &str) -> Option<u32> {
    let parts: Vec<&str> = text.trim().split([':', '.']).collect();
    if !(2..=3).contains(&parts.len()) || parts[1..].iter().any(|p| p.len() != 2) {
        return None;
    }
    let values: Option<Vec<u32>> = parts
        .iter()
        .map(|p| {
            p.bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| p.parse().ok())
                .flatten()
        })
        .collect();
    let values = values?;
    if values[1..].iter().any(|v| *v > 59) {
        return None;
    }
    values
        .iter()
        .try_fold(0u32, |total, v| total.checked_mul(60)?.checked_add(*v))
}

/// Il numero esatto dentro "1.234 brani". Niente per "58K", che non è esatto.
pub fn count(text: &str) -> Option<u32> {
    let is_separator = |c: char| ",.' \u{a0}\u{202f}\u{66c}\u{2019}".contains(c);
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let rest = &text[start..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && !is_separator(c))
        .unwrap_or(rest.len());
    let numeric = rest[..end].trim_end();
    let suffix = &rest[numeric.len()..];
    let unit = suffix.split_whitespace().next().unwrap_or_default();
    if suffix.starts_with(|c: char| !c.is_whitespace())
        || matches!(unit, "K" | "k" | "M" | "m" | "B" | "b")
        || unit.ends_with('.')
    {
        return None;
    }
    let groups: Vec<&str> = numeric
        .split(is_separator)
        .filter(|g| !g.is_empty())
        .collect();
    if let [first, middle @ .., last] = groups.as_slice() {
        let standard = first.len() <= 3 && last.len() == 3 && middle.iter().all(|g| g.len() == 3);
        let indian = first.len() <= 2 && last.len() == 3 && middle.iter().all(|g| g.len() == 2);
        if !standard && !indian {
            return None;
        }
    }
    groups.concat().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durate() {
        assert_eq!(seconds("3:45"), Some(225));
        assert_eq!(seconds("1:02:03"), Some(3723));
        assert_eq!(seconds("3.45"), Some(225));
        for bad in ["3:4", "3:75", "2024", "a:10", "1:2:3:4"] {
            assert_eq!(seconds(bad), None, "{bad}");
        }
    }

    #[test]
    fn quantita_esatte() {
        for (text, wanted) in [
            ("12 songs", Some(12)),
            ("1.234 brani", Some(1234)),
            ("1 234 titres", Some(1234)),
            ("12,34,567 songs", Some(1_234_567)),
            ("58K views", None),
            ("1,2 Mio. Aufrufe", None),
            ("1.5 brani", None),
            ("niente", None),
        ] {
            assert_eq!(count(text), wanted, "{text}");
        }
    }

    #[test]
    fn testo_con_link() {
        let v = serde_json::json!({ "runs": [
            { "text": "Da " }, { "text": "Wikipedia", "navigationEndpoint": { "urlEndpoint": { "url": "https://w.org" } } }, { "text": " ( )" }
        ]});
        assert_eq!(text_with_links(&v).unwrap(), "Da Wikipedia https://w.org");
    }
}
