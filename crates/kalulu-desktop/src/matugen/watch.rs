//! Segue il file dei colori.

use super::Palette;
use inotify::{Inotify, WatchMask};
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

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
