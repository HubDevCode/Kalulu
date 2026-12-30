//! La copia automatica: ogni giorno, settimana o mese, tenendo solo le ultime.

use crate::backup::BackupError;
use crate::{Data, civil, days_from_civil, now_ms};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, SystemTime};

const DAY: i64 = 86_400_000;
const RETRY: i64 = 5 * 60_000;
/// Quante copie automatiche si tengono.
pub const KEPT: usize = 10;
const PREFIX: &str = "kalulu-backup";
/// Le copie fatte prima di un ripristino non contano tra quelle automatiche, e non ne fanno sparire nessuna.
const SAFETY: &str = "kalulu-before-restore";
const SAFETY_KEPT: usize = 3;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Frequency {
    #[default]
    Daily,
    Weekly,
    Monthly,
}

impl Frequency {
    fn interval(self) -> i64 {
        match self {
            Self::Daily => DAY,
            Self::Weekly => 7 * DAY,
            Self::Monthly => 30 * DAY,
        }
    }

    fn due(self, last: i64, now: i64) -> bool {
        last <= 0 || now - last >= self.interval()
    }
}

/// `prefisso-20261224-181500`, in ora UTC.
pub fn backup_name(prefix: &str, ms: i64) -> String {
    let (year, month, day) = civil(ms.div_euclid(DAY));
    let seconds = ms.rem_euclid(DAY) / 1000;
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    format!("{prefix}-{year:04}{month:02}{day:02}-{h:02}{m:02}{s:02}")
}

/// Una copia da cui si può ripartire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedCopy {
    pub path: PathBuf,
    /// Quando è stata fatta, in millisecondi.
    pub at: i64,
    pub size: u64,
    /// Fatta da sola prima di un ripristino.
    pub safety: bool,
}

/// Quando è stata fatta una copia, dal suo nome, e se è una di quelle prima di un ripristino.
pub fn copy_time(name: &str) -> Option<(i64, bool)> {
    let name = name.strip_suffix(".zip")?;
    let (safety, rest) = match name.strip_prefix(SAFETY) {
        Some(rest) => (true, rest),
        None => (false, name.strip_prefix(PREFIX)?),
    };
    let (day, time) = rest.strip_prefix('-')?.split_once('-')?;
    if day.len() != 8 || time.len() != 6 || !day.bytes().chain(time.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number = |text: &str| text.parse::<u32>().ok();
    let (month, date) = (number(&day[4..6])?, number(&day[6..])?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&date) {
        return None;
    }
    let seconds = number(&time[..2])? * 3600 + number(&time[2..4])? * 60 + number(&time[4..])?;
    Some((days_from_civil(number(&day[..4])?.into(), month, date) * DAY + i64::from(seconds) * 1000, safety))
}

/// Tutte le copie fatte da Kalulu in questa cartella, dalla più recente.
pub fn saved_copies(dir: &Path) -> Vec<SavedCopy> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut all: Vec<_> = files
        .filter_map(|f| {
            let (at, safety) = copy_time(&f.file_name().to_string_lossy())?;
            Some(SavedCopy { path: f.path(), at, size: f.metadata().ok()?.len(), safety })
        })
        .collect();
    all.sort_by_key(|c| std::cmp::Reverse(c.at));
    all
}

/// Le copie nella cartella che cominciano così, dalla più recente.
fn copies(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut all: Vec<(SystemTime, PathBuf)> = files
        .filter(|f| {
            let name = f.file_name();
            let name = name.to_string_lossy();
            name.starts_with(prefix) && name.ends_with(".zip")
        })
        .filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path())))
        .collect();
    all.sort_by(|a, b| b.cmp(a));
    all.into_iter().map(|(_, path)| path).collect()
}

/// Finché c'è, fa una copia quando è ora. Lasciarlo cadere la ferma.
pub struct AutoBackup {
    dir: PathBuf,
    commands: Sender<Option<Frequency>>,
}

