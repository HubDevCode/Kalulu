//! Immagini negli appunti, nei due formati che i programmi cercano.

use crate::wrong;
use std::io;
use std::time::Duration;
use windows::Win32::Foundation::{GlobalFree, HANDLE};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_DIB;
use windows::core::w;

struct Open;

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: esiste solo se gli appunti sono aperti da questo thread.
        unsafe { CloseClipboard().ok() };
    }
}

/// `png` è l'immagine com'è; `pixels` gli stessi punti in RGBA, senza trasparenze.
pub fn put_image(png: &[u8], pixels: &[u8], width: u32, height: u32) -> io::Result<()> {
    assert_eq!(pixels.len(), width as usize * height as usize * 4);
    // SAFETY: chiamate senza altre condizioni; `Open` chiude in ogni caso.
    unsafe {
        // Un altro programma può averli in mano per un attimo.
        let mut left = 20;
        let _open = loop {
            match OpenClipboard(None) {
                Ok(()) => break Open,
                Err(e) if left == 0 => return Err(wrong(e)),
                Err(_) => std::thread::sleep(Duration::from_millis(25)),
            }
            left -= 1;
        };
        EmptyClipboard().map_err(wrong)?;
        put(RegisterClipboardFormatW(w!("PNG")), png)?;
        put(u32::from(CF_DIB.0), &dib(pixels, width, height))
    }
}

unsafe fn put(format: u32, data: &[u8]) -> io::Result<()> {
    // SAFETY: la memoria è lunga quanto `data`; quando gli appunti l'accettano è loro.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, data.len()).map_err(wrong)?;
        let to = GlobalLock(memory).cast::<u8>();
        if to.is_null() {
            let _ = GlobalFree(Some(memory));
            return Err(io::Error::last_os_error());
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), to, data.len());
        let _ = GlobalUnlock(memory);
        if let Err(e) = SetClipboardData(format, Some(HANDLE(memory.0))) {
            let _ = GlobalFree(Some(memory));
            return Err(wrong(e));
        }
        Ok(())
    }
}

/// `BITMAPINFOHEADER` e i punti in BGRA, dalla riga più bassa.
fn dib(pixels: &[u8], width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(40 + pixels.len());
    for number in [40, width, height, 32 << 16 | 1, 0, pixels.len() as u32, 0, 0, 0, 0] {
        out.extend(number.to_le_bytes());
    }
    for row in pixels.chunks_exact(width as usize * 4).rev() {
        out.extend(row.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], 255]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_becomes_that_of_windows() {
        let picture = [1, 2, 3, 255, 4, 5, 6, 255];
        let made = dib(&picture, 1, 2);
        assert_eq!((made.len(), &made[..4], made[12], made[14]), (48, &[40, 0, 0, 0][..], 1, 32));
        assert_eq!(made[40..], [6, 5, 4, 255, 3, 2, 1, 255]);
    }

    #[test]
    fn the_clipboard_takes_it() {
        put_image(b"png", &[9; 16], 2, 2).unwrap();
    }
}
