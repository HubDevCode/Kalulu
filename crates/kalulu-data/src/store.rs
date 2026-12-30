//! Ricerche fatte, scorciatoie della home, riconoscimenti, piccoli archivi e file delle impostazioni.

use kalulu_lang::tr;
use crate::{Area, Data, Result, now_ms};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fs;
use std::io::{self, Write};
use std::marker::PhantomData;
use std::path::PathBuf;

impl Data {
    pub fn remember_search(&self, query: &str) -> Result<()> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(());
        }
        self.write(Area::Search, |t| {
            t.execute(
                "INSERT OR REPLACE INTO search_history VALUES (?, ?)",
                params![query, now_ms()],
            )
            .map(drop)
        })
    }

    /// Le ricerche che cominciano così, dalla più recente.
    pub fn searches(&self, prefix: &str, limit: u32) -> Result<Vec<String>> {
        self.read(|c| {
            let sql = "SELECT query FROM search_history WHERE lower(substr(query, 1, length(?1))) = lower(?1)
                       ORDER BY at DESC, rowid DESC LIMIT ?2";
            c.prepare_cached(sql)?.query_map(params![prefix.trim_start(), limit], |r| r.get(0))?.collect()
        })
    }

    pub fn forget_search(&self, query: Option<&str>) -> Result<()> {
        self.write(Area::Search, |t| {
            t.execute(
                "DELETE FROM search_history WHERE ?1 IS NULL OR query = ?1",
                [query],
            )
            .map(drop)
        })
    }

    /// Le scorciatoie fissate in cima alla home, nell'ordine scelto.
    pub fn speed_dial<T: DeserializeOwned>(&self) -> Result<Vec<T>> {
        self.read(|c| {
            let mut query =
                c.prepare_cached("SELECT data FROM speed_dial ORDER BY position, rowid")?;
            let rows = query
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>>>()?;
            Ok(rows
                .iter()
                .filter_map(|d| serde_json::from_str(d).ok())
                .collect())
        })
    }

    pub fn pin(&self, id: &str, item: &impl Serialize) -> Result<()> {
        self.write(Area::SpeedDial, |t| {
            t.execute(
                "INSERT INTO speed_dial VALUES (?1, ?2, (SELECT COALESCE(MAX(position) + 1, 0) FROM speed_dial))
                 ON CONFLICT(id) DO UPDATE SET data = ?2",
                params![id, serde_json::to_string(item).unwrap_or_default()],
            )
            .map(drop)
        })
    }

    pub fn unpin(&self, id: &str) -> Result<()> {
        self.write(Area::SpeedDial, |t| {
            t.execute("DELETE FROM speed_dial WHERE id = ?", [id])
                .map(drop)
        })
    }

    pub fn is_pinned(&self, id: &str) -> Result<bool> {
        self.read(|c| {
            c.prepare_cached("SELECT 1 FROM speed_dial WHERE id = ?")?
                .exists([id])
        })
    }

    /// Riordina le scorciatoie; quelle non nominate vanno in fondo.
    pub fn order_pins(&self, ids: &[String]) -> Result<()> {
        self.write(Area::SpeedDial, |t| {
            t.execute("UPDATE speed_dial SET position = position + ?", [ids.len()])?;
            for (i, id) in ids.iter().enumerate() {
                t.execute(
                    "UPDATE speed_dial SET position = ? WHERE id = ?",
                    params![i, id],
                )?;
            }
            Ok(())
        })
    }

    pub fn put(&self, space: &str, key: &str, value: &impl Serialize) -> Result<()> {
        let value = serde_json::to_string(value).unwrap_or_default();
        self.0
            .connection
            .lock()
            .unwrap()
            .prepare_cached("INSERT OR REPLACE INTO store VALUES (?, ?, ?, ?)")?
            .execute(params![space, key, value, now_ms()])?;
        Ok(())
    }

    /// Toglie da uno spazio ciò che non si aggiorna da più di `age` millisecondi.
    pub fn drop_older(&self, space: &str, age: i64) -> Result<()> {
        self.0.connection.lock().unwrap().execute("DELETE FROM store WHERE space = ? AND at < ?", params![space, now_ms() - age])?;
        Ok(())
    }

    pub fn get<T: DeserializeOwned>(&self, space: &str, key: &str) -> Result<Option<T>> {
        Ok(self.get_with_age(space, key)?.map(|(v, _)| v))
    }

    /// Il valore e da quanti millisecondi è lì.
    pub fn get_with_age<T: DeserializeOwned>(
        &self,
        space: &str,
        key: &str,
    ) -> Result<Option<(T, i64)>> {
        let row: Option<(String, i64)> = self.read(|c| {
            let mut query =
                c.prepare_cached("SELECT value, at FROM store WHERE space = ? AND key = ?")?;
            query
                .query_row([space, key], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()
        })?;
        Ok(row.and_then(|(v, at)| Some((serde_json::from_str(&v).ok()?, now_ms() - at))))
    }

    pub fn all<T: DeserializeOwned>(&self, space: &str) -> Result<Vec<(String, T)>> {
        self.read(|c| {
            let mut query =
                c.prepare_cached("SELECT key, value FROM store WHERE space = ? ORDER BY at, key")?;
            let rows = query.query_map([space], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?;
            let rows = rows.collect::<Result<Vec<_>>>()?;
            Ok(rows
                .into_iter()
                .filter_map(|(k, v)| Some((k, serde_json::from_str(&v).ok()?)))
                .collect())
        })
    }

    /// Toglie una chiave, o tutto lo spazio.
    pub fn delete(&self, space: &str, key: Option<&str>) -> Result<()> {
        self.read(|c| {
            c.execute(
                "DELETE FROM store WHERE space = ?1 AND (?2 IS NULL OR key = ?2)",
                params![space, key],
            )
            .map(drop)
        })
    }

    pub fn remember_recognition(&self, found: &impl Serialize) -> Result<i64> {
        self.write(Area::Search, |t| {
            let data = serde_json::to_string(found).unwrap_or_default();
            t.execute(
                "INSERT INTO recognition(data, at) VALUES (?, ?)",
                params![data, now_ms()],
            )?;
            Ok(t.last_insert_rowid())
        })
    }

    /// Codice, data e brano di ogni riconoscimento, dal più recente.
    pub fn recognitions<T: DeserializeOwned>(&self) -> Result<Vec<(i64, i64, T)>> {
        self.read(|c| {
            let mut query = c.prepare("SELECT id, at, data FROM recognition ORDER BY at DESC, id DESC")?;
            let rows =
                query.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?;
            let rows = rows.collect::<Result<Vec<_>>>()?;
            Ok(rows
                .into_iter()
                .filter_map(|(id, at, d)| Some((id, at, serde_json::from_str(&d).ok()?)))
                .collect())
        })
    }

    pub fn forget_recognition(&self, id: Option<i64>) -> Result<()> {
        self.write(Area::Search, |t| {
            t.execute("DELETE FROM recognition WHERE ?1 IS NULL OR id = ?1", [id])
                .map(drop)
        })
    }
}

/// Un file JSON leggibile solo da chi usa il computer. I campi che mancano prendono il valore normale.
pub struct SettingsFile<T> {
    path: PathBuf,
    kind: PhantomData<T>,
}

impl<T: Serialize + DeserializeOwned + Default> SettingsFile<T> {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            kind: PhantomData,
        }
    }

    pub fn load(&self) -> T {
        let Ok(data) = fs::read(&self.path) else {
            return T::default();
        };
        serde_json::from_slice(&data).unwrap_or_else(|_| {
            // Un file rovinato si tiene da parte, non si perde in silenzio.
            fs::rename(&self.path, self.path.with_extension("rovinato")).ok();
            T::default()
        })
    }

    pub fn save(&self, value: &T) -> io::Result<()> {
        let dir = self
            .path
            .parent()
            .ok_or_else(|| io::Error::other(tr("path without a folder")))?;
        fs::create_dir_all(dir)?;
        // `tempfile` crea già il file con i permessi 0600.
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(&serde_json::to_vec_pretty(value)?)?;
        file.persist(&self.path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[test]
    fn ricerche_recenti() {
        let data = Data::in_memory().unwrap();
        for q in ["mina", "  ", "Mango", "mina"] {
            data.remember_search(q).unwrap();
        }
        assert_eq!(data.searches("", 10).unwrap(), ["mina", "Mango"]);
        assert_eq!(data.searches("ma", 10).unwrap(), ["Mango"]);
        data.forget_search(Some("Mango")).unwrap();
        assert_eq!(data.searches("", 10).unwrap(), ["mina"]);
        data.forget_search(None).unwrap();
        assert!(data.searches("", 10).unwrap().is_empty());
    }

    #[test]
    fn scorciatoie() {
        let data = Data::in_memory().unwrap();
        for id in ["a", "b", "c"] {
            data.pin(id, &id).unwrap();
        }
        data.order_pins(&["c".into(), "a".into()]).unwrap();
        assert_eq!(data.speed_dial::<String>().unwrap(), ["c", "a", "b"]);
        data.unpin("a").unwrap();
        assert!(!data.is_pinned("a").unwrap() && data.is_pinned("b").unwrap());
    }

    #[test]
    fn archivi_con_chiave() {
        let data = Data::in_memory().unwrap();
        data.put("testi", "a", &vec![1, 2]).unwrap();
        data.put("testi", "b", &vec![3]).unwrap();
        data.put("altro", "a", &"x").unwrap();
        assert_eq!(
            data.get::<Vec<i32>>("testi", "a").unwrap(),
            Some(vec![1, 2])
        );
        assert_eq!(
            data.get::<String>("testi", "a").unwrap(),
            None,
            "tipo diverso"
        );
        assert_eq!(data.all::<Vec<i32>>("testi").unwrap().len(), 2);
        data.delete("testi", None).unwrap();
        assert!(data.all::<Vec<i32>>("testi").unwrap().is_empty());
        assert_eq!(
            data.get::<String>("altro", "a").unwrap().as_deref(),
            Some("x")
        );
    }

    #[test]
    fn impostazioni_su_file() {
        #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        struct Demo {
            a: i32,
            b: String,
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("k/impostazioni.json");
        let file = SettingsFile::<Demo>::new(path.clone());
        assert_eq!(file.load(), Demo::default());
        file.save(&Demo {
            a: 3,
            b: "x".into(),
        })
        .unwrap();
        assert_eq!(file.load().a, 3);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        fs::write(&path, r#"{"a":5,"vecchio":1}"#).unwrap();
        assert_eq!(
            file.load(),
            Demo {
                a: 5,
                ..Default::default()
            }
        );
        fs::write(&path, "{").unwrap();
        assert_eq!(file.load(), Demo::default());
        assert!(path.with_extension("rovinato").exists());
    }
}
