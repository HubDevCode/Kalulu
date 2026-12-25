//! Brani già ascoltati, tenuti su disco fino a riempire lo spazio concesso.

use kalulu_dj::Analysis;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Quello che serve per riascoltare un brano senza chiedere niente a YouTube.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Meta {
    pub title: String,
    pub author: String,
    pub duration_ms: u64,
    pub loudness_db: Option<f64>,
    pub itag: i32,
    pub mime_type: String,
    pub bitrate: u32,
    pub len: u64,
}

/// Spazio che si lascia sempre libero sul disco.
const RESERVE: u64 = 1 << 30;

/// Da aumentare quando l'analisi di kalulu-dj cambia: quelle salvate si rifanno.
const ANALYSIS_VERSION: u32 = 3;

#[derive(Clone)]
pub struct AudioCache {
    dir: PathBuf,
}

impl AudioCache {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Il codice viene dalla rete: diventa un nome di file solo se è fatto di caratteri innocui.
    fn path(&self, id: &str, extension: &str) -> Option<PathBuf> {
        let safe = !id.is_empty()
            && id.len() < 100
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b));
        safe.then(|| self.dir.join(format!("{id}.{extension}")))
    }

    pub fn find(&self, id: &str) -> Option<(Meta, PathBuf)> {
        let audio = self.path(id, "audio")?;
        let meta: Meta = serde_json::from_slice(&fs::read(self.path(id, "json")?).ok()?).ok()?;
        // Un file tagliato o cambiato non si usa.
        if fs::metadata(&audio).ok()?.len() != meta.len {
            self.remove(id);
            return None;
        }
        // La data dice quando è stato ascoltato l'ultima volta.
        if let Ok(file) = fs::File::options().append(true).open(&audio) {
            file.set_modified(SystemTime::now()).ok();
        }
        Some((meta, audio))
    }

    pub fn store(&self, id: &str, meta: &Meta, data: &[u8], limit: Option<u64>) -> io::Result<()> {
        let (Some(audio), Some(json)) = (self.path(id, "audio"), self.path(id, "json")) else {
            return Ok(());
        };
        if data.len() < 1024 || limit.is_some_and(|l| (data.len() as u64) > l) {
            return Ok(());
        }
        fs::create_dir_all(&self.dir)?;
        write_whole(&audio, data)?;
        let meta = Meta {
            len: data.len() as u64,
            ..meta.clone()
        };
        write_whole(&json, &serde_json::to_vec(&meta)?)?;
        self.trim(limit);
        Ok(())
    }

    /// Le analisi pesano poco: restano anche quando l'audio lascia il posto ad altri brani.
    pub fn analysis(&self, id: &str) -> Option<Analysis> {
        let data = fs::read(self.path(id, "analisi")?).ok()?;
        let (version, analysis): (u32, Analysis) = serde_json::from_slice(&data).ok()?;
        (version == ANALYSIS_VERSION).then_some(analysis)
    }

    pub fn store_analysis(&self, id: &str, analysis: &Analysis) -> io::Result<()> {
        let Some(path) = self.path(id, "analisi") else {
            return Ok(());
        };
        fs::create_dir_all(&self.dir)?;
        write_whole(&path, &serde_json::to_vec(&(ANALYSIS_VERSION, analysis))?)
    }

    pub fn remove(&self, id: &str) {
        self.delete(id, &["audio", "json", "analisi"]);
    }

    fn delete(&self, id: &str, extensions: &[&str]) {
        for extension in extensions {
            if let Some(path) = self.path(id, extension) {
                fs::remove_file(path).ok();
            }
        }
    }

    fn songs(&self) -> Vec<(SystemTime, u64, String)> {
        let entries = fs::read_dir(&self.dir).into_iter().flatten().flatten();
        entries
            .filter_map(|e| {
                let path = e.path();
                let info = e
                    .metadata()
                    .ok()
                    .filter(|_| path.extension().is_some_and(|x| x == "audio"))?;
                Some((
                    info.modified().ok()?,
                    info.len(),
                    path.file_stem()?.to_str()?.to_owned(),
                ))
            })
            .collect()
    }

    /// I codici dei brani tenuti, dall'ultimo ascoltato.
    pub fn ids(&self) -> Vec<String> {
        let mut songs = self.songs();
        songs.sort_by(|a, b| b.0.cmp(&a.0));
        songs.into_iter().map(|s| s.2).collect()
    }

    /// Che cosa si sa di un brano tenuto, senza segnarlo come ascoltato.
    pub fn meta(&self, id: &str) -> Option<Meta> {
        serde_json::from_slice(&fs::read(self.path(id, "json")?).ok()?).ok()
    }

    pub fn size(&self) -> u64 {
        self.songs().iter().map(|s| s.1).sum()
    }

    pub fn clear(&self) {
        self.songs().iter().for_each(|s| self.remove(&s.2));
        for entry in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            if entry.path().extension().is_some_and(|x| x == "analisi") {
                fs::remove_file(entry.path()).ok();
            }
        }
    }

    /// Toglie i brani ascoltati meno di recente finché non si sta nello spazio.
    pub fn trim(&self, limit: Option<u64>) {
        let mut songs = self.songs();
        songs.sort();
        let mut total: u64 = songs.iter().map(|s| s.1).sum();
        let room =
            free_space(&self.dir).map_or(u64::MAX, |free| (total + free).saturating_sub(RESERVE));
        let limit = limit.unwrap_or(u64::MAX).min(room);
        for (_, len, id) in songs {
            if total <= limit {
                break;
            }
            self.delete(&id, &["audio", "json"]);
            total -= len;
        }
    }
}

