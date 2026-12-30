//! Copia di tutto in un file solo. Legge anche le copie fatte da Meld.

use kalulu_lang::{tr, trf};
use crate::{Area, Data, auto, meld, merge};
use kalulu_youtube::pages::Song;
use rusqlite::Connection;
use rusqlite::backup::Backup;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;

const DATABASE: &str = "kalulu.db";
const SETTINGS: &str = "impostazioni.json";
const MELD_DATABASE: &str = "song.db";
const MELD_SETTINGS: &str = "settings.json";
const MAX_DATABASE: u64 = 512 << 20;
const MAX_SETTINGS: u64 = 10 << 20;

#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    #[error("{}", trf!("file: {}", _0))]
    Io(#[from] io::Error),
    #[error("{}", trf!("storage: {}", _0))]
    Zip(#[from] zip::result::ZipError),
    #[error("dati: {0}")]
    Data(#[from] rusqlite::Error),
    #[error("{}", tr("this file isn't a Kalulu or Meld backup"))]
    Unknown,
    #[error("{}", tr("the backup is too large"))]
    TooLarge,
    /// La copia di sicurezza non è riuscita: i dati sono rimasti com'erano.
    #[error("{0}")]
    Safety(Box<BackupError>),
}

/// Che cosa fare dei dati di adesso quando si riapre una copia di Kalulu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Way {
    #[default]
    Replace,
    Merge,
}

/// Che cosa c'era nella copia; unendo, solo ciò che è stato aggiunto.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Restored {
    pub from_meld: bool,
    pub songs: usize,
    pub playlists: usize,
    /// Impostazioni di Kalulu in JSON, da applicare.
    pub settings: Option<String>,
    /// I "mi piace" arrivati unendo, dal più vecchio: i servizi collegati non li sanno ancora.
    pub likes: Vec<Song>,
}

