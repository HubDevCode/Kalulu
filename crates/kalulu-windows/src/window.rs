//! La finestra di Kalulu vista da Windows.

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::{NIF_INFO, NIIF_NONE, NIM_MODIFY, NOTIFYICONDATAW, SetCurrentProcessExplicitAppUserModelID, Shell_NotifyIconW};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, EnumWindows, FindWindowExW, FindWindowW, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongPtrW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE,
    SetForegroundWindow, ShowWindow, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};
use windows::core::{BOOL, HSTRING, PCWSTR, w};

/// Il nome con cui Windows raggruppa le finestre e riconosce chi suona.
pub fn name_process(id: &str) {
    // SAFETY: il testo finisce con zero.
    unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(id)).ok() };
}

/// Lascia passare davanti la copia già aperta: Windows lo permette solo a chi è davanti adesso.
pub fn yield_front() {
    // SAFETY: non ha condizioni.
    unsafe { AllowSetForegroundWindow(ASFW_ANY).ok() };
}

/// Porta davanti la finestra di questo programma, se si vede.
pub fn raise() {
    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: Windows passa finestre valide; `found` è l'indirizzo dato qui sotto.
        unsafe {
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            let main = process == GetCurrentProcessId() && IsWindowVisible(window).as_bool() && GetWindow(window, GW_OWNER).is_err();
            if main {
                *(found.0 as *mut HWND) = window;
            }
            BOOL::from(!main)
        }
    }
    let mut found = HWND::default();
    // SAFETY: `found` vive più della ricerca, che finisce qui.
    unsafe {
        // Fermandosi quando ha trovato risponde con un errore che non lo è.
        let _ = EnumWindows(Some(look), LPARAM(&raw mut found as isize));
        if !found.is_invalid() {
            if IsIconic(found).as_bool() {
                let _ = ShowWindow(found, SW_RESTORE);
            }
            let _ = SetForegroundWindow(found);
        }
    }
}

fn is_ours(window: HWND) -> bool {
    let mut process = 0;
    // SAFETY: una finestra che non c'è più lascia zero.
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    // SAFETY: non ha condizioni.
    process == unsafe { GetCurrentProcessId() }
}

/// Vero se la finestra di Kalulu sta sopra a quelle degli altri programmi, anche se il fuoco l'ha la barra.
pub fn in_front() -> bool {
    /// La prima che si vede; quelle sempre in primo piano, come la barra, non contano.
    unsafe extern "system" fn look(window: HWND, ours: LPARAM) -> BOOL {
        // SAFETY: Windows passa finestre valide; `ours` è l'indirizzo dato qui sotto.
        unsafe {
            let style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
            let aside = style & (WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0) != 0;
            // Le app dello Store sospese risultano visibili.
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
            if aside || cloaked != 0 || !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
                return BOOL::from(true);
            }
            *(ours.0 as *mut bool) = is_ours(window);
            BOOL::from(false)
        }
    }
    let mut ours = false;
    // SAFETY: `ours` vive più della ricerca, che finisce qui. Fermandosi risponde con un errore che non lo è.
    unsafe {
        let _ = EnumWindows(Some(look), LPARAM(&raw mut ours as isize));
    }
    ours
}

/// La barra delle applicazioni, dove stanno le icone.
pub fn has_taskbar() -> bool {
    // SAFETY: il nome finisce con zero.
    unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.is_ok_and(|w| !w.is_invalid())
}

/// Un avviso dall'icona di sistema di questo programma. Falso se l'icona non c'è.
pub fn balloon(title: &str, text: &str) -> bool {
    fn fill(to: &mut [u16], text: &str) {
        let room = to.len() - 1;
        to.iter_mut().zip(text.encode_utf16().take(room)).for_each(|(to, c)| *to = c);
    }
    let mut last = None;
    // L'icona è di Slint: la finestra nascosta che la tiene ha questo nome, e l'icona è la numero uno.
    // SAFETY: il nome finisce con zero, e `data` vive per tutta la chiamata.
    while let Ok(window) = unsafe { FindWindowExW(None, last, w!("SlintSystemTrayWindow"), PCWSTR::null()) } {
        if is_ours(window) {
            let mut data = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: window, uID: 1, uFlags: NIF_INFO, dwInfoFlags: NIIF_NONE, ..Default::default() };
            let (mut head, mut body) = (data.szInfoTitle, data.szInfo);
            fill(&mut head, title);
            fill(&mut body, text);
            (data.szInfoTitle, data.szInfo) = (head, body);
            return unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool();
        }
        last = Some(window);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_an_icon_there_is_no_notice() {
        assert!(!balloon("Prova", "Niente"));
        assert!(!in_front());
    }
}
