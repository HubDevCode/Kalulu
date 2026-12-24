//! Statistiche di un periodo: brani, artisti, album, giorni, ore e la sessione più lunga.

use crate::{Data, Result, SONG, song_from};
use kalulu_youtube::pages::{AlbumRef, ArtistRef, Song};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};

mod year;
pub use year::{Diary, Heard};

const DAY: i64 = 86_400_000;
/// Una pausa più lunga di così divide due sessioni.
const SESSION_GAP: i64 = 15 * 60_000;

#[derive(Debug, Clone, PartialEq)]
pub struct SongStat {
    pub song: Song,
    pub plays: u32,
    pub heard_ms: i64,
    pub last_at: i64,
    /// Ascolti di cui si conosce la durata: quelli presi da altri servizi non ce l'hanno.
    pub measured: u32,
}

impl SongStat {
    /// I brani arrivati solo da Last.fm non hanno niente da far partire.
    pub fn is_playable(&self) -> bool {
        !self.song.id.starts_with("lastfm:")
    }
}

/// Un artista o un album nelle statistiche.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stat {
    pub id: Option<String>,
    pub name: String,
    /// Gli artisti, per gli album.
    pub artists: Vec<String>,
    pub thumbnail: Option<String>,
    pub plays: u32,
    pub heard_ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stats {
    pub plays: u32,
    pub heard_ms: i64,
    pub songs: Vec<SongStat>,
    pub artists: Vec<Stat>,
    pub albums: Vec<Stat>,
    /// Ascolti per ora del giorno, ora locale. Solo quelli di cui si sa l'ora.
    pub hours: [u32; 24],
    /// Ascolti per giorno (`2026-12-23`), ora locale.
    pub days: Vec<(String, u32)>,
    pub longest_session: Option<Session>,
    /// Ascolti di Last.fm riconosciuti, e quelli che potevano essere di più brani e si sono lasciati fuori.
    pub scrobbles: u32,
    pub ambiguous: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Session {
    pub started: i64,
    pub plays: u32,
    pub heard_ms: i64,
}

/// In che ordine mettere le classifiche.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ranking {
    #[default]
    Plays,
    /// Per tempo ascoltato: chi arriva senza durata non supera la musica sentita davvero.
    Time,
}

/// Un ascolto preso da Last.fm.
#[derive(Debug, Clone, PartialEq)]
pub struct Listen {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub thumbnail: Option<String>,
    pub at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Week,
    Month,
    ThreeMonths,
    SixMonths,
    Year,
    All,
}

/// Da lunedì a domenica: giorno e ascolti.
pub type Week = [Option<(String, u32)>; 7];

struct Play {
    song: String,
    at: i64,
    heard: i64,
    remote: bool,
    day: String,
    hour: usize,
}

impl Play {
    /// Di YouTube si sa il giorno, non l'ora.
    fn is_precise(&self) -> bool {
        !self.remote || self.heard > 0
    }
}

fn normal(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

/// Titolo e ogni nome sotto cui Last.fm può conoscere il brano.
fn keys(song: &Song) -> HashSet<(String, String)> {
    let names: Vec<&str> = song.artists.iter().map(|a| a.name.as_str()).collect();
    let all = names.join(", ");
    let title = normal(&song.title);
    names
        .into_iter()
        .chain([all.as_str()])
        .map(|n| (title.clone(), normal(n)))
        .collect()
}

fn longest_session<'a>(plays: impl Iterator<Item = &'a Play>) -> Option<Session> {
    let mut best: Option<Session> = None;
    let mut current: Option<(Session, i64)> = None;
    for Play { at, heard, .. } in plays.filter(|p| p.heard > 0) {
        // L'ascolto si scrive quando finisce: era cominciato `heard` prima.
        let session = match current {
            Some((s, last)) if at - heard - last <= SESSION_GAP => Session {
                plays: s.plays + 1,
                heard_ms: s.heard_ms + heard,
                ..s
            },
            _ => Session {
                started: at - heard,
                plays: 1,
                heard_ms: *heard,
            },
        };
        current = Some((session, *at));
        if best.is_none_or(|b| session.heard_ms > b.heard_ms) {
            best = Some(session);
        }
    }
    best
}

