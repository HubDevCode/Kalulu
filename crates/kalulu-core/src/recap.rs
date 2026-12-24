//! Il riepilogo dell'anno: i capitoli da raccontare, con i loro numeri già pronti.

use kalulu_data::{Data, Listen, Ranking, Result, SavedItem, Stat, Stats, days_from_civil};
use kalulu_services::lastfm::Played;
use kalulu_youtube::YouTube;
use kalulu_youtube::pages::Song;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

const YEARS: &str = "album_year";
const MAX_FETCHES: usize = 15;
const FETCH_TIME: Duration = Duration::from_secs(10);

/// I capitoli, nell'ordine in cui si raccontano. Ci sono solo quelli che hanno qualcosa da dire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Chapter {
    Cover,
    /// Quanto tempo.
    Time,
    /// A che ore.
    Hours,
    Songs,
    /// Più giorni di fila e sessione più lunga.
    Streak,
    Artists,
    /// Tutti gli artisti insieme.
    Mix,
    /// Il giorno con più ascolti.
    Day,
    Albums,
    ListeningAge,
    Summary,
}

/// Quanti anni avrebbe chi ascolta musica di quegli anni.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListeningAge {
    pub age: i32,
    pub average_year: i32,
    /// Il decennio più ascoltato: 1980.
    pub decade: i32,
}

#[derive(Debug, Clone, Default)]
pub struct Recap {
    pub year: i64,
    pub stats: Stats,
    pub chapters: Vec<Chapter>,
    /// Primo e ultimo giorno di fila più lunghi, e quanti sono.
    pub streak: Option<(String, String, u32)>,
    pub biggest_day: Option<(String, u32)>,
    /// Le ore da disegnare, in ordine: salta il pezzo di giornata senza musica.
    pub hours: Vec<usize>,
    pub age: Option<ListeningAge>,
    /// Il brano da far sentire durante ogni capitolo.
    pub soundtrack: Vec<(Chapter, Song)>,
}

/// In dicembre la home invita ad aprire il riepilogo, dal 3 finché non lo si toglie.
/// `dismissed` è l'anno in cui è stato tolto l'ultima volta.
pub fn card_due((year, month, day): (i64, u32, u32), dismissed: i64) -> bool {
    month == 12 && day >= 3 && dismissed != year
}

/// Gli ascolti di Last.fm come li vogliono le statistiche.
pub fn listens(played: Vec<Played>) -> Vec<Listen> {
    let listen = |p: Played| {
        Some(Listen {
            at: p.at? as i64 * 1000,
            title: p.title,
            artist: p.artist,
            album: p.album,
            thumbnail: p.thumbnail,
        })
    };
    played.into_iter().filter_map(listen).collect()
}

fn number(day: &str) -> i64 {
    let mut parts = day.split('-').map(|p| p.parse::<i64>().unwrap_or(1));
    let mut next = || parts.next().unwrap_or(1);
    days_from_civil(next(), next() as u32, next() as u32)
}

fn streak(days: &[(String, u32)]) -> Option<(String, String, u32)> {
    let days: Vec<_> = days.iter().filter(|d| d.1 > 0).map(|d| &d.0).collect();
    let mut best: Option<(usize, usize)> = None;
    let mut start = 0;
    for i in 0..days.len() {
        if i > 0 && number(days[i - 1]) + 1 != number(days[i]) {
            start = i;
        }
        if best.is_none_or(|(a, b)| i - start > b - a) {
            best = Some((start, i));
        }
    }
    best.map(|(a, b)| (days[a].clone(), days[b].clone(), (b - a + 1) as u32))
}

