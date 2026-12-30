//! Lo stesso ponte, dalla parte di chi disegna: `K` in Swift, con le strutture, i valori che si vedono e i comandi.
//! Il file sta nel progetto Xcode, così lì non serve Rust per leggerlo; si riscrive da sé quando cambia lo stato.

use super::{COVERS, Global};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

const WORDS: [&str; 24] = [
    "import", "init", "default", "repeat", "in", "is", "as", "self", "switch", "case", "for", "while", "return", "true", "false", "nil", "let", "var", "func", "class", "struct", "enum",
    "extension", "where",
];

fn camel(name: &str) -> String {
    let all = super::pascal(name);
    let name = all[..1].to_lowercase() + &all[1..];
    if WORDS.contains(&name.as_str()) { format!("`{name}`") } else { name }
}

struct Names<'a> {
    structs: &'a BTreeMap<String, Vec<(String, String)>>,
    enums: &'a BTreeMap<String, Vec<String>>,
}

impl Names<'_> {
    fn of(&self, slint: &str) -> String {
        match slint {
            "string" | "styled-text" => "String".into(),
            "bool" => "Bool".into(),
            "int" => "Int".into(),
            "float" | "length" | "duration" | "angle" => "Double".into(),
            "color" | "brush" => "UInt32".into(),
            "image" => "Picture".into(),
            list if list.starts_with('[') => format!("[{}]", self.of(list[1..list.len() - 1].trim())),
            name if self.structs.contains_key(name) || self.enums.contains_key(name) => name.into(),
            other => panic!("{other}: non so come si dice in Swift"),
        }
    }

    fn blank(&self, slint: &str) -> String {
        match slint {
            "string" | "styled-text" => "\"\"".into(),
            "bool" => "false".into(),
            "int" | "color" | "brush" => "0".into(),
            "float" | "length" | "duration" | "angle" => "0.0".into(),
            "image" => "Picture()".into(),
            list if list.starts_with('[') => "[]".into(),
            name => self.enums.get(name).map_or(format!("{name}()"), |all| format!("{name}.{}", camel(&all[0]))),
        }
    }
}

pub fn write(globals: &BTreeMap<String, Global>, structs: &BTreeMap<String, Vec<(String, String)>>, enums: &BTreeMap<String, Vec<String>>, out: &Path) -> std::io::Result<()> {
    let names = Names { structs, enums };
    let mut to = String::from("// Scritto da `ponte_swift.rs`: non si cambia a mano.\nimport Foundation\nimport Observation\n\n/// Lo stato e i comandi del motore, coi nomi che hanno in tutto Kalulu.\nenum K {\n");
    let w = &mut to;
    for (name, all) in enums {
        writeln!(w, "    enum {name}: String, Codable, Hashable, Sendable, CaseIterable {{").unwrap();
        for one in all {
            writeln!(w, "        case {} = {one:?}", camel(one)).unwrap();
        }
        writeln!(w, "    }}").unwrap();
    }
    for (name, fields) in structs {
        writeln!(w, "    struct {name}: Codable, Hashable, Sendable {{").unwrap();
        let shown: Vec<_> = fields.iter().filter(|(f, _)| !COVERS.contains(&(name.as_str(), f.as_str()))).collect();
        for (field, of) in &shown {
            writeln!(w, "        var {}: {} = {}", camel(field), names.of(of), names.blank(of)).unwrap();
        }
        writeln!(w, "        enum CodingKeys: String, CodingKey {{").unwrap();
        for (field, _) in &shown {
            writeln!(w, "            case {} = {field:?}", camel(field)).unwrap();
        }
        writeln!(w, "        }}\n    }}").unwrap();
    }
    for (name, global) in globals {
        writeln!(w, "    @Observable @MainActor final class {name} {{").unwrap();
        for (property, of, writes) in &global.properties {
            let (id, of, blank) = (camel(property), names.of(of), names.blank(of));
            if *writes {
                let kept = format!("{}_", id.trim_matches('`'));
                writeln!(w, "        fileprivate var {kept}: {of} = {blank}").unwrap();
                writeln!(w, "        var {id}: {of} {{ get {{ {kept} }} set {{ {kept} = newValue; Bridge.set(\"{name}.{property}\", newValue) }} }}").unwrap();
            } else {
                writeln!(w, "        fileprivate(set) var {id}: {of} = {blank}").unwrap();
            }
        }
        for (call, wants, back) in &global.calls {
            let takes: Vec<_> = wants.iter().enumerate().map(|(i, of)| format!("_ v{i}: {}", names.of(of))).collect();
            let gives: Vec<_> = (0..wants.len()).map(|i| format!("v{i}")).collect();
            let (takes, gives) = (takes.join(", "), gives.join(", "));
            match back {
                Some(back) => {
                    let of = names.of(back);
                    writeln!(w, "        func {}({takes}) async -> {of} {{ await Bridge.ask(\"{name}.{call}\", [{gives}], or: {}) }}", camel(call), names.blank(back)).unwrap();
                }
                None => writeln!(w, "        func {}({takes}) {{ Bridge.call(\"{name}.{call}\", [{gives}]) }}", camel(call)).unwrap(),
            }
        }
        writeln!(w, "        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {{\n            switch name {{").unwrap();
        for (property, of, writes) in &global.properties {
            let id = camel(property);
            let id = if *writes { format!("{}_", id.trim_matches('`')) } else { id };
            writeln!(w, "            case \"{property}\": guard let v: {} = Bridge.read(json) else {{ return nil }}; return {{ {}.{id} = v }}", names.of(of), camel(&name.to_lowercase())).unwrap();
        }
        writeln!(w, "            default: return nil\n            }}\n        }}").unwrap();
        writeln!(w, "    }}").unwrap();
    }
    writeln!(w, "\n    @Observable @MainActor final class Colors {{ fileprivate(set) var to = Palette() }}\n    @MainActor static let colors = Colors()").unwrap();
    for name in globals.keys() {
        writeln!(w, "    @MainActor static let {} = {name}()", camel(&name.to_lowercase())).unwrap();
    }
    // Il JSON si legge nel thread del motore, e solo il valore già pronto passa alla grafica.
    writeln!(w, "\n    /// Che cosa fare di un valore appena cambiato. `nil` se non lo si conosce.\n    nonisolated static func hear(_ name: String, _ json: Data) -> (@MainActor @Sendable () -> Void)? {{\n        guard let dot = name.firstIndex(of: \".\") else {{ return nil }}\n        let part = name[name.index(after: dot)...]\n        switch name[..<dot] {{").unwrap();
    writeln!(w, "        case \"Theme\": guard let v: Palette = Bridge.read(json) else {{ return nil }}; return {{ colors.to = v }}").unwrap();
    for name in globals.keys() {
        writeln!(w, "        case \"{name}\": return {name}.hear(part, json)").unwrap();
    }
    writeln!(w, "        default: return nil\n        }}\n    }}\n}}").unwrap();
    // Riscriverlo uguale farebbe ricompilare tutto a Xcode.
    if std::fs::read_to_string(out).is_ok_and(|old| old == to) { Ok(()) } else { std::fs::write(out, to) }
}
