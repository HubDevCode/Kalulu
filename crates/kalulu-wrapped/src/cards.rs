//! Le schede del racconto: quali ci sono, quanto durano, che cosa c'è scritto e dove.

use crate::lettering::Lettering;
use crate::space::Color;
use crate::tale::{Kind, Named, Tale, thousands};
use crate::tones::{Mood, Tones, VIOLET};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Card {
    Open,
    Minutes,
    First,
    Quiz,
    TopSong,
    Songs,
    Race,
    TopArtist,
    Albums,
    City,
    Streak,
    Moment,
    World,
    Back,
    Age,
    Persona,
    Summary,
}

impl Card {
    /// Solo quelle che hanno qualcosa di vero da dire, nell'ordine in cui si raccontano.
    pub fn of(tale: &Tale) -> Vec<Card> {
        let raced = tale.race.len() >= 2 && tale.months.1 > tale.months.0;
        let all = [
            (Self::Open, true),
            (Self::Minutes, true),
            (Self::First, tale.first.is_some() && tale.plays > 1),
            (Self::Quiz, tale.quiz.is_some()),
            (Self::TopSong, !tale.songs.is_empty()),
            (Self::Songs, tale.songs.len() >= 3),
            (Self::Race, raced),
            (Self::TopArtist, !tale.artists.is_empty()),
            (Self::World, tale.artists.len() >= 6),
            (Self::Back, tale.back.is_some()),
            (Self::Albums, tale.albums.len() >= 3),
            (Self::City, tale.record.is_some_and(|r| r.1 > 1)),
            (Self::Streak, tale.streak.is_some_and(|(a, b)| b > a)),
            (Self::Moment, tale.hours.iter().sum::<u32>() >= 5),
            (Self::Age, tale.age.is_some()),
            (Self::Persona, tale.persona.is_some()),
            (Self::Summary, true),
        ];
        all.into_iter().filter(|c| c.1).map(|c| c.0).collect()
    }

    /// Quanto resta prima di passare alla prossima, in secondi. L'ultima resta.
    pub fn seconds(self) -> f32 {
        match self {
            Self::Open => 6.5,
            Self::First | Self::Streak | Self::Age | Self::Back => 7.5,
            Self::Quiz => 16.0,
            Self::Songs | Self::Race | Self::Albums | Self::Persona => 11.0,
            Self::Summary => 14.0,
            _ => 9.0,
        }
    }

    /// L'istante in cui tutto è arrivato al suo posto: è quello delle immagini da condividere.
    pub fn pose(self) -> f32 {
        match self {
            Self::Quiz => 5.0,
            Self::Race => 12.0,
            Self::Songs | Self::Albums => 10.6,
            Self::Open => 4.2,
            _ => 8.0,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "apertura",
            Self::Minutes => "minuti",
            Self::First => "primo-ascolto",
            Self::Quiz => "quiz",
            Self::TopSong => "brano",
            Self::Songs => "cinque-brani",
            Self::Race => "corsa",
            Self::TopArtist => "artista",
            Self::Albums => "dischi",
            Self::City => "giorno-record",
            Self::Streak => "giorni-di-fila",
            Self::Moment => "momento",
            Self::World => "mondo",
            Self::Back => "ritorno",
            Self::Age => "eta",
            Self::Persona => "personalita",
            Self::Summary => "riepilogo",
        }
    }

    pub fn mood(self) -> Mood {
        match self {
            Self::Minutes | Self::TopArtist | Self::Streak | Self::Back => Mood::Bold,
            Self::First | Self::Songs | Self::Albums | Self::Age => Mood::Day,
            _ => Mood::Night,
        }
    }

    /// La copertina che dà il colore alla scheda.
    pub fn dress(self, tale: &Tale) -> Option<&String> {
        fn of(n: Option<&Named>) -> Option<&Option<String>> {
            n.map(|n| &n.cover)
        }
        match self {
            Self::TopSong | Self::Summary => of(tale.songs.first()),
            Self::Songs => of(tale.songs.get(1)),
            Self::Minutes => of(tale.songs.get(2)),
            Self::First => of(tale.first.as_ref().map(|f| &f.0)),
            Self::TopArtist | Self::Race => of(tale.artists.first()),
            Self::Albums => of(tale.albums.first()),
            Self::World => of(tale.fresh.as_ref().map(|f| &f.best).or(tale.artists.get(1))),
            Self::Back => of(tale.back.as_ref().map(|b| &b.artist)),
            Self::City => of(tale.albums.get(1)),
            Self::Streak => of(tale.artists.get(2)),
            _ => None,
        }?
        .as_ref()
    }

