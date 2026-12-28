//! La postazione del DJ: mosse preparate per ogni brano, pilota automatico, parti separate, controllo dei passaggi e remix.

use super::*;
use crate::engine::Score;
use kalulu_dj::{Cue as Beat, Flight, Frame, Grid, Knob, Material, Mixer, Move, Playhead, RemixShelf, Report, Review, ScoreError, Stems, VecSource, When};
use std::cell::RefCell;

/// Quanto brano si separa al massimo in una volta, in secondi: in memoria sono circa 750 KB al secondo.
const LONGEST: f64 = 150.0;
/// Brani di cui si tengono le parti.
const KEPT: usize = 2;
/// Secondi di musica attorno a un passaggio da controllare.
const AROUND: f64 = 8.0;

/// La console com'è adesso.
#[derive(Debug, Clone, Default)]
pub struct Booth {
    pub playhead: Playhead,
    /// Battiti e battuta di quello che si sente.
    pub bpm: f64,
    pub bar: i64,
    pub beat: u8,
    /// Vero se le mosse arrivano al motore: con un altro dispositivo no.
    pub here: bool,
    pub autopilot: Option<f64>,
    pub stems: Separation,
}

#[derive(Default)]
pub(super) struct Desk {
    cues: HashMap<String, Vec<Beat>>,
    pub(super) autopilot: Option<f64>,
    /// Si è toccata la console dal vivo: da qui in poi le servono i battiti di ogni brano.
    awake: bool,
    stems: Vec<(String, Stems)>,
    /// Il brano di cui si stanno separando le parti, e il pezzo.
    working: Option<(String, f64, f64)>,
    failed: HashSet<String>,
    cancelled: Arc<AtomicBool>,
    /// Cambia a ogni modifica: dice quali posti vanno aggiornati.
    version: u64,
    sent: Vec<(u64, u64, bool, [i64; 2])>,
    /// Le parti usate dal prossimo passaggio.
    pub(super) next_parts: Option<[Arc<Parts>; 2]>,
}

/// Quanto è avanti un remix; restituisce falso per fermarlo.
pub type Remixing = dyn Fn(f64) -> bool + Send + Sync;

impl Player {
    pub fn booth(&self) -> Booth {
        let state = self.state();
        let analysis = state.song.as_ref().and_then(|s| self.shared.analysis(&s.id));
        let grid = analysis.as_ref().and_then(|a| Grid::of(a));
        let seconds = self.shared.position_ms() as f64 / 1000.0;
        let (sender, answer) = channel();
        self.act(move |c| {
            sender.send(c.booth.autopilot).ok();
        });
        Booth {
            playhead: self.shared.engine.playhead(),
            bpm: analysis.as_ref().map_or(0.0, |a| a.bpm),
            bar: grid.map_or(0, |g| g.bar(seconds)),
            beat: grid.map_or(0, |g| g.beat(seconds).floor().rem_euclid(4.0) as u8 + 1),
            here: self.shared.speaker().is_none(),
            autopilot: answer.recv_timeout(Duration::from_secs(2)).ok().flatten(),
            stems: self.shared.stems.lock().unwrap().clone(),
        }
    }

    /// Le mosse di un brano, al posto di quelle di prima; `None` lo lascia al pilota automatico.
    pub fn set_cues(&self, song: &str, cues: Option<Vec<Beat>>) {
        let song = song.to_owned();
        self.act(move |c| {
            match cues {
                Some(cues) => c.booth.cues.insert(song, cues),
                None => c.booth.cues.remove(&song),
            };
            // Una serata lunga ne ha qualche decina: di più è un errore.
            if c.booth.cues.len() > 300 {
                c.booth.cues.clear();
            }
            c.booth.version += 1;
        });
    }

    pub fn clear_cues(&self) {
        self.act(|c| {
            c.booth.cues.clear();
            c.booth.version += 1;
        });
        self.shared.engine.release();
    }

