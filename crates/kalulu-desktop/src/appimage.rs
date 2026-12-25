//! Kalulu in un file solo: dov'è, come si sostituisce con una versione nuova e come si riapre.

use rustix::fs::{Access, access};
use std::io::{Error, Result};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{env, fs, process};

static AGAIN: AtomicBool = AtomicBool::new(false);

/// Il file da cui gira questa copia. `None` se non è una AppImage.
pub fn file() -> Option<PathBuf> {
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
    fn a_plain_program_is_not_an_appimage() {
        assert_eq!((file(), is_replaceable()), (None, false));
    }
}