/// Le ore tolto il buco più lungo, lasciandone un po' ai lati: almeno nove quando si può.
fn listening_window(hours: &[u32; 24]) -> Vec<usize> {
    let (mut gap_start, mut gap) = (0, 0);
    for start in 0..24 {
        if hours[start] == 0 && hours[(start + 23) % 24] > 0 {
            let length = (0..24).take_while(|i| hours[(start + i) % 24] == 0).count();
            if length > gap {
                (gap_start, gap) = (start, length);
            }
        }
    }
    let end = gap_start + gap;
    if gap < 2 {
        return (0..24).map(|i| (end + i) % 24).collect();
    }
    let margin = ((10 - (24 - gap as i32)) / 2).clamp(1, gap as i32 / 2) as usize;
    (0..24 - gap + margin * 2)
        .map(|i| (end - margin + i) % 24)
        .collect()
}

fn valid(year: i32, last: i32) -> Option<i32> {
    (1920..=last).contains(&year).then_some(year)
}

fn age(
    entries: impl Iterator<Item = (Option<i32>, f64)>,
    min: usize,
    last: i32,
) -> Option<ListeningAge> {
    let (mut sum, mut total, mut count) = (0.0, 0.0, 0);
    let mut decades: BTreeMap<i32, f64> = BTreeMap::new();
    for (year, weight) in entries {
        let Some(year) = year.filter(|_| weight > 0.0) else {
            continue;
        };
        sum += f64::from(year) * weight;
        total += weight;
        count += 1;
        *decades.entry(year / 10 * 10).or_default() += weight;
    }
    if count < min || total <= 0.0 {
        return None;
    }
    let average = ((sum / total).round() as i32).clamp(1920, last);
    let decade = decades.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))?.0;
    Some(ListeningAge {
        age: (last - average + 18).clamp(13, 99),
        average_year: average,
        decade,
    })
}

/// Gli anni degli album: prima quelli che si sanno già, poi quindici al massimo da YouTube.
fn album_years(
    data: &Data,
    youtube: Option<&YouTube>,
    stats: &Stats,
    last: i32,
) -> Result<HashMap<String, i32>> {
    let mut years: HashMap<String, i32> = data.all::<i32>(YEARS)?.into_iter().collect();
    for saved in data.saved_albums(false)? {
        if let SavedItem::Album(album) = saved.item
            && let Some(year) = album.year.and_then(|y| y.parse().ok())
        {
            years.insert(album.id, year);
        }
    }
    let of_songs = stats
        .songs
        .iter()
        .filter_map(|s| s.song.album.as_ref()?.id.as_ref());
    let wanted = of_songs.chain(stats.albums.iter().filter_map(|a| a.id.as_ref()));
    let mut seen = HashSet::new();
    let missing: Vec<String> = wanted
        .filter(|id| {
            id.starts_with("MPRE") || id.starts_with("FEmusic_library_privately_owned_release")
        })
        .filter(|id| !years.contains_key(*id) && seen.insert(*id))
        .take(MAX_FETCHES)
        .cloned()
        .collect();
    if let Some(youtube) = youtube {
        let (send, receive) = channel();
        for id in missing {
            let (youtube, send) = (youtube.clone(), send.clone());
            std::thread::spawn(move || {
                if let Ok(Some(year)) = youtube.album_year(&id) {
                    let _ = send.send((id, year));
                }
            });
        }
        drop(send);
        let end = Instant::now() + FETCH_TIME;
        while let Ok((id, year)) =
            receive.recv_timeout(end.saturating_duration_since(Instant::now()))
        {
            data.put(YEARS, &id, &year)?;
            years.insert(id, year);
        }
    }
    years.retain(|_, y| valid(*y, last).is_some());
    Ok(years)
}

fn listening_age(stats: &Stats, years: &HashMap<String, i32>, last: i32) -> Option<ListeningAge> {
    let weight = |heard: i64, plays: u32| {
        let heard = if heard > 0 {
            heard
        } else {
            i64::from(plays) * 60_000
        };
        heard as f64
    };
    let songs = stats.songs.iter().map(|s| {
        let album = s.song.album.as_ref().and_then(|a| a.id.as_ref());
        (
            album.and_then(|a| years.get(a)).copied(),
            weight(s.heard_ms, s.plays),
        )
    });
    let albums = stats.albums.iter().map(|a| {
        let year = a.id.as_ref().and_then(|id| years.get(id));
        (year.copied(), weight(a.heard_ms, a.plays))
    });
    age(songs, 3, last).or_else(|| age(albums, 2, last))
}