    /// Una mossa adesso, sul brano che suona.
    pub fn cue(&self, cue: Beat) {
        if cue.uses_parts() {
            self.prepare_parts();
        }
        self.act(move |c| {
            // Prima i battiti, poi la mossa: se no partirebbe fuori tempo.
            c.booth.awake = true;
            c.cue_up();
            c.shared.engine.cue(cue);
        });
    }

    /// Rimette tutto com'era, subito.
    pub fn release_console(&self) {
        self.shared.engine.release();
    }

    /// Il DJ fa da solo le sue mosse sui brani che non ne hanno; da 0 a 1 quanto si fa sentire.
    pub fn set_autopilot(&self, energy: Option<f64>) {
        self.act(move |c| {
            if c.booth.autopilot == energy {
                return;
            }
            let off = energy.is_none();
            c.booth.autopilot = energy;
            c.booth.version += 1;
            // Anche il prossimo passaggio ha, o non ha più, il suo tocco.
            c.plan();
            if off {
                // Spento a metà di una mossa, il brano torna subito com'era.
                c.cue_up();
                c.shared.engine.release();
            }
        });
    }

    /// Separa le parti del brano che suona, da qui in poi.
    pub fn prepare_parts(&self) {
        self.act(|c| {
            let Some(id) = c.current.as_ref().map(|s| s.entry.song.id.clone()) else { return };
            let at = c.shared.position_ms() as f64 / 1000.0;
            let frame = ((at + 1.0) * f64::from(RATE)) as u64;
            if !c.booth.stems.iter().any(|(song, s)| *song == id && s.covers(frame)) {
                c.booth.failed.remove(&id);
                c.split_for_console(&id, at, at + LONGEST);
            }
        });
    }

    /// Suona in silenzio il prossimo passaggio e dice che cosa non torna. Ci mette qualche secondo.
    pub fn review_next(&self) -> Result<(Transition, Review), String> {
        let (sender, answer) = channel();
        let shared = self.shared.clone();
        self.act(move |c| {
            let pair = c.current.as_ref().zip(c.next.as_ref()).and_then(|(a, b)| {
                let (x, y) = (a.loaded.as_ref()?, b.loaded.as_ref()?);
                (x.opened.is_complete() && y.opened.is_complete()).then(|| ([x.opened.clone(), y.opened.clone()], [a.entry.song.id.clone(), b.entry.song.id.clone()], [x.track.gain(), y.track.gain()]))
            });
            sender.send(pair.map(|p| (p, c.booth.next_parts.clone()))).ok();
        });
        let ready = answer.recv_timeout(Duration::from_secs(3)).ok().flatten();
        let ((opened, ids, gains), parts) = ready.ok_or("the next song is not ready yet: try again in a few seconds")?;
        let plan = self.next_transition().ok_or("there is no mix planned: turn on the DJ or the crossfade")?;
        let [a, b] = ids.map(|id| shared.analysis(&id));
        let (a, b) = a.zip(b).ok_or("the songs have not been analyzed yet: try again in a few seconds")?;
        let read = |deck: usize, from: f64, length: f64| -> Result<Vec<Frame>, String> {
            let media = opened[deck].media().map_err(|e| e.to_string())?;
            let mut all = split::read(media, RATE, from, length).map_err(|e| e.to_string())?;
            all.iter_mut().for_each(|f| *f = f.map(|v| v * gains[deck]));
            Ok(all)
        };
        let start = plan.out_start.unwrap_or(a.duration - plan.length).max(0.0);
        let before = AROUND.min(start);
        let out = read(0, start - before, before + plan.length + plan.tail() + 0.5)?;
        let incoming = read(1, plan.in_offset, plan.in_end() - plan.in_offset + plan.ramp + AROUND + 2.0)?;
        let parts = parts.filter(|_| plan.parts);
        let part = |deck: usize| parts.as_ref().map(|p| (p[deck].clone(), gains[deck]));
        let until = (before * f64::from(RATE)) as usize;
        let mut mixer = Mixer::with_parts(plan.clone(), (VecSource::new(out), part(0)), (VecSource::new(incoming), part(1)), RATE, until, 0);
        let mut audio = vec![[0.0; 2]; ((2.0 * before + plan.length) * f64::from(RATE)) as usize];
        let n = kalulu_dj::Source::read(&mut mixer, &mut audio);
        audio.truncate(n);
        let review = kalulu_dj::review(&plan, &a, &b, &audio, RATE, before, parts.as_ref());
        Ok((plan, review))
    }

