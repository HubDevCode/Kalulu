//! I testi dei brani: ricerca nelle fonti, scelta del migliore, modifiche, pronuncia e traduzione.

use kalulu_lang::{tr, trf};
mod editor;
mod matching;
mod model;
mod models;
mod retime;
mod roman;
mod sources;
mod text;
mod translate;
mod ttml;

pub use editor::Editor;
pub use model::{Line, Lyrics, Side, Singer, SingerKind, Timing, Word};
pub use models::{Model, Models, default_model};
pub use roman::Script;
pub use sources::{Ask, Raw, Request, Source};
pub use text::{parse, write};
pub use translate::{Engine, Mode, PRESETS, Preset, Protocol, Translated};

use kalulu_data::Data;
use kalulu_youtube::YouTube;
use serde::{Deserialize, Serialize};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}", trf!("the lyrics service isn't responding: {}", _0))]
    Network(#[from] ureq::Error),
    #[error("{}", trf!("the lyrics service answers {}", _0))]
    Status(u16),
    #[error("{}", tr("unreadable answer"))]
    Unexpected,
    #[error("{}", tr("this service needs a key"))]
    NeedsKey,
    #[error("{}", tr("there's nothing to translate"))]
    Nothing,
    #[error(transparent)]
    YouTube(#[from] kalulu_youtube::Error),
    #[error(transparent)]
    Data(#[from] kalulu_data::Error),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// Le fonti accese, dalla preferita.
    pub sources: Vec<Source>,
    /// Usa i sottotitoli del video se nessuna fonte ha il brano.
    pub captions: bool,
    /// Meglio le parole a tempo che la fonte preferita.
    pub prefer_words: bool,
    /// Adatta i tempi ai videoclip.
    pub retime_videos: bool,
    /// Lingua di traduzioni e sottotitoli.
    pub language: String,
    pub romanize: bool,
    pub scripts: Vec<Script>,
    /// Riconosce la lingua cirillica riga per riga.
    pub cyrillic_by_line: bool,
    pub engine: Engine,
    pub mode: Mode,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            sources: Source::CHOICES.into(),
            captions: true,
            prefer_words: true,
            retime_videos: true,
            language: "it".into(),
            romanize: false,
            scripts: Script::ALL.into(),
            cyrillic_by_line: false,
            engine: Engine::Google,
            mode: Mode::Translate,
        }
    }
}

impl Options {
    fn order(&self, video: bool) -> Vec<Source> {
        let mut order = self.sources.clone();
        if video {
            order.push(Source::SimpMusic);
        }
        order.extend(self.captions.then_some(Source::Captions));
        order.push(Source::YouTube);
        order
    }
}

const SPACE: &str = "testi";
const TRANSLATIONS: &str = "traduzioni";
const MISS_MS: i64 = 7 * 24 * 3_600_000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    found: Option<Lyrics>,
    /// Scelto dall'elenco: non si cambia più da solo.
    chosen: bool,
    /// Scritto a mano, vince su tutto.
    own: Option<Lyrics>,
    /// La ricerca che non ha trovato niente, da non ripetere per una settimana.
    missed: Option<(Request, Vec<Source>)>,
}

/// Quello che arriva mentre si cerca: prima il primo testo buono, poi eventualmente uno migliore.
#[derive(Debug, Clone)]
pub enum Update {
    Lyrics(Box<Lyrics>),
    /// Nessuna fonte ha il brano.
    Missing,
    /// Non si è potuto cercare dappertutto.
    Failed(String),
}

#[derive(Clone)]
pub struct Finder(Arc<Inner>);

struct Inner {
    sources: sources::Sources,
    translator: translate::Translator,
    data: Data,
    options: Mutex<Options>,
}

fn better(found: (Timing, usize), best: (Timing, usize), prefer_words: bool) -> bool {
    let (timing, place) = found;
    if prefer_words && timing != best.0 {
        return timing > best.0;
    }
    let synced = |t| t != Timing::None;
    if synced(timing) != synced(best.0) {
        return synced(timing);
    }
    place < best.1 || (place == best.1 && timing > best.0)
}

