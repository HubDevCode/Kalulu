//! Adatta a un videoclip i tempi del testo dell'album, seguendo le parole dei sottotitoli.

use crate::matching::similarity;
use crate::model::*;
use kalulu_youtube::Cue;
use regex::Regex;
use std::sync::LazyLock;

/// Sotto questa parte di parole riconosciute non ci si fida.
pub const ENOUGH: f32 = 0.25;
pub const PRECISE: f32 = 0.85;

const MAX_CELLS: usize = 4_000_000;
const SPLIT_MS: i64 = 1000;
const OUTLIER_MS: i64 = 4000;

struct Token {
    text: String,
    start: i64,
    /// Prima parola della riga.
    first: bool,
}

struct Match {
    audio: i64,
    delta: i64,
    /// Inizio di riga da tutte e due le parti: il punto più sicuro.
    anchor: bool,
}

struct Block {
    from: i64,
    to: i64,
    offset: i64,
}

fn normalize(raw: &str) -> String {
    static CONTRACTION: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)['’‘´`](?:t|s|m|re|ve|ll|d)\b").unwrap());
    let text = raw.trim().to_lowercase();
    let mut text = CONTRACTION.replace_all(&text, "").into_owned();
    text.retain(|c| !".,!?♪♫\"'’‘´`()[]{}:;…-–—".contains(c));
    let short = |end: &str| text.ends_with(end);
    if text.chars().count() >= 5 && short("in") && !short("ain") && !short("oin") && !short("win") {
        text.push('g');
    }
    let known = match text.trim() {
        "gonna" | "gunna" | "imma" => "going",
        "wanna" => "want",
        "gotta" => "got",
        "kinda" => "kind",
        "sorta" => "sort",
        "outta" => "out",
        "tryna" => "trying",
        "cause" | "cuz" | "coz" => "because",
        "yea" | "yah" => "yeah",
        "ya" | "u" => "you",
        "r" => "are",
        "ur" => "your",
        "bout" => "about",
        "em" => "them",
        "til" => "until",
        "aint" => "isnt",
        "ooh" | "oooh" | "ohh" => "oh",
        "whoa" => "woah",
        "ahh" => "ah",
        other => other,
    };
    known.into()
}

fn is_noise(word: &str) -> bool {
    const NOISE: &[&str] = &[
        "music",
        "applause",
        "laughter",
        "cheering",
        "sound",
        "singing",
        "instrumental",
        "beatboxing",
        "whistling",
        "groaning",
        "screaming",
        "cheers",
        "chuckle",
        "snicker",
        "gasp",
        "sigh",
        "snort",
    ];
    NOISE.contains(&word)
}

fn same(a: &str, b: &str) -> bool {
    let asian = |t: &str| {
        t.chars().any(|c| matches!(c, '\u{4e00}'..='\u{9fff}' | '\u{3040}'..='\u{30ff}' | '\u{ac00}'..='\u{d7af}' | '\u{1100}'..='\u{11ff}'))
    };
    if a == b {
        return true;
    }
    if asian(a) && asian(b) {
        return a.contains(b) || b.contains(a) || similarity(a, b) >= 0.5;
    }
    similarity(a, b) >= 0.75
}

/// Distribuisce le parole senza tempi lungo la loro riga.
fn spread(words: Vec<String>, start: i64, length: i64, tokens: &mut Vec<Token>) {
    let step = length.max(1) / words.len().max(1) as i64;
    let word = |(i, text)| Token {
        text,
        start: start + i as i64 * step,
        first: i == 0,
    };
    tokens.extend(words.into_iter().enumerate().map(word));
}

