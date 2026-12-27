//! Un ascolto solo per due modi di riconoscere un brano: l'impronta, che conosce proprio quella
//! registrazione, e la melodia, che capisce anche chi canticchia. L'impronta prova presto e più volte; se
//! trova vince e ferma tutto, altrimenti parla la melodia.

use kalulu_hum::{Hit, Session};
use kalulu_services::Recognized;
use kalulu_services::recognize::{RATE, same_song, same_title};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

/// Quanto si ascolta al massimo.
pub const LISTEN: Duration = kalulu_hum::LISTEN;
/// Dopo quanti secondi prova l'impronta.
const TRIES: [usize; 3] = [4, 8, 12];
/// Quanto si aspetta l'ultima risposta dell'impronta, finito di ascoltare.
const PATIENCE: Duration = Duration::from_secs(8);
/// Da qui in su la melodia è sicura da sola. Le percentuali vere sono basse: parlando si arriva all'8%, e un
/// brano canticchiato bene sta spesso sotto al 30%.
const SURE: u8 = 25;
/// Da qui in su lo è se anche il secondo brano ha lo stesso titolo: chi sbaglia trova titoli tutti diversi.
const AGREED: u8 = 12;

const _: () = assert!(RATE == kalulu_hum::RATE);

#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// La registrazione, e gli altri brani a cui somiglia se la melodia aveva già risposto.
    Song(Box<Recognized>, Vec<Hit>),
    /// Il primo è quello giusto, con ogni probabilità.
    Tune(Vec<Hit>),
    /// Forse è uno di questi.
    Perhaps(Vec<Hit>),
    Unknown,
    /// Nessuno dei due servizi ha risposto.
    Unreachable(String),
}

/// Chi riconosce la melodia mentre l'audio arriva.
pub trait Tune {
    fn send(&mut self, part: &[i16]);
    /// Ha già risposto: `wait` non fa aspettare.
    fn answered(&self) -> bool;
    fn wait(self) -> Result<Vec<Hit>, String>;
}

impl Tune for Session {
    fn send(&mut self, part: &[i16]) {
        Session::send(self, part);
    }
    fn answered(&self) -> bool {
        Session::answered(self)
    }
    fn wait(self) -> Result<Vec<Hit>, String> {
        Session::wait(self).map_err(|e| e.to_string())
    }
}

type Print = Result<Option<Recognized>, String>;

/// Ascolta e dice che cos'è. `hear` consegna l'audio a [`RATE`] finché gli si risponde vero; `keep` riceve
/// l'intensità e può fermare tutto: allora il risultato è `None`. `quiet` avvisa che non si ascolta più.
pub fn listen<E>(
    hear: impl FnOnce(&mut dyn FnMut(&[i16], f32) -> bool) -> Result<bool, E>,
    identify: impl Fn(&[i16]) -> Print + Send + 'static,
    mut tune: Option<impl Tune>,
    mut keep: impl FnMut(f32) -> bool,
    quiet: impl FnOnce(),
) -> Result<Option<Heard>, E> {
    let (pieces, asked) = channel::<Vec<i16>>();
    let (tell, prints) = channel::<Print>();
    std::thread::spawn(move || {
        while let Ok(mut piece) = asked.recv() {
            // Rimasto indietro, salta al pezzo più lungo.
            while let Ok(longer) = asked.try_recv() {
                piece = longer;
            }
            let print = identify(&piece);
            let done = matches!(print, Ok(Some(_)));
            if tell.send(print).is_err() || done {
                return;
            }
        }
    });
    let mut pieces = Some(pieces);
    let mut audio: Vec<i16> = Vec::with_capacity(TRIES[2] * RATE as usize);
    let mut tries = TRIES.iter().map(|s| s * RATE as usize).peekable();
    let (mut print, mut waiting, mut stopped): (Print, _, _) = (Ok(None), true, false);
    hear(&mut |part, loud| {
        if !keep(loud) {
            stopped = true;
            return false;
        }
        if let Some(tune) = &mut tune {
            tune.send(part);
        }
        if let Some(to) = &pieces {
            audio.extend(part);
            if let Some(size) = tries.next_if(|size| audio.len() >= *size) {
                to.send(audio[..size].to_vec()).ok();
            }
            if tries.peek().is_none() {
                // Non ci sono altri pezzi: chi li legge finisce da solo.
                pieces = None;
            }
        }
        loop {
            match prints.try_recv() {
                Ok(told) => print = told,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => {
                    waiting = false;
                    break;
                }
            }
        }
        !matches!(print, Ok(Some(_))) && (waiting || tune.as_ref().is_some_and(|t| !t.answered()))
    })?;
    if stopped || !keep(0.0) {
        return Ok(None);
    }
    if !matches!(print, Ok(Some(_))) {
        quiet();
        drop(pieces);
        while waiting && !matches!(print, Ok(Some(_))) {
            match prints.recv_timeout(PATIENCE) {
                Ok(told) => print = told,
                Err(RecvTimeoutError::Disconnected) => waiting = false,
                Err(RecvTimeoutError::Timeout) => {
                    waiting = false;
                    if print == Ok(None) {
                        print = Err("no answer in time".into());
                    }
                }
            }
        }
    }
    // Trovata l'impronta la melodia si guarda solo se è già pronta: eliminarla chiude la connessione.
    let found = matches!(print, Ok(Some(_)));
    let tune = tune.filter(|t| !found || t.answered()).map(Tune::wait);
    Ok(keep(0.0).then(|| judge(print, tune)))
}