/// Prova le fonti in ordine e si ferma quando nessuna di quelle dopo può fare meglio.
/// Restituisce il migliore e se qualche fonte non ha risposto.
fn search(
    order: &[Source],
    prefer_words: bool,
    start: Option<Lyrics>,
    mut find: impl FnMut(Source) -> Result<Option<Lyrics>, Error>,
    mut show: impl FnMut(&Lyrics) -> bool,
) -> (Option<Lyrics>, Option<Error>) {
    let enough = if prefer_words {
        Timing::Words
    } else {
        Timing::Lines
    };
    let place = |l: &Lyrics| {
        order
            .iter()
            .position(|s| s.name() == l.source)
            .unwrap_or(usize::MAX)
    };
    let mut best = start.map(|l| (l.timing(), place(&l), l));
    let mut failure = None;
    for (i, source) in order.iter().enumerate() {
        if best.as_ref().is_some_and(|b| b.0 >= enough && i >= b.1) {
            break;
        }
        match find(*source) {
            Ok(Some(lyrics)) => {
                let timing = lyrics.timing();
                if best
                    .as_ref()
                    .is_none_or(|b| better((timing, i), (b.0, b.1), prefer_words))
                {
                    if !show(&lyrics) {
                        break;
                    }
                    best = Some((timing, i, lyrics));
                }
            }
            Ok(None) => {}
            Err(e) => failure = Some(e),
        }
    }
    (best.map(|b| b.2), failure)
}

impl Finder {
    pub fn new(youtube: YouTube, data: Data, options: Options) -> Self {
        Self(Arc::new(Inner {
            sources: sources::Sources::new(youtube),
            translator: translate::Translator::new(),
            data,
            options: Mutex::new(options),
        }))
    }

    /// Da dove viene il testo dei brani di NetEase e QQ Music. Si sceglie una volta sola.
    pub fn set_elsewhere(&self, ask: Ask) {
        self.0.sources.elsewhere.set(ask).ok();
    }

    pub fn options(&self) -> Options {
        self.0.options.lock().unwrap().clone()
    }

    pub fn set_options(&self, options: Options) {
        *self.0.options.lock().unwrap() = options;
    }

    fn saved(&self, id: &str) -> Result<Saved, Error> {
        Ok(self.0.data.get(SPACE, id)?.unwrap_or_default())
    }

    fn dress(&self, mut lyrics: Lyrics, options: &Options) -> Lyrics {
        if options.romanize {
            roman::add(&mut lyrics, &options.scripts, options.cyrillic_by_line);
        }
        lyrics
    }

    /// Il testo già salvato, senza rete.
    pub fn cached(&self, id: &str) -> Result<Option<Lyrics>, Error> {
        let saved = self.saved(id)?;
        Ok(saved
            .own
            .or(saved.found)
            .map(|l| self.dress(l, &self.options())))
    }

    /// Cerca il testo senza bloccare. `fresh` ignora quello già trovato, ma non quello scritto o scelto a mano.
    /// Se nessuno ascolta più la risposta la ricerca si ferma.
    pub fn find(&self, request: Request, fresh: bool) -> Receiver<Update> {
        let (sender, receiver) = channel();
        let finder = self.clone();
        std::thread::spawn(move || {
            let send = sender.clone();
            let show = move |l: &Lyrics| send.send(Update::Lyrics(Box::new(l.clone()))).is_ok();
            match finder.look(&request, fresh, show) {
                Ok(true) => {}
                Ok(false) => drop(sender.send(Update::Missing)),
                Err(e) => drop(sender.send(Update::Failed(e.to_string()))),
            }
        });
        receiver
    }

