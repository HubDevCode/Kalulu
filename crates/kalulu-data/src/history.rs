//! Cronologia e statistiche, con le domande che fa Meld.

use crate::{Area, Data, Result, SONG, now_ms, put_song, song_from};
use kalulu_youtube::pages::Song;
use rusqlite::{Connection, Row, params};
use std::collections::HashMap;

const DAY: i64 = 86_400_000;
/// Una pausa più lunga di così divide due sessioni.
const SESSION_GAP: i64 = 15 * 60_000;

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryEntry {
    pub id: i64,
    pub at: i64,
    pub heard_ms: i64,
    pub song: Song,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SongStat {
    pub song: Song,
    pub plays: u32,
    pub heard_ms: i64,
}

/// Un artista o un album nelle statistiche.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stat {
    pub id: Option<String>,
    pub name: String,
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
    /// Ascolti per ora del giorno, ora locale.
    pub hours: [u32; 24],
    /// Ascolti per giorno (`2026-12-23`), ora locale.
    pub days: Vec<(String, u32)>,
    pub longest_session: Option<Session>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Session {
    pub started: i64,
    pub plays: u32,
    pub heard_ms: i64,
}

fn songs(c: &Connection, sql: &str, args: impl rusqlite::Params) -> Result<Vec<Song>> {
    c.prepare_cached(sql)?.query_map(args, song_from)?.collect()
}

fn longest_session(plays: &[(i64, i64)]) -> Option<Session> {
    let mut best: Option<Session> = None;
    let mut current: Option<(Session, i64)> = None;
    for &(at, heard) in plays.iter().filter(|p| p.1 > 0) {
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
                heard_ms: heard,
            },
        };
        current = Some((session, at));
        if best.is_none_or(|b| session.heard_ms > b.heard_ms) {
            best = Some(session);
        }
    }
    best
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlayValues {
    pub plays: i64,
    pub heard_ms: i64,
    pub last_at: i64,
}

impl Data {
    /// Registra un ascolto. Chi chiama decide se è durato abbastanza.
    pub fn record_play(
        &self,
        song: &Song,
        at: i64,
        heard_ms: u64,
        playlist: Option<&str>,
    ) -> Result<i64> {
        self.write(Area::History, |t| {
            put_song(t, song)?;
            t.execute(
                "INSERT INTO event(song_id, at, heard_ms, playlist_id) VALUES (?, ?, ?, ?)",
                params![song.id, at, heard_ms, playlist],
            )?;
            let id = t.last_insert_rowid();
            t.execute(
                "UPDATE song SET play_ms = play_ms + ? WHERE id = ?",
                params![heard_ms, song.id],
            )?;
            Ok(id)
        })
    }

    /// Un ascolto fatto su un altro dispositivo. Falso se c'era già.
    pub fn record_remote_play(
        &self,
        song: &Song,
        at: i64,
        source: &str,
        token: &str,
    ) -> Result<bool> {
        self.write(Area::History, |t| {
            put_song(t, song)?;
            let sql = "INSERT OR IGNORE INTO event(song_id, at, heard_ms, source, remote_token) VALUES (?, ?, 0, ?, ?)";
            Ok(t.execute(sql, params![song.id, at, source, token])? > 0)
        })
    }

    pub fn history(&self, search: &str, limit: u32, offset: u32) -> Result<Vec<HistoryEntry>> {
        self.read(|c| {
            let sql = format!(
                "SELECT {SONG}, e.id, e.at, e.heard_ms FROM event e JOIN song ON song.id = e.song_id
                 WHERE ?1 = '' OR instr(lower(song.title || ' ' || song.artist), lower(?1)) > 0
                 ORDER BY e.at DESC, e.id DESC LIMIT ?2 OFFSET ?3"
            );
            let entry = |r: &Row| {
                Ok(HistoryEntry {
                    song: song_from(r)?,
                    id: r.get(5)?,
                    at: r.get(6)?,
                    heard_ms: r.get(7)?,
                })
            };
            c.prepare_cached(&sql)?
                .query_map(params![search.trim(), limit, offset], entry)?
                .collect()
        })
    }