    /// Il brano da far sentire intanto, per posto nel diario. `None` lascia andare quello di prima: durante il
    /// quiz, per esempio, il numero uno non si deve riconoscere.
    pub fn tune(self, tale: &Tale) -> Option<usize> {
        let of = |n: Option<&Named>| n.map(|n| n.track);
        match self {
            Self::Open => of(tale.songs.get(2).or(tale.songs.last())),
            Self::First => of(tale.first.as_ref().map(|f| &f.0)),
            Self::TopSong => of(tale.songs.first()),
            Self::Songs => of(tale.songs.get(1)),
            Self::TopArtist => of(tale.artists.first()),
            Self::World => of(tale.fresh.as_ref().map(|f| &f.best)),
            Self::Back => of(tale.back.as_ref().map(|b| &b.artist)),
            Self::Albums => of(tale.albums.first()),
            Self::Moment => of(tale.songs.get(3)),
            Self::Persona => of(tale.songs.get(4)),
            Self::Summary => of(tale.songs.first()),
            _ => None,
        }
    }

    /// Il colore di chi non ha una copertina sua.
    pub fn seed(self, tale: &Tale) -> Color {
        match self {
            Self::Persona => tale.persona.as_ref().map_or(VIOLET, |p| persona_seed(p.kind)),
            Self::Moment => [[38, 58, 150], [236, 140, 60], [40, 140, 200], [190, 70, 130]][quarter(tale)],
            Self::Age => [214, 120, 60],
            _ => VIOLET,
        }
    }
}

pub fn persona_seed(kind: Kind) -> Color {
    match kind {
        Kind::Moon => [74, 86, 200],
        Kind::Dawn => [240, 150, 70],
        Kind::Explorer => [30, 160, 130],
        Kind::Heart => [226, 60, 110],
        Kind::Loop => [130, 80, 230],
        Kind::Marathon => [230, 90, 40],
        Kind::Weekend => [200, 60, 190],
        Kind::Records => [40, 130, 200],
    }
}

/// La parte del giorno più ascoltata: notte, mattina, pomeriggio, sera.
pub fn quarter(tale: &Tale) -> usize {
    match best_hour(tale) {
        0..5 => 0,
        5..12 => 1,
        12..18 => 2,
        _ => 3,
    }
}

pub fn best_hour(tale: &Tale) -> usize {
    (0..24).rev().max_by_key(|h| tale.hours[*h]).unwrap_or(0)
}

/// Lo spazio della scheda, in punti; `top` e `low` li coprono le barre e i comandi.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub w: f32,
    pub h: f32,
    pub top: f32,
    pub low: f32,
}

impl Area {
    pub fn wide(&self) -> bool {
        self.w > self.h * 1.15
    }

    /// Quanto sono grandi scritte e margini rispetto a un telefono.
    pub fn unit(&self) -> f32 {
        if self.wide() { (self.h / 800.0).min(self.w / 1200.0).clamp(0.62, 1.5) * 1.15 } else { (self.w / 412.0).min(self.h / 800.0).clamp(0.62, 1.5) }
    }
}

/// Come entra una riga.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Enter {
    /// Sale e si accende.
    Rise,
    /// Si gonfia, per le parole forti.
    Grow,
    /// Arriva di lato.
    Side,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: String,
    pub x: f32,
    /// La cima della riga; è alta `size` per [`TALL`].
    pub y: f32,
    pub w: f32,
    pub size: f32,
    pub weight: u32,
    pub ink: Color,
    /// 0 a sinistra, 1 in mezzo, 2 a destra.
    pub align: u8,
    /// Quando entra.
    pub at: f32,
    pub enter: Enter,
    /// Un aiuto per chi tocca: nelle immagini non c'è.
    pub hint: bool,
}

pub const TALL: f32 = 1.2;

/// Dove stanno gli oggetti della scheda.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stage {
    pub x: f32,
    pub y: f32,
    /// Metà larghezza e metà altezza.
    pub rx: f32,
    pub ry: f32,
}

impl Stage {
    /// Il cerchio più grande che ci sta.
    pub fn r(&self) -> f32 {
        self.rx.min(self.ry)
    }
}