    fn look(
        &self,
        request: &Request,
        fresh: bool,
        show: impl Fn(&Lyrics) -> bool,
    ) -> Result<bool, Error> {
        let options = self.options();
        let mut order = options.order(request.is_video);
        // Il servizio da cui viene il brano ha il testo giusto.
        if kalulu_youtube::elsewhere::is_chinese(&request.id) {
            order.insert(0, Source::Elsewhere);
        }
        let saved = self.saved(&request.id)?;
        let show = |l: &Lyrics| show(&self.dress(l.clone(), &options));
        if let Some(own) = saved
            .own
            .as_ref()
            .or(saved.found.as_ref().filter(|_| saved.chosen))
        {
            show(own);
            return Ok(true);
        }
        let ticket = (request.clone(), order.clone());
        if !fresh && saved.missed.as_ref() == Some(&ticket) {
            let age = self
                .0
                .data
                .get_with_age::<Saved>(SPACE, &request.id)?
                .map_or(MISS_MS, |s| s.1);
            if age < MISS_MS {
                return Ok(false);
            }
        }
        let start = saved
            .found
            .clone()
            .filter(|l| !fresh && order.iter().any(|s| s.name() == l.source));
        if let Some(found) = &start {
            show(found);
        }
        let find = |source| {
            let found = self
                .0
                .sources
                .find(source, request, &options.language, true)?;
            Ok(found.map(|l| self.fit_video(l, source, request, &options)))
        };
        let had = start.clone();
        let (best, failure) = search(&order, options.prefer_words, start, find, &show);
        match (&best, failure) {
            (Some(best), _) => {
                if had.as_ref() != Some(best) {
                    self.0.data.put(
                        SPACE,
                        &request.id,
                        &Saved {
                            found: Some(best.clone()),
                            ..Default::default()
                        },
                    )?;
                }
                Ok(true)
            }
            (None, Some(e)) => Err(e),
            (None, None) => {
                if saved.found.is_none() {
                    self.0.data.put(
                        SPACE,
                        &request.id,
                        &Saved {
                            missed: Some(ticket),
                            ..Default::default()
                        },
                    )?;
                }
                Ok(false)
            }
        }
    }

    /// Per un videoclip i tempi dell'album non vanno bene: si seguono i sottotitoli del video.
    fn fit_video(
        &self,
        lyrics: Lyrics,
        source: Source,
        request: &Request,
        options: &Options,
    ) -> Lyrics {
        if !request.is_video
            || !options.retime_videos
            || lyrics.exact
            || lyrics.timing() == Timing::None
        {
            return lyrics;
        }
        let own = (source != Source::Unison)
            .then(|| {
                self.0
                    .sources
                    .find(Source::Unison, request, &options.language, true)
                    .ok()
                    .flatten()
            })
            .flatten()
            .filter(|l| l.exact && l.timing() != Timing::None);
        let mut tracks: Vec<Vec<kalulu_youtube::Cue>> = Vec::new();
        if let Some(own) = own {
            let cue = |(i, l): (usize, &Line)| kalulu_youtube::Cue {
                text: l.text.clone(),
                start_ms: l.start,
                duration_ms: own.end_of(i).unwrap_or(l.start).saturating_sub(l.start),
                words: l
                    .words
                    .iter()
                    .filter(|w| !w.background)
                    .map(|w| (w.text.clone(), w.start))
                    .collect(),
            };
            tracks.push(own.lines.iter().enumerate().map(cue).collect());
        }
        let fitted = |tracks: &[Vec<kalulu_youtube::Cue>]| {
            let mut best: Option<(Lyrics, f32)> = None;
            for cues in tracks {
                let Some(found) = retime::retime(&lyrics, cues).filter(|r| r.1 >= retime::ENOUGH)
                else {
                    continue;
                };
                if best.as_ref().is_none_or(|b| found.1 > b.1) {
                    best = Some(found);
                }
                if best.as_ref().is_some_and(|b| b.1 >= retime::PRECISE) {
                    break;
                }
            }
            best.map(|b| b.0)
        };
        fitted(&tracks)
            .or_else(|| fitted(&self.0.sources.all_cues(&request.id)))
            .unwrap_or(lyrics)
    }

    /// Chiede a tutte le fonti, tre per volta, per far scegliere a mano. I risultati arrivano appena pronti.
    pub fn all(&self, request: Request) -> Receiver<(Source, Result<Option<Lyrics>, String>)> {
        let (sender, receiver) = channel();
        let mut sources: Vec<Source> = Source::CHOICES.into();
        sources.extend([Source::SimpMusic, Source::Captions, Source::YouTube]);
        if kalulu_youtube::elsewhere::is_chinese(&request.id) {
            sources.insert(0, Source::Elsewhere);
        }
        sources.reverse();
        let queue = Arc::new(Mutex::new(sources));
        for _ in 0..3 {
            let (finder, request, queue, sender) =
                (self.clone(), request.clone(), queue.clone(), sender.clone());
            std::thread::spawn(move || {
                let options = finder.options();
                loop {
                    let Some(source) = queue.lock().unwrap().pop() else {
                        return;
                    };
                    let found = finder
                        .0
                        .sources
                        .find(source, &request, &options.language, false);
                    let found =
                        found.map(|l| l.map(|l| finder.fit_video(l, source, &request, &options)));
                    if sender
                        .send((source, found.map_err(|e| e.to_string())))
                        .is_err()
                    {
                        return;
                    }
                }
            });
        }
        receiver
    }