fn entry(
    archive: &mut zip::ZipArchive<File>,
    name: &str,
    limit: u64,
) -> Result<Option<Vec<u8>>, BackupError> {
    let file = match archive.by_name(name) {
        Ok(file) => file,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let mut data = Vec::new();
    // Il limite vale su quello che esce davvero, non su quello che l'archivio dichiara.
    file.take(limit + 1).read_to_end(&mut data)?;
    if data.len() as u64 > limit {
        Err(BackupError::TooLarge)
    } else {
        Ok(Some(data))
    }
}

/// Vero se è una copia di Kalulu: solo lì si sceglie tra sostituire e unire.
pub fn is_kalulu_backup(path: &Path) -> Result<bool, BackupError> {
    let archive = zip::ZipArchive::new(File::open(path)?)?;
    Ok(archive.index_for_name(DATABASE).is_some())
}

impl Data {
    /// `settings` non deve contenere accessi o chiavi: la copia può finire ovunque.
    pub fn backup(&self, path: &Path, settings: &str) -> Result<(), BackupError> {
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let copy = tempfile::NamedTempFile::new_in(dir)?;
        {
            let mut target = Connection::open(copy.path())?;
            let source = self.0.connection.lock().unwrap();
            Backup::new(&source, &mut target)?.run_to_completion(1000, Default::default(), None)?;
        }
        let out = tempfile::NamedTempFile::new_in(dir)?;
        let mut zip = zip::ZipWriter::new(out.reopen()?);
        let options = SimpleFileOptions::default().large_file(true);
        zip.start_file(DATABASE, options)?;
        io::copy(&mut copy.reopen()?, &mut zip)?;
        zip.start_file(SETTINGS, options)?;
        zip.write_all(settings.as_bytes())?;
        zip.finish()?.sync_all()?;
        out.persist(path).map_err(|e| e.error)?;
        Ok(())
    }

    /// Una copia di Kalulu prende il posto dei dati di adesso; una di Meld si aggiunge a quelli che ci sono.
    pub fn restore(&self, path: &Path) -> Result<Restored, BackupError> {
        self.restore_with(path, Way::Replace, || Ok(()))
    }

    /// Come [`Data::restore`], ma i dati di adesso prima finiscono in una copia nella cartella `copies`,
    /// con le impostazioni date. Se la copia non riesce non cambia niente. Una copia di Meld si aggiunge e basta.
    pub fn restore_safely(&self, path: &Path, way: Way, copies: &Path, settings: &str) -> Result<Restored, BackupError> {
        self.restore_with(path, way, || {
            auto::safety_copy(self, copies, settings, path).map(drop).map_err(|e| BackupError::Safety(Box::new(e)))
        })
    }

    /// `before` si chiama quando la copia si è rivelata buona, prima di toccare i dati.
    fn restore_with(&self, path: &Path, way: Way, before: impl FnOnce() -> Result<(), BackupError>) -> Result<Restored, BackupError> {
        let mut archive = zip::ZipArchive::new(File::open(path)?)?;
        let mut open =
            |name| -> Result<Option<(tempfile::NamedTempFile, Connection)>, BackupError> {
                let Some(data) = entry(&mut archive, name, MAX_DATABASE)? else {
                    return Ok(None);
                };
                let mut file = tempfile::NamedTempFile::new()?;
                file.write_all(&data)?;
                let connection = Connection::open(file.path())?;
                let check: String = connection.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
                if check == "ok" {
                    Ok(Some((file, connection)))
                } else {
                    Err(BackupError::Unknown)
                }
            };
        let restored = if let Some((_file, mut source)) = open(DATABASE)? {
            crate::prepare(&mut source).map_err(|_| BackupError::Unknown)?;
            before()?;
            if way == Way::Merge {
                let restored = self.write(Area::Songs, |t| merge::merge(&source, t))?;
                self.all_changed();
                return Ok(restored);
            }
            let count = |sql| source.query_row(sql, [], |r| r.get::<_, usize>(0));
            let (songs, playlists) = (
                count("SELECT COUNT(*) FROM song")?,
                count("SELECT COUNT(*) FROM playlist")?,
            );
            {
                let mut target = self.0.connection.lock().unwrap();
                Backup::new(&source, &mut target)?.run_to_completion(
                    1000,
                    Default::default(),
                    None,
                )?;
            }
            let settings = entry(&mut archive, SETTINGS, MAX_SETTINGS)?
                .and_then(|s| String::from_utf8(s).ok());
            Restored {
                from_meld: false,
                songs,
                playlists,
                settings,
                ..Default::default()
            }
        } else if let Some((_file, source)) = open(MELD_DATABASE)? {
            let settings = entry(&mut archive, MELD_SETTINGS, MAX_SETTINGS)?;
            self.write(Area::Songs, |t| {
                meld::import(&source, settings.as_deref(), t)
            })?
        } else {
            return Err(BackupError::Unknown);
        };
        self.all_changed();
        Ok(restored)
    }

    fn all_changed(&self) {
        for area in [
            Area::Songs,
            Area::Saved,
            Area::Playlists,
            Area::History,
            Area::Search,
            Area::SpeedDial,
        ] {
            self.changed(area);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sort;
    use crate::tests::song;

    #[test]
    fn va_e_torna() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("copia.kalulu");
        let data = Data::in_memory().unwrap();
        data.set_liked(&song("a", "Mina"), true).unwrap();
        data.create_playlist("Estate", &[song("b", "Lucio")])
            .unwrap();
        data.backup(&path, "{\"x\":1}").unwrap();
        let other = Data::open(&dir.path().join("nuovo.db")).unwrap();
        other.set_liked(&song("z", "Mina"), true).unwrap();
        let restored = other.restore(&path).unwrap();
        assert_eq!(
            (
                restored.songs,
                restored.playlists,
                restored.settings.as_deref()
            ),
            (2, 1, Some("{\"x\":1}"))
        );
        assert_eq!(other.liked_songs(Sort::Added).unwrap()[0].song.id, "a");
        assert_eq!(
            std::fs::read_dir(dir.path())
                .unwrap()
                .filter(|e| e
                    .as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".tmp"))
                .count(),
            0
        );
        std::fs::write(&path, "ciao").unwrap();
        assert!(other.restore(&path).is_err());
    }
}
