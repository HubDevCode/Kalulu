//! La finestra di Kalulu vista da Windows.

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE, SetForegroundWindow, ShowWindow,
};
use windows::core::{BOOL, HSTRING};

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
