//! L'equalizzatore: preset, bande, profili e rinforzo.

use super::*;
use kalulu_player::equalizer::{BOOST_DB, MAX_BANDS, PRESETS as READY};
use kalulu_player::Equalizer;

pub(super) fn tool() -> Tool {
    Tool::new(
        "sound",
        "Equalizer. get: state, bands as [hz, dB], presets and saved profiles. enable: on. preset: name. band: at, gain (dB, -30..30), hz. add_band: hz, gain. remove_band: at. boost: gain (-12..12). reset: back to the preset. save_profile: name. profile: apply by id. delete_profile: id, needs permission.",
        &["get", "enable", "preset", "band", "add_band", "remove_band", "boost", "reset", "save_profile", "profile", "delete_profile"],
        &[("on", "boolean"), ("name", "string"), ("id", "string"), ("at", "integer"), ("gain", "number"), ("hz", "number")],
        run,
    )
}

fn state(q: &Equalizer) -> Value {
    let id = &q.current.id;
    let ready = READY.iter().any(|p| p.0 == id);
    json!({
        "on": q.enabled,
        "preset": ready.then_some(id),
        "profile": (!ready && !id.is_empty()).then_some(id),
        "edited": (!q.current.bands.is_empty() && q.has_changes()).then_some(true),
        "bands": q.current.bands.iter().map(|b| json!([b.frequency.round(), b.gain])).collect::<Vec<_>>(),
        "boost": Some(q.current.boost).filter(|b| *b != 0.0),
    })
}

/// Cambia e risponde com'è venuto.
fn tune(change: impl FnOnce(&mut Equalizer) -> Result<(), Fault> + Send + 'static) -> Outcome {
    ask(move |e| {
        let mut outcome = Ok(());
        e.tune(|q| outcome = change(q));
        outcome.map(|()| state(&e.saved.borrow().player.equalizer))
    })?
}

fn no_band(q: &Equalizer, at: usize) -> Result<(), Fault> {
    let total = q.current.bands.len();
    if at < total { Ok(()) } else { Err(Fault::rejected(format!("No band {at}: there are {total}."))) }
}

fn run(call: &Call) -> Outcome {
    match call.action() {
        "get" => ask(|e| {
            let q = &e.saved.borrow().player.equalizer;
            let mut out = state(q);
            out["presets"] = json!(READY.map(|p| p.0));
            out["profiles"] = json!(q.saved.iter().map(|p| json!({ "id": p.id, "name": p.name })).collect::<Vec<_>>());
            out
        }),
        "enable" => {
            let on = call.flag("on");
            tune(move |q| {
                q.set_enabled(on.unwrap_or(!q.enabled));
                Ok(())
            })
        }
        "preset" => {
            let name = call.need("name")?.to_lowercase();
            let Some((id, _)) = READY.iter().find(|p| p.0 == name) else {
                return Err(Fault::rejected(format!("No such preset. Use one of: {}.", READY.map(|p| p.0).join(", "))));
            };
            tune(move |q| {
                q.choose_preset(id, id);
                Ok(())
            })
        }
        "band" => {
            let (at, gain, hz) = (call.place("at").ok_or_else(|| missing("at"))?, call.number("gain"), call.number("hz"));
            tune(move |q| {
                no_band(q, at)?;
                let old = q.current.bands[at];
                q.move_band(at, gain.unwrap_or(old.gain), hz.unwrap_or(old.frequency));
                Ok(())
            })
        }
        "add_band" => {
            let (gain, hz) = (call.number("gain"), call.number("hz"));
            tune(move |q| {
                let before = q.current.bands.len();
                if before >= MAX_BANDS {
                    return Err(Fault::rejected(format!("There are already {MAX_BANDS} bands.")));
                }
                q.add_band();
                if let Some(old) = q.current.bands.get(before).copied() {
                    q.move_band(before, gain.unwrap_or(old.gain), hz.unwrap_or(old.frequency));
                }
                Ok(())
            })
        }
        "remove_band" => {
            let at = call.place("at").ok_or_else(|| missing("at"))?;
            tune(move |q| {
                no_band(q, at)?;
                q.remove_band(at);
                Ok(())
            })
        }
        "boost" => {
            let gain = call.number("gain").ok_or_else(|| missing("gain"))?.clamp(BOOST_DB.0, BOOST_DB.1);
            tune(move |q| {
                q.set_boost(gain);
                Ok(())
            })
        }
        "reset" => tune(|q| {
            q.reset();
            Ok(())
        }),
        "save_profile" => {
            let name = call.long("name", 60)?.ok_or_else(|| missing("name"))?;
            tune(move |q| {
                if q.saved.len() >= MANY {
                    return Err(Fault::rejected("There are too many profiles."));
                }
                q.save(&name, false);
                Ok(())
            })
        }
        action @ ("profile" | "delete_profile") => {
            let delete = action == "delete_profile";
            if delete {
                call.permits.may_delete()?;
            }
            let id = call.need("id")?;
            tune(move |q| {
                if !q.saved.iter().any(|p| p.id == id) {
                    return Err(Fault::rejected("No profile with this id."));
                }
                if delete { q.delete(&id) } else { q.choose(&id) }
                Ok(())
            })
        }
        _ => Err(call.unknown()),
    }
}