pub struct Page {
    pub lines: Vec<Line>,
    pub stage: Stage,
}

/// Che cosa ha scelto chi gioca, e quando.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Answer {
    pub picked: Option<usize>,
    pub at: f32,
}

/// Mette le righe una sotto l'altra.
struct Column<'a> {
    letters: &'a Lettering,
    lines: Vec<Line>,
    x: f32,
    w: f32,
    y: f32,
    unit: f32,
    align: u8,
}

impl Column<'_> {
    fn say(&mut self, text: &str, size: f32, rows: usize, weight: u32, ink: Color, at: f32, enter: Enter) {
        if text.is_empty() {
            return;
        }
        let (size, all) = self.letters.fit(text, size * self.unit, size * self.unit * 0.56, self.w, rows);
        for (i, text) in all.into_iter().enumerate() {
            self.lines.push(Line { text, x: self.x, y: self.y, w: self.w, size, weight, ink, align: self.align, at: at + i as f32 * 0.07, enter, hint: false });
            self.y += size * TALL;
        }
    }

    fn gap(&mut self, by: f32) {
        self.y += by * self.unit;
    }
}

/// I due blocchi di testo: sopra e sotto agli oggetti sul telefono, uno dopo l'altro sul computer.
struct Words {
    head: Vec<Say>,
    foot: Vec<Say>,
    middle: bool,
}

struct Say {
    text: String,
    size: f32,
    rows: usize,
    weight: u32,
    ink: Color,
    at: f32,
    enter: Enter,
    gap: f32,
}