fn certain(hits: &[Hit]) -> bool {
    match hits {
        [] => false,
        [first, rest @ ..] => first.sure.is_none_or(|sure| {
            sure >= SURE || (sure >= AGREED && rest.first().is_some_and(|h| same_title(&h.title, &first.title)))
        }),
    }
}

fn judge(print: Print, tune: Option<Result<Vec<Hit>, String>>) -> Heard {
    match (print, tune) {
        (Ok(Some(found)), tune) => {
            let mut others = tune.and_then(Result::ok).unwrap_or_default();
            // Accanto a una registrazione riconosciuta si mette solo una melodia sicura, non le vaghe somiglianze.
            if !certain(&others) || same_song(&others[0].title, &others[0].artist, &found) {
                others.clear();
            }
            Heard::Song(Box::new(found), others)
        }
        (_, Some(Ok(hits))) if certain(&hits) => Heard::Tune(hits),
        (_, Some(Ok(hits))) if !hits.is_empty() => Heard::Perhaps(hits),
        (Err(why), None) => Heard::Unreachable(why),
        (Err(print), Some(Err(tune))) => Heard::Unreachable(format!("{print}; {tune}")),
        _ => Heard::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn hit(title: &str, sure: impl Into<Option<u8>>) -> Hit {
        Hit { id: title.into(), title: title.into(), artist: "Milva".into(), album: String::new(), sure: sure.into() }
    }

    fn song(title: &str) -> Recognized {
        Recognized { title: title.into(), artist: "Milva".into(), ..Default::default() }
    }

    /// Risponde dopo tanti secondi di audio.
    struct Hummed {
        after: usize,
        got: usize,
        answer: Result<Vec<Hit>, String>,
    }

    impl Tune for Hummed {
        fn send(&mut self, part: &[i16]) {
            self.got += part.len();
        }
        fn answered(&self) -> bool {
            self.got >= self.after * RATE as usize
        }
        fn wait(self) -> Result<Vec<Hit>, String> {
            self.answer
        }
    }

    /// L'ascolto con un microfono finto, a decimi di secondo. Dice anche quanti secondi ha ascoltato e
    /// quanto erano lunghi i pezzi chiesti all'impronta.
    fn run(print: impl Fn(usize) -> Print + Send + 'static, tune: Option<Hummed>, stop: Option<usize>) -> (Option<Heard>, f32, Vec<usize>) {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        let (mut parts, mut kept) = (0, 0);
        let heard = listen(
            |give| {
                for _ in 0..LISTEN.as_secs() * 10 {
                    parts += 1;
                    if !give(&[0; RATE as usize / 10], 0.5) {
                        return Ok::<_, ()>(false);
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                Ok(true)
            },
            move |audio| {
                let secs = audio.len() / RATE as usize;
                seen.lock().unwrap().push(secs);
                print(secs)
            },
            tune,
            |_| {
                kept += 1;
                stop.is_none_or(|s| kept < s * 10)
            },
            || {},
        );
        let asked = asked.lock().unwrap().clone();
        (heard.unwrap(), parts as f32 / 10.0, asked)
    }

    fn hummed(after: usize, answer: Result<Vec<Hit>, String>) -> Option<Hummed> {
        Some(Hummed { after, got: 0, answer })
    }

    #[test]
    fn a_recording_found_early_ends_everything() {
        let (heard, secs, asked) = run(|_| Ok(Some(song("Bella ciao"))), hummed(10, Ok(vec![hit("Altra", 90)])), None);
        assert_eq!(heard, Some(Heard::Song(Box::new(song("Bella ciao")), vec![])));
        assert!((4.0..6.0).contains(&secs), "{secs}");
        assert_eq!(asked, [4]);
    }

    #[test]
    fn the_recording_wins_even_if_the_tune_answers_first() {
        let late = |secs| Ok((secs == 12).then(|| song("Bella ciao")));
        let (heard, secs, asked) = run(late, hummed(5, Ok(vec![hit("Fischia il vento", 40), hit("Boh", 3)])), None);
        assert_eq!(heard, Some(Heard::Song(Box::new(song("Bella ciao")), vec![hit("Fischia il vento", 40), hit("Boh", 3)])));
        assert!((12.0..14.0).contains(&secs), "{secs}");
        assert_eq!(asked, [4, 8, 12]);
    }

    #[test]
    fn a_hummed_tune_waits_for_the_last_try_and_no_more() {
        let (heard, secs, _) = run(|_| Ok(None), hummed(9, Ok(vec![hit("Bella ciao", 60)])), None);
        assert_eq!(heard, Some(Heard::Tune(vec![hit("Bella ciao", 60)])));
        assert!((12.0..14.0).contains(&secs), "{secs}");
        let (heard, secs, _) = run(|_| Ok(None), hummed(16, Ok(vec![hit("Bella ciao", SURE - 1)])), None);
        assert_eq!(heard, Some(Heard::Perhaps(vec![hit("Bella ciao", SURE - 1)])));
        assert!((16.0..17.0).contains(&secs), "{secs}");
    }

    #[test]
    fn when_a_tune_can_be_trusted() {
        assert!(certain(&[hit("a", None)]) && certain(&[hit("a", SURE), hit("b", 5)]));
        assert!(certain(&[hit("Can't Help Falling In Love", 18), hit("Can't Help Falling in Love (Live)", 15)]));
        assert!(!certain(&[hit("a", 18), hit("b", 15), hit("a", 14)]) && !certain(&[hit("a", 9), hit("a", 9)]) && !certain(&[]));
        // La stessa canzone detta da tutti e due non si ripete.
        assert_eq!(judge(Ok(Some(song("Bella ciao"))), Some(Ok(vec![hit("Bella ciao (Live)", 60)]))), Heard::Song(Box::new(song("Bella ciao")), vec![]));
        assert_eq!(judge(Ok(Some(song("Bella ciao"))), Some(Ok(vec![hit("Boh", 8)]))), Heard::Song(Box::new(song("Bella ciao")), vec![]));
    }

    #[test]
    fn a_recording_known_by_the_other_service_is_trusted_too() {
        let (heard, secs, _) = run(|_| Ok(None), hummed(6, Ok(vec![hit("a", None)])), None);
        assert_eq!(heard, Some(Heard::Tune(vec![hit("a", None)])));
        assert!((12.0..14.0).contains(&secs), "{secs}");
    }

    #[test]
    fn one_service_is_enough() {
        let down = || Err::<Vec<Hit>, _>("giù".to_string());
        assert_eq!(run(|_| Err("giù".into()), hummed(9, Ok(vec![hit("a", 60)])), None).0, Some(Heard::Tune(vec![hit("a", 60)])));
        assert_eq!(run(|_| Ok(Some(song("a"))), hummed(1, down()), None).0, Some(Heard::Song(Box::new(song("a")), vec![])));
        assert_eq!(run(|_| Ok(None), hummed(1, down()), None).0, Some(Heard::Unknown));
        assert_eq!(run(|_| Ok(None), hummed(30, Ok(vec![])), None).0, Some(Heard::Unknown));
        assert_eq!(run(|_| Err("no".into()), hummed(1, down()), None).0, Some(Heard::Unreachable("no; giù".into())));
        // Dal computer si ascolta la registrazione vera: basta l'impronta.
        assert_eq!(run(|_| Ok(None), None, None).0, Some(Heard::Unknown));
    }

    #[test]
    fn a_failed_first_try_is_forgotten() {
        let (heard, _, asked) = run(|secs| if secs < 8 { Err("no".into()) } else { Ok(Some(song("a"))) }, hummed(20, Ok(vec![])), None);
        assert_eq!((heard, asked), (Some(Heard::Song(Box::new(song("a")), vec![])), vec![4, 8]));
    }

    #[test]
    fn stopping_gives_nothing() {
        let (heard, secs, _) = run(|_| Ok(None), hummed(9, Ok(vec![hit("a", 60)])), Some(3));
        assert_eq!((heard, secs), (None, 3.0));
    }
}