fn lyric_tokens(lines: &[Line]) -> Vec<Token> {
    let mut tokens = Vec::new();
    for line in lines.iter().filter(|l| !l.background) {
        let main: Vec<&Word> = line.words.iter().filter(|w| !w.background).collect();
        if main.is_empty() {
            let text = line.text.trim();
            if !(text.starts_with('(') && text.ends_with(')')) {
                let words: Vec<String> = text
                    .split_whitespace()
                    .map(normalize)
                    .filter(|w| !w.is_empty())
                    .collect();
                let end = line.end.unwrap_or(line.start + 5000);
                spread(
                    words,
                    line.start as i64,
                    end as i64 - line.start as i64,
                    &mut tokens,
                );
            }
            continue;
        }
        // Le sillabe si riuniscono in parole, dove gli spazi lo permettono.
        let spaced = main.iter().any(|w| w.space);
        let mut first = true;
        let mut start = 0;
        let mut text = String::new();
        for (i, word) in main.iter().enumerate() {
            if text.is_empty() {
                start = word.start as i64;
            }
            text += &word.text;
            if spaced && !word.space && i + 1 < main.len() {
                continue;
            }
            let normal = normalize(&std::mem::take(&mut text));
            if !normal.is_empty() {
                tokens.push(Token {
                    text: normal,
                    start,
                    first: std::mem::take(&mut first),
                });
            }
        }
    }
    tokens.sort_by_key(|t| t.start);
    tokens
}

fn caption_tokens(cues: &[Cue]) -> Vec<Token> {
    static NOISE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\[[^\]]*\]|\([^)]*(?:music|applause|laughter|audio|singing|cheering|sound|instrumental|beatbox|solo|guitar|piano|drum)[^)]*\)").unwrap()
    });
    let clean = |t: &str| {
        Some(normalize(&NOISE.replace_all(t, ""))).filter(|w| !w.is_empty() && !is_noise(w))
    };
    let mut tokens = Vec::new();
    for cue in cues {
        if cue.words.is_empty() {
            let text = NOISE.replace_all(&cue.text, "");
            let words = text.split_whitespace().filter_map(clean).collect();
            spread(
                words,
                cue.start_ms as i64,
                cue.duration_ms as i64,
                &mut tokens,
            );
        } else {
            let word = |(i, (text, start)): (usize, &(String, u64))| {
                Some(Token {
                    text: clean(text)?,
                    start: *start as i64,
                    first: i == 0,
                })
            };
            tokens.extend(cue.words.iter().enumerate().filter_map(word));
        }
    }
    tokens.sort_by_key(|t| t.start);
    // I sottotitoli automatici ripetono l'ultima parola della riga prima.
    tokens.dedup_by(|b, a| a.text == b.text && b.start - a.start <= 300);
    tokens
}

/// Mette in fila le due liste di parole, permettendo buchi da tutte e due le parti.
fn align(lyrics: &[Token], captions: &[Token]) -> Vec<Match> {
    let (n, m) = (lyrics.len(), captions.len());
    let mut previous = vec![0i32; m + 1];
    let mut row = vec![0i32; m + 1];
    let mut trace = vec![1u8; (n + 1) * (m + 1)];
    for i in 1..=n {
        row[0] = previous[0] - 1;
        for j in 1..=m {
            let pair = previous[j - 1]
                + if same(&lyrics[i - 1].text, &captions[j - 1].text) {
                    2
                } else {
                    -1
                };
            let skip_lyric = previous[j] - 1;
            let skip_caption = row[j - 1] - i32::from(j != 1 && j != m);
            let best = pair.max(skip_lyric).max(skip_caption);
            row[j] = best;
            trace[i * (m + 1) + j] = if best == pair {
                0
            } else if best == skip_lyric {
                1
            } else {
                2
            };
        }
        std::mem::swap(&mut previous, &mut row);
    }
    let mut j = (0..=m).rev().max_by_key(|j| previous[*j]).unwrap_or(m);
    let mut i = n;
    let mut matches = Vec::new();
    while i > 0 && j > 0 {
        match trace[i * (m + 1) + j] {
            0 => {
                let (l, c) = (&lyrics[i - 1], &captions[j - 1]);
                if same(&l.text, &c.text) {
                    matches.push(Match {
                        audio: l.start,
                        delta: c.start - l.start,
                        anchor: l.first && c.first,
                    });
                }
                i -= 1;
                j -= 1;
            }
            1 => i -= 1,
            _ => j -= 1,
        }
    }
    matches.reverse();
    matches
}

fn median(values: impl IntoIterator<Item = i64>) -> i64 {
    let mut values: Vec<i64> = values.into_iter().collect();
    values.sort_unstable();
    let half = values.len() / 2;
    match values.len() {
        0 => 0,
        n if n % 2 == 0 => (values[half - 1] + values[half]) / 2,
        _ => values[half],
    }
}