fn chapters(stats: &Stats, has_age: bool) -> Vec<Chapter> {
    let played = stats.days.iter().any(|d| d.1 > 0);
    let all = [
        (Chapter::Cover, true),
        (Chapter::Time, stats.heard_ms > 0),
        (Chapter::Hours, stats.hours.iter().any(|h| *h > 0)),
        (Chapter::Songs, !stats.songs.is_empty()),
        (Chapter::Streak, played),
        (Chapter::Artists, !stats.artists.is_empty()),
        (Chapter::Mix, stats.artists.len() >= 4),
        (Chapter::Day, played),
        (Chapter::Albums, !stats.albums.is_empty()),
        (Chapter::ListeningAge, has_age),
        (Chapter::Summary, true),
    ];
    all.into_iter().filter(|c| c.1).map(|c| c.0).collect()
}

fn soundtrack(stats: &Stats, chapters: &[Chapter]) -> Vec<(Chapter, Song)> {
    let songs: Vec<&Song> = stats
        .songs
        .iter()
        .filter(|s| s.is_playable())
        .take(500)
        .map(|s| &s.song)
        .collect();
    let by_artist = |artist: Option<&Stat>| {
        let artist = artist?;
        songs.iter().find(|s| {
            s.artists.iter().any(|a| match &artist.id {
                Some(id) => a.id.as_ref() == Some(id),
                None => a.name.to_lowercase() == artist.name.to_lowercase(),
            })
        })
    };
    let of_album = || {
        let wanted = stats.albums.first()?;
        songs.iter().find(|s| {
            s.album.as_ref().is_some_and(|a| match &wanted.id {
                Some(id) => a.id.as_ref() == Some(id),
                // Il solo nome non basta: serve anche un artista del disco.
                None => {
                    a.name.to_lowercase() == wanted.name.to_lowercase()
                        && s.artists.iter().any(|x| wanted.artists.contains(&x.name))
                }
            })
        })
    };
    let pick = |chapter: &Chapter| {
        let song = match chapter {
            Chapter::Songs | Chapter::Summary => None,
            Chapter::Cover => songs.get(1),
            Chapter::Time => songs.get(2),
            Chapter::Hours => songs.get(3),
            Chapter::Streak => songs.get(4),
            Chapter::Day => songs.get(5),
            Chapter::ListeningAge => songs.get(6),
            Chapter::Artists => by_artist(stats.artists.first()),
            Chapter::Mix => by_artist(stats.artists.get(1)),
            Chapter::Albums => of_album(),
        };
        let song = song.or(songs.first())?;
        Some((*chapter, (*song).clone()))
    };
    chapters.iter().filter_map(pick).collect()
}

