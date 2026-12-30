//! La coda: guardarla, aggiungere, spostare, togliere e saltare.

use super::*;

pub(super) fn tool() -> Tool {
    Tool::new(
        "queue",
        "The play queue; positions start from 0. list: from the current song on, or offset/limit. add: ids of songs, or id+kind of an album/playlist; next=true puts them right after the current song. move: from, to. remove: at (position or array). clear: removes the upcoming songs. jump: at.",
        &["list", "add", "move", "remove", "clear", "jump"],
        &[
            ("id", "string"), ("ids", "strings"), ("kind", "string"), ("next", "boolean"), ("from", "integer"), ("to", "integer"), ("at", "any"),
            ("offset", "integer"), ("limit", "integer"),
        ],
        run,
    )
}

/// Il posto c'è davvero, e chi comanda può toccarlo.
fn inside(e: &Engine, at: usize) -> Result<(), Fault> {
    play::free(e)?;
    let total = e.state.borrow().queue.entries().len();
    if at < total { Ok(()) } else { Err(Fault::rejected(format!("No position {at}: the queue has {total} songs."))) }
}

fn run(call: &Call) -> Outcome {
    match call.action() {
        "list" => {
            let state = ask(|e| e.state.borrow().clone())?;
            let current = state.queue.current_index();
            let mut out = call.slice(state.queue.entries(), current.unwrap_or(0), |entry| song_json(&entry.song));
            out["current"] = json!(current);
            out["title"] = json!(state.title);
            Ok(out)
        }
        "add" => {
            let next = call.flag("next").unwrap_or(false);
            let (songs, lost) = wanted(call)?;
            let count = songs.len();
            ask(move |e| {
                play::free(e)?;
                if next { e.deck.play_next(songs) } else { e.deck.add_to_queue(songs) }
                Ok(json!({ "added": count, "not_found": (!lost.is_empty()).then_some(lost) }))
            })?
        }
        "move" => {
            let (from, to) = (call.place("from").ok_or_else(|| missing("from"))?, call.place("to").ok_or_else(|| missing("to"))?);
            ask(move |e| {
                inside(e, from.max(to))?;
                e.deck.move_song(from, to);
                done()
            })?
        }
        "remove" => {
            let places = call.places()?;
            ask(move |e| {
                inside(e, places.last().copied().unwrap_or(0))?;
                let count = places.len();
                if e.deck.remote().is_some() {
                    // Dall'ultimo, così gli altri non cambiano posto.
                    for at in places.iter().rev() {
                        e.deck.remove_elsewhere(*at);
                    }
                } else {
                    drop(e.player.remove(places));
                }
                Ok(json!({ "removed": count }))
            })?
        }
        "clear" => ask(|e| {
            play::free(e)?;
            e.deck.clear_upcoming();
            done()
        })?,
        "jump" => {
            let at = call.place("at").ok_or_else(|| missing("at"))?;
            ask(move |e| {
                inside(e, at)?;
                let song = e.state.borrow().queue.get(at).map(|entry| song_json(&entry.song));
                e.deck.play_index(at);
                Ok(json!({ "song": song }))
            })?
        }
        _ => Err(call.unknown()),
    }
}
