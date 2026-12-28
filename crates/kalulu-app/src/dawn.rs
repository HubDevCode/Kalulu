//! Ciò che serve per aprirsi già coi colori giusti: quello dell'ultima copertina e se il sistema era allo scuro.

use crate::theme;
use kalulu_data::SettingsFile;
use serde::{Deserialize, Serialize};
use slint::Color;
use std::cell::RefCell;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
struct Dawn {
    tint: Option<[u8; 3]>,
    /// Il sistema, non l'app. Il telefono lo dice da sé all'avvio.
    light: bool,
}

thread_local!(static KEPT: RefCell<Option<(SettingsFile<Dawn>, Dawn)>> = const { RefCell::new(None) });

/// Riprende i colori dell'ultima volta.
pub fn load(folder: &Path) {
    let file = SettingsFile::<Dawn>::new(folder.join("avvio.json"));
    let last = file.load();
    if let Some([r, g, b]) = last.tint {
        theme::set_cover(Color::from_rgb_u8(r, g, b));
    }
    if !cfg!(target_os = "android") {
        theme::set_system_dark(!last.light);
    }
    KEPT.set(Some((file, last)));
}

pub fn keep_tint(tint: Color) {
    keep(|d| d.tint = Some([tint.red(), tint.green(), tint.blue()]));
}

pub fn keep_dark(dark: bool) {
    keep(|d| d.light = !dark);
}

/// Scrive solo se è cambiato qualcosa.
fn keep(change: impl FnOnce(&mut Dawn)) {
    KEPT.with_borrow_mut(|kept| {
        let Some((file, last)) = kept else { return };
        let before = *last;
        change(last);
        if *last != before
            && let Err(e) = file.save(last)
        {
            eprintln!("colori dell'avvio: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_color_comes_back() {
        let folder = std::env::temp_dir().join(format!("kalulu-avvio-{}", std::process::id()));
        load(&folder);
        assert_eq!(theme::cover(), theme::seed(0));
        keep_tint(Color::from_rgb_u8(200, 40, 60));
        theme::set_cover(theme::seed(3));
        load(&folder);
        std::fs::remove_dir_all(&folder).ok();
        assert_eq!(theme::cover(), Color::from_rgb_u8(200, 40, 60));
    }
}
