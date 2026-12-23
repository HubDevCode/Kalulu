//! LRC, LRC con i tempi delle parole e il formato a sezioni di Meld (MLX), che li contiene tutti e due.

use crate::model::*;
use regex::{Captures, Regex};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::LazyLock;

const MAX_LINES: usize = 5_000;
const MAX_LINE: usize = 16 * 1024;

macro_rules! regex {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).unwrap());
    };
}
regex!(SECTION, r"^\[([a-zA-Z_]+)\]$");
regex!(
    HEADER,
    r"^\[(\d+:\d{2}(?:[.:]\d{1,3})?)(?:~(\d+:\d{2}(?:[.:]\d{1,3})?))?(?:\|([^\]|]+))?\]\s*"
);
regex!(
    PART,
    r"(?i)^\[(?:part|songpart):?(?:\d+:\d{2}[.:]\d{2,3}(?:~\d+:\d{2}[.:]\d{2,3})?)?\]\s*(.*)$"
);
regex!(TIME, r"<(\d+:\d{2}(?:[.:]\d{1,3})?)>");
regex!(INLINE_BACKGROUND, r"\s*\[bg:(.*)\]$");
regex!(AGENT, r"\{agent:([^}]+)\}");
regex!(PREFIX, r"^(?:<[\d:.]+>)?(v\d+|bg):\s*");
regex!(
    METADATA,
    r"(?i)^\[(?:ar|al|ti|au|by|re|ve|length|offset|tool|la|id|#):?.*\]$"
);
regex!(
    OFFSET,
    r"(?im)^[ \t]*\[offset:[ \t]*([+-]?\d+)[ \t]*\][ \t]*\r?$"
);
// Le parole come le scrive Paxsenix e come le scriveva Metrolist: `<parola:1.2:1.5>`.
regex!(PACKED, r"<([^:|<>]+):([0-9.]+):([0-9.]+)>");

const SECTIONS: &[&str] = &[
    "meta",
    "song",
    "agents",
    "lyrics",
    "romanlyrics",
    "translatedlyrics",
    "colors",
    "songparts",
    "agentcolors",
];

/// `01:02.34` in millisecondi.
pub(crate) fn time(text: &str) -> u64 {
    let (minutes, rest) = text.trim().split_once(':').unwrap_or(("0", "0"));
    let (seconds, fraction) = rest.split_once(['.', ':']).unwrap_or((rest, "0"));
    let number = |t: &str| t.parse::<u64>().unwrap_or(0);
    let scale = [1, 100, 10, 1][fraction.len().min(3)];
    number(minutes) * 60_000 + number(seconds) * 1000 + number(fraction) * scale
}

fn seconds(text: &str) -> Option<u64> {
    text.parse::<f64>()
        .ok()
        .filter(|s| s.is_finite() && *s >= 0.0)
        .map(|s| (s * 1000.0) as u64)
}

fn word(raw: &str, start: u64, end: u64) -> Word {
    let space = raw.ends_with(' ');
    let text = raw.strip_suffix(' ').unwrap_or(raw).into();
    Word {
        text,
        start,
        end: end.max(start),
        space,
        background: false,
    }
}

/// Il testo di una riga e le sue parole, se hanno i tempi.
fn content(raw: &str, start: Option<u64>, end: Option<u64>) -> (String, Vec<Word>) {
    let marks: Vec<Captures> = TIME.captures_iter(raw).collect();
    if marks.is_empty() {
        let packed: Vec<Word> = PACKED
            .captures_iter(raw)
            .filter_map(|c| Some(word(&c[1], seconds(&c[2])?, seconds(&c[3])?)))
            .collect();
        return if packed.is_empty() {
            (raw.trim().into(), packed)
        } else {
            (join(&packed), packed)
        };
    }
    let mut words: Vec<Word> = Vec::new();
    let mut text = raw[..marks[0].get(0).unwrap().start()].to_string();
    // Quello che c'è prima del primo tempo comincia con la riga.
    let mut pending = Some(text.clone()).filter(|t| !t.trim().is_empty());
    let mut pending_start = start.unwrap_or(u64::MAX).min(time(&marks[0][1]));
    for (i, mark) in marks.iter().enumerate() {
        let now = time(&mark[1]);
        if let Some(raw) = pending.take() {
            words.push(word(&raw, pending_start, now));
        }
        let next = marks
            .get(i + 1)
            .map_or(raw.len(), |m| m.get(0).unwrap().start());
        let segment = &raw[mark.get(0).unwrap().end()..next];
        text.push_str(segment);
        if !segment.is_empty() {
            pending = Some(segment.into());
            pending_start = now;
        }
    }
    if let Some(raw) = pending {
        let end = end
            .filter(|e| *e > pending_start)
            .unwrap_or(pending_start + 500);
        words.push(word(&raw, pending_start, end));
    }
    (text.trim().into(), words)
}