    pub fn delete_history(&self, ids: &[i64]) -> Result<()> {
        self.write(Area::History, |t| {
            for id in ids {
                t.execute(
                    "UPDATE song SET play_ms = MAX(0, play_ms - (SELECT heard_ms FROM event WHERE id = ?1))
                     WHERE id = (SELECT song_id FROM event WHERE id = ?1)",
                    [id],
                )?;
                t.execute("DELETE FROM event WHERE id = ?", [id])?;
            }
            Ok(())
        })
    }

    pub fn clear_history(&self) -> Result<()> {
        self.write(Area::History, |t| {
            t.execute_batch("DELETE FROM event; UPDATE song SET play_ms = 0;")
        })
    }

    /// I brani simili a uno ascoltato: da qui nascono le scelte rapide.
    pub fn set_related(&self, song_id: &str, related: &[Song]) -> Result<()> {
        self.write(Area::Songs, |t| {
            t.execute("DELETE FROM related WHERE song_id = ?", [song_id])?;
            for song in related {
                put_song(t, song)?;
                t.execute(
                    "INSERT OR IGNORE INTO related VALUES (?, ?)",
                    [song_id, &song.id],
                )?;
            }
            Ok(())
        })
    }

    pub fn has_related(&self, song_id: &str) -> Result<bool> {
        self.read(|c| {
            c.prepare_cached("SELECT 1 FROM related WHERE song_id = ? LIMIT 1")?
                .exists([song_id])
        })
    }

