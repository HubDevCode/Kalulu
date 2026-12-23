use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// La riga si accende un attimo prima di essere cantata.
const LOOK_AHEAD_MS: u64 = 100;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Word {
    pub text: String,
    /// Millisecondi, come tutti i tempi di qui.
    pub start: u64,
    pub end: u64,
    pub space: bool,
    pub background: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub start: u64,
    pub end: Option<u64>,
    pub text: String,
    /// Vuoto se si conosce solo il tempo della riga.
    pub words: Vec<Word>,
    pub singer: Option<String>,
    /// Tutta la riga è di coro.
    pub background: bool,
    /// Il coro che si sente sotto alla riga.
    pub background_text: Option<String>,
    pub translation: Option<String>,
    pub romanized: Option<String>,
    pub romanized_words: Vec<Word>,
    /// Strofa, ritornello…
    pub part: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SingerKind {
    #[default]
    Person,
    Group,
    Other,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Singer {
    pub kind: SingerKind,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Timing {
    #[default]
    None,
    Lines,
    Words,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lyrics {
    /// Vuota se il testo è stato scritto a mano.
    pub source: String,
    pub source_id: Option<String>,
    pub curator: Option<String>,
    /// Fatto apposta per questo video: i tempi non vanno riadattati.
    pub exact: bool,
    pub writers: Vec<String>,
    pub singers: BTreeMap<String, Singer>,
    pub lines: Vec<Line>,
}

/// Dove sta una riga sullo schermo quando cantano in più persone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Come vuole chi ascolta.
    Normal,
    Start,
    Center,
    End,
}

pub(crate) fn join(words: &[Word]) -> String {
    let mut text = String::new();
    for word in words {
        text.push_str(&word.text);
        if word.space {
            text.push(' ');
        }
    }
    text.trim().into()
}

impl Lyrics {
    pub fn timing(&self) -> Timing {
        if self
            .lines
            .iter()
            .flat_map(|l| &l.words)
            .any(|w| w.end > w.start)
        {
            return Timing::Words;
        }
        let mut lines = self.lines.iter().filter(|l| !l.text.trim().is_empty());
        let Some(first) = lines.next() else {
            return Timing::None;
        };
        let mut rest = lines.peekable();
        let timed = match rest.peek() {
            None => first.start > 0 || first.end.is_some_and(|e| e > 0),
            Some(_) => rest.any(|l| l.start != first.start),
        };
        if timed { Timing::Lines } else { Timing::None }
    }

    /// Falso per testi vuoti o di prova.
    pub fn is_usable(&self) -> bool {
        let filler = |text: &str| {
            let text = text.trim().to_lowercase();
            let mut words = text.trim_end_matches(['.', '!']).split(' ');
            matches!(words.next(), Some("test" | "sample" | "placeholder"))
                && matches!(words.next(), Some("line" | "lyric" | "lyrics"))
                && words.all(|w| w.parse::<u32>().is_ok())
        };
        let mut lines = self
            .lines
            .iter()
            .filter(|l| !l.text.trim().is_empty())
            .peekable();
        lines.peek().is_some() && !lines.all(|l| filler(&l.text))
    }

    /// La riga che si canta a questo punto; `offset` è la correzione scelta per il brano.
    pub fn line_at(&self, position: u64, offset: i64) -> Option<usize> {
        let at = position.saturating_add_signed(offset) + LOOK_AHEAD_MS;
        self.lines.partition_point(|l| l.start < at).checked_sub(1)
    }

    /// Dove andare nel brano toccando una riga.
    pub fn seek_to(&self, line: usize, offset: i64) -> Option<u64> {
        Some(self.lines.get(line)?.start.saturating_add_signed(-offset))
    }

    pub fn end_of(&self, line: usize) -> Option<u64> {
        let l = self.lines.get(line)?;
        let sung = l.words.iter().map(|w| w.end).max();
        l.end
            .max(sung)
            .or_else(|| self.lines.get(line + 1).map(|n| n.start))
    }

    pub fn plain_text(&self) -> String {
        let text = |l: &Line| match &l.background_text {
            Some(background) => format!("{}\n{background}", l.text),
            None => l.text.clone(),
        };
        self.lines.iter().map(text).collect::<Vec<_>>().join("\n")
    }

    /// La pagina da cui viene il testo, se ce n'è una da aprire.
    pub fn page(&self) -> Option<String> {
        let id = self
            .source_id
            .as_deref()
            .filter(|id| !id.trim().is_empty())?;
        match self.source.as_str() {
            "Unison" if kalulu_youtube::video_id(id).is_ok() => {
                Some(format!("https://unison.betterlyrics.org/song/{id}"))
            }
            "lrc.red" if id.len() == 12 => Some(format!("https://lrc.red/s/{id}")),
            "LrcLib" if id.parse::<u64>().is_ok() => {
                Some(format!("https://lrclib.net/tracks/{id}"))
            }
            _ => None,
        }
    }

    /// Nei duetti le voci stanno ai due lati, i gruppi al centro.
    pub fn sides(&self) -> Vec<Side> {
        let kind = |id: &str| match self.singers.get(id) {
            Some(singer) => singer.kind,
            None if id == "v1000" || id.starts_with('g') => SingerKind::Group,
            None if id == "v2000" || id.starts_with('o') => SingerKind::Other,
            None => SingerKind::Person,
        };
        let mut left = true;
        let mut last: Option<&str> = None;
        let mut duet = false;
        let mut sides = Vec::with_capacity(self.lines.len());
        for line in &self.lines {
            let singer = line.singer.as_deref().map(|id| (id, kind(id)));
            sides.push(match singer {
                None => Side::Normal,
                Some((_, SingerKind::Group)) => Side::Center,
                Some((id, kind)) => {
                    match last {
                        None => left = kind != SingerKind::Other,
                        Some(last) if last != id => {
                            duet = true;
                            left = !left;
                        }
                        Some(_) => {}
                    }
                    last = Some(id);
                    if left { Side::Start } else { Side::End }
                }
            });
        }
        let right = sides.iter().filter(|s| **s == Side::End).count();
        let all = right + sides.iter().filter(|s| **s == Side::Start).count();
        // Una voce sola non ha bisogno di lati; se quasi tutto è a destra si scambiano.
        if !duet || right * 100 >= all * 85 {
            for side in &mut sides {
                *side = match *side {
                    Side::Start if duet => Side::End,
                    Side::End if duet => Side::Start,
                    Side::Start | Side::End => Side::Normal,
                    Side::Normal | Side::Center => continue,
                };
            }
        }
        sides
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start: u64, text: &str, singer: Option<&str>) -> Line {
        Line {
            start,
            text: text.into(),
            singer: singer.map(Into::into),
            ..Default::default()
        }
    }

    fn lyrics(lines: Vec<Line>) -> Lyrics {
        Lyrics {
            lines,
            ..Default::default()
        }
    }

    #[test]
    fn riga_attuale_e_salti() {
        let l = lyrics(vec![line(1000, "a", None), line(3000, "b", None)]);
        let at = |ms, offset| l.line_at(ms, offset);
        assert_eq!(
            [at(0, 0), at(901, 0), at(2900, 0), at(2901, 0), at(9999, 0)],
            [None, Some(0), Some(0), Some(1), Some(1)]
        );
        assert_eq!((at(2000, 1000), at(3500, -1000)), (Some(1), Some(0)));
        assert_eq!(
            (l.seek_to(1, 500), l.seek_to(0, 2000), l.seek_to(5, 0)),
            (Some(2500), Some(0), None)
        );
        assert_eq!((l.end_of(0), l.end_of(1)), (Some(3000), None));
    }

    #[test]
    fn capisce_che_tempi_ci_sono() {
        assert_eq!(
            lyrics(vec![line(0, "a", None), line(0, "b", None)]).timing(),
            Timing::None
        );
        assert_eq!(
            lyrics(vec![line(0, "a", None), line(5, "b", None)]).timing(),
            Timing::Lines
        );
        assert_eq!(lyrics(vec![line(5, "a", None)]).timing(), Timing::Lines);
        let mut l = lyrics(vec![line(0, "a", None)]);
        l.lines[0].words = vec![Word {
            text: "a".into(),
            end: 5,
            ..Default::default()
        }];
        assert_eq!(l.timing(), Timing::Words);
        assert!(
            l.is_usable()
                && !lyrics(vec![
                    line(0, "Test line 1", None),
                    line(0, "sample lyrics!", None)
                ])
                .is_usable()
        );
    }

    #[test]
    fn i_duetti_stanno_ai_lati() {
        use Side::*;
        let sides = |singers: &str| {
            let lines = singers
                .split(' ')
                .map(|s| line(0, "x", (s != "-").then_some(s)))
                .collect();
            lyrics(lines).sides()
        };
        assert_eq!(
            sides("v1 v1 v2 - v1000 v1"),
            [Start, Start, End, Normal, Center, Start]
        );
        assert_eq!(sides("v1 v1 -"), [Normal; 3]);
    }
}
