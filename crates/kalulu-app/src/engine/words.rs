//! Il testo del brano in ascolto, e ciò che si muove a ogni fotogramma.

use super::track::{Slot, Track};
use super::*;
use crate::Show;
use kalulu_lyrics::{Lyrics as Text, Line, Request, Side, Timing, Update, Word as Timed};
use std::sync::atomic::AtomicU64;

/// Una pausa più lunga si mostra con l'anello che si riempie, un po' dopo e fino a un po' prima.
const PAUSE_MS: u64 = 7_000;
const PAUSE_IN: u64 = 310;
const PAUSE_OUT: u64 = 800;
/// Quanto dura una riga di cui non si sa la fine.
const LINE_MS: u64 = 4_000;
/// Le parole tenute almeno così, e corte, si animano una lettera alla volta.
const HELD_MS: u64 = 1_000;
const HELD_LETTERS: usize = 7;
const FRAME: Duration = Duration::from_millis(33);
/// Le parole che si colorano si vedono scattare se vanno più piano dello schermo.
const WORD_FRAME: Duration = Duration::from_millis(16);
const NOTHING: &str = "Nessun testo per questo brano";

#[derive(Default)]
pub(super) struct Words {
    found: RefCell<Option<Text>>,
    track: RefCell<Track>,
    /// Le righe accese, una casella per riga.
    lit: RefCell<Rc<VecModel<bool>>>,
    offset: Cell<i64>,
    /// Cresce a ogni ricerca: chi cercava per il brano di prima smette.
    turn: Arc<AtomicU64>,
    frames: Timer,
}

/// Come si vede il testo: i nomi e i valori di partenza sono quelli di Meld.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Style {
    /// 0 Apple, 1 Braccato, 2 espressiva, 3 semplice, 4 nessuna.
    pub animation: i32,
    pub text_size: f32,
    pub spacing: f32,
    /// 0 sinistra, 1 centro, 2 destra.
    pub align: i32,
    pub neutral: bool,
    pub brighter: bool,
    pub echo_always: bool,
    pub tap_to_seek: bool,
    pub real_timing: bool,
    pub blur: bool,
    pub auto_scroll: bool,
    pub singer_sides: bool,
    pub syllables: bool,
    /// Per chi ha le casse in ritardo: vale per tutti i brani, in millisecondi.
    pub offset: i32,
    pub translate: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            animation: 0,
            text_size: 36.0,
            spacing: 1.3,
            align: 1,
            neutral: false,
            brighter: true,
            echo_always: false,
            tap_to_seek: true,
            real_timing: false,
            blur: false,
            auto_scroll: true,
            singer_sides: true,
            syllables: false,
            offset: 0,
            translate: false,
        }
    }
}

