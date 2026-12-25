//! Quello che su Windows si chiede in un altro modo. Sugli altri sistemi qui non c'è niente.
#![cfg(windows)]

pub mod clipboard;
pub mod pipe;
pub mod registry;
pub mod secret;
pub mod window;

use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Globalization::GetUserDefaultLocaleName;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::SystemInformation::{ComputerNamePhysicalDnsHostname, GetComputerNameExW};
use windows::Win32::UI::Shell::{FOLDERID_LocalAppData, FOLDERID_Music, FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{GUID, HSTRING, PWSTR, w};

/// Le cartelle che chi usa il computer può aver spostato: si chiedono, non si indovinano.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    /// Le impostazioni.
    Roaming,
    /// I dati che restano su questo computer.
    Local,
    Music,
}

pub fn folder(which: Folder) -> Option<PathBuf> {
    let id: GUID = match which {
        Folder::Roaming => FOLDERID_RoamingAppData,
        Folder::Local => FOLDERID_LocalAppData,
        Folder::Music => FOLDERID_Music,
    };
    // SAFETY: il testo restituito finisce con zero ed è nostro: si libera qui.
    unsafe {
        let text = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None::<HANDLE>).ok()?;
        let path = std::ffi::OsString::from_wide(text.as_wide());
        CoTaskMemFree(Some(text.0.cast()));
        Some(path.into()).filter(|p: &PathBuf| p.is_absolute())
    }
}

/// I byte che si possono ancora scrivere nel disco di `dir`.
pub fn free_space(dir: &Path) -> Option<u64> {
    let mut free = 0;
    // SAFETY: il percorso finisce con zero e `free` vive per tutta la chiamata.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(dir), Some(&mut free), None, None).ok()? };
    Some(free)
}

/// Il nome del computer nella rete.
pub fn computer_name() -> Option<String> {
    let mut text = [0u16; 256];
    let mut length = text.len() as u32;
    // SAFETY: `length` dice quanto è lungo `text`.
    unsafe { GetComputerNameExW(ComputerNamePhysicalDnsHostname, Some(PWSTR(text.as_mut_ptr())), &mut length).ok()? };
    Some(String::from_utf16_lossy(&text[..length as usize]))
}

/// La lingua di chi usa il computer, come `it-IT`.
pub fn language() -> Option<String> {
    let mut text = [0u16; 85];
    // SAFETY: `text` è lungo quanto il massimo di Windows.
    let length = unsafe { GetUserDefaultLocaleName(&mut text) };
    (length > 1).then(|| String::from_utf16_lossy(&text[..length as usize - 1]))
}

/// Apre un indirizzo o un file col programma scelto nel computer.
pub fn open(address: &str) -> bool {
    // SAFETY: i testi finiscono con zero e vivono per tutta la chiamata.
    let result = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(address), None, None, SW_SHOWNORMAL) };
    // Per ragioni storiche i valori fino a 32 sono errori.
    result.0 as usize > 32
}

fn wrong(error: windows::core::Error) -> std::io::Error {
    // Gli errori di Win32 arrivano dentro un HRESULT: `io` capisce solo il numero di partenza.
    let code = error.code().0 as u32;
    if code >> 16 == 0x8007 { std::io::Error::from_raw_os_error((code & 0xffff) as i32) } else { std::io::Error::other(error.message()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_answers() {
        for which in [Folder::Roaming, Folder::Local, Folder::Music] {
            assert!(folder(which).is_some(), "{which:?}");
        }
        assert!(free_space(&std::env::temp_dir()).unwrap() > 0);
        assert!(!computer_name().unwrap().is_empty());
        assert!(language().unwrap().len() >= 2);
    }
}
