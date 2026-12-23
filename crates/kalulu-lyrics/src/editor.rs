//! Modifica a mano del testo, riga per riga, con annulla e ripeti.

use crate::text::{stamp, time};
use crate::{Lyrics, text};
use regex::Regex;
use std::ops::Range;
use std::sync::LazyLock;

static TIMES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d+:\d{2}[.:]\d{1,3}|\d+:\d{2})").unwrap());
static HEADER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(?:\[[\d:.~]+(\|[^\]]*)?\]\s*)+").unwrap());
static WORD_TIME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<\d+:\d{2}(?:[.:]\d{1,3})?>").unwrap());

#[derive(Debug, Clone, Default)]
pub struct Editor {
    text: String,
    undo: Vec<String>,
    redo: Vec<String>,
}

const MAX_STEPS: usize = 100;

impl Editor {
    pub fn new(lyrics: &Lyrics) -> Self {
        Self {
            text: text::write(lyrics),
            ..Default::default()
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn lyrics(&self) -> Lyrics {
        text::parse(&self.text)
    }

    pub fn set_text(&mut self, text: &str) {
        if text != self.text {
            self.undo
                .push(std::mem::replace(&mut self.text, text.into()));
            if self.undo.len() > MAX_STEPS {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    fn change(&mut self, rows: Range<usize>, edit: impl Fn(&str) -> Option<String>) {
        let row = |(i, row): (usize, &str)| {
            if rows.contains(&i) {
                edit(row)
            } else {
                Some(row.into())
            }
        };
        let text: Vec<String> = self.text.split('\n').enumerate().filter_map(row).collect();
        self.set_text(&text.join("\n"));
    }

    /// Dà a una riga il punto in cui è arrivato il brano; le parole si spostano con lei.
    pub fn stamp(&mut self, row: usize, position: u64) {
        self.change(row..row + 1, |line| {
            let Some(header) = HEADER.captures(line) else {
                return Some(format!("[{}]{line}", stamp(position)));
            };
            let text = &line[header.get(0).map_or(0, |m| m.end())..];
            let old = TIMES.find(line).map_or(position, |t| time(t.as_str()));
            let by = position as i64 - old as i64;
            let words = WORD_TIME.replace_all(text, |t: &regex::Captures| shift(&t[0], by));
            Some(format!(
                "[{}{}]{words}",
                stamp(position),
                header.get(1).map_or("", |m| m.as_str())
            ))
        });
    }

    pub fn shift(&mut self, rows: Range<usize>, by: i64) {
        self.change(rows, |line| {
            let header = HEADER.find(line).map_or(0, |m| m.end());
            let words =
                WORD_TIME.replace_all(&line[header..], |t: &regex::Captures| shift(&t[0], by));
            Some(format!("{}{words}", shift(&line[..header], by)))
        });
    }

    pub fn delete(&mut self, rows: Range<usize>) {
        self.change(rows, |_| None);
    }

    pub fn undo(&mut self) -> bool {
        let Some(text) = self.undo.pop() else {
            return false;
        };
        self.redo.push(std::mem::replace(&mut self.text, text));
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(text) = self.redo.pop() else {
            return false;
        };
        self.undo.push(std::mem::replace(&mut self.text, text));
        true
    }
}

fn shift(text: &str, by: i64) -> String {
    TIMES
        .replace_all(text, |t: &regex::Captures| {
            stamp(time(&t[0]).saturating_add_signed(by))
        })
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifiche_e_ritorni() {
        let mut editor = Editor::new(&text::parse("uno\ndue\ntre"));
        editor.stamp(0, 1000);
        editor.stamp(1, 2500);
        assert_eq!(editor.text(), "[00:01.000]uno\n[00:02.500]due\ntre\n");
        editor.shift(0..2, -1500);
        assert_eq!(editor.text(), "[00:00.000]uno\n[00:01.000]due\ntre\n");
        editor.delete(2..3);
        assert_eq!(editor.lyrics().lines.len(), 2);
        assert!(editor.undo() && editor.undo() && editor.redo() && editor.undo());
        assert_eq!(editor.text(), "[00:01.000]uno\n[00:02.500]due\ntre\n");
        editor.set_text("[00:01.00|v2]<00:01.00>ciao 12:30<00:02.00>");
        editor.stamp(0, 5000);
        assert_eq!(
            editor.text(),
            "[00:05.000|v2]<00:05.000>ciao 12:30<00:06.000>"
        );
        assert!(!editor.redo());
    }
}
