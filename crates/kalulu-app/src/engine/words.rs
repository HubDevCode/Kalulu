//! Il testo del brano in ascolto, e ciò che si muove a ogni fotogramma.

use super::*;
use kalulu_lyrics::{Lyrics as Text, Request, Side, Timing, Update};
use std::sync::atomic::AtomicU64;

/// Una pausa più lunga si mostra con i pallini.
const PAUSE_MS: u64 = 4_000;
/// La riga si accende un attimo prima di essere cantata.
const AHEAD_MS: u64 = 100;
const FRAME: Duration = Duration::from_millis(33);
const NOTHING: &str = "Nessun testo per questo brano";

#[derive(Default)]
pub(super) struct Words {
    found: RefCell<Option<Text>>,
    /// Quando comincia ogni riga mostrata.
    starts: RefCell<Vec<u64>>,
    offset: Cell<i64>,
    /// Cresce a ogni ricerca: chi cercava per il brano di prima smette.
    turn: Arc<AtomicU64>,
    frames: Timer,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Style {
    effect: i32,
    size: f32,
    centered: bool,
    translate: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self { effect: 0, size: 1.0, centered: false, translate: false }
    }
}

pub(super) fn connect(app: &App) {
    let lyrics = app.global::<Lyrics>();
    lyrics.on_seek(|line| {
        with(|e| {
            if let Some(start) = e.words.starts.borrow().get(line.max(0) as usize) {
                e.deck.seek(start.saturating_add_signed(-e.words.offset.get()));
                e.deck.resume();
            }
        })
    });
    lyrics.on_shift(|ms| {
        with(|e| {
            let offset = if ms == 0 { 0 } else { e.words.offset.get() + i64::from(ms) };
            e.words.offset.set(offset);
            let song = e.playing.borrow().clone();
            log("anticipo del testo", e.data.set_lyrics_options(&song, offset, e.finder.options().romanize));
            e.ui(|app| app.global::<Lyrics>().set_offset(offset as i32));
            e.show_line();
        })
    });
    lyrics.on_refresh(|| with(|e| e.find_lyrics(true)));
    lyrics.on_copy(|| {
        with(|e| {
            let text = e.words.found.borrow().as_ref().map(Text::plain_text);
            if let Some(text) = text {
                e.copy(&text, "Testo copiato");
            }
        })
    });
    lyrics.on_style_changed(|| with(|e| e.read_style()));
    lyrics.on_help_changed(|| {
        with(|e| {
            e.read_style();
            let mut options = e.finder.options();
            e.ui(|app| options.romanize = app.global::<Lyrics>().get_romanize());
            e.saved.borrow_mut().lyrics = options.clone();
            e.finder.set_options(options);
            e.use_translator();
            e.save_settings();
            e.find_lyrics(false);
        })
    });
    app.global::<Nav>().on_watching(|| {
        with(|e| {
            e.pace();
            e.show_motion();
        })
    });
}

impl Engine {
    pub(super) fn fill_words(&self, app: &App) {
        let saved = self.saved.borrow();
        let (style, lyrics) = (&saved.style, app.global::<Lyrics>());
        lyrics.set_effect(style.effect);
        lyrics.set_size(style.size);
        lyrics.set_centered(style.centered);
        lyrics.set_translate(style.translate);
        lyrics.set_romanize(saved.lyrics.romanize);
    }

    fn read_style(&self) {
        self.ui(|app| {
            let lyrics = app.global::<Lyrics>();
            self.saved.borrow_mut().style = Style {
                effect: lyrics.get_effect(),
                size: lyrics.get_size(),
                centered: lyrics.get_centered(),
                translate: lyrics.get_translate(),
            };
        });
        self.save_settings();
    }

