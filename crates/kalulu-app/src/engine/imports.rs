//! Playlist che arrivano da link, elenchi, file e altre app, e quelle che vanno in un file.

use kalulu_lang::{tr, trf};
use super::*;
use kalulu_import::{Destination, Error as Refused, Format, Progress, Source};

pub(super) fn connect(app: &App) {
    let imports = app.global::<Imports>();
    imports.on_read(|text| {
        with(|e| {
            let importer = e.importer.clone();
            e.read_import(move || Some(importer.read(&text, "IT", &mut |_, _| true)));
        })
    });
    imports.on_open_file(|| {
        with(|e| {
            let importer = e.importer.clone();
            e.read_import(move || {
                let dialog = crate::FileDialog::new().set_title(tr("Open a playlist"));
                let dialog = dialog.add_filter(tr("Playlist"), &["csv", "tsv", "m3u", "m3u8", "json", "txt"]);
                let path = dialog.add_filter(tr("All files"), &["*"]).pick_file()?;
                Some(importer.read_file(&path))
            });
        })
    });
    imports.on_open_app(|| with(|e| e.import_app()));
    imports.on_start(|name, place| {
        with(|e| {
            let Some(source) = e.incoming.take() else { return };
            let place = match place {
                1 => Destination::NewOnYouTube,
                2 => Destination::Liked,
                _ => Destination::NewLocal,
            };
            if !e.importer.start(source, name.trim(), place) {
                e.toast(tr("Wait for the previous import to finish"));
            }
        })
    });
    imports.on_forget(|| {
        with(|e| {
            e.incoming.take();
            e.show_source("");
        })
    });
    imports.on_cancel(|| with(|e| e.importer.cancel()));
}

impl Engine {
    fn reading(&self, busy: bool) {
        self.ui(|app| app.global::<Imports>().set_busy(busy));
    }

    /// Legge la fonte in un altro thread; `None` se chi ascolta ci ha ripensato.
    fn read_import(&self, read: impl FnOnce() -> Option<Result<Source, Refused>> + Send + 'static) {
        self.reading(true);
        let read = move || {
            Some(read()?.and_then(|mut source| {
                if let Some(csv) = source.csv.take() {
                    source.tracks = csv.tracks(&csv.guess(), &|_| None)?;
                }
                if source.tracks.is_empty() { Err(Refused::NothingRecognized) } else { Ok(source) }
            }))
        };
        work(read, |e, source| {
            e.reading(false);
            match source {
                Some(Ok(source)) => {
                    e.incoming.replace(Some(source));
                    e.show_source("");
                }
                Some(Err(why)) => e.show_source(&capital(&why.to_string())),
                None => {}
            }
        });
    }

    fn show_source(&self, error: &str) {
        let incoming = self.incoming.borrow();
        self.ui(|app| {
            let imports = app.global::<Imports>();
            imports.set_error(error.into());
            imports.set_ready(incoming.is_some());
            if let Some(source) = &*incoming {
                let count = lists::quantity(source.tracks.len());
                imports.set_title(source.title.as_str().into());
                imports.set_note(match source.provider {
                    Some(from) => trf!("{count} from {}", count = count, from.name()).into(),
                    None => count.into(),
                });
            }
        });
    }

    fn import_app(&self) {
        self.reading(true);
        let data = self.data.clone();
        work(
            move || {
                let path = crate::FileDialog::new().set_title(tr("Open another app's backup")).pick_file()?;
                Some(data.import_library(&path).map_err(|e| e.to_string()))
            },
            |e, result| {
                e.reading(false);
                match result {
                    Some(Ok(found)) => {
                        // I mi piace sono già qui: restano da dire ai servizi collegati.
                        let (votes, likes) = (e.votes.clone(), found.likes);
                        std::thread::spawn(move || {
                            for song in &likes {
                                log("likes", votes.set_liked(song, true));
                            }
                        });
                        e.ui(|app| app.global::<Nav>().set_dialog(Dialog::None));
                        e.load_library();
                        e.home.contents_changed();
                        e.toast(&trf!("From {}: {} and {} playlists", format_args!("{:?}", found.app), lists::quantity(found.songs), found.playlists));
                    }
                    Some(Err(why)) => e.show_source(&trf!("Couldn't read the file: {why}", why = why)),
                    None => {}
                }
            },
        );
    }

    /// Chiamata a ogni passo dell'importazione.
    pub(super) fn show_import(&self) {
        let Some(status) = self.importer.status() else {
            return self.ui(|app| app.global::<Imports>().set_doing(SharedString::new()));
        };
        let (doing, done, total) = match status.progress {
            Progress::Matching { done, total, title, artist } => (trf!("{}: looking for {title} · {artist}", status.title, title = title, artist = artist), done, total),
            Progress::Saving { done, total } => (trf!("{}: saving the songs", status.title), done, total),
            Progress::Done(outcome) => {
                self.importer.dismiss();
                self.load_library();
                let missing = match outcome.missing.len() {
                    0 => String::new(),
                    1 => tr(", 1 not found").into(),
                    n => trf!(", {n} not found", n = n),
                };
                return self.toast(&trf!("{}: {} of {}{missing}", status.title, outcome.added, outcome.total, missing = missing));
            }
            Progress::Failed(why) => {
                self.importer.dismiss();
                return self.toast(&format!("{}: {why}", status.title));
            }
        };
        self.ui(|app| {
            let imports = app.global::<Imports>();
            imports.set_doing(doing.into());
            imports.set_progress(done as f32 / total.max(1) as f32);
        });
    }

    pub(super) fn export(self: &Rc<Self>, item: &Item) {
        let name = kalulu_files::disk_name(&item.song.title);
        self.gather(item, move |e, songs| {
            let data = e.data.clone();
            work(
                move || {
                    let dialog = crate::FileDialog::new().set_title(tr("Export playlist")).set_file_name(format!("{name}.csv"));
                    let path = dialog.add_filter(tr("CSV table"), &["csv"]).add_filter(tr("M3U playlist"), &["m3u"]).save_file()?;
                    let format = if path.extension().is_some_and(|e| e == "m3u") { Format::M3u } else { Format::Csv };
                    Some(kalulu_import::export(&data, &songs, format, &path).map_err(|e| e.to_string()).and_then(|()| crate::deliver(&path)))
                },
                |e, saved| match saved {
                    Some(Ok(())) => e.toast(tr("Playlist exported")),
                    Some(Err(why)) => e.toast(&trf!("Couldn't export it: {why}", why = why)),
                    None => {}
                },
            );
        });
    }
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}