/// Le scritte di una scheda. `answer` serve solo al quiz.
pub fn page(card: Card, tale: &Tale, tones: &Tones, letters: &Lettering, area: Area, answer: Answer) -> Page {
    let (ink, quiet, strong) = (tones.ink, tones.quiet, tones.primary);
    let say = |text: String, size: f32, rows: usize, weight: u32, ink: Color, at: f32, enter: Enter| Say { text, size, rows, weight, ink, at, enter, gap: 6.0 };
    let kick = |text: &str| say(text.into(), 19.0, 2, 700, quiet, 0.1, Enter::Rise);
    let head = |text: String, at: f32| say(text, 40.0, 3, 900, ink, at, Enter::Grow);
    let note = |text: String, at: f32| say(text, 17.0, 3, 500, quiet, at, Enter::Rise);
    let count = |n: u32, one: &str, more: &str| format!("{} {}", thousands(n.into()), if n == 1 { one } else { more });
    let mut words = Words { head: Vec::new(), foot: Vec::new(), middle: false };
    match card {
        Card::Open => {
            words.middle = true;
            words.head = vec![say("Kalulu Wrapped".into(), 20.0, 1, 800, quiet, 0.5, Enter::Rise), say("Il tuo anno in musica".into(), 40.0, 2, 900, ink, 0.7, Enter::Grow)];
            words.foot = vec![say("Tocca a destra per andare avanti, tieni premuto per fermarti".into(), 15.0, 2, 500, quiet, 2.4, Enter::Rise)];
        }
        Card::Minutes if tale.minutes == 0 => {
            words.head = vec![kick("Quest'anno hai premuto play")];
            words.foot = vec![head(if tale.plays == 1 { "volta" } else { "volte" }.into(), 1.6)];
        }
        Card::Minutes => {
            words.head = vec![kick("Quest'anno hai ascoltato musica per")];
                        let days = |n: u64| format!("{n} {}", if n == 1 { "giorno" } else { "giorni" });
            let hour = |n: u64| format!("{n} {}", if n == 1 { "ora" } else { "ore" });
            let long = match (tale.minutes / 1440, tale.minutes % 1440 / 60) {
                (0, 0) => String::new(),
                (0, h) => format!("{} di seguito, senza mai staccare.", hour(h)),
                (d, 0) => format!("{} interi, notti comprese.", days(d)),
                (d, h) => format!("{} e {} di seguito, notti comprese.", days(d), hour(h)),
            };
            let records = tale.minutes / 45;
            words.foot = vec![head(if tale.minutes == 1 { "minuto" } else { "minuti" }.into(), 1.6), note(long, 2.1)];
            if records >= 2 {
                words.foot.push(note(format!("Il tempo di {} vinili da 45 minuti, uno dietro l'altro.", thousands(records)), 2.5));
            }
        }
        Card::First => {
            let (song, day) = tale.first.as_ref().expect("la scheda c'è solo col primo ascolto");
            words.head = vec![kick("Il tuo anno è cominciato così")];
            words.foot = vec![say(song.name.clone(), 34.0, 2, 900, ink, 1.9, Enter::Grow), say(song.by.clone(), 19.0, 1, 600, quiet, 2.1, Enter::Rise), note(format!("Il primo ascolto dell'anno, {}", tale.the_date(*day)), 2.4)];
        }
        Card::Quiz => {
            words.head = vec![kick("Prima di dirtelo: indovina"), head("Qual è stato il tuo brano numero uno?".into(), 0.25)];
            let quiz = tale.quiz.as_ref().expect("la scheda c'è solo col quiz");
            words.foot = match answer.picked {
                None => vec![note("Tocca una copertina".into(), 1.4)],
                Some(i) => {
                    let at = answer.at + 0.35;
                    let title = &tale.songs[0].name;
                    let (word, text) = if i == quiz.right { ("Esatto!", format!("È proprio «{title}»")) } else if i < 4 { ("Quasi!", format!("Era «{title}»")) } else { ("Tempo scaduto!", format!("Era «{title}»")) };
                    vec![say(word.into(), 34.0, 1, 900, strong, at, Enter::Grow), say(text, 17.0, 2, 600, ink, at + 0.15, Enter::Rise)]
                }
            };
        }
        Card::TopSong => {
            let song = &tale.songs[0];
            words.head = vec![kick("Il brano del tuo anno")];
            let mut detail = count(song.plays, "ascolto", "ascolti");
            if song.ms >= 60_000 {
                detail += &format!(" · {}", count((song.ms / 60_000) as u32, "minuto", "minuti"));
            }
            words.foot = vec![say(song.name.clone(), 40.0, 2, 900, ink, 1.7, Enter::Grow), say(song.by.clone(), 20.0, 1, 700, strong, 1.9, Enter::Rise), note(detail, 2.3)];
            if let Some(best) = tale.best.as_ref().filter(|b| b.times >= 3) {
                let day = tale.the_date(best.day);
                words.foot.push(note(format!("Solo {day} l'hai fatto partire {} volte.", best.times), 2.8));
            }
        }
        Card::Songs => words.head = vec![kick("La tua classifica"), head("I brani che non hai mollato".into(), 0.2)],
        Card::Race => {
            words.head = vec![kick("Mese dopo mese, la corsa dei tuoi artisti"), say(format!("Vince {}", tale.race[0].name), 36.0, 2, 900, ink, RACE_END, Enter::Grow)];
        }
        Card::TopArtist => {
            let artist = &tale.artists[0];
            let mut detail = count(artist.plays, "ascolto", "ascolti");
            if artist.ms >= 60_000 {
                detail += &format!(" · {} insieme", count((artist.ms / 60_000) as u32, "minuto", "minuti"));
            }
            words.head = vec![kick("L'artista del tuo anno")];
            words.foot = vec![say(artist.name.clone(), 46.0, 2, 900, ink, 1.0, Enter::Grow), note(detail, 1.4)];
        }
        Card::Albums => {
            let top = &tale.albums[0];
            words.head = vec![kick("Dallo scaffale, i dischi più girati")];
            words.foot = vec![say(top.name.clone(), 34.0, 2, 900, ink, SHELF_END, Enter::Grow), say(top.by.clone(), 19.0, 1, 700, strong, SHELF_END + 0.15, Enter::Rise), note(format!("In tutto {}", count(tale.album_count, "album", "album")), SHELF_END + 0.5)];
        }
        Card::City => {
            let (day, plays) = tale.record.expect("la scheda c'è solo col record");
            words.head = vec![kick("Il tuo giorno più musicale"), head(tale.date(day), 1.6), note(format!("{} in un giorno solo. Ogni palazzo è un giorno del tuo {}.", count(plays.into(), "ascolto", "ascolti"), tale.year), 2.0)];
        }
        Card::Streak => {
            let (from, to) = tale.streak.expect("la scheda c'è solo con la serie");
            words.head = vec![kick("Senza mai fermarti")];
            words.foot = vec![head("giorni di fila".into(), 1.0), note(format!("Dal {} al {}: ogni giorno almeno un brano.", tale.date(from), tale.date(to)), 1.5)];
        }
        Card::Moment => {
            let hour = best_hour(tale);
            let what = ["Il tuo momento è la notte", "Il tuo momento è la mattina", "Il tuo momento è il pomeriggio", "Il tuo momento è la sera"][quarter(tale)];
            let at = if hour == 1 { "All'una".into() } else if hour == 0 { "A mezzanotte".into() } else { format!("Alle {hour}") };
            words.head = vec![kick("Che ore erano?"), head(what.into(), 0.6), note(format!("{at} hai premuto play più che in ogni altra ora: {}.", count(tale.hours[hour], "volta", "volte")), 1.4)];
        }
        Card::World => {
            words.head = match &tale.fresh {
                Some(new) => vec![
                    kick("Le tue scoperte"),
                    head(count(new.artists, "artista nuovo", "artisti nuovi"), 0.4),
                    note(format!("E {} mai sentiti prima. Chi ti ha preso di più: {}.", count(new.tracks, "brano", "brani"), new.best.name), 1.0),
                ],
                None => vec![kick("Il tuo pianeta"), head(count(tale.artist_count, "artista", "artisti"), 0.4), note("Tutti quelli che hai ascoltato quest'anno, nello stesso cielo.".into(), 1.0)],
            };
        }
        Card::Back => {
            let back = tale.back.as_ref().expect("la scheda c'è solo col ritorno");
            words.head = vec![kick("Certi giri fanno tornare")];
            words.foot = vec![
                say(back.artist.name.clone(), 42.0, 2, 900, ink, 1.8, Enter::Grow),
                note(format!("{} giorni di silenzio, poi {} l'hai ritrovato: {} da allora.", back.away, tale.the_date(back.day), count(back.plays, "ascolto", "ascolti")), 2.2),
            ];
        }
        Card::Age => {
            let age = tale.age.expect("la scheda c'è solo con l'età");
            let decade = if age.decade >= 2000 { format!("gli anni {}", age.decade) } else { format!("gli anni '{:02}", age.decade % 100) };
            words.head = vec![kick("Se i tuoi gusti avessero un'età")];
            words.foot = vec![head("anni".into(), 2.2), note(format!("La tua musica è uscita in media nel {}. Il tuo decennio: {decade}.", age.average), 2.6)];
        }
        Card::Persona => {
            let persona = tale.persona.as_ref().expect("la scheda c'è solo con la personalità");
            words.head = vec![kick("La tua carta da collezione")];
            words.foot = vec![say(persona.why.clone(), 19.0, 2, 700, ink, 2.0, Enter::Rise), say("Trascinala per girarla".into(), 14.0, 1, 500, quiet, 2.6, Enter::Rise)];
        }
        Card::Summary => {}
    }
    if card == Card::Summary {
        return summary(tale, tones, letters, area);
    }
    let mut page = lay(words, letters, area);
    let helps = ["Tocca ", "Trascinala", "premuto"];
    page.lines.iter_mut().filter(|l| l.size < 17.5 * area.unit() * 1.12 && helps.iter().any(|h| l.text.contains(h))).for_each(|l| l.hint = true);
    if card == Card::Songs {
        rows(&mut page, tale, tones, letters, area.unit());
    }
    page
}