    /// Ascolta un brano per intero e ne tiene l'analisi. Ci mette qualche secondo: va chiamato da un altro thread.
    pub fn analyze(&self, song: Song) -> Result<Arc<Analysis>, String> {
        let id = song.id.clone();
        let shelf = Records { shared: self.shared.clone(), splitter: None, songs: HashMap::from([(id.clone(), song)]), progress: &|_| true, opened: RefCell::default(), parts: RefCell::default(), done: std::cell::Cell::new(0.0) };
        let analysis = shelf.analysis(&id).map_err(|e| e.to_string())?;
        self.act(|c| {
            c.booth.version += 1;
            c.plan();
        });
        Ok(analysis)
    }

    /// Mette i posti `keys` uno dopo l'altro a partire da `from`. Quelli che nel frattempo non ci sono più si saltano.
    pub fn arrange(&self, from: usize, keys: Vec<u64>) {
        self.command(move |c| {
            // Il brano può essere cambiato mentre si decideva: si riordina solo ciò che deve ancora venire.
            let from = c.queue.current_index().map_or(from, |i| from.max(i + 1));
            c.edit(|q| {
                let mut to = from;
                for key in keys {
                    if let Some(at) = q.index_of(key).filter(|at| *at >= to) {
                        q.bring(at, to);
                        to += 1;
                    }
                }
            });
        });
    }

    /// Suona uno spartito in memoria. `songs` sono i brani, per codice. Può durare minuti: va chiamato da un altro thread.
    pub fn render_remix(&self, score: &kalulu_dj::Score, songs: HashMap<String, Song>, progress: &Remixing) -> Result<(Vec<Frame>, Report), ScoreError> {
        let (sender, answer) = channel();
        self.act(move |c| {
            sender.send(c.splitter.clone()).ok();
        });
        let splitter = answer.recv().ok().flatten();
        if score.uses_parts() && splitter.is_none() {
            return Err(ScoreError::Song("separate parts are off: turn on \"Separate voice and music\" in the DJ settings".into()));
        }
        let shelf = Records { shared: self.shared.clone(), splitter, songs, progress, opened: RefCell::default(), parts: RefCell::default(), done: std::cell::Cell::new(0.0) };
        kalulu_dj::render(score, &shelf, RATE)
    }
}

/// I dischi per un remix: li apre, li analizza e li separa solo dove servono.
struct Records<'a> {
    shared: Arc<Shared>,
    splitter: Option<Arc<dyn Splitter>>,
    songs: HashMap<String, Song>,
    progress: &'a Remixing,
    opened: RefCell<HashMap<String, Arc<Opened>>>,
    /// Gli ultimi pezzi separati: lo stesso ritornello torna spesso.
    parts: RefCell<VecDeque<((String, i64, i64), Arc<Parts>)>>,
    done: std::cell::Cell<f64>,
}

