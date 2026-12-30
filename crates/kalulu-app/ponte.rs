//! Scrive da sé il ponte tra lo stato dell'app, che sta nei `global` di Slint, e chi la disegna in un'altra lingua:
//! leggere e scrivere ogni proprietà, chiamare ogni comando, e passare strutture ed enumerazioni in JSON.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

#[path = "ponte_swift.rs"]
mod swift;

/// Servono solo a chi disegna con Slint.
const OUT: [&str; 7] = ["Wave", "Clock", "Brand", "Rise", "Bars", "Theme", "Ink"];
/// Le copertine viaggiano come indirizzi, in `art`.
const COVERS: [(&str, &str); 2] = [("Song", "cover"), ("Song", "sharp")];

#[derive(Default)]
struct Global {
    /// Nome, tipo e se si può anche scrivere.
    properties: Vec<(String, String, bool)>,
    /// Nome, tipi di ciò che vuole e di ciò che restituisce.
    calls: Vec<(String, Vec<String>, Option<String>)>,
}

/// Toglie i commenti.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("//") {
            rest = &after[after.find('\n').unwrap_or(after.len())..];
        } else if let Some(after) = rest.strip_prefix("/*") {
            rest = after.split_once("*/").map_or("", |p| p.1);
        } else if rest.starts_with('"') {
            let mut end = 1;
            while end < rest.len() && !rest[end..].starts_with('"') {
                end += if rest[end..].starts_with('\\') { 2 } else { rest[end..].chars().next().map_or(1, char::len_utf8) };
            }
            let end = (end + 1).min(rest.len());
            out.push_str(&rest[..end]);
            rest = &rest[end..];
        } else {
            let c = rest.chars().next().unwrap();
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// Il contenuto fino alla graffa che chiude, e ciò che segue. `text` comincia dopo quella aperta.
fn block(text: &str) -> (&str, &str) {
    let mut depth = 1;
    for (i, c) in text.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return (&text[..i], &text[i + 1..]);
        }
    }
    (text, "")
}

/// Le dichiarazioni di primo livello, senza ciò che sta dentro alle graffe.
fn statements(body: &str) -> Vec<String> {
    let (mut all, mut now, mut rest) = (Vec::new(), String::new(), body);
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '{' => {
                rest = block(rest).1;
                // Dopo il corpo di una funzione non c'è il punto e virgola.
                if now.contains("function") || now.contains("=>") {
                    all.push(std::mem::take(&mut now));
                }
            }
            ';' => all.push(std::mem::take(&mut now)),
            c => now.push(c),
        }
    }
    all.iter().map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|s| !s.is_empty()).collect()
}

/// Divide sulle virgole che non stanno dentro a delle parentesi.
fn commas(text: &str) -> Vec<String> {
    let (mut all, mut depth) = (vec![String::new()], 0);
    for c in text.chars() {
        depth += i32::from("[{(".contains(c)) - i32::from("]})".contains(c));
        if c == ',' && depth == 0 { all.push(String::new()) } else { all.last_mut().unwrap().push(c) }
    }
    all.iter().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect()
}

fn snake(name: &str) -> String {
    name.replace('-', "_")
}

fn pascal(name: &str) -> String {
    name.split('-').map(|w| w[..1].to_uppercase() + &w[1..]).collect()
}

fn call(text: &str) -> Option<(String, Vec<String>, Option<String>)> {
    let public = text.contains("public ");
    let (kind, rest) = if let Some((_, rest)) = text.split_once("callback ") { ("callback", rest) } else { ("function", text.split_once("function ")?.1) };
    if kind == "function" && !public {
        return None;
    }
    let (head, back) = rest.split_once("->").map_or((rest, None), |(h, b)| (h, Some(b.trim().to_owned())));
    let (name, wants) = head.split_once('(').map_or((head, ""), |(n, w)| (n, w.rsplit_once(')').map_or(w, |p| p.0)));
    // Le funzioni danno un nome a ciò che vogliono, i comandi di solito no.
    let wants = commas(wants).into_iter().map(|w| w.split_once(':').map_or(w.clone(), |p| p.1.trim().to_owned())).collect();
    Some((name.trim().to_owned(), wants, back))
}