    /// Tiene il testo scelto dall'elenco.
    pub fn choose(&self, id: &str, lyrics: &Lyrics) -> Result<(), Error> {
        Ok(self.0.data.put(
            SPACE,
            id,
            &Saved {
                found: Some(lyrics.clone()),
                chosen: true,
                ..Default::default()
            },
        )?)
    }

    /// Salva il testo scritto a mano; `None` torna a quello trovato.
    pub fn set_own(&self, id: &str, lyrics: Option<&Lyrics>) -> Result<(), Error> {
        let mut saved = self.saved(id)?;
        saved.own = lyrics.filter(|l| !l.lines.is_empty()).cloned();
        Ok(self.0.data.put(SPACE, id, &saved)?)
    }

    pub fn is_own(&self, id: &str) -> Result<bool, Error> {
        Ok(self.saved(id)?.own.is_some())
    }

    /// Dimentica i testi trovati da solo, ma non quelli scritti o scelti. Restituisce quanti erano.
    pub fn forget_found(&self) -> Result<usize, Error> {
        let mut count = 0;
        for (id, saved) in self.0.data.all::<Saved>(SPACE)? {
            if saved.own.is_none() && !saved.chosen {
                self.0.data.delete(SPACE, Some(&id))?;
                count += 1;
            }
        }
        Ok(count)
    }

    /// Mette la traduzione in ogni riga. Usa la rete solo la prima volta.
    pub fn translate(&self, lyrics: &Lyrics) -> Result<Lyrics, Error> {
        let options = self.options();
        let mut result = lyrics.clone();
        // Ogni coro si traduce insieme alla sua riga, ma resta su una riga sua.
        let mut texts: Vec<String> = lyrics.lines.iter().map(|l| l.text.clone()).collect();
        texts.extend(
            lyrics
                .lines
                .iter()
                .map(|l| l.background_text.clone().unwrap_or_default()),
        );
        let key = translate::memory_key(&texts, &options.language, &options.engine, options.mode);
        let translated = match self.0.data.get::<Translated>(TRANSLATIONS, &key)? {
            Some(known) => known,
            None => {
                let found = self.0.translator.translate(
                    &texts,
                    &options.language,
                    &options.engine,
                    options.mode,
                )?;
                self.0.data.put(TRANSLATIONS, &key, &found)?;
                found
            }
        };
        let count = result.lines.len();
        for (i, line) in result.lines.iter_mut().enumerate() {
            let get = |lines: &[String]| {
                let part = |i: usize| lines.get(i).map(|t| t.trim()).filter(|t| !t.is_empty());
                let whole = [part(i), part(i + count)]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" ");
                Some(whole).filter(|t| !t.is_empty())
            };
            let text = get(&translated.lines)
                .filter(|t| !matching::plain(t).eq(&matching::plain(&line.text)));
            if options.mode == Mode::Romanize {
                line.romanized = text.or(line.romanized.take());
            } else {
                line.translation = text;
                // Dove la pronuncia non si sa fare senza rete, si usa quella di Google.
                let foreign = line
                    .text
                    .chars()
                    .any(|c| c.is_alphabetic() && c > '\u{36f}');
                if options.romanize && foreign && line.romanized.is_none() {
                    line.romanized = get(&translated.romanized);
                }
            }
        }
        Ok(result)
    }
}