fn plays(c: &Connection, from: i64, to: i64) -> Result<Vec<Play>> {
    let local =
        |format: &str| format!("strftime('{format}', e.at / 1000, 'unixepoch', 'localtime')");
    let sql = format!(
        "SELECT song.id, e.at, e.heard_ms, e.source = 'YOUTUBE', {}, {} FROM event e
         JOIN song ON song.id = e.song_id WHERE e.at BETWEEN ? AND ? AND {ALLOWED} ORDER BY e.at, e.id",
        local("%Y-%m-%d"),
        local("%H")
    );
    let play = |r: &Row| {
        Ok(Play {
            song: r.get(0)?,
            at: r.get(1)?,
            heard: r.get(2)?,
            remote: r.get(3)?,
            day: r.get(4)?,
            hour: r.get::<_, String>(5)?.parse().unwrap_or(0),
        })
    };
    c.prepare_cached(&sql)?
        .query_map([from, to], play)?
        .collect()
}

/// Un ascolto fatto qui torna indietro anche dalla cronologia di YouTube: per ogni giorno e brano si tiene
/// il numero più grande dei due.
fn merge_sources(plays: Vec<Play>) -> Vec<Play> {
    let mut here: HashMap<(String, String), u32> = HashMap::new();
    for play in plays.iter().filter(|p| !p.remote) {
        *here
            .entry((play.song.clone(), play.day.clone()))
            .or_default() += 1;
    }
    let mut kept: Vec<Play> = Vec::with_capacity(plays.len());
    for play in plays.into_iter().rev() {
        if play.remote
            && let Some(left) = here.get_mut(&(play.song.clone(), play.day.clone()))
            && *left > 0
        {
            *left -= 1;
        } else {
            kept.push(play);
        }
    }
    kept.reverse();
    kept
}

/// Un ascolto di Last.fm che qui manca.
struct Added<'a> {
    song: String,
    day: String,
    listen: &'a Listen,
}

struct Merge<'a> {
    /// I brani che qui non ci sono.
    songs: HashMap<String, Song>,
    added: Vec<Added<'a>>,
    included: u32,
    ambiguous: u32,
}

fn merge_listens<'a>(
    c: &Connection,
    listens: &'a [Listen],
    known: &HashMap<String, Song>,
    counts: &HashMap<(String, String), u32>,
) -> Result<Merge<'a>> {
    let mut merge = Merge {
        songs: HashMap::new(),
        added: Vec::new(),
        included: 0,
        ambiguous: 0,
    };
    if listens.is_empty() {
        return Ok(merge);
    }
    let mut candidates: HashMap<(String, String), Vec<&String>> = HashMap::new();
    let (mut albums, mut artists) = (HashMap::new(), HashMap::new());
    for (id, song) in known {
        for key in keys(song) {
            if let Some(AlbumRef { id: Some(id), name }) = &song.album {
                let album: &mut HashSet<&String> =
                    albums.entry((normal(name), key.1.clone())).or_default();
                album.insert(id);
            }
            candidates.entry(key).or_default().push(id);
        }
        for artist in &song.artists {
            let ids: &mut HashSet<&String> = artists.entry(normal(&artist.name)).or_default();
            ids.extend(&artist.id);
        }
    }
    let only = |ids: Option<&HashSet<&String>>| {
        ids.filter(|i| i.len() == 1)
            .and_then(|i| i.iter().next().map(|i| (*i).clone()))
    };
    let mut hidden = HashSet::new();
    let sql = format!("SELECT {SONG} FROM song WHERE NOT ({ALLOWED})");
    for song in c.prepare(&sql)?.query_map([], song_from)? {
        hidden.extend(keys(&song?));
    }
    let mut groups: BTreeMap<(String, String), Vec<&Listen>> = BTreeMap::new();
    for listen in listens {
        let key = (normal(&listen.title), normal(&listen.artist));
        groups.entry(key).or_default().push(listen);
    }
    let mut local = c.prepare("SELECT date(? / 1000, 'unixepoch', 'localtime')")?;
    let mut resolved: BTreeMap<(String, String), Vec<&Listen>> = BTreeMap::new();
    for (key, tracks) in groups {
        if hidden.contains(&key) {
            continue;
        }
        let same = candidates.get(&key).map(Vec::as_slice).unwrap_or_default();
        let id = match same {
            [] => format!("lastfm:{}\u{1f}{}", key.0, key.1),
            [id] => (*id).clone(),
            _ => {
                merge.ambiguous += tracks.len() as u32;
                continue;
            }
        };
        merge.included += tracks.len() as u32;
        if same.is_empty() {
            let last = tracks.iter().max_by_key(|t| t.at).expect("almeno uno");
            let song = Song {
                id: id.clone(),
                title: last.title.clone(),
                thumbnail: last.thumbnail.clone(),
                artists: vec![ArtistRef {
                    id: only(artists.get(&key.1)),
                    name: last.artist.clone(),
                }],
                album: last.album.as_ref().map(|name| AlbumRef {
                    id: only(albums.get(&(normal(name), key.1.clone()))),
                    name: name.clone(),
                }),
                ..Default::default()
            };
            merge.songs.insert(id.clone(), song);
        }
        for track in tracks {
            let day: String = local.query_row([track.at], |r| r.get(0))?;
            resolved.entry((id.clone(), day)).or_default().push(track);
        }
    }
    for ((id, day), mut tracks) in resolved {
        let have = counts.get(&(id.clone(), day.clone())).copied().unwrap_or(0) as usize;
        tracks.sort_by_key(|t| Reverse(t.at));
        for track in tracks.iter().take(tracks.len().saturating_sub(have)) {
            merge.added.push(Added {
                song: id.clone(),
                day: day.clone(),
                listen: track,
            });
        }
    }
    Ok(merge)
}

