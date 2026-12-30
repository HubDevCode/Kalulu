//! L'ascolto insieme: stanze, codici e proposte di brani. Chi entra lo decide sempre chi ascolta.

use super::*;
use kalulu_together::{Connection, Role, State as Room, Track};

const OPENING: Duration = Duration::from_secs(15);

pub(super) fn tool() -> Tool {
    Tool::new(
        "together",
        "Listen Together rooms. status: room code, people and song requests. create: opens a room and returns its code. join: code. leave. answer: accept (on=true) or reject a song request by id. suggest: song ids to the host, as a guest. kick: id of a person, block: name; both need permission.",
        &["status", "create", "join", "leave", "answer", "suggest", "kick", "block"],
        &[("code", "string"), ("id", "string"), ("ids", "strings"), ("on", "boolean"), ("name", "string")],
        run,
    )
}

fn track_json(track: &Track) -> Value {
    json!({ "id": track.id, "title": track.title, "artists": track.artist })
}

fn status(s: &Room) -> Value {
    let people = |r: &kalulu_together::Room| {
        let one = |u: &kalulu_together::User| json!({ "id": u.id, "name": u.name, "host": u.host.then_some(true), "you": (s.me.as_deref() == Some(&u.id)).then_some(true) });
        r.users.iter().map(one).collect::<Vec<_>>()
    };
    let asked = |s: &kalulu_together::Suggestion| json!({ "id": s.id, "from": s.from, "song": track_json(&s.track) });
    json!({
        "enabled": s.options.enabled,
        "name": s.options.name,
        "connection": match s.connection {
            Connection::Off => "off",
            Connection::Connecting | Connection::Reconnecting(_) => "connecting",
            Connection::On => "on",
            Connection::Failed => "failed",
        },
        "code": s.room.as_ref().map(|r| &r.code),
        "host": s.room.is_some().then_some(s.role == Role::Host),
        "people": s.room.as_ref().map(people),
        "requests": (!s.suggestions.is_empty()).then(|| s.suggestions.iter().map(asked).collect::<Vec<_>>()),
        // Solo i nomi: farli entrare tocca a chi ascolta.
        "waiting_to_join": (!s.joins.is_empty()).then(|| s.joins.iter().map(|j| &j.1).collect::<Vec<_>>()),
    })
}

/// Prima di entrare in una stanza: accesa, con un nome e senza un'altra già aperta.
fn ready(e: &Engine) -> Result<(), Fault> {
    let state = e.together.state();
    if !state.options.enabled {
        return Err(Fault::rejected("Listen Together is off: turn on the setting \"together-on\"."));
    }
    if state.options.name.trim().is_empty() {
        return Err(Fault::rejected("The user needs a name first: set the setting \"together-name\"."));
    }
    if state.room.is_some() { Err(Fault::rejected("Already in a room: leave it first.")) } else { Ok(()) }
}

fn run(call: &Call) -> Outcome {
    match call.action() {
        "status" => ask(|e| status(&e.together.state())),
        "create" => {
            ask(|e| {
                ready(e)?;
                e.together.create();
                Ok::<_, Fault>(())
            })??;
            entered(OPENING, "The room is not open yet. Check with status.")
        }
        "join" => {
            let code = call.need("code")?;
            ask(move |e| {
                ready(e)?;
                if e.together.join(&code) { Ok(()) } else { Err(Fault::rejected("This code isn't valid.")) }
            })??;
            entered(OPENING, "Asked to join: waiting for the host's approval. Check with status.")
        }
        "leave" => {
            ask(|e| e.ui(|app| app.global::<Together>().invoke_leave()))?;
            done()
        }
        "answer" => {
            let (id, on) = (call.need("id")?, call.flag("on").ok_or_else(|| missing("on"))?);
            ask(move |e| {
                if !e.together.state().suggestions.iter().any(|s| s.id == id) {
                    return Err(Fault::rejected("No song request with this id. See status."));
                }
                e.together.answer_suggestion(&id, on);
                done()
            })?
        }
        "suggest" => {
            let songs = pick(&call.ids()?)?.0;
            ask(move |e| {
                let state = e.together.state();
                if state.room.is_none() || state.role != Role::Guest {
                    return Err(Fault::rejected("Only guests of a room suggest songs."));
                }
                e.together.suggest(songs);
                done()
            })?
        }
        "kick" => {
            call.permits.may_delete()?;
            let id = call.need("id")?;
            ask(move |e| {
                let state = e.together.state();
                let here = state.room.as_ref().is_some_and(|r| r.users.iter().any(|u| u.id == id && state.me.as_deref() != Some(&u.id)));
                if state.role != Role::Host || !here {
                    return Err(Fault::rejected("Only the host can remove other people of the room."));
                }
                e.together.kick(&id);
                done()
            })?
        }
        "block" => {
            call.permits.may_delete()?;
            let name = call.long("name", 60)?.ok_or_else(|| missing("name"))?;
            ask(move |e| e.together.block(&name))?;
            done()
        }
        _ => Err(call.unknown()),
    }
}

/// Aspetta che la stanza ci sia, o dice a che punto è.
fn entered(limit: Duration, waiting: &'static str) -> Outcome {
    let found = until(limit, |e| {
        let state = e.together.state();
        (state.room.is_some() || state.connection == Connection::Failed).then(|| status(&state))
    })?;
    match found {
        Some(state) if state["connection"] == "failed" => Err(Fault::rejected("Couldn't connect to the room server.")),
        Some(state) => Ok(state),
        None => Ok(json!({ "pending": waiting })),
    }
}
