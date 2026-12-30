//! Gli scaricamenti: brani, album e playlist da tenere anche senza rete.

use super::*;
use kalulu_files::downloads::State as Kept;

pub(super) fn tool() -> Tool {
    Tool::new(
        "downloads",
        "Offline songs. list: what is downloading with progress, and the collections kept offline (downloaded songs are in library downloaded). add: ids of songs, or id+kind of an album/playlist. pause: on. retry: the failed ones. remove: ids of songs or id of a kept collection, needs permission.",
        &["list", "add", "pause", "retry", "remove"],
        &[("id", "string"), ("ids", "strings"), ("kind", "string"), ("on", "boolean"), ("offset", "integer"), ("limit", "integer")],
        run,
    )
}

fn run(call: &Call) -> Outcome {
    match call.action() {
        "list" => {
            let downloads = ask(|e| e.downloads.clone())?;
            let paused = ask(|e| e.app.upgrade().is_some_and(|app| app.global::<Lists>().get_paused()))?;
            let active = downloads.active();
            let mut out = call.slice(&active, 0, |(song, state)| {
                let mut out = song_json(song);
                match state {
                    Kept::Running(part) => out["percent"] = json!((part * 100.0).round()),
                    Kept::Failed(why) => out["failed"] = json!(why),
                    _ => {}
                }
                out
            });
            let kept: Vec<Value> = downloads.kept_lists().into_iter().take(SHOWN_MOST).map(|(id, k)| json!({ "id": id, "title": k.title, "songs": k.songs.len() })).collect();
            out["paused"] = json!(paused.then_some(true));
            out["collections"] = json!(kept);
            out["megabytes"] = json!(downloads.size() / 1_000_000);
            Ok(out)
        }
        "add" => add(call),
        "pause" => {
            let on = call.flag("on");
            ask(move |e| {
                let now = e.app.upgrade().is_some_and(|app| app.global::<Lists>().get_paused());
                let on = on.unwrap_or(!now);
                e.ui(|app| app.global::<Lists>().set_paused(on));
                e.downloads.pause(on);
                json!({ "paused": on })
            })
        }
        "retry" => {
            ask(|e| e.downloads.retry(None))?;
            done()
        }
        "remove" => {
            call.permits.may_delete()?;
            let ids = call.ids()?;
            if ids.is_empty() {
                return Err(missing("ids"));
            }
            ask(move |e| {
                let gone = ids.iter().filter(|id| {
                    if e.downloads.is_kept(id) {
                        e.downloads.drop_list(id);
                    } else if e.downloads.state(id) != Kept::None {
                        e.downloads.remove(id);
                    } else {
                        return false;
                    }
                    true
                });
                let gone = gone.count();
                e.show_kept();
                e.show_downloads();
                json!({ "removed": gone })
            })
        }
        _ => Err(call.unknown()),
    }
}

fn add(call: &Call) -> Outcome {
    let kind = call.text("kind")?;
    let collection = call.text("id")?.filter(|id| call.value("ids").is_none() && !is_song(id, kind.as_deref()));
    if let Some(id) = collection {
        return ask(move |e| {
            let (place, item) = spot(e, &id, kind.as_deref()).ok_or_else(|| no_kind(&id))?;
            let kept = match &place {
                Place::Spotify(source, _) => e.spotify_downloads.is_kept(source),
                _ => e.downloads.is_kept(&id),
            };
            // `keep` fa da interruttore: chi c'è già resta.
            if !kept {
                e.keep(&place, &item.song.title);
            }
            Ok(json!({ "downloading": item.song.title.as_str(), "already": kept.then_some(true) }))
        })?;
    }
    let (songs, lost) = pick(&call.ids()?)?;
    ask(move |e| {
        let new: Vec<yt::Song> = songs.into_iter().filter(|s| matches!(e.downloads.state(&s.id), Kept::None | Kept::Failed(_))).collect();
        e.downloads.add(&new);
        json!({ "downloading": new.len(), "not_found": (!lost.is_empty()).then_some(lost) })
    })
}
