//! La barra di Windows che mostra le icone, e gli avvisi che partono da lì.

use kalulu_lang::tr;
use kalulu_windows::window;
use std::time::Duration;

/// Windows avvisa quando la barra torna ma non quando sparisce: ogni tanto si guarda.
const EVERY: Duration = Duration::from_secs(3);

/// Dice se c'è la barra che mostra le icone: subito, e ogni volta che cambia.
pub fn watch(changed: impl Fn(bool) + Send + 'static) {
    std::thread::spawn(move || {
        let mut last = None;
        loop {
            let now = window::has_taskbar();
            if last.replace(now) != Some(now) {
                changed(now);
            }
            std::thread::sleep(EVERY);
        }
    });
}

/// Un avviso di Windows, dall'icona di questo programma.
pub fn tell(title: &str, text: &str) -> std::io::Result<()> {
    if window::balloon(title, text) { Ok(()) } else { Err(std::io::Error::other(tr("Windows didn't show it"))) }
}
