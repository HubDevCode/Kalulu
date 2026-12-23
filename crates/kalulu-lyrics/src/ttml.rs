//! TTML come lo scrive Apple Music: parole, cori, più cantanti, traduzioni e romanizzazioni.

use crate::model::*;
use roxmltree::{Document, Node, ParsingOptions};
use std::collections::{BTreeMap, HashMap};

const MAX_BYTES: usize = 512 * 1024;
const MAX_NODES: u32 = 40_000;

/// Un attributo con uno dei nomi che usano le varie fonti (`ttm:agent`, `itunes:key`, `lrc:key`…).
fn attribute<'a>(node: Node<'a, '_>, name: &str) -> &'a str {
    let rank = |space: Option<&str>| match space {
        Some(s) if s.contains("apple.com") => 0,
        Some(s) if s.contains("lrc.red") => 1,
        Some(_) => 2,
        None => 3,
    };
    let found = node
        .attributes()
        .filter(|a| a.name() == name && !a.value().is_empty());
    found
        .min_by_key(|a| rank(a.namespace()))
        .map_or("", |a| a.value())
}

/// I secondi in millisecondi: `1:02.5`, `62.5s`, `500ms`, `2m`.
fn time(text: &str) -> u64 {
    let text = text.trim();
    let number = |t: &str| t.parse::<f64>().unwrap_or(0.0);
    let seconds = if text.contains(':') {
        text.split(':')
            .fold(0.0, |total, part| total * 60.0 + number(part))
    } else if let Some(ms) = text.strip_suffix("ms") {
        number(ms) / 1000.0
    } else if let Some(minutes) = text.strip_suffix('m') {
        number(minutes) * 60.0
    } else if let Some(hours) = text.strip_suffix('h') {
        number(hours) * 3600.0
    } else {
        number(text.strip_suffix('s').unwrap_or(text))
    };
    (seconds.max(0.0) * 1000.0).round() as u64
}

fn all_text(node: Node) -> String {
    node.descendants()
        .filter(Node::is_text)
        .filter_map(|n| n.text())
        .collect()
}

struct Reader<'a> {
    offset: i64,
    language: &'a str,
}

impl Reader<'_> {
    fn at(&self, node: Node, name: &str) -> Option<u64> {
        let value = attribute(node, name);
        (!value.is_empty()).then(|| time(value).saturating_add_signed(self.offset))
    }

    fn word(&self, span: Node) -> Option<Word> {
        let (start, end) = (self.at(span, "begin")?, self.at(span, "end")?);
        // Lo spazio tra due parole può stare fuori dai tag; un a capo lì è solo impaginazione.
        let after = span
            .next_sibling()
            .filter(Node::is_text)
            .and_then(|n| n.text())
            .unwrap_or_default();
        let outside = if after.starts_with(['\n', '\r']) {
            !after.trim().is_empty()
        } else {
            after.starts_with([' ', '\t'])
        };
        let text = all_text(span);
        let space = outside || text.ends_with(char::is_whitespace);
        let text = if space {
            text.strip_suffix(' ').unwrap_or(&text).to_string()
        } else {
            text
        };
        (!text.is_empty()).then_some(Word {
            text,
            start,
            end,
            space,
            background: false,
        })
    }

    fn translation(&self, node: Node) -> Option<String> {
        let mut spans = node
            .children()
            .filter(|n| attribute(*n, "role") == "x-translation");
        let found = spans.find(|n| same_language(attribute(*n, "lang"), self.language))?;
        Some(all_text(found).trim().to_string()).filter(|t| !t.is_empty())
    }

    /// Le parole di una riga o di un coro, e il testo anche quando le parole non ci sono.
    fn words(&self, node: Node) -> (String, Vec<Word>) {
        let special =
            |n: Node| matches!(attribute(n, "role"), "x-bg" | "x-translation" | "x-roman");
        let words: Vec<Word> = node
            .children()
            .filter(|n| n.has_tag_name_local("span") && !special(*n))
            .filter_map(|n| self.word(n))
            .collect();
        if !words.is_empty() {
            return (line_text(&words), words);
        }
        let own = node
            .children()
            .filter(|n| n.is_text() || (n.has_tag_name_local("span") && !special(*n)));
        (own.map(all_text).collect::<String>().trim().into(), words)
    }

    fn line(&self, p: Node, singer: &str, part: Option<&str>) -> Option<Line> {
        let spans = || p.children().filter(|n| n.has_tag_name_local("span"));
        let start = self
            .at(p, "begin")
            .or_else(|| spans().filter_map(|n| self.at(n, "begin")).min())?;
        let singer = Some(attribute(p, "agent"))
            .filter(|a| !a.is_empty())
            .unwrap_or(singer);
        let all_background = attribute(p, "role") == "x-bg";
        let (mut text, mut words) = self.words(p);
        let mut background_text = None;
        let mut end = self.at(p, "end");
        for coro in spans().filter(|n| attribute(*n, "role") == "x-bg") {
            let (sung, sung_words) = self.words(coro);
            if all_background {
                text = sung;
                words = sung_words;
                continue;
            }
            if sung.is_empty() {
                continue;
            }
            end = end.map(|e| e.max(sung_words.iter().map(|w| w.end).max().unwrap_or(0)));
            background_text = Some(match background_text {
                Some(before) => format!("{before} {sung}"),
                None => sung,
            });
            words.extend(sung_words.into_iter().map(|w| Word {
                background: true,
                ..w
            }));
        }
        let only_background = text.is_empty();
        if only_background {
            text = background_text.take()?;
        }
        Some(Line {
            start,
            end,
            text,
            words,
            singer: Some(singer.to_string()).filter(|s| !s.is_empty()),
            background: all_background || only_background,
            background_text,
            translation: self.translation(p),
            part: Some(attribute(p, "songPart"))
                .filter(|p| !p.is_empty())
                .or(part)
                .map(Into::into),
            ..Default::default()
        })
    }

    fn walk(&self, node: Node, singer: &str, part: Option<&str>, lines: &mut Vec<(String, Line)>) {
        for child in node.children().filter(Node::is_element) {
            if child.has_tag_name_local("p") {
                let key = ["key", "for", "id"]
                    .iter()
                    .map(|n| attribute(child, n))
                    .find(|k| !k.is_empty());
                let line = self.line(child, singer, part);
                lines.extend(line.map(|l| (key.unwrap_or_default().to_string(), l)));
                continue;
            }
            let own = |name| Some(attribute(child, name)).filter(|a| !a.is_empty());
            let part = own("songPart").or(part).map(String::from);
            self.walk(
                child,
                own("agent").unwrap_or(singer),
                part.as_deref(),
                lines,
            );
        }
    }
}

