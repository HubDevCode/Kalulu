//! I conti dell'anno: da un elenco di ascolti a ciò che c'è da raccontare. Qui non si inventa niente: ciò
//! che i dati non dicono resta vuoto e la sua scheda non c'è.

use std::collections::{HashMap, HashSet};

pub const MONTHS: [&str; 12] = ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"];

/// Con meno ascolti di così non si può dire che tipo di ascoltatore si è.
const PERSONA_PLAYS: usize = 40;
/// Un ritorno: tanti giorni senza sentirlo e almeno tanti ascolti dopo.
const AWAY_DAYS: u16 = 45;
const BACK_PLAYS: u32 = 5;

#[derive(Debug, Clone, Default)]
pub struct Track {
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub cover: Option<String>,
    /// Può fare da colonna sonora.
    pub playable: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Play {
    pub track: usize,
    /// Giorno dell'anno, da 0.
    pub day: u16,
    pub hour: Option<u8>,
    pub ms: u32,
}

/// Ciò che si sa dell'anno, in ordine di tempo.
#[derive(Debug, Clone, Default)]
pub struct Diary {
    pub year: i32,
    /// L'ultimo giorno da contare.
    pub today: u16,
    pub tracks: Vec<Track>,
    pub plays: Vec<Play>,
    pub knows_before: bool,
    pub old_tracks: HashSet<usize>,
    /// Nomi minuscoli.
    pub old_artists: HashSet<String>,
    /// Età dei gusti, anno medio e decennio.
    pub age: Option<Age>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Age {
    pub age: i32,
    pub average: i32,
    pub decade: i32,
}

/// Una riga di classifica.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Named {
    pub name: String,
    /// L'artista, per brani e album.
    pub by: String,
    pub cover: Option<String>,
    pub plays: u32,
    pub ms: u64,
    /// Il brano da far sentire, per posto nel diario.
    pub track: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Runner {
    pub name: String,
    pub cover: Option<String>,
    /// Quanto aveva alla fine di ogni mese.
    pub sums: [f32; 12],
}

/// Il brano preferito visto da vicino.
#[derive(Debug, Clone, PartialEq)]
pub struct Best {
    pub first: u16,
    /// Il giorno in cui l'ha sentito di più.
    pub day: u16,
    pub times: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fresh {
    pub artists: u32,
    pub tracks: u32,
    /// Quello nuovo che ha conquistato di più.
    pub best: Named,
    /// Le copertine dei nuovi, dal più sentito.
    pub covers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Back {
    pub artist: Named,
    pub away: u16,
    pub day: u16,
    pub plays: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Moon,
    Dawn,
    Explorer,
    Heart,
    Loop,
    Marathon,
    Weekend,
    Records,
}

impl Kind {
    pub const ALL: [Self; 8] = [Self::Moon, Self::Dawn, Self::Explorer, Self::Heart, Self::Loop, Self::Marathon, Self::Weekend, Self::Records];

    pub fn name(self) -> &'static str {
        match self {
            Self::Moon => "Coniglio della Luna",
            Self::Dawn => "Coniglio dell'Alba",
            Self::Explorer => "Coniglio Esploratore",
            Self::Heart => "Coniglio Innamorato",
            Self::Loop => "Coniglio in Loop",
            Self::Marathon => "Coniglio Maratoneta",
            Self::Weekend => "Coniglio del Sabato",
            Self::Records => "Coniglio dei Dischi",
        }
    }

    pub fn motto(self) -> &'static str {
        match self {
            Self::Moon => "Quando gli altri dormono, tu alzi il volume",
            Self::Dawn => "La giornata comincia quando parte la musica",
            Self::Explorer => "Sempre una tana nuova da scoprire",
            Self::Heart => "Quando trovi qualcuno, non lo lasci più",
            Self::Loop => "Ancora una volta. E poi un'altra",
            Self::Marathon => "Un giorno senza musica? Quasi mai",
            Self::Weekend => "La settimana è solo il conto alla rovescia",
            Self::Records => "I dischi si ascoltano interi",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Persona {
    pub kind: Kind,
    /// Il numero che l'ha deciso, in parole.
    pub why: String,
    /// Cinque misure vere, da 0 a 1.
    pub traits: [(&'static str, f32); 5],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Quiz {
    /// Quattro posti in [`Tale::songs`].
    pub options: [usize; 4],
    pub right: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Tale {
    pub year: i32,
    pub today: u16,
    pub minutes: u64,
    pub plays: u32,
    pub track_count: u32,
    pub artist_count: u32,
    pub album_count: u32,
    pub songs: Vec<Named>,
    pub artists: Vec<Named>,
    pub albums: Vec<Named>,
    pub best: Option<Best>,
    pub first: Option<(Named, u16)>,
    /// I mesi della corsa, primo e ultimo compresi.
    pub months: (usize, usize),
    pub race: Vec<Runner>,
    pub days: Vec<u16>,
    pub record: Option<(u16, u16)>,
    /// Primo e ultimo giorno.
    pub streak: Option<(u16, u16)>,
    pub hours: [u32; 24],
    pub fresh: Option<Fresh>,
    pub back: Option<Back>,
    pub age: Option<Age>,
    pub persona: Option<Persona>,
    pub quiz: Option<Quiz>,
}

pub fn leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// Mese da 0 e giorno del mese da 1.
pub fn month_day(year: i32, day: u16) -> (usize, u16) {
    let long = [31, if leap(year) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut left = day;
    for (i, n) in long.into_iter().enumerate() {
        if left < n {
            return (i, left + 1);
        }
        left -= n;
    }
    (11, 31)
}

pub fn day_of(year: i32, month: u32, day: u32) -> u16 {
    (0..366).find(|d| month_day(year, *d) == (month as usize - 1, day as u16)).unwrap_or(0)
}

/// Da 0, lunedì.
pub fn weekday(year: i32, day: u16) -> usize {
    let y = i64::from(year) - 1;
    ((y * 365 + y / 4 - y / 100 + y / 400 + i64::from(day)) % 7) as usize
}

fn low(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// `12.480`, come si scrive in italiano.
pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

fn percent(part: f32) -> u32 {
    (part * 100.0).round() as u32
}

#[derive(Default)]
struct Sum {
    name: Named,
    days: Vec<u16>,
    /// Di chi è la copertina: del brano più sentito.
    best: (u64, u32),
}

/// Somma gli ascolti per una chiave e mette in fila: prima il tempo, poi gli ascolti, poi il nome.
fn rank(diary: &Diary, keys: impl Fn(&Track) -> Vec<(String, String, String)>, weights: &HashMap<usize, (u64, u32)>) -> Vec<Sum> {
    let mut all: HashMap<String, Sum> = HashMap::new();
    for play in &diary.plays {
        let track = &diary.tracks[play.track];
        let mut seen = HashSet::new();
        for (key, name, by) in keys(track) {
            if !seen.insert(key.clone()) {
                continue;
            }
            let sum = all.entry(key).or_insert_with(|| Sum { name: Named { name, by, track: play.track, ..Default::default() }, ..Default::default() });
            sum.name.plays += 1;
            sum.name.ms += u64::from(play.ms);
            sum.days.push(play.day);
            let weight = weights[&play.track];
            if sum.name.cover.is_none() || (weight > sum.best && track.cover.is_some()) {
                sum.name.cover.clone_from(&track.cover);
                sum.best = weight;
            }
            if track.playable && (!diary.tracks[sum.name.track].playable || weight > weights[&sum.name.track]) {
                sum.name.track = play.track;
            }
        }
    }
    let mut all: Vec<Sum> = all.into_values().collect();
    all.sort_by(|a, b| (b.name.ms, b.name.plays).cmp(&(a.name.ms, a.name.plays)).then_with(|| a.name.name.cmp(&b.name.name)));
    all
}

fn streak(days: &[u16]) -> Option<(u16, u16)> {
    let mut best: Option<(usize, usize)> = None;
    let mut from = None;
    for (i, n) in days.iter().enumerate() {
        if *n == 0 {
            from = None;
            continue;
        }
        let start = *from.get_or_insert(i);
        if best.is_none_or(|(a, b)| i - start > b - a) {
            best = Some((start, i));
        }
    }
    best.map(|(a, b)| (a as u16, b as u16))
}

/// I primi della classifica finale, mese per mese.
fn race(diary: &Diary, artists: &[Sum]) -> Vec<Runner> {
    // Chi arriva da altri servizi non ha la durata: se manca a tutti si contano gli ascolti.
    let timed = artists.iter().take(5).any(|a| a.name.ms > 0);
    artists
        .iter()
        .take(5)
        .map(|a| {
            let key = low(&a.name.name);
            let mut sums = [0.0f32; 12];
            for play in &diary.plays {
                if diary.tracks[play.track].artists.iter().any(|n| low(n) == key) {
                    sums[month_day(diary.year, play.day).0] += if timed { play.ms as f32 / 60_000.0 } else { 1.0 };
                }
            }
            for i in 1..12 {
                sums[i] += sums[i - 1];
            }
            Runner { name: a.name.name.clone(), cover: a.name.cover.clone(), sums }
        })
        .collect()
}

fn persona(diary: &Diary, tale: &Tale, artists: &[Sum]) -> Option<Persona> {
    let count = diary.plays.len();
    if count < PERSONA_PLAYS || tale.artist_count < 3 {
        return None;
    }
    let timed: u32 = tale.hours.iter().sum();
    let share = |from: usize, to: usize| {
        let sum: u32 = (from..to).map(|h| tale.hours[h % 24]).sum();
        if timed == 0 { 0.0 } else { sum as f32 / timed as f32 }
    };
    let (night, dawn) = (share(22, 29), share(5, 10));
    let whole: u64 = diary.plays.iter().map(|p| u64::from(p.ms)).sum();
    let of = |named: &Named| if whole > 0 { named.ms as f32 / whole as f32 } else { named.plays as f32 / count as f32 };
    let one = artists.first().map_or(0.0, |a| of(&a.name));
    let five: f32 = artists.iter().take(5).map(|a| of(&a.name)).sum::<f32>().min(1.0);
    let again = 1.0 - tale.track_count as f32 / count as f32;
    let first_day = diary.plays.first().map_or(0, |p| p.day);
    let lived = f32::from(diary.today - first_day.min(diary.today) + 1);
    let active = tale.days.iter().filter(|d| **d > 0).count() as f32;
    let steady = active / lived;
    let variety = (tale.artist_count as f32 / count as f32).min(1.0);
    let weekend = diary.plays.iter().filter(|p| weekday(diary.year, p.day) >= 5).count() as f32 / count as f32;
    // Un brano dopo l'altro dello stesso disco.
    let same = diary.plays.windows(2).filter(|w| {
        let (a, b) = (&diary.tracks[w[0].track], &diary.tracks[w[1].track]);
        w[0].track != w[1].track && a.album.is_some() && a.album == b.album && a.artists.first() == b.artists.first()
    });
    let records = same.count() as f32 / count as f32;
    let average = count as f32 / tale.track_count.max(1) as f32;
    // Quanto ognuna supera ciò che farebbe chiunque: vince la più marcata.
    let score = |value: f32, usual: f32, strong: f32| (value - usual) / (strong - usual);
    let scores = [
        (Kind::Moon, score(night, 0.24, 0.5), format!("Il {}% dei tuoi ascolti è tra le 22 e le 5", percent(night))),
        (Kind::Dawn, score(dawn, 0.2, 0.42), format!("Il {}% dei tuoi ascolti è tra le 5 e le 10", percent(dawn))),
        (Kind::Explorer, score(variety, 0.2, 0.55), format!("{} artisti diversi in {} ascolti", thousands(tale.artist_count.into()), thousands(count as u64))),
        (Kind::Heart, score(one, 0.14, 0.4), format!("{} si è preso il {}% del tuo tempo", artists.first().map_or("", |a| &a.name.name), percent(one))),
        (Kind::Loop, score(average, 3.0, 12.0), format!("Ogni brano, in media, {} volte", format!("{average:.1}").replace('.', ","))),
        (Kind::Marathon, if lived >= 21.0 { score(steady, 0.6, 0.95) } else { 0.0 }, format!("Musica in {} giorni su {}", active as u32, lived as u32)),
        (Kind::Weekend, score(weekend, 0.33, 0.6), format!("Il {}% dei tuoi ascolti è di sabato o domenica", percent(weekend))),
        (Kind::Records, score(records, 0.2, 0.6), format!("Il {}% delle volte resti sullo stesso disco", percent(records))),
    ];
    let (kind, _, why) = scores.into_iter().reduce(|a, b| if b.1 > a.1 { b } else { a })?;
    let traits = [("Notte", night), ("Varietà", variety), ("Fedeltà", five), ("Ripetizione", again), ("Costanza", steady.min(1.0))];
    Some(Persona { kind, why, traits })
}

/// Quattro brani tra i primi, quello giusto in un posto che cambia da persona a persona.
fn quiz(songs: &[Named], plays: u32, year: i32) -> Option<Quiz> {
    let first = songs.first()?;
    let others: Vec<usize> = (1..songs.len().min(8)).filter(|i| songs[*i].name != first.name && (songs[*i].ms, songs[*i].plays) < (first.ms, first.plays)).collect();
    if others.len() < 3 {
        return None;
    }
    let seed = plays.wrapping_mul(31).wrapping_add(year as u32) as usize;
    let right = seed % 4;
    let mut rest = (0..3).map(|i| others[(seed / 4 + i) % others.len()]);
    let options = std::array::from_fn(|i| if i == right { 0 } else { rest.next().unwrap_or(1) });
    Some(Quiz { options, right })
}

impl Tale {
    /// `None` se quell'anno non c'è neanche un ascolto.
    pub fn new(diary: &Diary) -> Option<Self> {
        let last = diary.plays.last()?;
        let mut weights: HashMap<usize, (u64, u32)> = HashMap::new();
        for play in &diary.plays {
            let one = weights.entry(play.track).or_default();
            *one = (one.0 + u64::from(play.ms), one.1 + 1);
        }
        let lead = |t: &Track| t.artists.first().cloned().unwrap_or_default();
        let songs = rank(diary, |t| vec![(format!("{}\u{1f}{}", low(&t.title), low(&lead(t))), t.title.clone(), t.artists.join(", "))], &weights);
        let artists = rank(diary, |t| t.artists.iter().filter(|a| !a.trim().is_empty()).map(|a| (low(a), a.clone(), String::new())).collect(), &weights);
        let albums = rank(
            diary,
            |t| t.album.iter().filter(|a| !a.trim().is_empty()).map(|a| (format!("{}\u{1f}{}", low(a), low(&lead(t))), a.clone(), lead(t))).collect(),
            &weights,
        );
        let mut tale = Tale {
            year: diary.year,
            today: diary.today,
            minutes: diary.plays.iter().map(|p| u64::from(p.ms)).sum::<u64>() / 60_000,
            plays: diary.plays.len() as u32,
            track_count: songs.len() as u32,
            artist_count: artists.len() as u32,
            album_count: albums.len() as u32,
            days: vec![0; if leap(diary.year) { 366 } else { 365 }],
            age: diary.age,
            ..Default::default()
        };
        for play in &diary.plays {
            if let Some(day) = tale.days.get_mut(usize::from(play.day)) {
                *day += 1;
            }
            if let Some(hour) = play.hour {
                tale.hours[usize::from(hour) % 24] += 1;
            }
        }
        // A parità vince il primo giorno.
        tale.record = tale.days.iter().enumerate().rev().max_by_key(|d| d.1).map(|(d, n)| (d as u16, *n)).filter(|r| r.1 > 0);
        tale.streak = streak(&tale.days);
        tale.months = (month_day(diary.year, diary.plays[0].day).0, month_day(diary.year, last.day).0);
        tale.race = race(diary, &artists);
        tale.best = songs.first().map(|top| {
            let mut counts: HashMap<u16, u32> = HashMap::new();
            top.days.iter().for_each(|d| *counts.entry(*d).or_default() += 1);
            let (day, times) = counts.into_iter().max_by_key(|(d, n)| (*n, std::cmp::Reverse(*d))).unwrap_or_default();
            Best { first: top.days[0], day, times }
        });
        let opening = &diary.tracks[diary.plays[0].track];
        tale.first = Some((
            Named { name: opening.title.clone(), by: opening.artists.join(", "), cover: opening.cover.clone(), track: diary.plays[0].track, plays: 1, ms: 0 },
            diary.plays[0].day,
        ));
        if diary.knows_before {
            let new: Vec<&Sum> = artists.iter().filter(|a| !diary.old_artists.contains(&low(&a.name.name))).collect();
            let tracks = diary.plays.iter().map(|p| p.track).filter(|t| !diary.old_tracks.contains(t)).collect::<HashSet<_>>().len();
            tale.fresh = new.first().map(|best| Fresh { artists: new.len() as u32, tracks: tracks as u32, best: best.name.clone(), covers: new.iter().filter_map(|a| a.name.cover.clone()).take(40).collect() });
        }
        tale.back = artists
            .iter()
            .filter_map(|a| {
                let (at, gap) = a.days.windows(2).enumerate().map(|(i, w)| (i + 1, w[1] - w[0])).max_by_key(|g| g.1)?;
                let plays = (a.days.len() - at) as u32;
                (gap >= AWAY_DAYS && plays >= BACK_PLAYS && at as u32 >= 3).then(|| Back { artist: a.name.clone(), away: gap, day: a.days[at], plays })
            })
            .max_by_key(|b| u32::from(b.away) * b.plays.min(40));
        tale.persona = persona(diary, &tale, &artists);
        let names = |all: Vec<Sum>, n: usize| all.into_iter().take(n).map(|s| s.name).collect::<Vec<_>>();
        tale.songs = names(songs, 10);
        tale.artists = names(artists, 40);
        tale.albums = names(albums, 7);
        tale.quiz = quiz(&tale.songs, tale.plays, tale.year);
        Some(tale)
    }

    /// `24 dicembre`.
    pub fn date(&self, day: u16) -> String {
        let (month, day) = month_day(self.year, day);
        format!("{day} {}", MONTHS[month])
    }

    /// Col suo articolo: `l'8 marzo`, `il 24 dicembre`.
    pub fn the_date(&self, day: u16) -> String {
        let n = month_day(self.year, day).1;
        format!("{}{}", if matches!(n, 8 | 11) { "l'" } else { "il " }, self.date(day))
    }

    /// Le copertine da avere, le più importanti davanti.
    pub fn covers(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        let first = self.first.iter().map(|f| &f.0);
        let rest = self.fresh.iter().map(|f| &f.best).chain(self.back.iter().map(|b| &b.artist));
        let all = self.songs.iter().take(1).chain(self.artists.iter().take(1)).chain(&self.albums).chain(&self.songs).chain(first).chain(rest).chain(&self.artists);
        let new = self.fresh.iter().flat_map(|f| f.covers.iter().cloned());
        all.filter_map(|n| n.cover.clone()).chain(new).filter(|c| seen.insert(c.clone())).take(60).collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn track(title: &str, artist: &str, album: &str) -> Track {
        Track { title: title.into(), artists: vec![artist.into()], album: Some(album.into()), cover: Some(format!("c:{title}")), playable: true }
    }

    fn play(track: usize, day: u16, hour: u8) -> Play {
        Play { track, day, hour: Some(hour), ms: 180_000 }
    }

    fn diary(plays: Vec<Play>) -> Diary {
        let tracks = (0..12).map(|i| track(&format!("Brano {i}"), &format!("Artista {}", i / 2), &format!("Disco {}", i / 3))).collect();
        Diary { year: 2026, today: 358, tracks, plays, ..Default::default() }
    }

    #[test]
    fn an_empty_year_has_no_tale_and_one_song_is_enough_for_a_short_one() {
        assert!(Tale::new(&diary(Vec::new())).is_none());
        let tale = Tale::new(&diary(vec![play(3, 40, 23)])).unwrap();
        assert_eq!((tale.minutes, tale.plays, tale.songs.len()), (3, 1, 1));
        assert!(tale.persona.is_none() && tale.quiz.is_none() && tale.fresh.is_none() && tale.back.is_none());
        assert_eq!((tale.record, tale.streak), (Some((40, 1)), Some((40, 40))));
        assert_eq!(tale.the_date(40), "il 10 febbraio");
    }

    #[test]
    fn days_months_and_weekdays_match_the_calendar() {
        assert_eq!((month_day(2026, 0), month_day(2026, 358), month_day(2028, 59)), ((0, 1), (11, 25), (1, 29)));
        assert_eq!(day_of(2026, 12, 25), 358);
        // Il primo gennaio 2026 era giovedì, il primo gennaio 2024 lunedì.
        assert_eq!((weekday(2026, 0), weekday(2024, 0), weekday(2026, 358)), (3, 0, 4));
        assert_eq!((thousands(999), thousands(38_412), thousands(1_000_000)), ("999".into(), "38.412".into(), "1.000.000".into()));
    }

    #[test]
    fn rankings_race_and_record_come_from_the_plays() {
        let mut plays: Vec<Play> = (0..30).map(|d| play(0, d, 23)).collect();
        plays.extend((60..75).flat_map(|d| [play(4, d, 23), play(5, d, 1), play(8, d, 2)]));
        plays.extend((0..6).map(|_| play(6, 100, 3)));
        plays.sort_by_key(|p| p.day);
        let tale = Tale::new(&diary(plays)).unwrap();
        assert_eq!(tale.songs[0].name, "Brano 0");
        // Trenta ascolti ciascuno: a parità decide il nome.
        assert_eq!(tale.artists[..2].iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Artista 0", "Artista 2"]);
        assert_eq!((tale.streak, tale.record), (Some((0, 29)), Some((100, 6))));
        assert_eq!(tale.race[1].sums[1], 0.0);
        assert_eq!(tale.race[1].sums[11], 90.0);
        assert!(tale.race.iter().all(|r| r.sums.windows(2).all(|w| w[1] >= w[0])));
        let persona = tale.persona.unwrap();
        assert_eq!(persona.kind, Kind::Moon);
        assert_eq!(persona.why, "Il 100% dei tuoi ascolti è tra le 22 e le 5");
        assert!(persona.traits.iter().all(|t| (0.0..=1.0).contains(&t.1)));
    }

    #[test]
    fn the_quiz_has_one_right_answer_and_four_different_songs() {
        for more in 0..9 {
            let mut plays: Vec<Play> = (0..5).flat_map(|t| (0..20 - t as u16 * 2).map(move |d| play(t, d, 12))).collect();
            plays.extend((0..more).map(|d| play(9, d, 12)));
            plays.sort_by_key(|p| p.day);
            let tale = Tale::new(&diary(plays)).unwrap();
            let quiz = tale.quiz.unwrap();
            assert_eq!(quiz.options[quiz.right], 0);
            assert_eq!(quiz.options.iter().collect::<HashSet<_>>().len(), 4);
        }
    }

    #[test]
    fn something_is_new_only_when_the_past_is_known() {
        let plays = vec![play(0, 3, 9), play(2, 4, 9), play(2, 5, 9)];
        let mut diary = diary(plays);
        assert!(Tale::new(&diary).unwrap().fresh.is_none());
        diary.knows_before = true;
        diary.old_artists.insert("artista 0".into());
        diary.old_tracks.insert(0);
        let fresh = Tale::new(&diary).unwrap().fresh.unwrap();
        assert_eq!((fresh.artists, fresh.tracks, fresh.best.name.as_str()), (1, 1, "Artista 1"));
    }

    #[test]
    fn a_return_needs_a_real_absence() {
        let mut plays: Vec<Play> = (0..4).map(|d| play(0, d, 9)).collect();
        plays.extend((90..100).map(|d| play(0, d, 9)));
        let back = Tale::new(&diary(plays.clone())).unwrap().back.unwrap();
        assert_eq!((back.away, back.day, back.plays), (87, 90, 10));
        plays.truncate(6);
        assert!(Tale::new(&diary(plays)).unwrap().back.is_none());
    }

    #[test]
    fn long_listening_to_whole_records_makes_a_record_rabbit() {
        let plays: Vec<Play> = (0..60u16).map(|i| play(usize::from(i) % 12, i * 5, 12 + (i % 9) as u8)).collect();
        let persona = Tale::new(&diary(plays)).unwrap().persona.unwrap();
        assert_eq!(persona.kind, Kind::Records, "{persona:?}");
    }
}
