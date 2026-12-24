//! Gli ascolti di un anno uno per uno, per raccontarli: chi, che giorno, a che ora e per quanto.

use super::*;

/// Un ascolto. `song` è il posto in [`Diary::songs`].
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub song: usize,
    /// `2026-12-23`, ora locale.
    pub day: String,
    /// Di YouTube si sa il giorno, non l'ora.
    pub hour: Option<u8>,
    pub heard_ms: i64,
}

#[derive(Debug, Clone, Default)]
pub struct Diary {
    pub songs: Vec<Song>,
    /// Dal primo all'ultimo.
    pub plays: Vec<Heard>,
    /// C'era già qualche ascolto prima: solo così si può dire che cosa è nuovo.
    pub knows_before: bool,
    /// I brani e gli artisti (nome minuscolo) sentiti anche prima.
    pub old_songs: HashSet<usize>,
    pub old_artists: HashSet<String>,
}

impl Data {
    /// Gli stessi ascolti che contano le statistiche, senza sommarli.
    pub fn diary(&self, from: i64, to: i64, listens: &[Listen]) -> Result<Diary> {
        self.read(|c| {
            let all = merge_sources(plays(c, from, to)?);
            let mut read = c.prepare_cached(&format!("SELECT {SONG} FROM song WHERE id = ?"))?;
            let mut known: HashMap<String, Song> = HashMap::new();
            let mut counts: HashMap<(String, String), u32> = HashMap::new();
            for play in &all {
                if !known.contains_key(&play.song) {
                    known.insert(play.song.clone(), read.query_row([&play.song], song_from)?);
                }
                *counts.entry((play.song.clone(), play.day.clone())).or_default() += 1;
            }
            let merge = merge_listens(c, listens, &known, &counts)?;
            known.extend(merge.songs);
            let mut hour = c.prepare("SELECT CAST(strftime('%H', ? / 1000, 'unixepoch', 'localtime') AS INTEGER)")?;
            let mut timed: Vec<(i64, String, String, Option<u8>, i64)> = Vec::with_capacity(all.len() + merge.added.len());
            for play in all {
                let precise = play.is_precise().then_some(play.hour as u8);
                timed.push((play.at, play.song, play.day, precise, play.heard));
            }
            for one in merge.added {
                let at = one.listen.at;
                timed.push((at, one.song, one.day, Some(hour.query_row([at], |r| r.get(0))?), 0));
            }
            timed.sort_by_key(|t| t.0);

            let mut diary = Diary::default();
            let mut places: HashMap<String, usize> = HashMap::new();
            for (_, id, day, hour, heard_ms) in timed {
                let next = diary.songs.len();
                let song = *places.entry(id).or_insert_with_key(|id| {
                    diary.songs.push(known[id].clone());
                    next
                });
                diary.plays.push(Heard { song, day, hour, heard_ms });
            }
            let mut before = c.prepare(&format!(
                "SELECT {SONG} FROM song WHERE id IN (SELECT song_id FROM event WHERE at < ?) AND {ALLOWED}"
            ))?;
            for song in before.query_map([from], song_from)? {
                let song = song?;
                diary.knows_before = true;
                diary.old_songs.extend(places.get(&song.id));
                diary.old_artists.extend(song.artists.iter().map(|a| normal(&a.name)));
            }
            Ok(diary)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::days_from_civil;

    fn song(id: &str, artist: &str) -> Song {
        Song {
            id: id.into(),
            title: format!("Brano {id}"),
            artists: vec![ArtistRef { id: None, name: artist.into() }],
            ..Default::default()
        }
    }

    #[test]
    fn a_diary_keeps_every_play_and_knows_what_is_new() {
        let data = Data::in_memory().unwrap();
        let noon = |year, month, day| days_from_civil(year, month, day) * DAY + DAY / 2;
        data.record_play(&song("a", "Marea"), noon(2025, 5, 1), 60_000, None).unwrap();
        for (id, artist, day) in [("a", "Marea", 3), ("b", "Nadir", 1), ("a", "Marea", 9)] {
            data.record_play(&song(id, artist), noon(2026, 2, day), 90_000, None).unwrap();
        }
        let listen = Listen { title: "Altro".into(), artist: "Vera".into(), album: None, thumbnail: None, at: noon(2026, 2, 5) };
        let diary = data.diary(noon(2026, 1, 1), noon(2026, 12, 1), &[listen]).unwrap();
        let days: Vec<&str> = diary.plays.iter().map(|p| p.day.as_str()).collect();
        assert_eq!(days, ["2026-02-01", "2026-02-03", "2026-02-05", "2026-02-09"]);
        assert_eq!(diary.songs.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["Brano b", "Brano a", "Altro"]);
        assert!(diary.knows_before && diary.old_songs == HashSet::from([1]));
        assert!(diary.old_artists.contains("marea") && !diary.old_artists.contains("nadir"));
        assert!(diary.plays.iter().all(|p| p.hour.is_some()));
        // Lo stesso totale delle statistiche.
        let stats = data.stats(noon(2026, 1, 1), noon(2026, 12, 1)).unwrap();
        assert_eq!(stats.heard_ms, diary.plays.iter().map(|p| p.heard_ms).sum::<i64>());
    }
}