/// Quando finisce la corsa e quando lo scaffale arriva al primo.
pub const RACE_END: f32 = 6.6;
pub const SHELF_END: f32 = 5.4;
/// Quando arriva la riga `i` dei cinque brani: dall'ultima alla prima.
pub fn row_time(i: usize, count: usize) -> f32 {
    0.7 + (count - 1 - i) as f32 * 0.75
}

fn lay(words: Words, letters: &Lettering, area: Area) -> Page {
    let unit = area.unit();
    let write = |column: &mut Column, all: Vec<Say>| {
        for s in all {
            column.say(&s.text, s.size, s.rows, s.weight, s.ink, s.at, s.enter);
            column.gap(s.gap);
        }
    };
    if area.wide() {
        let x = area.w * 0.075;
        let mut column = Column { letters, lines: Vec::new(), x, w: area.w * 0.36, y: 0.0, unit: unit * 1.12, align: 0 };
        write(&mut column, words.head);
        column.gap(10.0);
        write(&mut column, words.foot);
        let shift = (area.h - column.y) / 2.0;
        column.lines.iter_mut().for_each(|l| l.y += shift);
        let stage = Stage { x: area.w * 0.7, y: area.h * 0.51, rx: area.w * 0.25, ry: (area.h - area.top - area.low) * 0.44 };
        return Page { lines: column.lines, stage };
    }
    let side = 26.0 * unit;
    let align = u8::from(words.middle);
    let mut column = Column { letters, lines: Vec::new(), x: side, w: area.w - side * 2.0, y: area.top + 14.0 * unit, unit, align };
    write(&mut column, words.head);
    let from = column.y;
    let at = column.lines.len();
    column.y = 0.0;
    write(&mut column, words.foot);
    let foot = area.h - area.low - column.y - 8.0 * unit;
    column.lines[at..].iter_mut().for_each(|l| l.y += foot);
    let (from, to) = (from + 6.0 * unit, foot - 6.0 * unit);
    Page { lines: column.lines, stage: Stage { x: area.w / 2.0, y: (from + to) / 2.0, rx: area.w / 2.0 - 18.0 * unit, ry: ((to - from) / 2.0).max(40.0) } }
}

