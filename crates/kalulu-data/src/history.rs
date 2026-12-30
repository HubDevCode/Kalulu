//! Cronologia e statistiche, con le domande che fa Meld.

use crate::stats::{SongStat, song_stats};
use crate::{Area, Data, Result, SONG, now_ms, put_song, song_from};
use kalulu_youtube::pages::Song;
use rusqlite::{Connection, Row, params};
use std::collections::HashMap;

const DAY: i64 = 86_400_000;

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryEntry {
    pub id: i64,
    pub at: i64,
    pub heard_ms: i64,
    pub song: Song,
}

fn songs(c: &Connection, sql: &str, args: impl rusqlite::Params) -> Result<Vec<Song>> {
    c.prepare_cached(sql)?.query_map(args, song_from)?.collect()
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
                 SELECT song_id FROM (SELECT song_id FROM event ORDER BY at DESC, id DESC LIMIT 5)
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
}