impl Records<'_> {
    fn go(&self) -> bool {
        (self.progress)(self.done.get())
    }

    fn open(&self, id: &str) -> Result<Arc<Opened>, ScoreError> {
        if let Some(opened) = self.opened.borrow().get(id) {
            return Ok(opened.clone());
        }
        let song = self.songs.get(id).ok_or_else(|| ScoreError::Song(format!("unknown song {id}")))?;
        let opened = self.shared.library.open(song, &HashSet::new()).map_err(|e| ScoreError::Song(format!("can't open \"{}\": {e}", song.title)))?;
        if opened.is_live() {
            return Err(ScoreError::Song(format!("\"{}\" is a live stream", song.title)));
        }
        let until = Instant::now() + Duration::from_secs(120);
        while !opened.is_complete() {
            if !self.go() {
                return Err(ScoreError::Cancelled);
            }
            if opened.failure().is_some() || Instant::now() > until {
                return Err(ScoreError::Song(format!("can't download \"{}\"", song.title)));
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        self.shared.library.keep(song, &opened);
        let opened = Arc::new(opened);
        self.opened.borrow_mut().insert(id.into(), opened.clone());
        Ok(opened)
    }
}

impl RemixShelf for Records<'_> {
    fn analysis(&self, id: &str) -> Result<Arc<Analysis>, ScoreError> {
        if let Some(known) = self.shared.analysis(id) {
            return Ok(known);
        }
        let opened = self.open(id)?;
        let error = |e: String| ScoreError::Song(e);
        let media = opened.media().map_err(|e| error(e.to_string()))?;
        let samples = crate::decoder::decode_mono(media, ANALYSIS_RATE as u32, || self.go()).map_err(|e| error(e.to_string()))?;
        if !self.go() {
            return Err(ScoreError::Cancelled);
        }
        let analysis = Arc::new(kalulu_dj::analyze(&samples));
        self.shared.library.keep_analysis(id, &analysis);
        self.shared.remember(id, analysis.clone());
        Ok(analysis)
    }

    fn material(&self, id: &str, from: f64, length: f64, parts: bool) -> Result<Material, ScoreError> {
        let opened = self.open(id)?;
        let from = (from * 1000.0).round() / 1000.0;
        let media = opened.media().map_err(|e| ScoreError::Song(e.to_string()))?;
        let mix = split::read(media, RATE, from, length).map_err(|e| ScoreError::Song(e.to_string()))?;
        let Some(splitter) = self.splitter.as_ref().filter(|_| parts) else {
            return Ok(Material { mix, parts: None });
        };
        let key = (id.to_owned(), (from * 1000.0) as i64, (length * 1000.0) as i64);
        if let Some(found) = self.parts.borrow().iter().find(|p| p.0 == key) {
            return Ok(Material { mix, parts: Some(found.1.clone()) });
        }
        let made = split::piece(&**splitter, &opened, from, length, &|| self.go()).map_err(|e| if self.go() { ScoreError::Song(e) } else { ScoreError::Cancelled })?;
        let made = Arc::new(made);
        let mut kept = self.parts.borrow_mut();
        kept.push_back((key, made.clone()));
        // Circa 200 MB in tutto.
        while kept.iter().map(|p| p.1.len()).sum::<usize>() > 270 * RATE as usize && kept.len() > 1 {
            kept.pop_front();
        }
        Ok(Material { mix, parts: Some(made) })
    }

    fn progress(&self, done: f64) -> bool {
        self.done.set(done);
        self.go()
    }
}

