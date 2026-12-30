//! Il testo del brano in ascolto, e come lo si vede.

use super::*;
use kalulu_lyrics::{Line, Lyrics as Text, Timing};

pub(super) fn tool() -> Tool {
    Tool::new(
        "lyrics",
        "Lyrics of the current song. get: all the lines with their time and the current one; plain=true for the words only. line: just the line being sung. shift: ms earlier (+) or later (-) for this song, 0 resets. translate, romanize: on. refresh: look for them again.",
        &["get", "line", "shift", "translate", "romanize", "refresh"],
        &[("plain", "boolean"), ("ms", "integer"), ("on", "boolean")],
        run,
    )
}

/// Una riga come `[1:05] parole / traduzione`.
fn verse(line: &Line, timed: bool) -> String {
    let time = if timed { format!("[{}] ", tone::clock(line.start / 1000)) } else { String::new() };
    let extra = [&line.translation, &line.romanized].into_iter().flatten().filter(|t| !t.trim().is_empty() && *t != &line.text);
    let words = std::iter::once(line.text.trim()).chain(extra.map(|t| t.trim())).collect::<Vec<_>>().join(" / ");
    time + &words
}

/// Il testo, aspettando se lo si sta ancora cercando.
fn found() -> Result<Text, Fault> {
    if ask(|e| e.state.borrow().song.is_none())? {
        return Err(Fault::rejected("Nothing is playing."));
    }
    let text = until(LONG, |e| {
        let searching = e.app.upgrade().is_some_and(|app| app.global::<Lyrics>().get_searching());
        e.found_words().map(Some).or_else(|| (!searching).then_some(None))
    })?;
    text.flatten().ok_or_else(|| Fault::rejected("No lyrics were found for this song."))
}

/// La riga che si canta adesso.
fn sung(text: &Text) -> Result<Option<usize>, Fault> {
    if text.timing() == Timing::None {
        return Ok(None);
    }
    let (at, offset) = ask(|e| (e.position().ms, e.lyrics_offset()))?;
    Ok(text.line_at(at, offset))
}

fn run(call: &Call) -> Outcome {
    match call.action() {
        "get" => {
            let text = found()?;
            if call.flag("plain").unwrap_or(false) {
                return Ok(json!({ "text": text.plain_text() }));
            }
            let timed = text.timing() != Timing::None;
            let lines: Vec<String> = text.lines.iter().map(|l| verse(l, timed)).collect();
            Ok(json!({ "source": text.source, "current": sung(&text)?, "lines": lines }))
        }
        "line" => {
            let text = found()?;
            let at = sung(&text)?;
            Ok(json!({ "current": at, "line": at.and_then(|at| text.lines.get(at)).map(|l| verse(l, true)) }))
        }
        "shift" => {
            let by = call.number("ms").ok_or_else(|| missing("ms"))?.clamp(-60_000.0, 60_000.0) as i32;
            ask(move |e| {
                if e.state.borrow().song.is_none() {
                    return Err(Fault::rejected("Nothing is playing."));
                }
                let mut offset = 0;
                e.ui(|app| {
                    let lyrics = app.global::<Lyrics>();
                    lyrics.invoke_shift(by);
                    offset = lyrics.get_offset();
                });
                Ok(json!({ "offset_ms": offset }))
            })?
        }
        action @ ("translate" | "romanize") => {
            let (on, translate) = (call.flag("on"), action == "translate");
            ask(move |e| {
                let mut now = false;
                e.ui(|app| {
                    let lyrics = app.global::<Lyrics>();
                    now = on.unwrap_or(!if translate { lyrics.get_translate() } else { lyrics.get_romanize() });
                    if translate { lyrics.set_translate(now) } else { lyrics.set_romanize(now) }
                    lyrics.invoke_help_changed();
                });
                e.refresh_prefs();
                json!({ "on": now })
            })
        }
        "refresh" => {
            ask(|e| e.find_lyrics(true))?;
            done()
        }
        _ => Err(call.unknown()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_says_when_and_what() {
        let line = Line { start: 65_300, text: " Ciao ".into(), translation: Some("Hello".into()), romanized: Some(" ".into()), ..Default::default() };
        assert_eq!((verse(&line, true), verse(&line, false)), ("[1:05] Ciao / Hello".into(), "Ciao / Hello".into()));
    }
}