/// Il posto delle cinque copertine: centro e lato.
pub fn row_place(stage: &Stage, i: usize, count: usize) -> (f32, f32, f32) {
    let step = (stage.ry * 2.0 / count as f32).min(stage.rx * 0.52);
    let top = stage.y - step * count as f32 / 2.0;
    let side = step * 0.8;
    (stage.x - stage.rx + step * 0.62 + side / 2.0, top + step * (i as f32 + 0.5), side)
}

/// Il posto delle quattro copertine del quiz: centro e lato.
pub fn quiz_places(stage: &Stage, unit: f32) -> [(f32, f32, f32); 4] {
    // Sotto a ogni copertina c'è il titolo.
    let title = 30.0 * unit;
    let gap = 16.0 * unit;
    let side = ((stage.rx * 2.0 - gap) / 2.0).min((stage.ry * 2.0 - gap) / 2.0 - title);
    let (dx, dy) = ((side + gap) / 2.0, (side + title + gap) / 2.0);
    [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].map(|(x, y): (f32, f32)| (stage.x + x * dx, stage.y + y * dy - title / 2.0, side))
}

/// Le righe accanto alle copertine: posto, titolo e artista.
fn rows(page: &mut Page, tale: &Tale, tones: &Tones, letters: &Lettering, unit: f32) {
    let count = tale.songs.len().min(5);
    let stage = page.stage;
    for (i, song) in tale.songs[..count].iter().enumerate() {
        let (x, y, side) = row_place(&stage, i, count);
        let at = row_time(i, count) + 0.25;
        let left = x + side / 2.0 + 14.0 * unit;
        let room = stage.x + stage.rx - left;
        let size = (side * 0.26).min(24.0 * unit);
        let line = |text: String, y: f32, size: f32, weight: u32, ink: Color, x: f32, w: f32, align: u8| Line { text, x, y, w, size, weight, ink, align, at, enter: Enter::Side, hint: false };
        let rank = side * 0.5;
        page.lines.push(line((i + 1).to_string(), y - rank * TALL / 2.0, rank, 900, tones.primary, stage.x - stage.rx, x - side / 2.0 - (stage.x - stage.rx) - 6.0 * unit, 1));
        page.lines.push(line(letters.cut(&song.name, size, room), y - size * 1.18, size, 800, tones.ink, left, room, 0));
        let small = size * 0.76;
        let plays = format!("{} · {} {}", song.by, thousands(song.plays.into()), if song.plays == 1 { "ascolto" } else { "ascolti" });
        let plays = if letters.width(&plays) * small <= room { plays } else { letters.cut(&song.by, small, room) };
        page.lines.push(line(plays, y + size * 0.12, small, 500, tones.quiet, left, room, 0));
    }
}

