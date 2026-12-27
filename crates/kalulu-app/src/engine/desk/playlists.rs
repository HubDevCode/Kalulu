//! Le playlist: rinominarle, riordinarle, toglierne brani, cancellarle, portarle fuori e portarne dentro.

use super::*;
use kalulu_core::{PlaylistError, Playlists};
use kalulu_import::{Destination, Format, Job, Report, Step};

/// Quanti brani si rispondono come testo: di più riempirebbero la conversazione.
const TEXT_SONGS: usize = 500;
/// Un elenco incollato, al massimo.
const PASTED: usize = 1 << 20;
/// Dove finiscono le playlist esportate da qui, nella cartella di Kalulu.
const EXPORTED: &str = "esportate";

pub(super) fn tool() -> Tool {
    Tool::new(
        "playlists",
        "Edit library playlists (see also list_playlists, get_playlist, create_playlist, add_to_playlist). rename: name. remove: at (positions from 0) or ids. move: from, to. delete: needs permission. export: format csv|m3u; returns text, or with save=true a file in Kalulu's own folder. import: source is a link (Spotify, YouTube, Deezer...) or pasted text, name optional; then import_status.",
        &["rename", "remove", "move", "delete", "export", "import", "import_status"],
        &[
            ("id", "string"), ("name", "string"), ("ids", "strings"), ("at", "any"), ("from", "integer"), ("to", "integer"), ("format", "string"),
            ("save", "boolean"), ("source", "string"),
        ],
        run,
    )
}

fn refused(why: PlaylistError) -> Fault {
    failed(format!("Not done: {why}."))
}

/// Una playlist di qui, e chi la cambia.
fn own(id: &str) -> Result<(Playlists, Data), Fault> {
    let (playlists, data) = ask(|e| (e.playlists.clone(), e.data.clone()))?;
    let found = data.playlist(id).map_err(internal)?;
    let missing = || Fault::rejected("No library playlist with this id. Use list_playlists to find one.");
    if found.ok_or_else(missing)?.editable { Ok((playlists, data)) } else { Err(Fault::rejected("This playlist can't be edited.")) }
}

/// Rimette in pari ciò che si vede: la libreria e la pagina della playlist, se è aperta.
fn changed(id: String) -> Result<(), Fault> {
    ask(move |e| {
        e.playlists_changed();
        let open = e.opened.borrow().place.clone();
        if open.and_then(|p| e.own_playlist(&p)).as_ref() == Some(&id) {
            e.reopen();
        }
    })
}

fn run(call: &Call) -> Outcome {
    match call.action() {
        "import" => return import(call),
        "import_status" => return import_status(),
        "export" => return export(call),
        _ => {}
    }
    let id = call.need("id")?;
    match call.action() {
        "rename" => {
            let name = call.need("name")?;
            own(&id)?.0.rename(&id, &name).map_err(refused)?;
            let of = id.clone();
            ask(move |e| {
                e.ui(|app| {
                    let nav = app.global::<Nav>();
                    let mut open = nav.get_item();
                    if open.song.id == of.as_str() {
                        open.song.title = name.into();
                        nav.set_item(open);
                    }
                })
            })?;
            changed(id)?;
            done()
        }
        "remove" => {
            let (playlists, data) = own(&id)?;
            let all = data.playlist_songs(&id).map_err(internal)?;
            let gone: Vec<i64> = if call.value("at").is_some() {
                let places = call.places()?;
                if places.last().is_some_and(|at| *at >= all.len()) {
                    return Err(Fault::rejected(format!("The playlist has {} songs.", all.len())));
                }
                places.into_iter().map(|at| all[at].entry).collect()
            } else {
                let ids = call.value("ids").map(|_| call.ids()).transpose()?.ok_or_else(|| missing("at or ids"))?;
                all.iter().filter(|e| ids.contains(&e.song.id)).map(|e| e.entry).collect()
            };
            if gone.is_empty() {
                return Err(Fault::rejected("None of these songs is in the playlist."));
            }
            playlists.remove(&id, &gone).map_err(refused)?;
            changed(id)?;
            Ok(json!({ "removed": gone.len() }))
        }
        "move" => {
            let (from, to) = (call.place("from").ok_or_else(|| missing("from"))?, call.place("to").ok_or_else(|| missing("to"))?);
            let (playlists, data) = own(&id)?;
            let total = data.playlist_songs(&id).map_err(internal)?.len();
            if from.max(to) >= total {
                return Err(Fault::rejected(format!("The playlist has {total} songs.")));
            }
            playlists.move_song(&id, from, to).map_err(refused)?;
            changed(id)?;
            done()
        }
        "delete" => {
            call.permits.may_delete()?;
            let (playlists, data) = ask(|e| (e.playlists.clone(), e.data.clone()))?;
            if data.playlist(&id).map_err(internal)?.is_none() {
                return Err(Fault::rejected("No library playlist with this id."));
            }
            playlists.delete(&id).map_err(refused)?;
            ask(move |e| {
                let open = e.opened.borrow().place.clone();
                let seen = matches!(&open, Some(Place::Here(Found::Playlist(p))) if p.id == id);
                e.playlists_changed();
                e.ui(|app| {
                    let nav = app.global::<Nav>();
                    if seen && nav.get_page() == Page::Collection {
                        nav.invoke_back();
                    }
                });
            })?;
            done()
        }
        _ => Err(call.unknown()),
    }
}