impl Data {
    /// Le statistiche tra due istanti, per tempo ascoltato.
    pub fn stats(&self, from: i64, to: i64) -> Result<Stats> {
        self.stats_with(from, to, Ranking::Time, &[])
    }

    /// Come [`Data::stats`], scegliendo l'ordine e aggiungendo gli ascolti di Last.fm. Quelli già contati qui
    /// nello stesso giorno non si contano due volte.
    pub fn stats_with(
        &self,
        from: i64,
        to: i64,
        ranking: Ranking,
        listens: &[Listen],
    ) -> Result<Stats> {
        self.read(|c| {
            let all = plays(c, from, to)?;
            let mut stats = Stats {
                longest_session: longest_session(all.iter()),
                ..Default::default()
            };
            for play in all.iter().filter(|p| p.is_precise()) {
                stats.hours[play.hour.min(23)] += 1;
            }
            let all = merge_sources(all);
            let mut known: HashMap<String, Song> = HashMap::new();
            let mut read = c.prepare_cached(&format!("SELECT {SONG} FROM song WHERE id = ?"))?;
            let mut counts: HashMap<(String, String), u32> = HashMap::new();
            let mut days: BTreeMap<String, u32> = BTreeMap::new();
            for play in &all {
                if !known.contains_key(&play.song) {
                    known.insert(play.song.clone(), read.query_row([&play.song], song_from)?);
                }
                *counts
                    .entry((play.song.clone(), play.day.clone()))
                    .or_default() += 1;
                *days.entry(play.day.clone()).or_default() += 1;
            }
            let merge = merge_listens(c, listens, &known, &counts)?;
            (stats.scrobbles, stats.ambiguous) = (merge.included, merge.ambiguous);
            known.extend(merge.songs);

            let mut songs: HashMap<&str, SongStat> = HashMap::new();
            let (mut artists, mut albums) = (HashMap::new(), HashMap::new());
            let mut count = |id: &str,
                             at: i64,
                             heard: i64,
                             album: Option<&AlbumRef>,
                             cover: Option<&String>| {
                let Some((id, song)) = known.get_key_value(id) else {
                    return;
                };
                let stat = songs.entry(id).or_insert_with(|| SongStat {
                    song: song.clone(),
                    plays: 0,
                    heard_ms: 0,
                    last_at: at,
                    measured: 0,
                });
                stat.plays += 1;
                stat.heard_ms += heard;
                stat.last_at = stat.last_at.max(at);
                stat.measured += u32::from(heard > 0);
                let names: Vec<String> = song.artists.iter().map(|a| a.name.clone()).collect();
                let cover = cover.or(song.thumbnail.as_ref());
                let add = |map: &mut HashMap<String, Stat>,
                           key: String,
                           id: Option<&String>,
                           name: &str,
                           artists: &[String]| {
                    let stat = map.entry(key).or_insert_with(|| Stat {
                        id: id.cloned(),
                        name: name.into(),
                        artists: artists.to_vec(),
                        ..Default::default()
                    });
                    if stat.thumbnail.is_none() {
                        stat.thumbnail = cover.cloned();
                    }
                    stat.plays += 1;
                    stat.heard_ms += heard;
                };
                let mut seen = HashSet::new();
                for artist in &song.artists {
                    let key = artist.id.clone().unwrap_or_else(|| normal(&artist.name));
                    if seen.insert(key.clone()) {
                        add(&mut artists, key, artist.id.as_ref(), &artist.name, &[]);
                    }
                }
                if let Some(album) = album
                    .or(song.album.as_ref())
                    .filter(|a| !a.name.trim().is_empty())
                {
                    // Due dischi con lo stesso nome sono lo stesso solo se il primo artista è lo stesso.
                    let lead = names.first().map(|n| normal(n)).unwrap_or_default();
                    let key = album
                        .id
                        .clone()
                        .unwrap_or_else(|| format!("{}\u{1f}{lead}", normal(&album.name)));
                    add(&mut albums, key, album.id.as_ref(), &album.name, &names);
                }
            };
            // Dal più recente: nomi e copertine sono quelli dell'ultimo ascolto.
            for play in all.iter().rev() {
                count(&play.song, play.at, play.heard, None, None);
            }
            for Added { song, day, listen } in &merge.added {
                let (id, album) = (song.as_str(), &listen.album);
                let same =
                    |a: &&AlbumRef| album.as_ref().is_some_and(|n| normal(n) == normal(&a.name));
                let own = known[id].album.as_ref().filter(same).cloned();
                let album = own.or_else(|| {
                    Some(AlbumRef {
                        id: None,
                        name: album.clone()?,
                    })
                });
                count(id, listen.at, 0, album.as_ref(), listen.thumbnail.as_ref());
                *days.entry(day.clone()).or_default() += 1;
            }

            stats.songs = songs.into_values().collect();
            stats.plays = stats.songs.iter().map(|s| s.plays).sum();
            stats.heard_ms = stats.songs.iter().map(|s| s.heard_ms).sum();
            stats.days = days.into_iter().collect();
            let score = |plays: u32, heard: i64| match ranking {
                Ranking::Plays => (i64::from(plays), heard),
                Ranking::Time => (heard, i64::from(plays)),
            };
            stats.songs.sort_by_cached_key(|s| {
                (
                    Reverse(score(s.plays, s.heard_ms)),
                    Reverse(s.last_at),
                    s.song.id.clone(),
                )
            });
            let sorted = |map: HashMap<String, Stat>| {
                let mut all: Vec<Stat> = map.into_values().collect();
                all.sort_by_cached_key(|s| (Reverse(score(s.plays, s.heard_ms)), s.name.clone()));
                all
            };
            stats.artists = sorted(artists);
            stats.albums = sorted(albums);
            Ok(stats)
        })
    }

