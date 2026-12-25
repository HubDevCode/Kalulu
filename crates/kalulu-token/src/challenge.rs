//! La sfida di YouTube letta dalla pagina di un video.

use kalulu_lang::{tr, trf};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE};
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

type Read<T> = Result<T, String>;

macro_rules! pattern {
    ($name:ident, $text:literal) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).unwrap());
    };
}
pattern!(CONFIG, r"ytcfg\s*\.\s*set\s*\(");
pattern!(CALL, r"window\s*\.\s*ytAtN\s*\(");
pattern!(KEY, r#"(?:["']R["']|\bR)\s*:\s*"#);
pattern!(ASSIGNMENT, r"window\s*\.\s*ytAtR\s*=\s*");
pattern!(
    INTERPRETER,
    r"^https://(?:www\.google\.com|www\.gstatic\.com)/botguard\.js$|^https://www\.google\.com/js/th/[A-Za-z0-9_-]{20,256}\.js$"
);

/// Una stringa JavaScript che comincia qui: il testo e quanto è lunga nel codice.
fn string(code: &str) -> Option<(String, usize)> {
    let quote = code.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    let mut text = String::new();
    let mut chars = code.char_indices().skip(1);
    while let Some((at, c)) = chars.next() {
        if c == quote {
            return Some((text, at + 1));
        }
        if c != '\\' {
            text.push(c);
            continue;
        }
        let (_, escaped) = chars.next()?;
        match escaped {
            'b' => text.push('\u{8}'),
            'f' => text.push('\u{c}'),
            'n' => text.push('\n'),
            'r' => text.push('\r'),
            't' => text.push('\t'),
            '\n' => {}
            'u' | 'x' => {
                let digits: String = chars
                    .by_ref()
                    .take(if escaped == 'u' { 4 } else { 2 })
                    .map(|c| c.1)
                    .collect();
                text.push(
                    char::from_u32(u32::from_str_radix(&digits, 16).ok()?).unwrap_or('\u{fffd}'),
                );
            }
            other => text.push(other),
        }
    }
    None
}

/// Un oggetto `{…}` che comincia qui. Le graffe dentro alle stringhe non contano.
fn object(code: &str) -> Option<&str> {
    let mut depth = 0;
    let mut at = 0;
    while let Some(c) = code[at..].chars().next() {
        match c {
            '\'' | '"' => {
                at += string(&code[at..])?.1;
                continue;
            }
            '{' => depth += 1,
            '}' if depth == 1 => return Some(&code[..=at]),
            '}' => depth -= 1,
            _ if depth == 0 => return None,
            _ => {}
        }
        at += c.len_utf8();
    }
    None
}

fn challenge_in(text: &str) -> Option<Value> {
    serde_json::from_str::<Value>(text)
        .ok()?
        .get("bgChallenge")
        .cloned()
        .filter(Value::is_object)
}

fn from_call(code: &str) -> Option<Value> {
    // L'argomento può avere dell'altro prima dell'oggetto.
    let start = code
        .find(['{', ')', '\'', '"'])
        .filter(|i| code[*i..].starts_with('{'))?;
    let wrapper = object(&code[start..])?;
    let value = &wrapper[KEY.find(wrapper)?.end()..];
    if value.starts_with('{') {
        challenge_in(object(value)?)
    } else {
        challenge_in(&string(value)?.0)
    }
}

/// La sfida e il codice dell'evento, che devono venire dalla stessa pagina.
pub fn read_page(page: &str) -> Option<(Value, String)> {
    let modern = CALL
        .find_iter(page)
        .take(1000)
        .find_map(|m| from_call(&page[m.end()..]));
    let legacy = || challenge_in(&string(&page[ASSIGNMENT.find(page)?.end()..])?.0);
    let event = CONFIG.find_iter(page).take(1000).find_map(|m| {
        let config: Value = serde_json::from_str(object(page[m.end()..].trim_start())?).ok()?;
        config["EVENT_ID"]
            .as_str()
            .filter(|e| !e.is_empty() && e.len() <= 1024)
            .map(String::from)
    })?;
    Some((modern.or_else(legacy)?, event))
}

/// Dove sta il programma della sfida: solo dai siti di Google.
pub fn interpreter_url(challenge: &Value) -> Read<String> {
    let url = challenge["interpreterUrl"]["privateDoNotAccessOrElseTrustedResourceUrlWrappedValue"]
        .as_str();
    let url = url.ok_or(tr("the challenge has no program"))?;
    let url = if url.starts_with("//") {
        format!("https:{url}")
    } else {
        url.into()
    };
    if INTERPRETER.is_match(&url) {
        Ok(url)
    } else {
        Err(tr("program from an unknown address").into())
    }
}

/// Quello che `runBotGuard` vuole.
pub fn prepare(challenge: &Value, interpreter: &str) -> Read<Value> {
    let part = |name: &str| {
        challenge
            .get(name)
            .cloned()
            .ok_or(trf!("the challenge is missing {name}", name = name))
    };
    let url =
        &challenge["interpreterUrl"]["privateDoNotAccessOrElseTrustedResourceUrlWrappedValue"];
    Ok(json!({
        "interpreterJavascript": {
            "privateDoNotAccessOrElseSafeScriptWrappedValue": interpreter,
            "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue": url,
        },
        "interpreterHash": part("interpreterHash")?,
        "program": part("program")?,
        "globalName": part("globalName")?,
    }))
}

pub fn js_bytes(bytes: &[u8]) -> String {
    format!("new Uint8Array({bytes:?})")
}

/// La prova di integrità, pronta per JavaScript, e quanti secondi vale.
pub fn integrity(answer: &str) -> Read<(String, u64)> {
    let bad = || tr("invalid integrity answer").to_string();
    let data: Value = serde_json::from_str(answer).map_err(|_| bad())?;
    let count = data.as_array().map_or(0, Vec::len);
    let (Some(token), Some(seconds), true) =
        (data[0].as_str(), data[1].as_u64(), (2..=3).contains(&count))
    else {
        return Err(bad());
    };
    let token = token.replace('-', "+").replace('_', "/");
    let bytes = STANDARD_NO_PAD
        .decode(token.trim_end_matches(['=', '.']))
        .map_err(|_| bad())?;
    Ok((js_bytes(&bytes), seconds))
}

/// I byte arrivano da JavaScript come numeri separati da virgole.
pub fn token(list: &str) -> Read<String> {
    let bytes: Result<Vec<u8>, _> = list.split(',').map(str::parse).collect();
    bytes
        .map(|b| URL_SAFE.encode(b))
        .map_err(|_| tr("invalid token").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(page: &str) -> Option<String> {
        let page = format!("ytcfg.set({{\"EVENT_ID\":\"evento\"}}); {page}");
        read_page(&page).map(|(c, e)| {
            assert_eq!(e, "evento");
            c["program"].as_str().unwrap_or_default().to_string()
        })
    }

    #[test]
    fn sfida_nella_pagina() {
        let valid = r#"window.ytAtN({R:'{"bgChallenge":{"program":"nuovo"}}'});"#;
        assert_eq!(program(valid).as_deref(), Some("nuovo"));
        assert_eq!(
            program(&format!("window.ytAtN({{R:'{{}}'}});{valid}")).as_deref(),
            Some("nuovo")
        );
        assert_eq!(
            program(&format!(
                "{}{valid}",
                "window.ytAtN({invalid: true});".repeat(100)
            ))
            .as_deref(),
            Some("nuovo")
        );
        let quoted = r#"window.ytAtN('bootstrap'); window . ytAtN({'R':'{\"bgChallenge\":{\"program\":\"t\x65st\"}}'});"#;
        assert_eq!(program(quoted).as_deref(), Some("test"));
        let legacy = r#"window.ytAtR = '{\"bgChallenge\":{\"program\":\"vecchio\"}}';"#;
        assert_eq!(program(legacy).as_deref(), Some("vecchio"));
        assert_eq!(program("window.ytAtN({R:'unterminated});"), None);
        assert_eq!(program(r#"window.ytAtR = '{\"bgChallenge\":{}';"#), None);
        assert!(read_page(valid).is_none());
    }

    #[test]
    fn programma_solo_da_google() {
        let url = |url: &str| {
            interpreter_url(
                &json!({ "interpreterUrl": { "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue": url } }),
            )
        };
        assert_eq!(
            url("//www.gstatic.com/botguard.js").unwrap(),
            "https://www.gstatic.com/botguard.js"
        );
        assert!(
            url("https://www.google.com/js/th/Fg54iyAtrBqvUWW6KE6BOe068ROoHjedFsFuJo_8vFk.js")
                .is_ok()
        );
        for bad in [
            "https://example.com/botguard.js",
            "http://www.gstatic.com/botguard.js",
            "https://www.gstatic.com:8443/botguard.js",
            "https://user@www.gstatic.com/botguard.js",
            "https://www.gstatic.com/js/th/Fg54iyAtrBqvUWW6KE6BOe068ROoHjedFsFuJo_8vFk.js",
            "https://www.google.com/js/th/short.js",
        ] {
            assert!(url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn byte_e_token() {
        assert_eq!(
            integrity(r#"["AQID",120,60]"#),
            Ok(("new Uint8Array([1, 2, 3])".into(), 120))
        );
        assert_eq!(
            integrity(r#"["--8=",120]"#).unwrap().0,
            "new Uint8Array([251, 239])"
        );
        for bad in ["[]", r#"["AQID",1,2,3]"#, r#"["not base64!",1]"#] {
            assert!(integrity(bad).is_err());
        }
        assert_eq!(token("251,239").unwrap(), "--8=");
        assert!(token("0,256").is_err() && token("0,-1").is_err() && token("").is_err());
    }
}
