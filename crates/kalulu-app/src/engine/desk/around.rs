//! Dove suona la musica: gli altri Kalulu già abbinati, le TV e le casse. Gli abbinamenti nuovi restano a chi ascolta.

use super::*;
use kalulu_cast::{Connection, Prompt};
use kalulu_connect::PeerState;

/// Quanto si cerca prima di rispondere, e quanto si aspetta un dispositivo.
const SEARCH: Duration = Duration::from_secs(4);
const JOIN: Duration = Duration::from_secs(12);

pub(super) fn tool() -> Tool {
    Tool::new(
        "devices",
        "Where the music plays. list: other Kalulu devices, TVs and speakers; search=true looks for them for a few seconds. play_on: id of a device. here: back to this one. New devices must be paired by the user.",
        &["list", "play_on", "here"],
        &[("id", "string"), ("search", "boolean")],
        run,
    )
}

/// I dispositivi, senza indirizzi.
fn all(e: &Engine) -> Vec<Value> {
    let (state, cast) = (e.deck.connect.state(), e.caster.state());
    let target = state.playback.following.then(|| state.playback.target.clone()).flatten();
    let near = state.peers.iter().map(|p| {
        let state = match p.state {
            _ if target.as_ref() == Some(&p.id) => "playing",
            PeerState::Connected => "ready",
            PeerState::Connecting | PeerState::Pairing => "connecting",
            _ if p.paired => "away",
            _ => "not paired",
        };
        json!({ "id": p.id, "name": p.name, "type": "kalulu", "state": state })
    });
    let casts = cast.devices.iter().chain(cast.device.as_ref().filter(|c| !cast.devices.iter().any(|d| d.id == c.id))).map(|d| {
        let own = cast.device.as_ref().is_some_and(|c| c.id == d.id);
        let state = match cast.connection {
            Connection::On if own => "playing",
            Connection::Connecting if own => "connecting",
            _ => "ready",
        };
        json!({ "id": d.id, "name": d.name, "type": devices::protocol(d.protocol), "state": state })
    });
    near.chain(casts).collect()
}

fn run(call: &Call) -> Outcome {
    match call.action() {
        "list" => {
            if call.flag("search").unwrap_or(false) {
                ask(|e| {
                    e.look_around.set(Some(Instant::now() + SEARCH * 2));
                    e.caster.search(true);
                    if e.deck.connect.state().enabled {
                        e.deck.connect.search_again();
                    }
                })?;
                std::thread::sleep(SEARCH);
            }
            ask(|e| json!({ "sharing": e.deck.connect.state().enabled, "devices": all(e) }))
        }
        "play_on" => {
            let id = call.need("id")?;
            let wanted = id.clone();
            ask(move |e| start(e, &wanted))??;
            let arrived = until(JOIN, move |e| {
                let on = all(e).iter().any(|d| d["id"] == id.as_str() && d["state"] == "playing");
                let cast = e.caster.state();
                // I codici li scrive chi ascolta.
                let asks = cast.prompt.as_ref().is_some_and(|p| *p != Prompt::ChooseInput);
                let trouble = cast.problem.map(|p| failed(devices::trouble(p)));
                let asks = asks.then(|| Fault::rejected("This device must be paired first: the user has to follow the instructions on the screen."));
                if on { Some(Ok(())) } else { trouble.or(asks).map(Err) }
            })?;
            match arrived {
                Some(Ok(())) => done(),
                Some(Err(why)) => Err(why),
                None => Err(Fault::rejected("The device has not taken the music yet. Check with list.")),
            }
        }
        "here" => {
            ask(|e| e.ui(|app| app.global::<Devices>().invoke_here()))?;
            done()
        }
        _ => Err(call.unknown()),
    }
}

fn start(e: &Engine, id: &str) -> Result<(), Fault> {
    if e.state.borrow().song.is_none() {
        return Err(Fault::rejected("Play a song first."));
    }
    let (state, cast) = (e.deck.connect.state(), e.caster.state());
    if let Some(peer) = state.peers.iter().find(|p| p.id == id) {
        // Toccarne uno non abbinato chiederebbe l'abbinamento: quello lo decide chi ascolta.
        if peer.state != PeerState::Connected {
            return Err(Fault::rejected("This device is not connected: the user must pair or open it first."));
        }
        e.ui(|app| app.global::<Devices>().invoke_choose(id.into()));
        return Ok(());
    }
    if !cast.devices.iter().any(|d| d.id == id) {
        return Err(Fault::rejected("No device with this id. Use list with search=true."));
    }
    // Sceglierlo di nuovo lo staccherebbe.
    if !cast.device.as_ref().is_some_and(|d| d.id == id) || cast.connection == Connection::Off {
        e.ui(|app| app.global::<Devices>().invoke_cast(id.into()));
    }
    Ok(())
}