fn around(values: &[i64], i: usize) -> i64 {
    median(
        values[i.saturating_sub(3)..(i + 4).min(values.len())]
            .iter()
            .copied(),
    )
}

/// Un video può avere un'introduzione o una pausa in mezzo: ogni pezzo ha il suo spostamento.
fn blocks(matches: &[Match]) -> Vec<Block> {
    let deltas: Vec<i64> = matches.iter().map(|m| m.delta).collect();
    let middle = median(deltas.iter().copied());
    let good = |i: usize| {
        (deltas[i] - around(&deltas, i)).abs() <= OUTLIER_MS
            || (deltas[i] - middle).abs() <= OUTLIER_MS
    };
    let clean: Vec<&Match> = (0..matches.len())
        .filter(|i| good(*i))
        .map(|i| &matches[i])
        .collect();
    let deltas: Vec<i64> = clean.iter().map(|m| m.delta).collect();
    let middle_of = |block: &[&Match]| median(block.iter().map(|m| m.delta));
    let mut raw: Vec<Vec<&Match>> = Vec::new();
    for (i, found) in clean.iter().enumerate() {
        let new = raw.last().is_none_or(|block| {
            let middle = middle_of(block);
            (around(&deltas, i) - middle).abs() > SPLIT_MS
                && (found.delta - middle).abs() > SPLIT_MS
        });
        if new {
            raw.push(Vec::new());
        }
        raw.last_mut().expect("appena aggiunto").push(found);
    }
    let mut solid: Vec<Vec<&Match>> = Vec::new();
    for block in raw {
        let sure = block.len() >= 6 || block.iter().filter(|m| m.anchor).count() >= 2;
        match solid.last_mut() {
            Some(last) if !sure || (middle_of(&block) - middle_of(last)).abs() <= SPLIT_MS => {
                last.extend(block)
            }
            _ => solid.push(block),
        }
    }
    let block = |matches: Vec<&Match>| {
        let anchors: Vec<i64> = matches
            .iter()
            .filter(|m| m.anchor)
            .map(|m| m.delta)
            .collect();
        let offset = if anchors.len() >= 2 {
            median(anchors)
        } else {
            middle_of(&matches)
        };
        Block {
            from: matches[0].audio,
            to: matches[matches.len() - 1].audio,
            offset,
        }
    };
    solid.into_iter().map(block).collect()
}

fn points(matches: &[Match], blocks: &[Block]) -> Vec<(i64, i64)> {
    let mut anchors: Vec<(i64, i64)> = matches
        .iter()
        .filter(|m| m.anchor)
        .map(|m| (m.audio, m.delta))
        .collect();
    if anchors.is_empty() {
        return blocks
            .iter()
            .map(|b| (b.from + (b.to - b.from) / 2, b.offset))
            .collect();
    }
    anchors.sort_unstable();
    let grouped: Vec<(i64, i64)> = anchors
        .chunk_by(|a, b| a.0 == b.0)
        .map(|g| (g[0].0, median(g.iter().map(|p| p.1))))
        .collect();
    let smooth = |&(time, offset): &(i64, i64)| {
        let block = blocks
            .iter()
            .rev()
            .find(|b| (b.from..=b.to).contains(&time));
        let near: Vec<&(i64, i64)> = grouped
            .iter()
            .filter(|p| block.is_none_or(|b| (b.from..=b.to).contains(&p.0)))
            .collect();
        if near.len() < 3 {
            return (time, offset);
        }
        let i = near.iter().position(|p| p.0 == time).unwrap_or(0);
        (
            time,
            median(
                near[i.saturating_sub(1)..(i + 2).min(near.len())]
                    .iter()
                    .map(|p| p.1),
            ),
        )
    };
    grouped.iter().map(smooth).collect()
}

fn offset_at(time: i64, points: &[(i64, i64)]) -> i64 {
    let next = points.partition_point(|p| p.0 < time);
    if next == 0 {
        return points[0].1;
    }
    let Some(right) = points.get(next) else {
        return points[points.len() - 1].1;
    };
    let left = points[next - 1];
    let progress = (time - left.0) as f64 / (right.0 - left.0).max(1) as f64;
    (left.1 as f64 + (right.1 - left.1) as f64 * progress).round() as i64
}