    /// Cerca il testo del brano in ascolto. `fresh` non si accontenta di quello già trovato.
    pub(super) fn find_lyrics(&self, fresh: bool) {
        let turn = self.words.turn.fetch_add(1, Relaxed) + 1;
        self.words.found.take();
        let song = self.state.borrow().song.clone();
        self.show_verses(if song.is_some() { "Cerco il testo…" } else { NOTHING });
        let Some(song) = song else { return };
        let stored = self.data.song(&song.id).ok().flatten();
        self.words.offset.set(stored.map_or(0, |s| s.lyrics_offset_ms));
        self.ui(|app| app.global::<Lyrics>().set_offset(self.words.offset.get() as i32));
        let duration = song.duration.map(|s| u64::from(s) * 1000).or(Some(self.state.borrow().duration_ms));
        let request = Request {
            id: song.id.clone(),
            title: song.title.clone(),
            artist: song.artist_names(),
            album: song.album.as_ref().map(|a| a.name.clone()),
            duration_ms: duration.filter(|d| *d > 0),
            is_video: song.is_video(),
        };
        let (updates, latest) = (self.finder.find(request, fresh), self.words.turn.clone());
        std::thread::spawn(move || {
            for update in updates {
                if latest.load(Relaxed) != turn {
                    return;
                }
                on_screen(move |e| {
                    if e.words.turn.load(Relaxed) == turn {
                        e.lyrics_arrived(update);
                    }
                });
            }
        });
    }

    fn lyrics_arrived(self: &Rc<Self>, update: Update) {
        match update {
            Update::Lyrics(text) => {
                self.words.found.replace(Some(*text));
                self.show_verses("");
                if self.saved.borrow().style.translate {
                    self.translate();
                }
            }
            Update::Missing => self.show_verses(NOTHING),
            Update::Failed(why) => {
                eprintln!("testo: {why}");
                if self.words.found.borrow().is_none() {
                    self.show_verses("Non riesco a cercare il testo. Riprova più tardi");
                }
            }
        }
    }

    fn translate(&self) {
        let Some(text) = self.words.found.borrow().clone() else { return };
        self.ui(|app| app.global::<Lyrics>().set_translating(true));
        let (finder, before) = (self.finder.clone(), text.clone());
        work(
            move || finder.translate(&text),
            move |e, result| {
                e.ui(|app| app.global::<Lyrics>().set_translating(false));
                // Nel frattempo può essere arrivato un testo migliore, o un altro brano.
                if e.words.found.borrow().as_ref() != Some(&before) {
                    return;
                }
                if let Some(text) = log("traduzione", result) {
                    e.words.found.replace(Some(text));
                    e.show_verses("");
                }
            },
        );
    }

    fn show_verses(&self, note: &str) {
        let found = self.words.found.borrow();
        let (verses, starts) = found.as_ref().map(verses).unwrap_or_default();
        let synced = found.as_ref().is_some_and(|t| t.timing() != Timing::None);
        self.words.starts.replace(starts);
        self.ui(|app| {
            let lyrics = app.global::<Lyrics>();
            lyrics.set_line(-1);
            lyrics.set_synced(synced);
            lyrics.set_source(found.as_ref().map(|t| t.source.as_str()).unwrap_or_default().into());
            lyrics.set_note(note.into());
            lyrics.set_verses(list(verses));
        });
        self.show_line();
        self.pace();
    }

    /// Porta il testo al punto in cui è il brano.
    pub(super) fn show_line(&self) {
        self.ui(|app| {
            let lyrics = app.global::<Lyrics>();
            if !lyrics.get_synced() || !lyrics.get_watched() {
                // Il pannello laterale lo riprende quando si torna a guardarlo.
                return;
            }
            let at = self.position().ms.saturating_add_signed(self.words.offset.get());
            lyrics.set_now(at as i32);
            lyrics.set_line(line_at(&self.words.starts.borrow(), at));
        });
    }