/// L'ultima scheda: tutto l'anno in una pagina, fatta per essere mandata.
fn summary(tale: &Tale, tones: &Tones, letters: &Lettering, area: Area) -> Page {
    let unit = area.unit();
    let wide = area.wide();
    let side = 26.0 * unit;
    let mut lines = Vec::new();
    // Sul computer le liste stanno a sinistra e il cubo a destra; sul telefono il cubo sta in cima.
    let (x, w, top, stage) = if wide {
        let w = area.w * 0.46;
        (area.w * 0.07, w, area.h * 0.17, Stage { x: area.w * 0.77, y: area.h * 0.5, rx: area.w * 0.2, ry: area.h * 0.4 })
    } else {
        let tall = (area.h - area.top - area.low) * 0.36;
        (side, area.w - side * 2.0, area.top + tall, Stage { x: area.w / 2.0, y: area.top + tall * 0.5, rx: area.w / 2.0 - side, ry: tall * 0.48 })
    };
    let room = if wide { area.h * 0.7 } else { area.h - area.low - top };
    let mut put = |text: String, x: f32, y: f32, w: f32, size: f32, weight: u32, ink: Color, at: f32, enter: Enter| {
        let text = letters.cut(&text, size, w);
        lines.push(Line { text, x, y, w, size, weight, ink, align: 0, at, enter, hint: false });
    };
    // Dodici righe in tutto: la misura la decide lo spazio.
    let step = (room / 11.6).min(40.0 * unit);
    let title = step * 1.02;
    let (big, small) = (step * 0.56, step * 0.42);
    let mut y = top;
    let name = format!("Il mio {} in musica", tale.year);
    let title = title.min(w / (letters.width(&name) * 1.02));
    put(name, x, y, w, title, 900, tones.ink, 0.4, Enter::Grow);
    y += step * 1.42;
    let half = (w - 18.0 * unit) / 2.0;
    let numbers = if tale.minutes > 0 { [(thousands(tale.minutes), "minuti"), (thousands(tale.artist_count.into()), "artisti")] } else { [(thousands(tale.plays.into()), "ascolti"), (thousands(tale.artist_count.into()), "artisti")] };
    for (i, (number, what)) in numbers.into_iter().enumerate() {
        let left = x + (half + 18.0 * unit) * i as f32;
        put(what.into(), left, y, half, small, 600, tones.quiet, 0.7 + i as f32 * 0.1, Enter::Rise);
        put(number, left, y + small * 1.2, half, step * 0.9, 900, tones.primary, 0.75 + i as f32 * 0.1, Enter::Grow);
    }
    y += step * 2.0;
    for (i, (name, all)) in [("Artisti", &tale.artists), ("Brani", &tale.songs)].into_iter().enumerate() {
        let left = x + (half + 18.0 * unit) * i as f32;
        put(name.into(), left, y, half, small, 600, tones.quiet, 1.0, Enter::Rise);
        for (n, one) in all.iter().take(5).enumerate() {
            put(format!("{}  {}", n + 1, one.name), left, y + small * 1.5 + n as f32 * step * 0.86, half, big, if n == 0 { 900 } else { 700 }, tones.ink, 1.1 + n as f32 * 0.09 + i as f32 * 0.05, Enter::Side);
        }
    }
    y += small * 1.5 + step * 4.45;
    if let Some(persona) = &tale.persona {
        put("La mia carta".into(), x, y, w, small, 600, tones.quiet, 1.8, Enter::Rise);
        put(persona.kind.name().into(), x, y + small * 1.3, w, step * 0.74, 900, tones.tertiary, 1.9, Enter::Grow);
    } else if let Some((day, _)) = tale.record {
        put("Il mio giorno record".into(), x, y, w, small, 600, tones.quiet, 1.8, Enter::Rise);
        put(tale.date(day), x, y + small * 1.3, w, step * 0.74, 900, tones.tertiary, 1.9, Enter::Grow);
    }
    Page { lines, stage }
}

/// Il mese, scritto corto per le etichette.
pub fn short_month(month: usize) -> &'static str {
    ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"][month % 12]
}

/// Tutto ciò che c'è scritto, di fila: per chi ascolta lo schermo.
pub fn spoken(page: &Page, card: Card, tale: &Tale) -> String {
    let extra = match card {
        Card::Minutes => Some(thousands(if tale.minutes > 0 { tale.minutes } else { tale.plays.into() })),
        Card::Streak => tale.streak.map(|(a, b)| (b - a + 1).to_string()),
        Card::Age => tale.age.map(|a| a.age.to_string()),
        Card::Persona => tale.persona.as_ref().map(|p| format!("{}. {}", p.kind.name(), p.kind.motto())),
        _ => None,
    };
    let mut all: Vec<String> = page.lines.iter().map(|l| l.text.clone()).collect();
    if let Some(extra) = extra {
        all.insert(1.min(all.len()), extra);
    }
    all.join(" ")
}