/// Sposta tutti i tempi con `offset`; le sillabe di una parola restano unite.
pub fn shifted(lyrics: &Lyrics, offset: impl Fn(u64) -> i64) -> Lyrics {
    let mut lyrics = lyrics.clone();
    for line in &mut lyrics.lines {
        line.end = line.end.map(|e| e.saturating_add_signed(offset(e)));
        line.start = line.start.saturating_add_signed(offset(line.start));
        line.end = line.end.map(|e| e.max(line.start + 1));
        for words in [&mut line.words, &mut line.romanized_words] {
            let (mut by, mut begins) = (0, true);
            for word in words {
                if begins {
                    by = offset(word.start);
                }
                begins = word.space;
                word.start = word.start.saturating_add_signed(by);
                word.end = word.end.saturating_add_signed(by);
            }
        }
    }
    lyrics
}

/// Il testo con i tempi del video e quanta parte delle parole è stata riconosciuta.
pub fn retime(lyrics: &Lyrics, cues: &[Cue]) -> Option<(Lyrics, f32)> {
    if lyrics.exact || lyrics.timing() == Timing::None {
        return None;
    }
    let (words, captions) = (lyric_tokens(&lyrics.lines), caption_tokens(cues));
    if words.is_empty() || captions.is_empty() || words.len() * captions.len() > MAX_CELLS {
        return None;
    }
    let matches = align(&words, &captions);
    let blocks = blocks(&matches);
    if blocks.is_empty() {
        return None;
    }
    let points = points(&matches, &blocks);
    let score = matches.len() as f32 / words.len() as f32;
    Some((shifted(lyrics, |t| offset_at(t as i64, &points)), score))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: [&str; 6] = [
        "walking down the empty street tonight",
        "nobody knows where I am going",
        "every light has burned away",
        "and the river keeps on flowing",
        "take me back to summer days",
        "when we danced until the morning",
    ];

    fn lyrics() -> Lyrics {
        let line = |(i, t): (usize, &&str)| Line {
            start: 10_000 + i as u64 * 5000,
            end: Some(14_000 + i as u64 * 5000),
            text: t.to_string(),
            ..Default::default()
        };
        Lyrics {
            lines: TEXT.iter().enumerate().map(line).collect(),
            ..Default::default()
        }
    }

    fn cues(offset: impl Fn(usize) -> u64) -> Vec<Cue> {
        let cue = |(i, t): (usize, &&str)| Cue {
            text: t.to_string(),
            start_ms: 10_000 + i as u64 * 5000 + offset(i),
            duration_ms: 4000,
            words: vec![],
        };
        TEXT.iter().enumerate().map(cue).collect()
    }

    #[test]
    fn segue_introduzione_e_pausa() {
        let mut captions = cues(|_| 7000);
        captions.insert(
            0,
            Cue {
                text: "[Music]".into(),
                start_ms: 100,
                duration_ms: 5000,
                words: vec![],
            },
        );
        let (moved, score) = retime(&lyrics(), &captions).unwrap();
        assert!(score > 0.99);
        assert_eq!(
            moved.lines.iter().map(|l| l.start).collect::<Vec<_>>(),
            [17_000, 22_000, 27_000, 32_000, 37_000, 42_000]
        );
        assert_eq!(moved.lines[0].end, Some(21_000));

        let (moved, _) = retime(&lyrics(), &cues(|i| if i < 3 { 2000 } else { 12_000 })).unwrap();
        assert_eq!(
            (moved.lines[1].start, moved.lines[4].start),
            (17_000, 42_000)
        );
    }

    #[test]
    fn non_inventa() {
        let other = [Cue {
            text: "tutt'altra canzone in italiano".into(),
            start_ms: 0,
            duration_ms: 1000,
            words: vec![],
        }];
        assert!(retime(&lyrics(), &other).is_none_or(|r| r.1 < ENOUGH));
        assert!(
            retime(
                &Lyrics {
                    exact: true,
                    ..lyrics()
                },
                &cues(|_| 0)
            )
            .is_none()
        );
        assert_eq!(
            (
                normalize("Runnin'"),
                normalize("don't"),
                normalize("Gonna,")
            ),
            ("running".into(), "don".into(), "going".into())
        );
    }
}