    /// Il giorno di un istante, in ora locale.
    pub fn local_day(&self, at: i64) -> Result<(i64, u32, u32)> {
        let day: String = self.read(|c| {
            c.query_row(
                "SELECT date(? / 1000, 'unixepoch', 'localtime')",
                [at],
                |r| r.get(0),
            )
        })?;
        let mut parts = day.split('-').map(|p| p.parse().unwrap_or(1));
        let mut next = || parts.next().unwrap_or(1);
        Ok((next(), next() as u32, next() as u32))
    }

    /// Dall'inizio di un giorno alla fine di un altro, compresi, in ora locale: l'ora legale è già contata.
    pub fn days_range(&self, first: (i64, u32, u32), last: (i64, u32, u32)) -> Result<(i64, i64)> {
        let start = |days: i64| {
            let (y, m, d) = crate::civil(days);
            let day = format!("{y:04}-{m:02}-{d:02}");
            self.read(|c| {
                let at: Option<i64> = c
                    .query_row(
                        "SELECT CAST(strftime('%s', ?, 'utc') AS INTEGER)",
                        [day],
                        |r| r.get(0),
                    )
                    .optional()?;
                Ok(at.unwrap_or(0) * 1000)
            })
        };
        let days = |(y, m, d)| crate::days_from_civil(y, m, d);
        Ok((start(days(first))?, start(days(last) + 1)? - 1))
    }