impl Recap {
    /// Il riepilogo dell'anno di `now`; il primo gennaio è ancora quello dell'anno prima.
    /// Con `youtube` cerca gli anni degli album che mancano, e ci mette al massimo dieci secondi.
    /// `None` se quell'anno non si è ascoltato niente.
    pub fn build(
        data: &Data,
        youtube: Option<&YouTube>,
        listens: &[Listen],
        now: i64,
    ) -> Result<Option<Self>> {
        let mut today = data.local_day(now)?;
        if (today.1, today.2) == (1, 1) {
            today = (today.0 - 1, 12, 31);
        }
        let year = today.0;
        let (from, to) = data.days_range((year, 1, 1), today)?;
        let to = to.min(now);
        let listens: Vec<Listen> = listens
            .iter()
            .filter(|l| (from..=to).contains(&l.at))
            .cloned()
            .collect();
        let stats = data.stats_with(from, to, Ranking::Time, &listens)?;
        if stats.plays == 0 {
            return Ok(None);
        }
        let years = album_years(data, youtube, &stats, year as i32)?;
        let age = listening_age(&stats, &years, year as i32);
        let chapters = chapters(&stats, age.is_some());
        Ok(Some(Self {
            year,
            streak: streak(&stats.days),
            // A parità vince il primo.
            biggest_day: stats.days.iter().rev().max_by_key(|d| d.1).cloned(),
            hours: listening_window(&stats.hours),
            soundtrack: soundtrack(&stats, &chapters),
            chapters,
            age,
            stats,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalulu_youtube::pages::{Album, AlbumRef, ArtistRef};

    fn song(id: usize, album: usize) -> Song {
        Song {
            id: format!("s{id}"),
            title: format!("Brano {id}"),
            artists: vec![ArtistRef {
                id: None,
                name: format!("Artista {id}"),
            }],
            album: Some(AlbumRef {
                id: Some(format!("MPREb{album}")),
                name: format!("Disco {album}"),
            }),
            ..Default::default()
        }
    }

    #[test]
    fn riepilogo() {
        const DAY: i64 = 86_400_000;
        let data = Data::in_memory().unwrap();
        let noon = |month, day| days_from_civil(2026, month, day) * DAY + DAY / 2;
        assert!(
            Recap::build(&data, None, &[], noon(12, 5))
                .unwrap()
                .is_none()
        );
        for (id, month, day) in [(0, 3, 1), (1, 3, 2), (2, 3, 3), (3, 5, 9), (0, 5, 9)] {
            let heard = 300_000 - id as u64 * 1000;
            data.record_play(&song(id, id % 2), noon(month, day), heard, None)
                .unwrap();
        }
        data.record_play(&song(9, 9), days_from_civil(2025, 6, 1) * DAY, 1000, None)
            .unwrap();
        for (id, year) in [(0, "1982"), (1, "2026")] {
            let album = Album {
                id: format!("MPREb{id}"),
                title: format!("Disco {id}"),
                year: Some(year.into()),
                ..Default::default()
            };
            data.save(&SavedItem::Album(album)).unwrap();
        }
        // Il primo gennaio si racconta ancora l'anno finito.
        let new_year = days_from_civil(2027, 1, 1) * DAY + DAY / 2;
        let recap = Recap::build(&data, None, &[], new_year).unwrap().unwrap();
        assert_eq!((recap.year, recap.stats.plays), (2026, 5));
        assert_eq!(
            recap.streak,
            Some(("2026-03-01".into(), "2026-03-03".into(), 3))
        );
        assert_eq!(recap.biggest_day, Some(("2026-05-09".into(), 2)));
        assert_eq!(recap.chapters.len(), 11);
        let age = recap.age.unwrap();
        assert_eq!((age.decade, age.average_year, age.age), (1980, 2000, 44));
        assert_eq!(recap.soundtrack.len(), 11);
        assert_eq!(recap.soundtrack[0].1.id, "s1");
        assert_eq!(recap.soundtrack[3].1.id, "s0");
        assert_eq!(recap.stats.songs[0].song.id, "s0");
    }

    #[test]
    fn ore_e_invito() {
        let mut hours = [0; 24];
        hours[22] = 1;
        hours[1] = 2;
        let window = listening_window(&hours);
        assert_eq!((window.len(), window[0]), (10, 19));
        assert!(window.contains(&22) && window.contains(&1));
        assert_eq!(listening_window(&[1; 24]), (0..24).collect::<Vec<_>>());
        assert_eq!(listening_window(&[0; 24]).len(), 24);
        assert!(card_due((2026, 12, 3), 2025));
        assert!(!card_due((2026, 12, 2), 0) && !card_due((2026, 12, 9), 2026));
        assert!(!card_due((2026, 11, 9), 0));
    }
}