fn section(lines: &[String]) -> Vec<Line> {
    // Le parole possono stare a capo, sotto al loro tempo.
    let mut joined: Vec<String> = Vec::new();
    for line in lines {
        match joined.last_mut() {
            Some(last)
                if HEADER
                    .find(last.trim())
                    .is_some_and(|m| m.end() == last.trim().len())
                    && line.trim_start().starts_with('<') =>
            {
                *last = format!("{}{}", last.trim(), line.trim_start());
            }
            _ => joined.push(line.clone()),
        }
    }
    let mut starts: Vec<u64> = joined
        .iter()
        .filter_map(|l| Some(time(&HEADER.captures(l.trim())?[1])))
        .collect();
    starts.sort_unstable();
    let mut result: Vec<Line> = Vec::new();
    let (mut part, mut last_singer, mut any_time) = (None, None::<String>, false);
    let mut previous = 0..0;
    for raw in &joined {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let packed = line.starts_with('<') && line.ends_with('>') && !TIME.is_match(line);
        if packed {
            // La riga delle parole viene dopo quella del testo.
            let inner = &line[1..line.len() - 1];
            let count = inner.split('|').count();
            let words = inner.split('|').enumerate().filter_map(|(i, w)| {
                let mut parts = w.rsplitn(3, ':');
                let (end, start) = (seconds(parts.next()?)?, seconds(parts.next()?)?);
                let text = parts.next()?.to_string();
                Some(Word {
                    text,
                    start,
                    end,
                    space: i + 1 < count,
                    background: false,
                })
            });
            let words: Vec<Word> = words.collect();
            if !words.is_empty() && !previous.is_empty() {
                for line in &mut result[previous.clone()] {
                    line.end = words.iter().map(|w| w.end).max();
                    line.words.clone_from(&words);
                }
                previous = 0..0;
                continue;
            }
        }
        if let Some(found) = PART.captures(line) {
            part = Some(found[1].trim().to_string())
                .filter(|p| !p.is_empty())
                .or(part);
            continue;
        }
        let mut rest = line;
        let mut headers = Vec::new();
        while let Some(found) = HEADER.captures(rest) {
            let get = |i| found.get(i).map(|m| m.as_str());
            headers.push((time(&found[1]), get(2).map(time), get(3).map(String::from)));
            rest = &rest[found.get(0).unwrap().end()..];
        }
        let standalone = headers.is_empty() && rest.starts_with("[bg:") && rest.ends_with(']');
        if standalone
            && result.last().is_some_and(|l| l.background_text.is_none())
            && !previous.is_empty()
        {
            // Il coro scritto sotto alla riga a cui appartiene.
            let (start, end) = (
                result[previous.start].start,
                starts
                    .iter()
                    .copied()
                    .find(|s| *s > result[previous.start].start),
            );
            let (text, words) = content(&rest[4..rest.len() - 1], Some(start), end);
            for line in &mut result[previous.clone()] {
                line.background_text = Some(text.clone());
                line.words.extend(words.iter().map(|w| Word {
                    background: true,
                    ..w.clone()
                }));
            }
            continue;
        }
        if headers.is_empty() && !standalone && METADATA.is_match(rest) {
            continue;
        }
        any_time |= !headers.is_empty();
        let mut rest = rest.to_string();
        let tagged = AGENT.captures(&rest).map(|c| c[1].to_string());
        rest = AGENT.replace_all(&rest, "").into_owned();
        let prefix = PREFIX.captures(&rest).map(|c| {
            (
                c.get(1).unwrap().start(),
                c.get(0).unwrap().end(),
                c[1].to_string(),
            )
        });
        if let Some((from, to, _)) = &prefix {
            rest.replace_range(from..to, "");
        }
        let named = tagged.or(prefix.map(|p| p.2));
        let background = rest.contains("{bg}") || named.as_deref() == Some("bg") || standalone;
        rest = rest.replace("{bg}", "");
        if standalone {
            rest = rest[4..rest.len() - 1].into();
        }
        let header = headers.first().cloned();
        let explicit = header
            .as_ref()
            .and_then(|h| h.2.clone())
            .or(named.filter(|n| n != "bg"));
        let singer = if explicit.is_none() && background {
            last_singer.clone()
        } else {
            explicit
        };
        if !background && singer.is_some() {
            last_singer.clone_from(&singer);
        }
        let inline = INLINE_BACKGROUND
            .captures(&rest)
            .map(|c| (c.get(0).unwrap().start(), c[1].to_string()));
        let main = inline
            .as_ref()
            .map_or(rest.as_str(), |(at, _)| &rest[..*at]);
        let start = header.as_ref().map(|h| h.0);
        let end = header.as_ref().and_then(|h| h.1);
        let limit = end.or_else(|| start.and_then(|s| starts.iter().copied().find(|x| *x > s)));
        let (text, mut words) = content(main, start, limit);
        let mut background_text = None;
        if let Some((_, raw)) = inline {
            let (text, sung) = content(&raw, start, limit);
            background_text = Some(text).filter(|t| !t.is_empty());
            words.extend(sung.into_iter().map(|w| Word {
                background: true,
                ..w
            }));
        }
        let base = Line {
            start: start.or(words.first().map(|w| w.start)).unwrap_or(0),
            end,
            text,
            words,
            singer,
            background,
            background_text,
            part: part.clone(),
            ..Default::default()
        };
        let first = result.len();
        result.extend(headers.iter().skip(1).map(|h| Line {
            start: h.0,
            ..base.clone()
        }));
        result.insert(first, base);
        previous = first..result.len();
    }
    result.sort_by_key(|l| l.start);
    let timed = any_time || result.iter().any(|l| l.start > 0);
    for i in (0..result.len()).rev().filter(|_| timed) {
        if result[i].end.is_none() {
            let start = result[i].start;
            let next = result[i..].iter().map(|l| l.start).find(|s| *s > start);
            let sung = result[i].words.iter().map(|w| w.end).max();
            result[i].end = sung.or(next).or(Some(start + 10_000));
        }
    }
    result
}