    /// Accende l'orologio veloce solo quando c'è qualcosa che si muove da guardare.
    pub(super) fn pace(&self) {
        self.show_line();
        self.ui(|app| {
            let (lyrics, sound) = (app.global::<Lyrics>(), app.global::<Sound>());
            let playing = self.state.borrow().playing;
            let hear = playing && sound.get_watched();
            self.player.spectrum().show(hear);
            if !hear {
                self.levels.iter().enumerate().for_each(|(i, _)| self.levels.set_row_data(i, 0.0));
            }
            let read = playing && lyrics.get_watched() && lyrics.get_synced();
            if !hear && !read {
                self.words.frames.stop();
            } else if !self.words.frames.running() {
                self.words.frames.start(TimerMode::Repeated, FRAME, || with(|e| e.show_frame()));
            }
        });
    }

    fn show_frame(&self) {
        self.show_line();
        self.ui(|app| {
            if app.global::<Sound>().get_watched() {
                for (i, level) in self.player.spectrum().levels().into_iter().enumerate() {
                    self.levels.set_row_data(i, level);
                }
            }
        });
    }
}

fn line_at(starts: &[u64], at: u64) -> i32 {
    starts.partition_point(|s| *s < at + AHEAD_MS) as i32 - 1
}

/// Le righe da mostrare, con le pause in mezzo, e quando comincia ognuna.
fn verses(text: &Text) -> (Vec<Verse>, Vec<u64>) {
    let (mut all, mut starts) = (Vec::new(), Vec::new());
    let timed = text.timing() != Timing::None;
    let mut last_end = 0;
    for (i, (line, side)) in text.lines.iter().zip(text.sides()).enumerate() {
        if line.text.trim().is_empty() && line.background_text.is_none() {
            continue;
        }
        if timed && line.start > last_end + PAUSE_MS {
            all.push(Verse { start: last_end as i32, end: line.start as i32, gap: true, ..Default::default() });
            starts.push(last_end);
        }
        let end = text.end_of(i).unwrap_or(line.start + PAUSE_MS).max(line.start);
        last_end = end;
        let words = line.words.iter().filter(|w| !w.background).map(|w| Word {
            text: w.text.as_str().into(),
            start: w.start as i32,
            end: w.end as i32,
            space: w.space,
        });
        let words: Vec<Word> = if line.words.iter().any(|w| w.end > w.start) { words.collect() } else { Vec::new() };
        let part = |t: &Option<String>| SharedString::from(t.as_deref().unwrap_or_default());
        all.push(Verse {
            text: line.text.trim().into(),
            start: line.start as i32,
            end: end as i32,
            words: list(words),
            translation: part(&line.translation),
            romanized: part(&line.romanized),
            echo: part(&line.background_text),
            side: match side {
                Side::Normal => 0,
                Side::Start => 1,
                Side::Center => 2,
                Side::End => 3,
            },
            gap: false,
        });
        starts.push(line.start);
    }
    (all, starts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalulu_lyrics::Line;

    #[test]
    fn long_pauses_become_dots_and_lines_light_up_in_time() {
        let line = |start, end, text: &str| Line { start, end: Some(end), text: text.into(), ..Default::default() };
        let text = Text { lines: vec![line(9_000, 11_000, "uno"), line(12_000, 13_000, "due"), line(30_000, 31_000, "tre")], ..Default::default() };
        let (verses, starts) = verses(&text);
        assert_eq!(verses.iter().map(|v| v.gap).collect::<Vec<_>>(), [true, false, false, true, false]);
        assert_eq!(starts, [0, 9_000, 12_000, 13_000, 30_000]);
        assert_eq!([0, 8_950, 12_500, 20_000, 60_000].map(|at| line_at(&starts, at)), [0, 1, 2, 3, 4]);
        assert_eq!(line_at(&[5_000], 0), -1);
    }

    #[test]
    fn plain_lyrics_have_no_pauses_and_no_words() {
        let line = |text: &str| Line { text: text.into(), ..Default::default() };
        let (verses, _) = verses(&Text { lines: vec![line("uno"), line(" "), line("due")], ..Default::default() });
        assert_eq!(verses.len(), 2);
        assert!(verses.iter().all(|v| !v.gap && v.words.row_count() == 0));
    }
}
