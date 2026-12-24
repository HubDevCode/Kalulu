//! I colori del sistema scelti da Matugen, scritti in un file `.properties` con lo stesso formato di Meld:
//! `source_color=#rrggbb`, poi `light.primary=#rrggbb`, `dark.on_surface=#rrggbb` e così via.

use inotify::{Inotify, WatchMask};
use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Rosso, verde e blu.
pub type Rgb = [u8; 3];

/// I ruoli di Material 3 che il file deve avere, per il chiaro e per lo scuro.
pub const ROLES: [&str; 48] = [
    "primary",
    "on_primary",
    "primary_container",
    "on_primary_container",
    "inverse_primary",
    "secondary",
    "on_secondary",
    "secondary_container",
    "on_secondary_container",
    "tertiary",
    "on_tertiary",
    "tertiary_container",
    "on_tertiary_container",
    "background",
    "on_background",
    "surface",
    "on_surface",
    "surface_variant",
    "on_surface_variant",
    "surface_tint",
    "inverse_surface",
    "inverse_on_surface",
    "error",
    "on_error",
    "error_container",
    "on_error_container",
    "outline",
    "outline_variant",
    "scrim",
    "surface_bright",
    "surface_container",
    "surface_container_high",
    "surface_container_highest",
    "surface_container_low",
    "surface_container_lowest",
    "surface_dim",
    "primary_fixed",
    "primary_fixed_dim",
    "on_primary_fixed",
    "on_primary_fixed_variant",
    "secondary_fixed",
    "secondary_fixed_dim",
    "on_secondary_fixed",
    "on_secondary_fixed_variant",
    "tertiary_fixed",
    "tertiary_fixed_dim",
    "on_tertiary_fixed",
    "on_tertiary_fixed_variant",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    /// Il colore da cui nascono gli altri.
    pub source: Rgb,
    light: HashMap<&'static str, Rgb>,
    dark: HashMap<&'static str, Rgb>,
}

fn color(text: &str) -> Option<Rgb> {
    let hex = text.strip_prefix('#').unwrap_or(text);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    let [_, r, g, b] = value.to_be_bytes();
    Some([r, g, b])
}

impl Palette {
    /// In errore il nome del colore che manca o è scritto male.
    pub fn parse(text: &str) -> Result<Self, String> {
        let lines = text.lines().map(str::trim);
        let values: HashMap<&str, &str> = lines
            .filter(|line| !line.starts_with(['#', '!']))
            .filter_map(|line| line.split_once(['=', ':']))
            .map(|(name, value)| (name.trim(), value.trim()))
            .collect();
        let find = |name: String| {
            let found = values.get(name.as_str()).and_then(|value| color(value));
            found.ok_or(name)
        };
        let scheme = |mode: &str| -> Result<HashMap<_, _>, String> {
            let role = |role| Ok((role, find(format!("{mode}.{role}"))?));
            ROLES.into_iter().map(role).collect()
        };
        Ok(Self {
            source: find("source_color".into())?,
            light: scheme("light")?,
            dark: scheme("dark")?,
        })
    }

    /// `role` è uno di [`ROLES`].
    pub fn color(&self, role: &str, dark: bool) -> Option<Rgb> {
        let scheme = if dark { &self.dark } else { &self.light };
        scheme.get(role).copied()
    }
}

/// Smette di avvisare quando viene buttato.
pub struct Watch(Arc<AtomicBool>);

impl Drop for Watch {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Dà i colori del file subito e ogni volta che Matugen lo riscrive. `None` se il file non c'è.
pub fn watch(file: &Path, changed: impl Fn(Option<Palette>) + Send + 'static) -> io::Result<Watch> {
    let folder = file.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(folder)?;
    let mut inotify = Inotify::init()?;
    let mask = WatchMask::CLOSE_WRITE
        | WatchMask::MOVED_TO
        | WatchMask::MOVED_FROM
        | WatchMask::DELETE
        | WatchMask::ONLYDIR;
    inotify.watches().add(folder, mask)?;
    let stop = Arc::new(AtomicBool::new(false));
    let (stopped, file) = (stop.clone(), file.to_path_buf());
    std::thread::spawn(move || {
        let load = || match std::fs::read_to_string(&file) {
            // Letto a metà o sbagliato: restano i colori di prima.
            Ok(text) => {
                if let Ok(palette) = Palette::parse(&text) {
                    changed(Some(palette));
                }
            }
            Err(_) => changed(None),
        };
        load();
        let mut buffer = [0; 4096];
        while let Ok(events) = inotify.read_events_blocking(&mut buffer) {
            let ours = events.filter(|e| e.name == file.file_name()).count() > 0;
            if stopped.load(Ordering::Relaxed) {
                return;
            }
            if ours {
                load();
            }
        }
    });
    Ok(Watch(stop))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    fn file(primary: &str) -> String {
        let mut text = String::from("# Matugen\nsource_color = #0a0B0c\n");
        for mode in ["light", "dark"] {
            for role in ROLES {
                let value = if (mode, role) == ("dark", "primary") {
                    primary
                } else {
                    "102030"
                };
                text += &format!("{mode}.{role}=#{value}\n");
            }
        }
        text
    }

    #[test]
    fn legge_i_colori() {
        let palette = Palette::parse(&file("ff8000")).unwrap();
        assert_eq!(palette.source, [10, 11, 12]);
        assert_eq!(palette.color("primary", true), Some([255, 128, 0]));
        assert_eq!(palette.color("primary", false), Some([16, 32, 48]));
        assert_eq!(palette.color("boh", false), None);
        let wrong = Palette::parse(&file("rosso!")).unwrap_err();
        assert_eq!(wrong, "dark.primary");
        assert_eq!(Palette::parse("").unwrap_err(), "source_color");
    }

    #[test]
    fn segue_il_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kalulu/matugen.properties");
        let (sender, colors) = channel();
        let watching = watch(&path, move |p| {
            let primary = p.map(|p| p.color("primary", true).unwrap());
            sender.send(primary).ok();
        })
        .unwrap();
        let next = || colors.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(next(), None);
        std::fs::write(&path, file("010203")).unwrap();
        assert_eq!(next(), Some([1, 2, 3]));
        // Un file rotto non toglie i colori.
        std::fs::write(&path, "light.primary=").unwrap();
        let new = path.with_extension("nuovo");
        std::fs::write(&new, file("040506")).unwrap();
        std::fs::rename(&new, &path).unwrap();
        assert_eq!(next(), Some([4, 5, 6]));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(next(), None);
        drop(watching);
        std::fs::write(&path, file("070809")).unwrap();
        assert!(colors.recv_timeout(Duration::from_millis(200)).is_err());
    }
}