/// Scrive di lato e poi rinomina: se si spegne tutto a metà non resta un file rotto.
pub fn write_whole(path: &Path, data: &[u8]) -> io::Result<()> {
    let part = path.with_extension("parte");
    fs::write(&part, data)?;
    fs::rename(part, path)
}

#[cfg(windows)]
use kalulu_windows::free_space;

#[cfg(unix)]
fn free_space(dir: &Path) -> Option<u64> {
    let stat = rustix::fs::statvfs(dir).ok()?;
    Some(stat.f_bavail * stat.f_frsize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn le_analisi_restano_anche_senza_audio() {
        let dir = tempfile::tempdir().unwrap();
        let cache = AudioCache::new(dir.path().into());
        let analysis = Analysis {
            bpm: 120.0,
            energy: vec![0.5, 1.0],
            ..Default::default()
        };
        cache.store_analysis("a", &analysis).unwrap();
        cache
            .store("a", &Meta::default(), &[1; 2000], None)
            .unwrap();
        cache.trim(Some(0));
        assert!(cache.find("a").is_none());
        assert_eq!(cache.analysis("a"), Some(analysis));
        fs::write(dir.path().join("b.analisi"), "[0,{}]").unwrap();
        assert_eq!(cache.analysis("b"), None);
        cache.clear();
        assert_eq!(cache.analysis("a"), None);
    }

    #[test]
    fn tiene_gli_ultimi_e_scarta_i_file_rotti() {
        let dir = tempfile::tempdir().unwrap();
        let cache = AudioCache::new(dir.path().join("audio"));
        let meta = Meta {
            title: "Uno".into(),
            itag: 251,
            ..Default::default()
        };
        for id in ["uno", "due", "tre"] {
            cache.store(id, &meta, &[1; 2000], None).unwrap();
        }
        let old = fs::File::options()
            .append(true)
            .open(cache.path("due", "audio").unwrap())
            .unwrap();
        old.set_modified(SystemTime::now() - Duration::from_secs(60))
            .unwrap();
        drop(old);
        cache.trim(Some(4500));
        assert!(cache.find("due").is_none());
        let (found, path) = cache.find("uno").unwrap();
        assert_eq!(
            (found.title.as_str(), found.len, cache.size()),
            ("Uno", 2000, 4000)
        );
        fs::write(path, [1; 10]).unwrap();
        assert!(cache.find("uno").is_none());
        cache.store("../fuori", &meta, &[1; 2000], None).unwrap();
        cache
            .store("grande", &meta, &[1; 5000], Some(4500))
            .unwrap();
        cache.clear();
        assert_eq!(cache.size(), 0);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