/// Abbina romanizzazioni e traduzioni alle righe: prima per tempo, poi per posto.
fn matched(main: &[Line], other: Vec<Line>) -> Vec<Option<Line>> {
    let mut times: HashMap<u64, VecDeque<usize>> = HashMap::new();
    for (i, line) in other.iter().enumerate() {
        times.entry(line.start).or_default().push_back(i);
    }
    let known: Vec<u64> = times.keys().copied().collect();
    let exact: Vec<Option<usize>> = main
        .iter()
        .map(|l| times.get_mut(&l.start)?.pop_front())
        .collect();
    let place = |(i, line): (usize, &Line)| {
        let free = i < other.len() && !exact.contains(&Some(i)) && !known.contains(&line.start);
        exact[i].or(free.then_some(i)).map(|i| other[i].clone())
    };
    main.iter().enumerate().map(place).collect()
}

fn values(lines: &[String]) -> BTreeMap<String, String> {
    let pairs = lines.iter().filter_map(|l| l.trim().split_once('='));
    pairs
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .filter(|(_, v)| !v.is_empty())
        .collect()
}

/// Legge un testo con o senza tempi.
pub fn parse(text: &str) -> Lyrics {
    let text = text.replace("&#x27;", "'");
    if text.lines().count() > MAX_LINES || text.lines().any(|l| l.len() > MAX_LINE) {
        return Lyrics::default();
    }
    let mut sections: HashMap<String, Vec<String>> = HashMap::new();
    let mut current = "lyrics".to_string();
    for line in text.lines() {
        let name = SECTION
            .captures(line.trim())
            .map(|c| c[1].to_lowercase().replace('_', ""));
        match name.filter(|n| SECTIONS.contains(&n.as_str())) {
            Some(name) => current = name,
            None => sections
                .entry(current.clone())
                .or_default()
                .push(line.into()),
        }
    }
    let get = |name: &str| sections.get(name).map_or(&[][..], Vec::as_slice);
    let mut lines = section(get("lyrics"));
    let roman = matched(&lines, section(get("romanlyrics")));
    let translated = matched(&lines, section(get("translatedlyrics")));
    for ((line, roman), translated) in lines.iter_mut().zip(roman).zip(translated) {
        let text = |l: &Line| Some(l.text.clone()).filter(|t| !t.is_empty());
        line.translation = translated.as_ref().and_then(text);
        line.romanized = roman.as_ref().and_then(text);
        line.romanized_words = roman.map(|r| r.words).unwrap_or_default();
    }
    let offset: i64 = OFFSET
        .captures_iter(&text)
        .last()
        .and_then(|c| c[1].parse().ok())
        .unwrap_or(0);
    if offset != 0 {
        shift(&mut lines, offset);
    }
    let singer = |(id, value): (String, String)| {
        let (kind, name) = value.split_once(',').unwrap_or((&value, ""));
        let kind = match kind.trim().to_lowercase().as_str() {
            "group" => SingerKind::Group,
            "other" => SingerKind::Other,
            _ => SingerKind::Person,
        };
        let name = Some(name.trim().to_string()).filter(|n| !n.is_empty());
        (id, Singer { kind, name })
    };
    let (mut meta, song) = (values(get("meta")), values(get("song")));
    let writers = song
        .get("songwriters")
        .map(|w| w.split(',').map(|w| w.trim().to_string()).collect());
    Lyrics {
        source: meta
            .remove("provider")
            .or(meta.remove("lyric_source"))
            .unwrap_or_default(),
        source_id: meta.remove("source_id"),
        curator: meta.remove("lyrics_curator").or(meta.remove("curator")),
        exact: meta.get("ignore_retiming").is_some_and(|v| v == "true"),
        writers: writers.unwrap_or_default(),
        singers: values(get("agents")).into_iter().map(singer).collect(),
        lines,
    }
}