    /// Gli istanti di un periodo fino a `now`: gli ultimi giorni, o con `calendar` da quando è cominciata la
    /// settimana, il mese, il trimestre… `first_weekday` è 0 per lunedì.
    pub fn period(
        &self,
        period: Period,
        calendar: bool,
        first_weekday: u32,
        now: i64,
    ) -> Result<(i64, i64)> {
        let length = match period {
            Period::Week => 7,
            Period::Month => 30,
            Period::ThreeMonths => 90,
            Period::SixMonths => 180,
            Period::Year => 365,
            Period::All => return Ok((0, now)),
        };
        let today = self.local_day(now)?;
        if !calendar {
            // Alla stessa ora di oggi, anche se nel mezzo cambia l'ora.
            let days = crate::days_from_civil(today.0, today.1, today.2);
            let start = self.days_range(today, today)?.0;
            let then = crate::civil(days - length);
            return Ok((self.days_range(then, then)?.0 + now - start, now));
        }
        let (year, month, day) = today;
        let first = match period {
            Period::Week => {
                let days = crate::days_from_civil(year, month, day);
                // Il primo gennaio 1970 era giovedì.
                let weekday = (days + 3).rem_euclid(7);
                crate::civil(days - (weekday - i64::from(first_weekday % 7)).rem_euclid(7))
            }
            Period::Month => (year, month, 1),
            Period::ThreeMonths => (year, (month - 1) / 3 * 3 + 1, 1),
            Period::SixMonths => (year, (month - 1) / 6 * 6 + 1, 1),
            _ => (year, 1, 1),
        };
        Ok((self.days_range(first, today)?.0, now))
    }

    /// Le settimane da disegnare nella mappa delle abitudini, da lunedì, con gli ascolti di ogni giorno.
    /// `None` dove il giorno è fuori dal periodo. Senza `first` sono le ultime quindici.
    pub fn activity(
        &self,
        days: &[(String, u32)],
        first: Option<i64>,
        now: i64,
    ) -> Result<Vec<Week>> {
        let number = |(y, m, d)| crate::days_from_civil(y, m, d);
        let today = number(self.local_day(now)?);
        let first = first.map(|at| self.local_day(at).map(number)).transpose()?;
        let monday = |day: i64| day - (day + 3).rem_euclid(7);
        let start = first.map_or(monday(today) - 14 * 7, monday);
        let counts: HashMap<&str, u32> = days.iter().map(|(d, n)| (d.as_str(), *n)).collect();
        let cell = |day: i64| {
            if day > today || first.is_some_and(|f| day < f) {
                return None;
            }
            let name = crate::date(day * DAY);
            let plays = counts.get(name.as_str()).copied().unwrap_or(0);
            Some((name, plays))
        };
        let weeks = (start..=today).step_by(7);
        Ok(weeks
            .map(|w| std::array::from_fn(|i| cell(w + i as i64)))
            .collect())
    }

    /// Da quando c'è qualcosa in cronologia.
    pub fn first_play(&self) -> Result<Option<i64>> {
        self.read(|c| c.query_row("SELECT MIN(at) FROM event", [], |r| r.get(0)))
    }
}

/// I segni sull'asse di un grafico: al massimo cinque, a passi di 1, 2 o 5.
pub fn ticks(max: u32) -> Vec<u64> {
    let max = u64::from(max.max(1));
    let rough = max.div_ceil(4);
    let mut magnitude = 1;
    while magnitude * 10 <= rough {
        magnitude *= 10;
    }
    let step = [1, 2, 5, 10]
        .map(|s| s * magnitude)
        .into_iter()
        .find(|s| *s >= rough);
    let step = step.unwrap_or(rough);
    (0..=max.div_ceil(step)).map(|i| i * step).collect()
}

/// Le fasce di colore della mappa: zero, poi al massimo quattro uguali fino a `max`.
pub fn shades(max: u32) -> Vec<std::ops::RangeInclusive<u32>> {
    let (max, count) = (u64::from(max), u64::from(max.min(4)));
    let shade = |i| (max * i / count + 1) as u32..=(max * (i + 1) / count) as u32;
    std::iter::once(0..=0)
        .chain((0..count).map(shade))
        .collect()
}