trait Local {
    fn has_tag_name_local(&self, name: &str) -> bool;
}

impl Local for Node<'_, '_> {
    /// Il nome senza guardare lo spazio dei nomi, che ogni fonte scrive a modo suo.
    fn has_tag_name_local(&self, name: &str) -> bool {
        self.is_element() && self.tag_name().name().eq_ignore_ascii_case(name)
    }
}

fn line_text(words: &[Word]) -> String {
    let mut text = String::new();
    for word in words {
        text += &word.text;
        if word.space && !word.text.ends_with('-') {
            text.push(' ');
        }
    }
    text.trim().into()
}

/// `en-US` e `en` sono la stessa lingua; il cinese cambia con la scrittura.
fn same_language(found: &str, wanted: &str) -> bool {
    let base = |l: &str| {
        l.split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_lowercase()
    };
    let traditional = |l: &str| {
        ["tw", "hk", "hant"]
            .iter()
            .any(|t| l.to_lowercase().contains(t))
    };
    !found.is_empty()
        && base(found) == base(wanted)
        && (base(found) != "zh" || traditional(found) == traditional(wanted))
}

/// `language` è quella in cui si vogliono le traduzioni.
pub fn parse(text: &str, source: &str, language: &str) -> Option<Lyrics> {
    if text.len() > MAX_BYTES {
        return None;
    }
    let options = ParsingOptions {
        nodes_limit: MAX_NODES,
        ..Default::default()
    };
    let document = Document::parse_with_options(text.trim(), options).ok()?;
    let root = document.root_element();
    let find = |name: &str| {
        root.descendants()
            .filter(move |n| n.has_tag_name_local(name))
            .collect::<Vec<_>>()
    };
    let offset = find("audio")
        .first()
        .map_or(0.0, |a| attribute(*a, "lyricOffset").parse().unwrap_or(0.0));
    let reader = Reader {
        offset: (offset * 1000.0) as i64,
        language,
    };
    let mut lines = Vec::new();
    for body in find("body") {
        reader.walk(body, "", None, &mut lines);
    }
    lines.sort_by_key(|(_, l)| l.start);
    if lines.is_empty() {
        let plain = find("p")
            .into_iter()
            .map(|p| all_text(p).trim().to_string())
            .filter(|t| !t.is_empty());
        lines = plain
            .map(|text| {
                (
                    String::new(),
                    Line {
                        text,
                        ..Default::default()
                    },
                )
            })
            .collect();
    }

    let mut singers = BTreeMap::new();
    for agent in find("agent") {
        let kind = match attribute(agent, "type") {
            "group" => SingerKind::Group,
            "other" => SingerKind::Other,
            _ => SingerKind::Person,
        };
        let name = agent
            .children()
            .find(|n| n.has_tag_name_local("name"))
            .map(all_text);
        let name = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        singers.insert(attribute(agent, "id").to_string(), Singer { kind, name });
    }
    // Le romanizzazioni senza chiave seguono l'ordine delle righe.
    let ordered: Vec<Line> = find("transliteration").first().map_or(Vec::new(), |t| {
        let keyless = t
            .descendants()
            .filter(|n| n.has_tag_name_local("text") || n.has_tag_name_local("p"));
        keyless
            .filter(|n| attribute(*n, "for").is_empty())
            .map(|n| reader.words(n))
            .map(|(text, words)| Line {
                text,
                words,
                ..Default::default()
            })
            .collect()
    });
    for (line, found) in lines.iter_mut().filter(|(_, l)| !l.background).zip(ordered) {
        line.1.romanized = Some(found.text).filter(|t| !t.is_empty());
        line.1.romanized_words = found.words;
    }
    let texts = |container: Node| -> HashMap<String, Line> {
        let read = |n: Node| {
            let (text, words) = reader.words(n);
            (
                attribute(n, "for").to_string(),
                Line {
                    text,
                    words,
                    ..Default::default()
                },
            )
        };
        container
            .descendants()
            .filter(|n| n.has_tag_name_local("text") || n.has_tag_name_local("p"))
            .map(read)
            .collect()
    };
    let mine = |n: &Node| same_language(attribute(*n, "lang"), language);
    let translations = find("translation")
        .into_iter()
        .find(mine)
        .map(texts)
        .unwrap_or_default();
    let romanized = find("transliteration")
        .first()
        .map(|n| texts(*n))
        .unwrap_or_default();
    for (key, line) in lines.iter_mut().filter(|(key, _)| !key.is_empty()) {
        let text = |l: &Line| Some(l.text.clone()).filter(|t| !t.is_empty());
        line.translation = line
            .translation
            .take()
            .or_else(|| translations.get(key).and_then(text));
        if let Some(found) = romanized.get(key) {
            line.romanized = text(found);
            line.romanized_words.clone_from(&found.words);
        }
    }
    let mut writers: Vec<String> = Vec::new();
    for writer in find("songwriter") {
        let name = all_text(writer).trim().to_string();
        if !name.is_empty() && !writers.contains(&name) {
            writers.push(name);
        }
    }
    let alone = singers.len() < 2;
    if alone {
        singers.clear();
    }
    let mut lines: Vec<Line> = lines.into_iter().map(|(_, l)| l).collect();
    lines
        .iter_mut()
        .filter(|_| alone)
        .for_each(|l| l.singer = None);
    (!lines.is_empty()).then(|| Lyrics {
        source: source.into(),
        writers,
        singers,
        lines,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata" xmlns:itunes="http://music.apple.com/lyric-ttml-internal" itunes:timing="Word"><head><metadata><ttm:agent type="person" xml:id="v1"><ttm:name type="full">Anna</ttm:name></ttm:agent><ttm:agent type="group" xml:id="v1000"/><iTunesMetadata xmlns="http://music.apple.com/lyric-ttml-internal"><translations><translation xml:lang="fr"><text for="L1">bonjour</text></translation><translation xml:lang="it-IT"><text for="L1">ciao a tutti</text></translation></translations><songwriters><songwriter>Uno</songwriter><songwriter>Due</songwriter><songwriter>Uno</songwriter></songwriters><transliterations><transliteration xml:lang="x"><text for="L1"><span begin="1.0" end="1.5">hai</span> <span begin="1.5" end="2">all</span></text></transliteration></transliterations></iTunesMetadata></metadata></head>"#;

    #[test]
    fn parole_cori_e_traduzioni() {
        let text = format!(
            r#"{HEAD}<body><div itunes:songPart="Verse"><p begin="1.0" end="2.0" itunes:key="L1" ttm:agent="v1"><span begin="1.0" end="1.4">Hi</span> <span begin="1.4" end="1.7">ev</span><span begin="1.7" end="2.0">ery</span><span ttm:role="x-bg"><span begin="2.0" end="2.3">(oh)</span></span></p>
            <p begin="1:05" end="1:06.5" itunes:key="L2" ttm:agent="v1000">All</p></div></body></tt>"#
        );
        let l = parse(&text, "Prova", "it").unwrap();
        assert_eq!(
            (
                l.writers.join(","),
                l.singers.len(),
                l.singers["v1"].name.as_deref()
            ),
            ("Uno,Due".into(), 2, Some("Anna"))
        );
        let first = &l.lines[0];
        assert_eq!(
            (first.text.as_str(), first.background_text.as_deref()),
            ("Hi every", Some("(oh)"))
        );
        assert_eq!(
            (
                first.start,
                first.end,
                first.words.len(),
                first.words[3].background
            ),
            (1000, Some(2300), 4, true)
        );
        assert_eq!(
            (first.translation.as_deref(), first.romanized.as_deref()),
            (Some("ciao a tutti"), Some("hai all"))
        );
        assert_eq!(
            (first.part.as_deref(), first.singer.as_deref()),
            (Some("Verse"), Some("v1"))
        );
        assert_eq!(
            (l.lines[1].start, l.lines[1].end, l.lines[1].text.as_str()),
            (65_000, Some(66_500), "All")
        );
    }

    #[test]
    fn senza_tempi_o_rotto() {
        let l = parse(
            "<tt><body><div><p>Uno</p><p>Due</p></div></body></tt>",
            "x",
            "it",
        )
        .unwrap();
        assert_eq!((l.lines.len(), l.timing()), (2, Timing::None));
        assert!(parse("<tt><body>", "x", "it").is_none());
        assert_eq!(
            [time("500ms"), time("2m"), time("1:02:03.5"), time("4.25s")],
            [500, 120_000, 3_723_500, 4250]
        );
    }
}