impl Core {
    /// Dà alla console le mosse del brano che suona e di quello dopo, quando qualcosa è cambiato.
    pub(super) fn cue_up(&mut self) {
        if self.booth.cues.is_empty() && self.booth.autopilot.is_none() && !self.booth.awake && self.booth.sent.is_empty() && self.booth.stems.is_empty() {
            return;
        }
        let slots: Vec<(u64, String, bool)> = [&self.current, &self.next]
            .into_iter()
            .flatten()
            .filter(|s| s.loaded.is_some())
            .map(|s| (s.deck, s.entry.song.id.clone(), s.loaded.as_ref().is_some_and(|l| l.opened.is_complete())))
            .collect();
        let version = self.booth.version;
        // Il pilota lavora solo dove il brano si sente da solo: tra il passaggio di prima e quello dopo.
        let plan = self.shared.transition.lock().unwrap().clone();
        let entered = self.current.as_ref().map_or(0.0, |s| s.entered);
        let playing = self.current.as_ref().map(|s| s.deck);
        self.booth.sent.retain(|s| slots.iter().any(|x| x.0 == s.0));
        for (deck, id, complete) in slots {
            let analysis = self.shared.analysis(&id);
            let alone = if playing == Some(deck) {
                // Entrato da un passaggio, ci mette un po' a tornare alla sua velocità.
                let settled = if entered > 0.0 { entered + analysis.as_ref().map_or(8.0, |a| (16.0 * a.beat_period()).max(6.0)) } else { 0.0 };
                (settled, plan.as_ref().and_then(|t| t.out_start).unwrap_or(f64::MAX))
            } else {
                (plan.as_ref().map_or(0.0, |t| t.in_end() + t.ramp), f64::MAX)
            };
            let known = (deck, version, analysis.is_some(), [alone.0, alone.1.min(1e6)].map(|s| (s * 10.0) as i64));
            let stems = self.booth.stems.iter().find(|s| s.0 == id).map(|s| s.1.clone());
            let cues = match (self.booth.cues.get(&id), &analysis, self.booth.autopilot) {
                (Some(cues), ..) => cues.clone(),
                (None, Some(a), Some(energy)) => kalulu_dj::direct(a, &Flight { energy, stems: self.splitter.is_some(), from: alone.0, to: alone.1 }),
                _ => Vec::new(),
            };
            if !self.booth.sent.contains(&known) {
                self.booth.sent.retain(|s| s.0 != deck);
                self.booth.sent.push(known);
                let grid = analysis.as_deref().and_then(Grid::of);
                self.shared.engine.set_score(deck, Score { grid, cues: cues.clone(), stems: stems.clone() });
            }
            // Le parti si separano per tempo, solo dove una mossa le tocca.
            if let (Some(grid), true, None) = (analysis.as_deref().and_then(Grid::of), complete, &stems)
                && let Some((from, to)) = span(&cues, grid, analysis.as_ref().map_or(0.0, |a| a.duration))
                && to > self.position_in(deck) + 15.0
            {
                self.split_for_console(&id, from.max(self.position_in(deck)), to);
            }
        }
    }

    fn position_in(&self, deck: u64) -> f64 {
        let playing = self.current.as_ref().is_some_and(|s| s.deck == deck);
        if playing { self.shared.position_ms() as f64 / 1000.0 } else { 0.0 }
    }

    fn split_for_console(&mut self, id: &str, from: f64, to: f64) {
        if self.booth.working.is_some() || self.booth.failed.contains(id) {
            return;
        }
        let Some(splitter) = self.splitter.clone() else {
            *self.shared.stems.lock().unwrap() = Separation::Failed(tr("Separate voice and music is off in the DJ settings").into());
            return;
        };
        let opened = [&self.current, &self.next].into_iter().flatten().find(|s| s.entry.song.id == id).and_then(|s| s.loaded.as_ref()).map(|l| l.opened.clone()).filter(|o| o.is_complete());
        let Some(opened) = opened else { return };
        let (from, length) = (from.max(0.0), (to - from).clamp(1.0, LONGEST));
        self.booth.cancelled = Arc::new(AtomicBool::new(false));
        self.booth.working = Some((id.to_owned(), from, length));
        *self.shared.stems.lock().unwrap() = Separation::Working;
        self.shared.emit(&Event::Dj);
        let (cancelled, id) = (self.booth.cancelled.clone(), id.to_owned());
        let work = move || split::piece(&*splitter, &opened, from, length, &|| !cancelled.load(Relaxed));
        self.background(work, move |c, result| {
            c.booth.working = None;
            *c.shared.stems.lock().unwrap() = match result {
                Ok(parts) => {
                    let from = ((from * 1000.0).round() / 1000.0 * f64::from(RATE)).round() as u64;
                    c.booth.stems.retain(|s| s.0 != id);
                    c.booth.stems.push((id, Stems { parts: Arc::new(parts), from }));
                    if c.booth.stems.len() > KEPT {
                        c.booth.stems.remove(0);
                    }
                    c.booth.version += 1;
                    Separation::Ready
                }
                Err(error) => {
                    c.booth.failed.insert(id);
                    Separation::Failed(error)
                }
            };
            c.shared.emit(&Event::Dj);
        });
    }
}

