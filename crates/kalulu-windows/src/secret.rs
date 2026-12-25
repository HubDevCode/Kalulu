//! File che può leggere solo chi li ha scritti: li cifra Windows con la chiave dell'utente (DPAPI).

use crate::wrong;
use std::io::{self, Write};
use std::path::Path;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
use windows::core::w;

/// Così comincia un file cifrato: uno in chiaro, scritto da una versione vecchia, si legge lo stesso.
const MARK: &[u8] = b"kalulu-dpapi\n";

fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() }
}

/// Copia ciò che Windows ha preparato e lo libera.
fn taken(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    // SAFETY: Windows ha riempito `cbData` byte e li lascia a noi.
    unsafe {
        let data = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData.cast())));
        data
    }
}

fn seal(data: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: Windows legge soltanto `data`.
    unsafe { CryptProtectData(&blob(data), w!("Kalulu"), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).map_err(wrong)? };
    Ok([MARK, &taken(out)].concat())
}

fn unseal(data: &[u8]) -> io::Result<Vec<u8>> {
    let Some(sealed) = data.strip_prefix(MARK) else { return Ok(data.to_vec()) };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: come sopra.
    unsafe { CryptUnprotectData(&blob(sealed), None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).map_err(wrong)? };
    Ok(taken(out))
}

pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    unseal(&std::fs::read(path)?)
}

/// Scrive di lato e poi rinomina: il file c'è sempre intero.
pub fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    let new = path.with_extension("nuovo");
    let mut file = std::fs::File::create(&new)?;
    file.write_all(&seal(data)?)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(new, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_user_reads_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("accessi.json");
        write(&path, b"{\"cookie\":\"segreto\"}").unwrap();
        write(&path, b"{\"cookie\":\"segreto due\"}").unwrap();
        let raw = std::fs::read(&path).unwrap();
        assert!(!raw.windows(7).any(|w| w == b"segreto"));
        assert_eq!(read(&path).unwrap(), b"{\"cookie\":\"segreto due\"}");
        std::fs::write(&path, b"{}").unwrap();
        assert_eq!(read(&path).unwrap(), b"{}");
        std::fs::write(&path, [MARK, b"rovinato"].concat()).unwrap();
        assert!(read(&path).is_err());
    }
}