/// Falso se la fonte cerca per titolo: allora per un video conviene guardare anche i sottotitoli.
pub fn matches_video(source: Source) -> bool {
    source.by_video()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lyrics(source: Source, timing: Timing) -> Lyrics {
        let words = if timing == Timing::Words {
            vec![Word {
                text: "a".into(),
                end: 5,
                ..Default::default()
            }]
        } else {
            vec![]
        };
        let line = |start| Line {
            start,
            text: "a".into(),
            words: words.clone(),
            ..Default::default()
        };
        let second = if timing == Timing::None { 0 } else { 10 };
        Lyrics {
            source: source.name().into(),
            lines: vec![line(0), line(second)],
            ..Default::default()
        }
    }

    fn run(
        prefer_words: bool,
        start: Option<Lyrics>,
        found: &[(Source, Option<Timing>)],
    ) -> (Option<String>, usize) {
        let order: Vec<Source> = found.iter().map(|f| f.0).collect();
        let mut asked = 0;
        let find = |source| {
            asked += 1;
            let timing = found.iter().find(|f| f.0 == source).unwrap().1;
            timing
                .map(|t| Some(lyrics(source, t)))
                .ok_or(Error::Unexpected)
        };
        let best = search(&order, prefer_words, start, find, |_| true).0;
        (best.map(|l| l.source), asked)
    }

    #[test]
    fn sceglie_e_si_ferma() {
        use Source::*;
        let all = [
            (LrcLib, Some(Timing::Lines)),
            (Unison, None),
            (KuGou, Some(Timing::Words)),
            (YouTube, Some(Timing::None)),
        ];
        assert_eq!(run(true, None, &all), (Some("KuGou".into()), 3));
        assert_eq!(run(false, None, &all), (Some("LrcLib".into()), 1));
        // Quello salvato resta finché le fonti preferite non hanno di meglio.
        assert_eq!(
            run(true, Some(lyrics(KuGou, Timing::Words)), &all),
            (Some("KuGou".into()), 2)
        );
        assert_eq!(run(true, None, &[(Unison, None)]), (None, 1));
        assert_eq!(
            run(
                true,
                None,
                &[(LrcLib, Some(Timing::None)), (KuGou, Some(Timing::Lines))]
            )
            .0
            .unwrap(),
            "KuGou"
        );
    }

    #[test]
    fn a_mano_scelti_e_dimenticati() {
        let data = Data::in_memory().unwrap();
        let finder = Finder::new(
            YouTube::new(kalulu_youtube::Locale::system(), None),
            data,
            Options::default(),
        );
        let (found, mine) = (
            lyrics(Source::LrcLib, Timing::Lines),
            parse("scritto da me"),
        );
        finder.choose("a", &found).unwrap();
        finder.set_own("a", Some(&mine)).unwrap();
        assert_eq!(
            (
                finder.cached("a").unwrap().unwrap(),
                finder.is_own("a").unwrap()
            ),
            (mine, true)
        );
        finder.set_own("a", None).unwrap();
        assert_eq!(finder.cached("a").unwrap().unwrap(), found);
        finder
            .0
            .data
            .put(
                SPACE,
                "b",
                &Saved {
                    found: Some(found),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(
            (
                finder.forget_found().unwrap(),
                finder.cached("b").unwrap(),
                finder.cached("a").unwrap().is_some()
            ),
            (1, None, true)
        );
        let request = Request {
            id: "a".into(),
            ..Default::default()
        };
        assert!(matches!(
            finder.find(request, true).recv().unwrap(),
            Update::Lyrics(_)
        ));
    }

    /// `cargo test -p kalulu-lyrics dal_vivo -- --ignored --nocapture`
    #[test]
    #[ignore = "usa la rete"]
    fn dal_vivo() {
        let finder = Finder::new(
            YouTube::new(kalulu_youtube::Locale::system(), None),
            Data::in_memory().unwrap(),
            Options::default(),
        );
        let request = Request {
            id: "fJ9rUzIMcZQ".into(),
            title: "Bohemian Rhapsody".into(),
            artist: "Queen".into(),
            album: Some("A Night At The Opera".into()),
            duration_ms: Some(354_000),
            is_video: false,
        };
        let start = std::time::Instant::now();
        for update in finder.find(request.clone(), false) {
            match update {
                Update::Lyrics(l) => println!(
                    "{:?} {} {:?} {} righe",
                    start.elapsed(),
                    l.source,
                    l.timing(),
                    l.lines.len()
                ),
                other => println!("{other:?}"),
            }
        }
        for (source, found) in finder.all(request) {
            let found = found.map(|l| {
                l.map(|l| {
                    (
                        l.timing(),
                        l.lines.len(),
                        l.lines[l.lines.len() / 2].text.clone(),
                    )
                })
            });
            println!("{:?} {source:?}: {found:?}", start.elapsed());
        }
        let ready = finder
            .translate(&parse("Is this the real life?\nIs this just fantasy?"))
            .unwrap();
        println!(
            "{:?}",
            ready
                .lines
                .iter()
                .map(|l| l.translation.clone())
                .collect::<Vec<_>>()
        );
    }
}