/// Il pezzo di brano in cui una mossa tocca le parti, in secondi.
fn span(cues: &[Beat], grid: Grid, duration: f64) -> Option<(f64, f64)> {
    let at = |c: &Beat| match c.when {
        When::At(bar) => Some(grid.seconds((bar - 1.0) * 4.0)),
        _ => None,
    };
    let from = cues.iter().filter(|c| c.uses_parts()).filter_map(at).fold(f64::MAX, f64::min);
    if from == f64::MAX {
        return None;
    }
    // Finiscono quando tutte le parti tornano al loro posto.
    let last = cues.iter().filter(|c| c.uses_parts() || matches!(c.action, Move::Reset { .. })).filter(|c| at(c).is_some_and(|t| t >= from)).max_by(|a, b| at(a).partial_cmp(&at(b)).expect("sono numeri"))?;
    let back = match last.action {
        Move::Reset { beats } => Some(beats),
        Move::Turn { knob, to, beats } if knob.is_part() && (to - Knob::rest(knob)).abs() < 1e-3 => Some(beats),
        _ => None,
    };
    let to = back.map_or(duration, |beats| at(last).expect("filtrato") + beats * grid.period + 1.0);
    Some(((from - 1.0).max(0.0), to.min(duration)))
}

/// Salva l'audio come WAV a 16 bit.
pub fn write_wav(path: &std::path::Path, frames: &[Frame]) -> std::io::Result<()> {
    let part = path.with_extension("parte");
    let done = write_part(&part, frames).and_then(|()| std::fs::rename(&part, path));
    if done.is_err() {
        // Col disco pieno non deve restare un pezzo a metà.
        std::fs::remove_file(&part).ok();
    }
    done
}

fn write_part(part: &std::path::Path, frames: &[Frame]) -> std::io::Result<()> {
    use std::io::Write;
    let size = u32::try_from(frames.len() * 4).map_err(std::io::Error::other)?;
    let mut out = std::io::BufWriter::new(std::fs::File::create(part)?);
    out.write_all(b"RIFF")?;
    out.write_all(&(size + 36).to_le_bytes())?;
    out.write_all(b"WAVEfmt ")?;
    out.write_all(&16u32.to_le_bytes())?;
    out.write_all(&1u16.to_le_bytes())?;
    out.write_all(&2u16.to_le_bytes())?;
    out.write_all(&RATE.to_le_bytes())?;
    out.write_all(&(RATE * 4).to_le_bytes())?;
    out.write_all(&4u16.to_le_bytes())?;
    out.write_all(&16u16.to_le_bytes())?;
    out.write_all(b"data")?;
    out.write_all(&size.to_le_bytes())?;
    for f in frames {
        for v in f {
            out.write_all(&((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())?;
        }
    }
    out.into_inner().map_err(|e| e.into_error())?.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_split_only_where_they_are_touched() {
        let grid = Grid { first: 0.0, period: 0.5 };
        let cue = |bar: f64, action| Beat { when: When::At(bar), action };
        let mute = |to: f64| Move::Turn { knob: Knob::Voice, to, beats: 0.0 };
        assert_eq!(span(&[cue(9.0, Move::Brake { beats: 4.0 })], grid, 200.0), None);
        let some = [cue(9.0, mute(0.0)), cue(17.0, mute(1.0)), cue(30.0, Move::Brake { beats: 4.0 })];
        assert_eq!(span(&some, grid, 200.0), Some((15.0, 33.0)));
        assert_eq!(span(&some[..1], grid, 200.0), Some((15.0, 200.0)));
        assert_eq!(span(&[some[0].clone(), cue(11.0, Move::Reset { beats: 2.0 })], grid, 200.0), Some((15.0, 22.0)));
    }

    #[test]
    fn a_wav_comes_back_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prova.wav");
        let frames: Vec<Frame> = (0..RATE as usize).map(|i| [(i as f32 * 0.05).sin() * 0.5, -0.25]).collect();
        write_wav(&path, &frames).unwrap();
        let back = split::read(Box::new(std::fs::File::open(&path).unwrap()), RATE, 0.0, 1.0).unwrap();
        assert_eq!(back.len(), frames.len());
        assert!(back.iter().zip(&frames).all(|(a, b)| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3));
    }
}
