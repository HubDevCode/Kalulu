//! Le chiavi dell'utente nel registro.

use crate::wrong;
use std::io;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW};
use windows::core::HSTRING;

/// Il testo di un valore sotto `HKEY_CURRENT_USER`; il nome vuoto è quello della chiave stessa.
pub fn text(key: &str, name: &str) -> Option<String> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let mut length = 0;
    // SAFETY: la prima chiamata chiede solo quanto è lungo, la seconda scrive in uno spazio di quella misura.
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &key, &name, RRF_RT_REG_SZ, None, None, Some(&mut length)).ok().ok()?;
        let mut data = vec![0u16; length as usize / 2 + 1];
        length = data.len() as u32 * 2;
        RegGetValueW(HKEY_CURRENT_USER, &key, &name, RRF_RT_REG_SZ, None, Some(data.as_mut_ptr().cast()), Some(&mut length)).ok().ok()?;
        let end = data.iter().position(|c| *c == 0).unwrap_or(data.len());
        Some(String::from_utf16_lossy(&data[..end]))
    }
}

/// Scrive un testo, creando la chiave se manca.
pub fn set(key: &str, name: &str, value: &str) -> io::Result<()> {
    let data: Vec<u16> = value.encode_utf16().chain([0]).collect();
    // SAFETY: la lunghezza è quella di `data`, zero finale compreso.
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(data.as_ptr().cast()), data.len() as u32 * 2).ok().map_err(wrong) }
}

/// Toglie una chiave con tutto ciò che contiene.
pub fn remove(key: &str) -> io::Result<()> {
    // SAFETY: il nome finisce con zero.
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)).ok().map_err(wrong) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_comes_back() {
        let key = format!(r"Software\Kalulu-prova-{}", std::process::id());
        assert_eq!(text(&key, ""), None);
        set(&format!(r"{key}\dentro"), "", "perché «sì»").unwrap();
        set(&key, "vuoto", "").unwrap();
        assert_eq!(text(&format!(r"{key}\dentro"), "").as_deref(), Some("perché «sì»"));
        assert_eq!(text(&key, "vuoto").as_deref(), Some(""));
        remove(&key).unwrap();
        assert_eq!(text(&format!(r"{key}\dentro"), ""), None);
    }
}