impl AutoBackup {
    /// `settings` dà le impostazioni da mettere nella copia, senza accessi; `done` sa com'è andata.
    pub fn start(
        data: Data,
        dir: PathBuf,
        frequency: Option<Frequency>,
        settings: impl Fn() -> String + Send + 'static,
        done: impl Fn(Result<PathBuf, BackupError>) + Send + 'static,
    ) -> Self {
        let (commands, inbox) = channel();
        let folder = dir.clone();
        std::thread::spawn(move || {
            let mut frequency = frequency;
            loop {
                let mut wait = i64::MAX;
                if let Some(every) = frequency {
                    let last = data
                        .get("backup", "last")
                        .ok()
                        .flatten()
                        .unwrap_or_default();
                    let now = now_ms();
                    wait = RETRY;
                    if every.due(last, now) {
                        let result = make(&data, &folder, &settings(), now);
                        done(result);
                    } else {
                        // Ogni tanto si ricontrolla: il computer può essere stato spento o addormentato.
                        wait = wait.min(last + every.interval() - now).max(1);
                    }
                }
                let received = if wait == i64::MAX {
                    inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
                } else {
                    inbox.recv_timeout(Duration::from_millis(wait as u64))
                };
                match received {
                    Ok(new) => frequency = new,
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        Self { dir, commands }
    }

    /// `None` la spegne.
    pub fn set_frequency(&self, frequency: Option<Frequency>) {
        self.commands.send(frequency).ok();
    }

    /// Dove stanno le copie.
    pub fn folder(&self) -> &Path {
        &self.dir
    }

    /// Le copie che ci sono, dalla più recente; si riaprono con [`Data::restore`].
    pub fn copies(&self) -> Vec<PathBuf> {
        copies(&self.dir, PREFIX)
    }
}

fn make(data: &Data, dir: &Path, settings: &str, now: i64) -> Result<PathBuf, BackupError> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{}.zip", backup_name(PREFIX, now)));
    data.backup(&path, settings)?;
    data.put("backup", "last", &now)?;
    for old in copies(dir, PREFIX).into_iter().skip(KEPT) {
        std::fs::remove_file(old)?;
    }
    Ok(path)
}

/// Una copia dei dati di adesso, da fare prima di cambiarli. `open` è quella che si sta leggendo: non si tocca.
pub(crate) fn safety_copy(data: &Data, dir: &Path, settings: &str, open: &Path) -> Result<PathBuf, BackupError> {
    std::fs::create_dir_all(dir)?;
    let mut now = now_ms();
    let path = loop {
        let path = dir.join(format!("{}.zip", backup_name(SAFETY, now)));
        if !path.exists() {
            break path;
        }
        now += 1000;
    };
    data.backup(&path, settings)?;
    let same = |old: &Path| matches!((old.canonicalize(), open.canonicalize()), (Ok(a), Ok(b)) if a == b);
    for old in copies(dir, SAFETY).into_iter().skip(SAFETY_KEPT) {
        if !same(&old) {
            // Una vecchia che non si lascia togliere non è un motivo per fermarsi: quella nuova c'è.
            std::fs::remove_file(old).ok();
        }
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quando_tocca() {
        assert!(Frequency::Daily.due(0, 5));
        assert!(!Frequency::Daily.due(1000, 1000 + DAY - 1));
        assert!(Frequency::Daily.due(1000, 1000 + DAY));
        assert!(!Frequency::Weekly.due(1000, 1000 + DAY));
        // L'orologio tornato indietro non fa ripartire le copie.
        assert!(!Frequency::Monthly.due(5000, 1000));
        assert_eq!(backup_name("x", 1_709_210_096_789), "x-20240229-123456");
    }

    #[test]
    fn il_nome_dice_quando() {
        let at = 1_709_210_096_000;
        assert_eq!(copy_time(&format!("{}.zip", backup_name(PREFIX, at))), Some((at, false)));
        assert_eq!(copy_time(&format!("{}.zip", backup_name(SAFETY, at))), Some((at, true)));
        for wrong in ["kalulu-2026-12-30.zip", "kalulu-backup-20261330-101010.zip", "kalulu-backup-2026123à-10101.zip", "kalulu-backup-20261230-101010", "mia.zip"] {
            assert_eq!(copy_time(wrong), None, "{wrong}");
        }
        let dir = tempfile::tempdir().unwrap();
        for (prefix, ms) in [(PREFIX, at), (SAFETY, at + DAY), (PREFIX, at + 2 * DAY)] {
            std::fs::write(dir.path().join(format!("{}.zip", backup_name(prefix, ms))), "x").unwrap();
        }
        std::fs::write(dir.path().join("mia.zip"), "x").unwrap();
        let all: Vec<_> = saved_copies(dir.path()).into_iter().map(|c| (c.at, c.safety, c.size)).collect();
        assert_eq!(all, [(at + 2 * DAY, false, 1), (at + DAY, true, 1), (at, false, 1)]);
        assert!(saved_copies(&dir.path().join("niente")).is_empty());
    }

    #[test]
    fn ne_fa_una_e_tiene_le_ultime() {
        let dir = tempfile::tempdir().unwrap();
        for day in 0..12 {
            let name = format!("{}.zip", backup_name(PREFIX, day * DAY));
            std::fs::write(dir.path().join(name), "x").unwrap();
        }
        std::fs::write(dir.path().join("mia.zip"), "x").unwrap();
        let (sender, receiver) = channel();
        let data = Data::in_memory().unwrap();
        let auto = AutoBackup::start(
            data.clone(),
            dir.path().into(),
            None,
            || "{}".into(),
            move |r| sender.send(r.unwrap()).unwrap(),
        );
        auto.set_frequency(Some(Frequency::Daily));
        let path = receiver.recv_timeout(Duration::from_secs(20)).unwrap();
        let copies = auto.copies();
        assert_eq!((copies.len(), &copies[0]), (KEPT, &path));
        assert!(dir.path().join("mia.zip").exists());
        auto.set_frequency(Some(Frequency::Weekly));
        assert!(receiver.recv_timeout(Duration::from_millis(300)).is_err());
        assert!(!data.restore(&path).unwrap().from_meld);
    }
}