fn shift(lines: &mut [Line], by: i64) {
    for line in lines {
        if line.end.is_none() && line.words.is_empty() && line.start == 0 {
            continue;
        }
        line.start = line.start.saturating_add_signed(by);
        line.end = line.end.map(|e| e.saturating_add_signed(by));
        for word in line.words.iter_mut().chain(&mut line.romanized_words) {
            word.start = word.start.saturating_add_signed(by);
            word.end = word.end.saturating_add_signed(by);
        }
    }
}

pub(crate) fn stamp(ms: u64) -> String {
    format!("{:02}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
}

/// Il testo da modificare a mano, che [`parse`] rilegge uguale.
pub fn write(lyrics: &Lyrics) -> String {
    let timed = lyrics.timing() != Timing::None;
    let sung = |words: &[Word], background| -> String {
        let mut text = String::new();
        let mut last = None;
        for word in words.iter().filter(|w| w.background == background) {
            if last.is_some_and(|end| end != word.start) {
                text += &format!("<{}>", stamp(last.unwrap_or(0)));
            }
            text += &format!(
                "<{}>{}{}",
                stamp(word.start),
                word.text,
                if word.space { " " } else { "" }
            );
            last = Some(word.end);
        }
        last.map_or(text.clone(), |end| format!("{text}<{}>", stamp(end)))
    };
    let line = |line: &Line, text: &str, words: &[Word]| {
        let mut out = String::new();
        if timed {
            out += &format!("[{}", stamp(line.start));
            if let Some(end) = line.end {
                out += &format!("~{}", stamp(end));
            }
            if let Some(singer) = &line.singer {
                out += &format!("|{singer}");
            }
            out.push(']');
        }
        if line.background {
            out += "{bg}";
        }
        let main = sung(words, false);
        out += if main.is_empty() { text } else { &main };
        let background = sung(words, true);
        let background = if background.is_empty() {
            line.background_text.clone().unwrap_or_default()
        } else {
            background
        };
        if !background.is_empty() && !line.background {
            out += &format!(" [bg:{background}]");
        }
        out + "\n"
    };
    let mut text = String::new();
    if !lyrics.singers.is_empty() {
        text += "[agents]\n";
        for (id, singer) in &lyrics.singers {
            let kind = format!("{:?}", singer.kind).to_lowercase();
            text += &format!(
                "{id}={kind}{}\n",
                singer
                    .name
                    .as_ref()
                    .map_or(String::new(), |n| format!(",{n}"))
            );
        }
        text += "[lyrics]\n";
    }
    let mut part = None;
    for l in &lyrics.lines {
        if l.part.is_some() && l.part != part {
            part.clone_from(&l.part);
            text += &format!("[part] {}\n", l.part.as_deref().unwrap_or_default());
        }
        text += &line(l, &l.text, &l.words);
    }
    for (name, get) in [
        (
            "romanLyrics",
            (|l: &Line| l.romanized.clone()) as fn(&Line) -> Option<String>,
        ),
        ("translatedLyrics", |l| l.translation.clone()),
    ] {
        if lyrics.lines.iter().any(|l| get(l).is_some()) {
            text += &format!("[{name}]\n");
            for l in &lyrics.lines {
                let bare = Line {
                    background_text: None,
                    background: false,
                    ..l.clone()
                };
                let words: &[Word] = if name == "romanLyrics" {
                    &l.romanized_words
                } else {
                    &[]
                };
                text += &line(&bare, &get(l).unwrap_or_default(), words);
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(lyrics: &Lyrics) -> Vec<String> {
        lyrics
            .lines
            .iter()
            .map(|l| format!("{}-{} {}", l.start, l.end.unwrap_or(0), l.text))
            .collect()
    }

    fn words(line: &Line) -> String {
        let show = |w: &Word| {
            format!(
                "{}{}@{}-{}",
                if w.background { "~" } else { "" },
                w.text,
                w.start,
                w.end
            )
        };
        line.words.iter().map(show).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn lrc_semplice() {
        let l = parse(
            "[ar:Muse]\n[offset:+100]\n[00:10.5]Due\n[00:01.00][00:20:00]Uno\r\n[00:30.123] \n",
        );
        assert_eq!(
            show(&l),
            [
                "1100-10600 Uno",
                "10600-20100 Due",
                "20100-30223 Uno",
                "30223-40223 "
            ]
        );
        assert_eq!(l.timing(), Timing::Lines);
        let plain = parse("Prima riga\n\nSeconda");
        assert_eq!((show(&plain).len(), plain.timing()), (2, Timing::None));
    }

    #[test]
    fn lrc_con_le_parole() {
        let l = parse(
            "[00:01.00]v1: <00:01.00>Ciao <00:01.50>a <00:02.00>tutti<00:02.40>\n[bg: <00:02.10>oh <00:02.30>oh]\n[00:05.00]v2: <00:05.00>E poi",
        );
        assert_eq!(
            words(&l.lines[0]),
            "Ciao@1000-1500 a@1500-2000 tutti@2000-2400 ~oh@2100-2300 ~oh@2300-5000"
        );
        assert_eq!(
            (
                l.lines[0].text.as_str(),
                l.lines[0].background_text.as_deref()
            ),
            ("Ciao a tutti", Some("oh oh"))
        );
        assert_eq!(
            (l.lines[0].singer.as_deref(), l.lines[1].singer.as_deref()),
            (Some("v1"), Some("v2"))
        );
        assert_eq!(words(&l.lines[1]), "E poi@5000-5500");
        let old = parse(
            "[00:01.00]{agent:v2}Ciao a\n<Ciao:1.0:1.5|a:1.5:2.0>\n[00:03.00]<x :3.0:3.5><y:3.5:4.0>",
        );
        assert_eq!(
            (
                words(&old.lines[0]).as_str(),
                old.lines[0].singer.as_deref()
            ),
            ("Ciao@1000-1500 a@1500-2000", Some("v2"))
        );
        assert_eq!(
            (words(&old.lines[1]).as_str(), old.lines[1].text.as_str()),
            ("x@3000-3500 y@3500-4000", "x y")
        );
    }

    #[test]
    fn formato_di_meld_con_traduzioni() {
        let l = parse(
            "[meta]\nprovider=Unison\nsource_id=abc\n[song]\nsongwriters=A, B\n[agents]\nv1=person,Anna\nv1000=group\n[lyrics]\n[part] Verse\n[00:01.00~00:02.00|v1]<00:01.00>君<00:01.50>が [bg:<00:01.60>la]\n[00:03.00|v1000]二\n[romanLyrics]\n[00:01.00]kimi ga\n[00:03.00]ni\n[translatedLyrics]\n[00:01.00]tu\n[00:03.00]due\n",
        );
        assert_eq!(
            (
                l.source.as_str(),
                l.writers.len(),
                l.singers["v1"].name.as_deref()
            ),
            ("Unison", 2, Some("Anna"))
        );
        assert_eq!(l.singers["v1000"].kind, SingerKind::Group);
        let first = &l.lines[0];
        assert_eq!(
            (first.text.as_str(), first.part.as_deref()),
            ("君が", Some("Verse"))
        );
        assert_eq!(
            (first.romanized.as_deref(), first.translation.as_deref()),
            (Some("kimi ga"), Some("tu"))
        );
        assert_eq!(words(first), "君@1000-1500 が@1500-2000 ~la@1600-2000");
        // Scritto e riletto resta uguale.
        let again = parse(&write(&l));
        assert_eq!((again.lines, again.singers), (l.lines, l.singers));
        let plain = parse("a\nb");
        assert_eq!(parse(&write(&plain)).lines, plain.lines);
    }
}