pub(super) fn connect(app: &App) {
    let lyrics = app.global::<Lyrics>();
    lyrics.on_seek(|line| {
        with(|e| {
            let start = e.words.track.borrow().start(line.max(0) as usize);
            if let Some(start) = start {
                e.deck.seek(start.saturating_add_signed(-e.lyrics_offset()));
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
        lyrics.set_effect(style.animation);
        lyrics.set_size(style.text_size);
        lyrics.set_spacing(style.spacing);
        lyrics.set_align(style.align);
        lyrics.set_neutral(style.neutral);
        lyrics.set_brighter(style.brighter);
        lyrics.set_echo_always(style.echo_always);
        lyrics.set_tap_to_seek(style.tap_to_seek);
        lyrics.set_blur(style.blur);
        lyrics.set_auto_scroll(style.auto_scroll);
        lyrics.set_singer_sides(style.singer_sides);
        lyrics.set_syllables(style.syllables);
        lyrics.set_translate(style.translate);
        lyrics.set_romanize(saved.lyrics.romanize);
    }

    fn read_style(&self) {
        self.ui(|app| {
            let lyrics = app.global::<Lyrics>();
            let style = &mut self.saved.borrow_mut().style;
            style.animation = lyrics.get_effect();
            style.text_size = lyrics.get_size();
            style.align = lyrics.get_align();
            style.translate = lyrics.get_translate();
        });
        self.save_settings();
    }

    /// L'anticipo del brano più quello di tutti.
    fn lyrics_offset(&self) -> i64 {
        self.words.offset.get() + i64::from(self.saved.borrow().style.offset)
    }

    /// Cerca il testo del brano in ascolto. `fresh` non si accontenta di quello già trovato.
    pub(super) fn find_lyrics(&self, fresh: bool) {
        let turn = self.words.turn.fetch_add(1, Relaxed) + 1;
        self.words.found.take();
        let song = self.state.borrow().song.clone();
        self.show_verses(if song.is_some() { "Cerco il testo…" } else { NOTHING });
        self.ui(|app| app.global::<Lyrics>().set_searching(song.is_some()));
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
        let timing = found.as_ref().map_or(Timing::None, Text::timing);
        let (verses, slots) = found.as_ref().map(verses).unwrap_or_default();
        let lit = Rc::new(VecModel::from(vec![false; verses.len()]));
        self.words.track.replace(Track::new(slots, timing == Timing::Words));
        self.words.lit.replace(lit.clone());
        self.ui(|app| {
            let lyrics = app.global::<Lyrics>();
            lyrics.set_searching(false);
            lyrics.set_line(-1);
            lyrics.set_synced(timing != Timing::None);
            lyrics.set_source(found.as_ref().map(|t| t.source.as_str()).unwrap_or_default().into());
            lyrics.set_writers(found.as_ref().map(|t| t.writers.join(", ")).unwrap_or_default().into());
            lyrics.set_note(note.into());
            lyrics.set_lit(ModelRc::from(lit));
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
            let at = self.position().ms.saturating_add_signed(self.lyrics_offset());
            lyrics.set_now(at as i32);
            let mut track = self.words.track.borrow_mut();
            track.update(at, self.saved.borrow().style.real_timing);
            let lit = self.words.lit.borrow();
            for i in 0..lit.row_count() {
                let on = track.lit().contains(&i);
                if lit.row_data(i) != Some(on) {
                    lit.set_row_data(i, on);
                }
            }
            let row = track.row().map_or(-1, |r| r as i32);
            lyrics.set_last_lit(track.lit().last().map_or(row, |l| *l as i32));
            lyrics.set_line(row);
        });
    }

    /// Accende l'orologio veloce solo quando c'è qualcosa che si muove da guardare.
    pub(super) fn pace(&self) {
        self.show_line();
        self.ui(|app| {
            let (lyrics, sound) = (app.global::<Lyrics>(), app.global::<Sound>());
            let playing = self.state.borrow().playing;
            let show = app.global::<Show>().get_watched();
            let hear = playing && (sound.get_watched() || show);
            self.player.spectrum().show(hear);
            self.pace_show();
            if !hear {
                self.levels.iter().enumerate().for_each(|(i, _)| self.levels.set_row_data(i, 0.0));
            }
            let read = playing && lyrics.get_watched() && lyrics.get_synced();
            if !(playing && sound.get_watched()) && !read {
                self.words.frames.stop();
            } else {
                let words = read && lyrics.get_verses().iter().any(|v| v.words.row_count() > 0);
                let every = if words { WORD_FRAME } else { FRAME };
                if !self.words.frames.running() || self.words.frames.interval() != every {
                    self.words.frames.start(TimerMode::Repeated, every, || with(|e| e.show_frame()));
                }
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

/// Scritture che vanno a capo tra un segno e l'altro.
fn is_ideograph(c: char) -> bool {
    matches!(c, '\u{2E80}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FFEF}')
}

fn is_rtl(text: &str) -> bool {
    text.chars().find(|c| c.is_alphabetic()).is_some_and(|c| matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FEFC}'))
}

/// Scritture in cui le lettere si legano, o hanno segni che vanno disegnati insieme.
fn joins(text: &str) -> bool {
    text.chars().any(|c| matches!(c, '\u{0300}'..='\u{036F}' | '\u{0590}'..='\u{109F}' | '\u{1780}'..='\u{17FF}' | '\u{200D}'))
}

/// Le sillabe raccolte in parole. `roman` è la pronuncia, una per sillaba.
fn sung(all: &[Timed], background: bool, roman: &[Timed]) -> Vec<Word> {
    let roman = |i: usize| if roman.len() == all.len() { roman[i].text.trim() } else { "" };
    let mut words: Vec<Vec<usize>> = Vec::new();
    let mut open = false;
    for (i, part) in all.iter().enumerate().filter(|(_, w)| w.background == background && !w.text.trim().is_empty()) {
        let wide = part.text.chars().any(is_ideograph);
        match words.last_mut() {
            Some(word) if open && !wide => word.push(i),
            _ => words.push(vec![i]),
        }
        open = !part.space && !wide;
    }
    words
        .into_iter()
        .map(|parts| {
            let text: String = parts.iter().map(|i| all[*i].text.trim()).collect();
            let (first, last) = (&all[parts[0]], &all[parts[parts.len() - 1]]);
            let count = text.chars().count();
            let wide = text.chars().any(is_ideograph);
            let held = !background
                && last.end.saturating_sub(first.start) >= HELD_MS
                && (1..=HELD_LETTERS).contains(&count)
                && !wide
                && !joins(&text);
            let mut before = 0;
            let syllables = parts.iter().map(|i| {
                let part = &all[*i];
                let text = part.text.trim();
                let letters: Vec<SharedString> = if held { text.chars().map(|c| c.to_string().into()).collect() } else { Vec::new() };
                before += letters.len() as i32;
                Syllable {
                    text: text.into(),
                    start: part.start as i32,
                    end: part.end as i32,
                    first: before - letters.len() as i32,
                    letters: list(letters),
                    roman: roman(*i).into(),
                }
            });
            Word {
                parts: list(syllables.collect()),
                start: first.start as i32,
                end: last.end as i32,
                count: count as i32,
                space: last.space || !wide,
                held,
            }
        })
        .collect()
}

/// Le righe da mostrare, con le pause in mezzo, e i loro tempi.
fn verses(text: &Text) -> (Vec<Verse>, Vec<Slot>) {
    let (mut all, mut slots) = (Vec::new(), Vec::new());
    let timed = text.timing() != Timing::None;
    let mut last_end = 0;
    for (i, (line, side)) in text.lines.iter().zip(text.sides()).enumerate() {
        if line.text.trim().is_empty() && line.background_text.is_none() {
            continue;
        }
        if timed && line.start >= last_end + PAUSE_MS {
            let slot = Slot { start: last_end + PAUSE_IN, end: line.start - PAUSE_OUT, gap: true, echo: false };
            all.push(Verse { start: slot.start as i32, end: slot.end as i32, gap: true, ..Default::default() });
            slots.push(slot);
        }
        let end = text.end_of(i).unwrap_or(line.start + LINE_MS).max(line.start);
        last_end = last_end.max(end);
        slots.push(Slot { start: line.start, end, gap: false, echo: line.background_text.is_some() });
        all.push(verse(line, side, end));
    }
    (all, slots)
}

fn verse(line: &Line, side: Side, end: u64) -> Verse {
    let part = |t: &Option<String>| SharedString::from(t.as_deref().unwrap_or_default().trim());
    let timed = line.words.iter().any(|w| w.end > w.start);
    let words = |background| if timed { sung(&line.words, background, &line.romanized_words) } else { Vec::new() };
    let (words, echo_words) = (words(false), words(true));
    // Il coro che comincia per primo sta sopra.
    let echo_first = echo_words.first().zip(words.first()).is_some_and(|(e, w)| e.start < w.start);
    Verse {
        text: line.text.trim().into(),
        start: line.start as i32,
        end: end as i32,
        syllabled: timed && line.romanized_words.len() == line.words.len(),
        words: list(words),
        echo: part(&line.background_text),
        echo_words: list(echo_words),
        echo_first,
        translation: part(&line.translation),
        romanized: part(&line.romanized),
        side: match side {
            Side::Normal => 0,
            Side::Start => 1,
            Side::Center => 2,
            Side::End => 3,
        },
        rtl: is_rtl(&line.text),
        gap: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_pauses_get_a_ring_of_their_own() {
        let line = |start, end, text: &str| Line { start, end: Some(end), text: text.into(), ..Default::default() };
        let text = Text { lines: vec![line(9_000, 11_000, "uno"), line(12_000, 13_000, "due"), line(30_000, 31_000, "tre")], ..Default::default() };
        let (verses, slots) = verses(&text);
        assert_eq!(verses.iter().map(|v| v.gap).collect::<Vec<_>>(), [true, false, false, true, false]);
        assert_eq!(slots.iter().map(|s| s.start).collect::<Vec<_>>(), [310, 9_000, 12_000, 13_310, 30_000]);
        assert_eq!(slots[3].end, 29_200);
    }

    #[test]
    fn plain_lyrics_have_no_pauses_and_no_words() {
        let line = |text: &str| Line { text: text.into(), ..Default::default() };
        let (verses, _) = verses(&Text { lines: vec![line("uno"), line(" "), line("due")], ..Default::default() });
        assert_eq!(verses.len(), 2);
        assert!(verses.iter().all(|v| !v.gap && v.words.row_count() == 0));
    }

    #[test]
    fn syllables_stay_in_their_word_and_long_ones_split_in_letters() {
        let part = |text: &str, start, end, space| Timed { text: text.into(), start, end, space, background: false };
        let words = sung(&[part("not", 0, 600, false), part("te", 600, 1_800, true), part("mia", 1_800, 2_000, true)], false, &[]);
        assert_eq!(words.len(), 2);
        assert_eq!((words[0].parts.row_count(), words[0].count, words[0].held), (2, 5, true));
        let second = words[0].parts.row_data(1).unwrap();
        assert_eq!((second.first, second.letters.row_count()), (3, 2));
        assert!(!words[1].held);
        assert_eq!(sung(&[part("夜", 0, 5, false), part("の", 5, 9, false)], false, &[]).len(), 2);
    }

    #[test]
    fn choirs_that_start_first_go_above() {
        let part = |text: &str, start, background| Timed { text: text.into(), start, end: start + 100, space: true, background };
        let line = Line { words: vec![part("uh", 0, true), part("ciao", 200, false)], background_text: Some("uh".into()), ..Default::default() };
        let verse = verse(&line, Side::Normal, 900);
        assert!(verse.echo_first && verse.echo_words.row_count() == 1 && verse.words.row_count() == 1);
        assert!(is_rtl("مرحبا") && !is_rtl("ciao"));
    }
}