/// Un nome libero nella cartella: ciò che si era già esportato non si tocca.
fn free_file(folder: &std::path::Path, name: &str, extension: &str) -> PathBuf {
    let numbered = (2..1000).map(|n| format!("{name} ({n}).{extension}"));
    let mut names = std::iter::once(format!("{name}.{extension}")).chain(numbered);
    names.find(|n| !folder.join(n).exists()).map_or_else(|| folder.join(format!("{name}.{extension}")), |n| folder.join(n))
}

fn export(call: &Call) -> Outcome {
    let id = call.need("id")?;
    let format = match call.text("format")?.as_deref() {
        None | Some("csv") => Format::Csv,
        Some("m3u") => Format::M3u,
        _ => return Err(Fault::rejected("format must be csv or m3u.")),
    };
    let save = call.flag("save").unwrap_or(false);
    let wanted = id.clone();
    let found = ask(move |e| spot(e, &wanted, None).map(|(place, item)| (place, item.song.title.to_string(), e.reader.clone(), e.data.clone())))?;
    let (place, title, reader, data) = found.ok_or_else(|| no_kind(&id))?;
    let songs = reader.all_songs(&place).map_err(failed)?;
    if songs.is_empty() {
        return Err(Fault::rejected("There are no songs in it."));
    }
    if save {
        let folder = data_folder().join(EXPORTED);
        std::fs::create_dir_all(&folder).map_err(internal)?;
        let name = kalulu_files::disk_name(if title.is_empty() { "playlist" } else { &title });
        let file = free_file(&folder, &name, format.extension());
        kalulu_import::export(&data, &songs, format, &file).map_err(internal)?;
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        return Ok(json!({ "songs": songs.len(), "file": format!("{EXPORTED}/{name}"), "folder": "Kalulu data folder" }));
    }
    if songs.len() > TEXT_SONGS {
        return Err(Fault::rejected(format!("{} songs are too many to return as text. Use save=true.", songs.len())));
    }
    // I percorsi dei file di questo computer non si dicono a nessuno.
    let link = |s: &yt::Song| kalulu_youtube::elsewhere::song_page(&s.id).unwrap_or_default();
    Ok(json!({ "songs": songs.len(), "text": format.render(&songs, link) }))
}

fn import(call: &Call) -> Outcome {
    let source = call.long("source", PASTED)?.ok_or_else(|| missing("source"))?;
    let name = call.text("name")?;
    let importer = ask(|e| e.importer.clone())?;
    if importer.status().is_some_and(|s| s.is_running()) {
        return Err(Fault::rejected("Another import is running. See import_status."));
    }
    let album = imports::is_album(&source);
    let read = importer.read(&source, "IT", &mut |_, _| true).and_then(imports::tidy).map_err(failed)?;
    let title = name.unwrap_or_else(|| read.title.clone());
    let total = read.tracks.len();
    let job = Job {
        title: title.clone(),
        cover: read.cover.clone(),
        total,
        destination: if album { Destination::Album } else { Destination::NewLocal },
        load: Box::new(|| Ok(read)),
    };
    if !importer.start_all(vec![job]) {
        return Err(Fault::rejected("Another import is running. See import_status."));
    }
    Ok(json!({ "started": title, "songs": total }))
}

fn import_status() -> Outcome {
    let importer = ask(|e| e.importer.clone())?;
    let one = |r: &Report| {
        let (state, why) = match &r.step {
            Step::Waiting => ("waiting", None),
            Step::Running => ("running", None),
            Step::Done => ("done", None),
            Step::Failed(why) => ("failed", Some(why)),
            Step::Stopped => ("stopped", None),
        };
        let lost: Vec<String> = r.missing.iter().take(SHOWN).map(|t| format!("{} - {}", t.artist, t.title)).collect();
        json!({
            "title": r.title, "state": state, "why": why, "id": r.playlist, "done": r.done, "total": r.total, "added": r.added,
            "to_check": (!r.doubtful.is_empty()).then_some(r.doubtful.len()),
            "missing": (!lost.is_empty()).then_some(lost),
        })
    };
    let running = importer.status().is_some_and(|s| s.is_running());
    Ok(json!({ "running": running, "imports": importer.reports().iter().map(one).collect::<Vec<_>>() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exporting_twice_keeps_both() {
        let folder = std::env::temp_dir().join(format!("kalulu-esportate-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let first = free_file(&folder, "Mia", "csv");
        std::fs::write(&first, "").unwrap();
        assert_eq!(free_file(&folder, "Mia", "csv"), folder.join("Mia (2).csv"));
        assert_eq!(free_file(&folder, "Mia", "m3u"), folder.join("Mia.m3u"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