    /// Brani simili agli ultimi cinque ascoltati, ai cinque della settimana e ai dieci di sempre.
    pub fn quick_picks(&self) -> Result<Vec<Song>> {
        let sql = format!(
            "SELECT {SONG} FROM (SELECT related_id, COUNT(*) AS times FROM related WHERE song_id IN (
                 SELECT song_id FROM (SELECT song_id FROM event ORDER BY id DESC LIMIT 5)
                 UNION SELECT song_id FROM (SELECT song_id FROM event WHERE at > ?1 GROUP BY song_id
                     ORDER BY SUM(heard_ms) DESC LIMIT 5)
                 UNION SELECT id FROM (SELECT id FROM song ORDER BY play_ms DESC LIMIT 10)
             ) GROUP BY related_id) r JOIN song ON song.id = r.related_id ORDER BY r.times DESC LIMIT 100"
        );
        self.read(|c| songs(c, &sql, [now_ms() - 7 * DAY]))
    }

    /// Brani ascoltati molto più di un mese fa e quasi più da allora.
    pub fn forgotten_favorites(&self) -> Result<Vec<Song>> {
        let sql = format!(
            "SELECT {SONG} FROM (SELECT song_id, SUM(CASE WHEN at < ?1 THEN heard_ms ELSE 0 END) AS old,
                    SUM(CASE WHEN at > ?1 THEN heard_ms ELSE 0 END) AS new
                 FROM event GROUP BY song_id HAVING SUM(at < ?1) > 0) t
             JOIN song ON song.id = t.song_id WHERE 0.2 * t.old > t.new ORDER BY t.old LIMIT 100"
        );
        self.read(|c| songs(c, &sql, [now_ms() - 30 * DAY]))
    }

    /// I più ascoltati tra due date, per tempo o per numero di ascolti.
    pub fn most_played(
        &self,
        from: i64,
        to: i64,
        limit: u32,
        by_plays: bool,
    ) -> Result<Vec<SongStat>> {
        self.read(|c| song_stats(c, from, to, limit, by_plays))
    }

    /// Le playlist "più ascoltati" della settimana (7) e del mese (30): trenta brani.
    pub fn top_of_days(&self, days: i64) -> Result<Vec<Song>> {
        let now = now_ms();
        Ok(self
            .most_played(now - days * DAY, now, 30, true)?
            .into_iter()
            .map(|s| s.song)
            .collect())
    }

    /// Per ogni brano quante volte, per quanto tempo e quando è stato ascoltato l'ultima volta.
    pub fn play_values(&self) -> Result<HashMap<String, PlayValues>> {
        self.read(|c| {
            let mut query = c.prepare(
                "SELECT song_id, COUNT(*), SUM(heard_ms), MAX(at) FROM event GROUP BY song_id",
            )?;
            let row = |r: &rusqlite::Row| {
                let values = PlayValues {
                    plays: r.get(1)?,
                    heard_ms: r.get(2)?,
                    last_at: r.get(3)?,
                };
                Ok((r.get(0)?, values))
            };
            query.query_map([], row)?.collect()
        })
    }

    /// Non conta più un brano (`song`), un artista (`artist`) o un album (`album`) nelle statistiche.
    pub fn exclude_from_stats(&self, kind: &str, value: &str, excluded: bool) -> Result<()> {
        self.write(Area::History, |t| {
            let sql = if excluded {
                "INSERT OR IGNORE INTO stat_exclusion VALUES (?, ?)"
            } else {
                "DELETE FROM stat_exclusion WHERE kind = ? AND value = ?"
            };
            t.execute(sql, [kind, value]).map(drop)
        })
    }

    pub fn stats(&self, from: i64, to: i64) -> Result<Stats> {
        self.read(|c| {
            let mut stats = Stats { songs: song_stats(c, from, to, u32::MAX, false)?, ..Default::default() };
            let (mut artists, mut albums) = (HashMap::new(), HashMap::new());
            for s in &stats.songs {
                stats.plays += s.plays;
                stats.heard_ms += s.heard_ms;
                let add = |map: &mut HashMap<String, Stat>, id: Option<&String>, name: &str, cover: Option<&String>| {
                    let stat = map.entry(id.cloned().unwrap_or_else(|| name.to_lowercase())).or_default();
                    if stat.name.is_empty() {
                        *stat = Stat { id: id.cloned(), name: name.into(), thumbnail: cover.cloned(), ..Default::default() };
                    }
                    stat.plays += s.plays;
                    stat.heard_ms += s.heard_ms;
                };
                for artist in &s.song.artists {
                    add(&mut artists, artist.id.as_ref(), &artist.name, None);
                }
                if let Some(album) = &s.song.album {
                    add(&mut albums, album.id.as_ref(), &album.name, s.song.thumbnail.as_ref());
                }
            }
            let sorted = |map: HashMap<String, Stat>| {
                let mut all: Vec<Stat> = map.into_values().collect();
                all.sort_by(|a, b| (b.heard_ms, b.plays).cmp(&(a.heard_ms, a.plays)).then_with(|| a.name.cmp(&b.name)));
                all
            };
            stats.artists = sorted(artists);
            stats.albums = sorted(albums);
            let bucket = |format: &str| {
                format!(
                    "SELECT strftime('{format}', e.at / 1000, 'unixepoch', 'localtime') AS b, COUNT(*) FROM event e
                     JOIN song ON song.id = e.song_id WHERE e.at BETWEEN ? AND ? AND {ALLOWED} GROUP BY b ORDER BY b"
                )
            };
            let pair = |r: &Row| Ok((r.get::<_, String>(0)?, r.get(1)?));
            stats.days = c.prepare_cached(&bucket("%Y-%m-%d"))?.query_map([from, to], pair)?.collect::<Result<_>>()?;
            for hour in c.prepare_cached(&bucket("%H"))?.query_map([from, to], pair)? {
                let (hour, plays) = hour?;
                if let Some(slot) = hour.parse::<usize>().ok().and_then(|h| stats.hours.get_mut(h)) {
                    *slot = plays;
                }
            }
            let sql = format!(
                "SELECT e.at, e.heard_ms FROM event e JOIN song ON song.id = e.song_id
                 WHERE e.at BETWEEN ? AND ? AND {ALLOWED} ORDER BY e.at"
            );
            let mut query = c.prepare_cached(&sql)?;
            let plays = query.query_map([from, to], |r| Ok((r.get(0)?, r.get(1)?)))?;
            stats.longest_session = longest_session(&plays.collect::<Result<Vec<_>>>()?);
            Ok(stats)
        })
    }
}