pub fn write(ui: &Path, out: &Path, swift: &Path) -> std::io::Result<()> {
    let (mut globals, mut structs, mut enums) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    let mut files: Vec<_> = std::fs::read_dir(ui)?.flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "slint")).collect();
    files.sort();
    for file in files {
        let text = plain(&std::fs::read_to_string(&file)?);
        let mut rest = text.as_str();
        while let Some(at) = rest.find("export ") {
            rest = &rest[at + 7..];
            let Some((head, body)) = rest.split_once('{') else { break };
            let mut words = head.split_whitespace();
            let (kind, name) = (words.next().unwrap_or_default(), words.next().unwrap_or_default().to_owned());
            let (body, after) = block(body);
            match kind {
                "global" if !OUT.contains(&name.as_str()) => {
                    let mut global = Global::default();
                    for line in statements(body) {
                        let public = ["in ", "in-out ", "out "].iter().any(|p| line.starts_with(p));
                        if let Some((_, rest)) = line.split_once("property <").filter(|_| public) {
                            let Some((of, rest)) = rest.split_once('>') else { continue };
                            let name = rest.split([':', '<']).next().unwrap_or_default().trim();
                            global.properties.push((name.into(), of.trim().into(), !line.starts_with("out ")));
                        } else if let Some(call) = call(&line) {
                            global.calls.push(call);
                        }
                    }
                    globals.insert(name, global);
                }
                "struct" => {
                    let fields: Vec<(String, String)> = commas(body).iter().filter_map(|f| f.split_once(':').map(|(n, t)| (n.trim().into(), t.trim().into()))).collect();
                    structs.insert(name, fields);
                }
                "enum" => {
                    enums.insert(name, commas(body));
                }
                _ => {
                    // Un componente, o un elenco di nomi: dentro non c'è altro da esportare.
                    rest = after;
                    continue;
                }
            }
            rest = after;
        }
    }
    if swift.parent().is_some_and(Path::exists) {
        swift::write(&globals, &structs, &enums, swift)?;
    }
    let mut to = String::new();
    let w = &mut to;
    for (name, fields) in &structs {
        let covers = |field: &str| COVERS.contains(&(name.as_str(), field));
        let shown: Vec<_> = fields.iter().filter(|(field, _)| !covers(field)).collect();
        writeln!(w, "impl Speak for crate::{name} {{\n    fn speak(&self) -> Value {{\n        let mut all = serde_json::Map::new();").unwrap();
        for (field, _) in &shown {
            writeln!(w, "        all.insert({field:?}.into(), self.{}.speak());", snake(field)).unwrap();
        }
        writeln!(w, "        Value::Object(all)\n    }}\n    fn hear(v: &Value) -> Self {{\n        let mut all = Self::default();").unwrap();
        for (field, _) in &shown {
            writeln!(w, "        if let Some(v) = v.get({field:?}) {{ all.{} = Speak::hear(v); }}", snake(field)).unwrap();
        }
        writeln!(w, "        all\n    }}\n}}").unwrap();
    }
    for (name, all) in &enums {
        writeln!(w, "impl Speak for crate::{name} {{\n    fn speak(&self) -> Value {{\n        match self {{").unwrap();
        for one in all {
            writeln!(w, "            Self::{} => {one:?}.into(),", pascal(one)).unwrap();
        }
        writeln!(w, "            #[allow(unreachable_patterns)]\n            _ => Value::Null,\n        }}\n    }}\n    fn hear(v: &Value) -> Self {{\n        match v.as_str().unwrap_or_default() {{").unwrap();
        for one in all {
            writeln!(w, "            {one:?} => Self::{},", pascal(one)).unwrap();
        }
        writeln!(w, "            _ => Self::default(),\n        }}\n    }}\n}}").unwrap();
    }
    writeln!(w, "/// Tiene d'occhio tutto ciò che si vede.\npub(super) fn watch(app: &App, told: fn(&'static str, &str)) -> Vec<ChangeTracker> {{\n    let mut all = Vec::new();").unwrap();
    writeln!(w, "    all.push(follow(app, \"Theme.to\", told, |app| app.global::<crate::Theme>().get_to().speak()));").unwrap();
    for (name, global) in &globals {
        for (property, ..) in &global.properties {
            writeln!(w, "    all.push(follow(app, \"{name}.{property}\", told, |app| app.global::<crate::{name}>().get_{}().speak()));", snake(property)).unwrap();
        }
    }
    writeln!(w, "    all\n}}\n\n/// Cambia una proprietà. Falso se non c'è o non si può.\npub(super) fn set(app: &App, name: &str, v: &Value) -> bool {{\n    match name {{").unwrap();
    for (name, global) in &globals {
        for (property, ..) in global.properties.iter().filter(|p| p.2) {
            writeln!(w, "        \"{name}.{property}\" => app.global::<crate::{name}>().set_{}(Speak::hear(v)),", snake(property)).unwrap();
        }
    }
    writeln!(w, "        _ => return false,\n    }}\n    true\n}}\n\n/// Esegue un comando. `None` se non c'è.\npub(super) fn call(app: &App, name: &str, v: &[Value]) -> Option<Value> {{\n    Some(match name {{").unwrap();
    for (name, global) in &globals {
        for (call, wants, back) in &global.calls {
            let wants: Vec<_> = (0..wants.len()).map(|i| format!("part(v, {i})")).collect();
            let body = format!("app.global::<crate::{name}>().invoke_{}({})", snake(call), wants.join(", "));
            let end = if back.is_some() { ".speak()".into() } else { String::new() };
            if back.is_some() {
                writeln!(w, "        \"{name}.{call}\" => {body}{end},").unwrap();
            } else {
                writeln!(w, "        \"{name}.{call}\" => {{ {body}; Value::Null }}").unwrap();
            }
        }
    }
    writeln!(w, "        _ => return None,\n    }})\n}}").unwrap();
    std::fs::write(out, to)
}