/// Lascia fuori quello che non deve contare.
pub(crate) const ALLOWED: &str = "NOT EXISTS (SELECT 1 FROM stat_exclusion x WHERE
    x.kind = 'song' AND x.value = song.id
    OR x.kind = 'album' AND x.value = json_extract(song.data, '$.album.id')
    OR x.kind = 'artist' AND x.value IN (SELECT artist_id FROM song_artist WHERE song_id = song.id))";

pub(crate) fn song_stats(
    c: &Connection,
    from: i64,
    to: i64,
    limit: u32,
    by_plays: bool,
) -> Result<Vec<SongStat>> {
    let order = if by_plays {
        "plays DESC, heard DESC, last DESC"
    } else {
        "heard DESC, plays DESC, last DESC"
    };
    let sql = format!(
        "SELECT {SONG}, COUNT(*) AS plays, SUM(e.heard_ms) AS heard, MAX(e.at) AS last, SUM(e.heard_ms > 0)
         FROM event e JOIN song ON song.id = e.song_id
         WHERE e.at BETWEEN ? AND ? AND {ALLOWED} GROUP BY song.id ORDER BY {order} LIMIT ?"
    );
    let stat = |r: &Row| {
        Ok(SongStat {
            song: song_from(r)?,
            plays: r.get(5)?,
            heard_ms: r.get(6)?,
            last_at: r.get(7)?,
            measured: r.get(8)?,
        })
    };
    c.prepare_cached(&sql)?
        .query_map(params![from, to, limit], stat)?
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::song;

    fn ids<'a>(songs: impl IntoIterator<Item = &'a SongStat>) -> String {
        songs.into_iter().map(|s| s.song.id.as_str()).collect()
    }

    #[test]
    fn statistiche() {
        let data = Data::in_memory().unwrap();
        for (id, artist, at, heard) in [
            ("a", "Mina", 1_000_000, 100_000),
            ("b", "Mina", 1_200_000, 150_000),
            ("c", "Lucio", 9_000_000, 200_000),
        ] {
            data.record_play(&song(id, artist), at, heard, None)
                .unwrap();
        }
        let stats = data.stats(0, 10_000_000).unwrap();
        assert_eq!(
            (stats.plays, stats.heard_ms, stats.albums.len()),
            (3, 450_000, 1)
        );
        assert_eq!(
            (stats.artists[0].name.as_str(), stats.artists[0].plays),
            ("Mina", 2)
        );
        assert_eq!(stats.hours.iter().sum::<u32>(), 3);
        assert_eq!(
            stats.longest_session,
            Some(Session {
                started: 900_000,
                plays: 2,
                heard_ms: 250_000
            })
        );
        data.exclude_from_stats("artist", "UCMina", true).unwrap();
        assert_eq!(ids(&data.stats(0, 10_000_000).unwrap().songs), "c");
        data.exclude_from_stats("artist", "UCMina", false).unwrap();
        assert_eq!(data.stats(0, 10_000_000).unwrap().plays, 3);
    }

    #[test]
    fn la_copia_di_youtube_non_conta_due_volte() {
        let data = Data::in_memory().unwrap();
        let at = 100 * DAY;
        data.record_play(&song("a", "Mina"), at, 100_000, None)
            .unwrap();
        for (i, id) in ["a", "a", "a", "b"].iter().enumerate() {
            data.record_remote_play(&song(id, "Mina"), at + i as i64, "YOUTUBE", &i.to_string())
                .unwrap();
        }
        let stats = data
            .stats_with(0, i64::MAX / 2, Ranking::Plays, &[])
            .unwrap();
        assert_eq!(
            (stats.plays, stats.songs[0].plays, stats.songs[0].measured),
            (4, 3, 1)
        );
        assert_eq!(stats.hours.iter().sum::<u32>(), 1);
        assert_eq!(stats.days.iter().map(|d| d.1).sum::<u32>(), 4);
    }

    #[test]
    fn ascolti_di_last_fm() {
        let data = Data::in_memory().unwrap();
        let at = 100 * DAY;
        data.record_play(&song("a", "Mina"), at, 100_000, None)
            .unwrap();
        data.record_play(&song("x", "Nascosto"), at, 100_000, None)
            .unwrap();
        data.exclude_from_stats("song", "x", true).unwrap();
        for id in ["d1", "d2"] {
            let mut song = song(id, "Doppio");
            song.title = "Uguale".into();
            data.record_play(&song, at, 1000, None).unwrap();
        }
        let listen = |title: &str, artist: &str, at| Listen {
            title: title.into(),
            artist: artist.into(),
            album: Some("Disco".into()),
            thumbnail: None,
            at,
        };
        let listens = [
            listen("titolo  A", "mina", at + 1),
            listen("Titolo a", "Mina", at + 2),
            listen("Titolo x", "Nascosto", at),
            listen("Uguale", "Doppio", at),
            listen("Nuovo", "Mina", at + 3),
        ];
        let stats = data
            .stats_with(0, i64::MAX / 2, Ranking::Plays, &listens)
            .unwrap();
        assert_eq!((stats.scrobbles, stats.ambiguous), (3, 1));
        // Uno dei due c'era già; il brano nuovo si aggiunge e l'artista si riconosce dal nome.
        assert_eq!(
            (stats.songs[0].song.id.as_str(), stats.songs[0].plays),
            ("a", 2)
        );
        let new = stats.songs.iter().find(|s| !s.is_playable()).unwrap();
        assert_eq!(new.song.artists[0].id.as_deref(), Some("UCMina"));
        assert_eq!(
            new.song.album.as_ref().unwrap().id.as_deref(),
            Some("MPREb1")
        );
        assert_eq!((stats.plays, stats.artists[0].plays), (5, 3));
        assert_eq!(stats.days.iter().map(|d| d.1).sum::<u32>(), 5);
    }

    #[test]
    fn periodi() {
        let data = Data::in_memory().unwrap();
        // Mezzogiorno UTC del 18 novembre 2026, un mercoledì.
        let now = crate::days_from_civil(2026, 11, 18) * DAY + DAY / 2;
        let start = |period, first| {
            let from = data.period(period, true, first, now).unwrap().0;
            data.local_day(from).unwrap()
        };
        assert_eq!(start(Period::Week, 0), (2026, 11, 16));
        assert_eq!(start(Period::Week, 6), (2026, 11, 15));
        assert_eq!(start(Period::Month, 0), (2026, 11, 1));
        assert_eq!(start(Period::ThreeMonths, 0), (2026, 10, 1));
        assert_eq!(start(Period::SixMonths, 0), (2026, 7, 1));
        assert_eq!(start(Period::Year, 0), (2026, 1, 1));
        assert_eq!(data.period(Period::All, true, 0, now).unwrap(), (0, now));
        let from = data.period(Period::Week, false, 0, now).unwrap().0;
        assert_eq!(data.local_day(from).unwrap(), (2026, 11, 11));
        let (from, to) = data.days_range((2026, 12, 31), (2026, 12, 31)).unwrap();
        assert_eq!(to - from + 1, DAY);
        assert_eq!(data.local_day(to).unwrap(), (2026, 12, 31));
    }

    #[test]
    fn mappa_e_assi() {
        let data = Data::in_memory().unwrap();
        let now = crate::days_from_civil(2026, 11, 18) * DAY + DAY / 2;
        let days = [("2026-11-17".to_string(), 3)];
        let weeks = data.activity(&days, None, now).unwrap();
        assert_eq!(weeks.len(), 15);
        assert_eq!(weeks[14][1], Some(("2026-11-17".into(), 3)));
        assert_eq!(
            (&weeks[14][2], &weeks[14][3]),
            (&Some(("2026-11-18".into(), 0)), &None)
        );
        let weeks = data.activity(&days, Some(now - DAY), now).unwrap();
        assert_eq!((weeks.len(), &weeks[0][0]), (1, &None));
        assert_eq!(ticks(0), [0, 1]);
        assert_eq!(ticks(7), [0, 2, 4, 6, 8]);
        assert_eq!(ticks(41), [0, 20, 40, 60]);
        assert_eq!(shades(0).len(), 1);
        assert_eq!(shades(2), [0..=0, 1..=1, 2..=2]);
        assert_eq!(shades(10), [0..=0, 1..=2, 3..=5, 6..=7, 8..=10]);
    }
}
