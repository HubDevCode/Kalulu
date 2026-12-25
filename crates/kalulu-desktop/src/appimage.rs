//! Kalulu in un file solo: dov'è, come si sostituisce con una versione nuova e come si riapre.

use rustix::fs::{Access, access};
use std::io::{Error, Result};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{env, fs, process};

static AGAIN: AtomicBool = AtomicBool::new(false);
/// Dove l'ha portato [`install`]: `APPIMAGE` dice ancora il posto di prima.
static MOVED: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Il file da cui gira questa copia. `None` se non è una AppImage.
pub fn file() -> Option<PathBuf> {
    if let Some(file) = MOVED.lock().ok().and_then(|m| m.clone()) {
        return file.is_file().then_some(file);
    }
    // Le variabili si ereditano anche da un terminale aperto da un'altra AppImage: il programma deve starci dentro.
    let inside = fs::canonicalize(env::var_os("APPDIR")?).ok()?;
    let program = fs::canonicalize(env::current_exe().ok()?).ok()?;
    let file = PathBuf::from(env::var_os("APPIMAGE")?);
    (program.starts_with(inside) && file.is_absolute() && file.is_file()).then_some(file)
}

/// Vero se il file si può sostituire: nella sua cartella bisogna poter scrivere.
pub fn is_replaceable() -> bool {
    file().is_some_and(|f| f.parent().is_some_and(|folder| access(folder, Access::WRITE_OK | Access::EXEC_OK).is_ok()))
}

/// Il posto fisso di Kalulu: `~/Applications/Kalulu.AppImage`, dove le AppImage le tengono anche gli altri programmi.
fn home() -> Option<PathBuf> {
    env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute()).map(|h| h.join("Applications/Kalulu.AppImage"))
}

/// Vero se questa copia gira già dal suo posto fisso.
pub fn is_installed() -> bool {
    let real = |f: PathBuf| fs::canonicalize(f).ok();
    file().and_then(real).is_some_and(|f| home().and_then(real) == Some(f))
}

/// Porta il file al suo posto fisso e lo mette nella lista delle applicazioni. Kalulu resta aperto.
pub fn install() -> Result<PathBuf> {
    let missing = || Error::from_raw_os_error(2);
    let (from, to) = (file().ok_or_else(missing)?, home().ok_or_else(missing)?);
    if !is_installed() {
        settle(&from, &to)?;
        if let Ok(mut moved) = MOVED.lock() {
            *moved = Some(to.clone());
        }
    }
    crate::register()?;
    Ok(to)
}

/// Sposta `from` in `to`, al posto di una versione che ci fosse già.
fn settle(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to.parent().unwrap_or(to))?;
    // Un collegamento non si sposta: si copia il file a cui porta.
    if fs::symlink_metadata(from)?.is_symlink() || fs::rename(from, to).is_err() {
        let part = to.with_extension("part");
        let done = fs::copy(from, &part).and_then(|_| fs::File::open(&part)?.sync_all()).and_then(|()| fs::rename(&part, to));
        if done.is_err() {
            fs::remove_file(&part).ok();
        }
        done?;
        fs::remove_file(from).ok();
    }
    fs::set_permissions(to, fs::Permissions::from_mode(fs::metadata(to)?.permissions().mode() | 0o700))
}

/// Toglie il file dal suo posto fisso e la voce dalla lista. Musica e impostazioni restano.
pub fn uninstall() -> Result<()> {
    if !is_installed() {
        return Err(Error::from_raw_os_error(2));
    }
    fs::remove_file(home().unwrap_or_default())?;
    crate::links::unlist()
}

/// Mette `package` al posto di `program`, con lo stesso nome: voci, scorciatoie e avvio automatico restano buoni.
/// In ogni momento c'è un file intero, il vecchio o il nuovo; chi è aperto continua col vecchio.
pub fn replace(package: &Path, program: &Path) -> Result<()> {
    // Se è un collegamento si cambia il file vero.
    let program = fs::canonicalize(program)?;
    let folder = program.parent().ok_or(Error::from_raw_os_error(2))?;
    let part = folder.join(format!(".kalulu-{}.part", process::id()));
    let done = (|| {
        fs::copy(package, &part)?;
        let mode = fs::metadata(&program)?.permissions().mode();
        fs::set_permissions(&part, fs::Permissions::from_mode(mode | 0o700))?;
        fs::File::open(&part)?.sync_all()?;
        fs::rename(&part, &program)
    })();
    if done.is_err() {
        fs::remove_file(&part).ok();
    }
    done
}

/// Appena questa copia si è chiusa se ne apre un'altra dallo stesso file.
pub fn reopen_on_exit() {
    AGAIN.store(true, Ordering::Relaxed);
}

/// Da chiamare alla fine. Se c'è da riaprire non torna, a meno di un errore.
pub fn reopen_if_asked() {
    if let Some(file) = file().filter(|_| AGAIN.load(Ordering::Relaxed)) {
        let mut next = process::Command::new(file);
        for one in ["APPDIR", "APPIMAGE", "ARGV0", "OWD"] {
            next.env_remove(one);
        }
        eprintln!("reopen: {}", next.exec());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_file_takes_the_place_of_the_old_one() {
        let folder = env::temp_dir().join(format!("kalulu-appimage-{}", process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (old, new, link) = (folder.join("Il mio Kalulu.AppImage"), folder.join("nuovo"), folder.join("link"));
        fs::write(&old, "vecchio").unwrap();
        fs::set_permissions(&old, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(&new, "nuovo").unwrap();
        std::os::unix::fs::symlink(&old, &link).unwrap();
        let mut open = fs::File::open(&old).unwrap();
        replace(&new, &link).unwrap();
        assert_eq!(fs::read_to_string(&old).unwrap(), "nuovo");
        assert_eq!(fs::metadata(&old).unwrap().permissions().mode() & 0o777, 0o755);
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        // Chi era aperto legge ancora il suo.
        assert_eq!(std::io::read_to_string(&mut open).unwrap(), "vecchio");
        // Se va male resta il vecchio, e nessun avanzo.
        assert!(replace(&folder.join("manca"), &old).is_err());
        assert_eq!(fs::read_to_string(&old).unwrap(), "nuovo");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 3);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn installing_moves_the_file_over_the_old_one() {
        let folder = env::temp_dir().join(format!("kalulu-installa-{}", process::id()));
        let (from, to) = (folder.join("Kalulu-9.AppImage"), folder.join("Applications/Kalulu.AppImage"));
        for text in ["prima", "seconda"] {
            fs::create_dir_all(&folder).unwrap();
            fs::write(&from, text).unwrap();
            settle(&from, &to).unwrap();
            assert_eq!((fs::read_to_string(&to).unwrap().as_str(), from.exists()), (text, false));
            assert!(fs::metadata(&to).unwrap().permissions().mode() & 0o100 != 0);
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_plain_program_is_not_an_appimage() {
        assert_eq!((file(), is_replaceable()), (None, false));
    }
}