/// Lascia fuori quello che non deve contare.
const ALLOWED: &str = "NOT EXISTS (SELECT 1 FROM stat_exclusion x WHERE
    x.kind = 'song' AND x.value = song.id
    OR x.kind = 'album' AND x.value = json_extract(song.data, '$.album.id')
    OR x.kind = 'artist' AND x.value IN (SELECT artist_id FROM song_artist WHERE song_id = song.id))";

fn song_stats(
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
        "SELECT {SONG}, COUNT(*) AS plays, SUM(e.heard_ms) AS heard, MAX(e.at) AS last
         FROM event e JOIN song ON song.id = e.song_id
         WHERE e.at BETWEEN ? AND ? AND {ALLOWED} GROUP BY song.id ORDER BY {order} LIMIT ?"
    );
    let stat = |r: &Row| {
        Ok(SongStat {
            song: song_from(r)?,
            plays: r.get(5)?,
            heard_ms: r.get(6)?,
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

    fn ids<'a>(songs: impl IntoIterator<Item = &'a Song>) -> String {
        songs.into_iter().map(|s| s.id.as_str()).collect()
    }

    #[test]
    fn cronologia_e_tempo_ascoltato() {
        let data = Data::in_memory().unwrap();
        data.record_play(&song("a", "Mina"), 1000, 40_000, None)
            .unwrap();
        let second = data
            .record_play(&song("a", "Mina"), 2000, 50_000, None)
            .unwrap();
        data.record_play(&song("b", "Lucio"), 3000, 60_000, Some("LP1"))
            .unwrap();
        assert_eq!(
            ids(data.history("", 10, 0).unwrap().iter().map(|e| &e.song)),
            "baa"
        );
        assert_eq!(data.history("luci", 10, 0).unwrap().len(), 1);
        data.delete_history(&[second]).unwrap();
        assert_eq!(data.song("a").unwrap().unwrap().play_ms, 40_000);
        assert!(
            data.record_remote_play(&song("c", "Mina"), 5, "YOUTUBE", "t1")
                .unwrap()
        );
        assert!(
            !data
                .record_remote_play(&song("c", "Mina"), 5, "YOUTUBE", "t1")
                .unwrap()
        );
        data.clear_history().unwrap();
        assert!(data.history("", 10, 0).unwrap().is_empty());
    }

    #[test]
    fn scelte_rapide_e_preferiti_dimenticati() {
        let (data, now) = (Data::in_memory().unwrap(), now_ms());
        data.record_play(&song("a", "Mina"), now, 1000, None)
            .unwrap();
        data.record_play(&song("b", "Mina"), now, 1000, None)
            .unwrap();
        data.set_related("a", &[song("x", "Uno"), song("y", "Due")])
            .unwrap();
        data.set_related("b", &[song("y", "Due")]).unwrap();
        assert_eq!(ids(&data.quick_picks().unwrap()), "yx");
        data.record_play(&song("v", "Mina"), now - 40 * DAY, 100_000, None)
            .unwrap();
        data.record_play(&song("w", "Mina"), now - 40 * DAY, 100_000, None)
            .unwrap();
        data.record_play(&song("w", "Mina"), now, 90_000, None)
            .unwrap();
        assert_eq!(ids(&data.forgotten_favorites().unwrap()), "v");
        assert_eq!(ids(&data.top_of_days(7).unwrap()).len(), 3);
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
        assert_eq!(
            ids(data
                .stats(0, 10_000_000)
                .unwrap()
                .songs
                .iter()
                .map(|s| &s.song)),
            "c"
        );
        data.exclude_from_stats("artist", "UCMina", false).unwrap();
        assert_eq!(data.stats(0, 10_000_000).unwrap().plays, 3);
    }
}
