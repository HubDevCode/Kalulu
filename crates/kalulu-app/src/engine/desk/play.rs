//! La riproduzione: dove si è, il volume, il tempo, l'ordine e i «mi piace».

use super::*;
use kalulu_player::sleep::Until;

const ACTIONS: &[&str] = &["now", "play", "pause", "resume", "next", "previous", "seek", "volume", "tempo", "shuffle", "repeat", "sleep", "radio", "like"];

/// Dopo avanti e indietro il brano nuovo arriva un attimo dopo.
const CHANGE: Duration = Duration::from_millis(1500);

pub(super) fn tool() -> Tool {
    Tool::new(
        "player",
        "Playback. now: full state. play: id+kind (album, artist, playlist, podcast) or ids of songs, shuffle. seek: seconds, or by (+/-). volume: value 0-100. tempo: speed 0.5-2, semitones -12..12, linked. shuffle/like: on (omit to toggle); like takes ids or the current song. repeat: mode off|all|one. sleep: minutes (0 cancels) or until song|queue. radio: from id or the current song.",
        ACTIONS,
        &[
            ("id", "string"), ("ids", "strings"), ("kind", "string"), ("shuffle", "boolean"), ("seconds", "number"), ("by", "number"), ("value", "number"),
            ("speed", "number"), ("semitones", "number"), ("linked", "boolean"), ("on", "boolean"), ("mode", "string"), ("minutes", "integer"), ("until", "string"),
        ],
        run,
    )
}

fn round(value: f64, step: f64) -> f64 {
    (value * step).round() / step
}

/// Tutto lo stato, senza ciò che è come al solito.
fn now(e: &Engine) -> Value {
    let (state, at) = (e.state.borrow().clone(), e.position());
    let saved = e.saved.borrow();
    let mut song = state.song.as_ref().map(song_json);
    if let (Some(out), Some(s)) = (&mut song, &state.song) {
        out["album"] = json!(s.album.as_ref().map(|a| &a.name));
        out["seconds"] = json!((state.duration_ms > 0).then_some(state.duration_ms / 1000).or(s.duration.map(u64::from)));
        out["liked"] = json!(e.data.is_liked(&s.id).unwrap_or(false).then_some(true));
    }
    let semitones = round(12.0 * saved.player.pitch.log2(), 10.0);
    let elsewhere = e.app.upgrade().map(|app| app.global::<Devices>().get_elsewhere().to_string());
    json!({
        "song": song,
        "playing": state.playing,
        "problem": match &state.status {
            Status::Failed(why) => Some(why.clone()),
            Status::Loading | Status::Buffering | Status::Reconnecting => Some("loading".into()),
            _ => None,
        },
        "position": at.ms / 1000,
        "volume": (f64::from(state.volume) * 100.0).round(),
        "speed": Some(round(saved.player.speed, 100.0)).filter(|s| *s != 1.0),
        "semitones": Some(semitones).filter(|s| *s != 0.0),
        "shuffle": state.queue.is_shuffled(),
        "repeat": match state.repeat { Repeat::Off => "off", Repeat::All => "all", Repeat::One => "one" },
        "sleep": match (state.sleep, at.sleep_left) {
            (None, _) => None,
            (Some(Until::EndOfSong), _) => Some(json!("song")),
            (Some(Until::EndOfQueue), None) => Some(json!("queue")),
            (_, left) => Some(json!(left.unwrap_or_default().as_secs())),
        },
        "queue": { "index": state.queue.current_index(), "total": state.queue.entries().len(), "title": state.title },
        "mixing": at.mix.map(|m| round(f64::from(m), 100.0)),
        "device": elsewhere,
        "in_room": state.in_room.then_some(true),
    })
}

/// In una stanza comanda chi la guida: gli altri lo devono sapere, invece di credere che sia successo.
pub(super) fn free(e: &Engine) -> Result<(), Fault> {
    if e.state.borrow().locked { Err(Fault::rejected("In this room only the host controls the music. Use together suggest.")) } else { Ok(()) }
}

fn current(e: &Engine) -> Result<yt::Song, Fault> {
    e.state.borrow().song.clone().ok_or_else(|| Fault::rejected("Nothing is playing."))
}

/// Il brano che suona adesso, in breve.
fn brief(e: &Engine) -> Value {
    let state = e.state.borrow();
    json!({ "playing": state.playing, "song": state.song.as_ref().map(song_json) })
}

fn run(call: &Call) -> Outcome {
    match call.action() {
        "now" => ask(|e| now(e)),
        "play" => play(call),
        "pause" => ask(|e| {
            free(e)?;
            if e.state.borrow().playing {
                e.deck.toggle();
            }
            done()
        })?,
        "resume" => ask(|e| {
            free(e)?;
            current(e)?;
            e.deck.resume();
            done()
        })?,
        "next" | "previous" => {
            let by = if call.action() == "next" { 1 } else { -1 };
            let before = ask(move |e| {
                free(e)?;
                let place = e.state.borrow().queue.current().map(|c| c.key);
                e.change_song(by);
                Ok::<_, Fault>(place)
            })??;
            // Indietro può anche solo ricominciare il brano: allora si risponde lo stesso.
            until(CHANGE, move |e| (e.state.borrow().queue.current().map(|c| c.key) != before).then_some(()))?;
            ask(|e| brief(e))
        }
        "seek" => {
            let (to, by) = (call.number("seconds"), call.number("by"));
            if to.is_none() && by.is_none() {
                return Err(missing("seconds or by"));
            }
            ask(move |e| {
                free(e)?;
                current(e)?;
                let at = e.position();
                let to = to.unwrap_or(at.ms as f64 / 1000.0) + by.unwrap_or(0.0);
                let most = if at.duration_ms > 0 { at.duration_ms as f64 } else { f64::MAX };
                let ms = (to * 1000.0).clamp(0.0, most) as u64;
                e.deck.seek(ms);
                Ok(json!({ "position": ms / 1000 }))
            })?
        }
        "volume" => {
            let value = call.number("value").ok_or_else(|| missing("value"))?.clamp(0.0, 100.0);
            ask(move |e| {
                e.ui(|app| {
                    let (player, volume) = (app.global::<Player>(), (value / 100.0) as f32);
                    player.set_volume(volume);
                    player.invoke_set_volume(volume);
                });
                json!({ "volume": value.round() })
            })
        }
        "tempo" => tempo(call),
        "shuffle" => {
            let on = call.flag("on");
            ask(move |e| {
                free(e)?;
                let now = e.state.borrow().queue.is_shuffled();
                let on = on.unwrap_or(!now);
                if on != now {
                    e.deck.toggle_shuffle();
                }
                Ok(json!({ "shuffle": on }))
            })?
        }
        "repeat" => {
            let mode = call.need("mode")?;
            let to = match mode.as_str() {
                "off" => Repeat::Off,
                "all" => Repeat::All,
                "one" => Repeat::One,
                _ => return Err(Fault::rejected("mode must be off, all or one.")),
            };
            ask(move |e| {
                free(e)?;
                e.deck.set_repeat(to);
                Ok(json!({ "repeat": mode }))
            })?
        }
        "sleep" => sleep(call),
        "radio" => {
            let ids = call.ids()?;
            let song = if ids.is_empty() { ask(|e| current(e))?? } else { pick(&ids[..1])?.0.remove(0) };
            let out = song_json(&song);
            ask(move |e| {
                free(e)?;
                e.deck.play_radio(song);
                Ok(json!({ "radio": out }))
            })?
        }
        "like" => like(call),
        _ => Err(call.unknown()),
    }
}

fn play(call: &Call) -> Outcome {
    let shuffle = call.flag("shuffle").unwrap_or(false);
    let kind = call.text("kind")?;
    // Una raccolta intera parte come toccandola: il seguito arriva da solo.
    if let Some(id) = call.text("id")?.filter(|id| !shuffle && call.value("ids").is_none() && !is_song(id, kind.as_deref())) {
        let wanted = id.clone();
        return ask(move |e| {
            free(e)?;
            let (_, item) = spot(e, &wanted, kind.as_deref()).ok_or_else(|| no_kind(&wanted))?;
            e.start_item(&item);
            Ok(json!({ "started": item.song.title.as_str() }))
        })?;
    }
    let (songs, lost) = wanted(call)?;
    let count = songs.len();
    ask(move |e| {
        free(e)?;
        if shuffle { e.play_shuffled(songs) } else { e.deck.play(songs, 0, None) }
        Ok(json!({ "queued": count, "not_found": (!lost.is_empty()).then_some(lost) }))
    })?
}

fn tempo(call: &Call) -> Outcome {
    let (speed, semitones, linked) = (call.number("speed"), call.number("semitones"), call.flag("linked"));
    if speed.is_none() && semitones.is_none() && linked.is_none() {
        return Err(missing("speed, semitones or linked"));
    }
    ask(move |e| {
        free(e)?;
        let (low, high) = sound::SPEED_RANGE;
        e.bend(|s| {
            if let Some(speed) = speed {
                s.speed = speed.clamp(low, high);
            }
            if let Some(tones) = semitones {
                s.pitch = 2f64.powf(tones.clamp(-12.0, 12.0) / 12.0).clamp(low, high);
            }
            s.linked_pitch = linked.unwrap_or(s.linked_pitch);
        });
        let saved = e.saved.borrow();
        let p = &saved.player;
        Ok(json!({ "speed": round(p.speed, 100.0), "semitones": round(12.0 * p.pitch.log2(), 10.0), "linked": p.linked_pitch }))
    })?
}

fn sleep(call: &Call) -> Outcome {
    let minutes = match (call.text("until")?.as_deref(), call.number("minutes")) {
        (Some("song"), _) => -1,
        (Some("queue"), _) => -2,
        (Some(_), _) => return Err(Fault::rejected("until must be song or queue.")),
        (None, Some(m)) if (0.0..=1440.0).contains(&m) => m as i32,
        (None, Some(_)) => return Err(Fault::rejected("minutes must be between 0 and 1440.")),
        (None, None) => return Err(missing("minutes or until")),
    };
    ask(move |e| e.sleep(minutes))?;
    done()
}

fn like(call: &Call) -> Outcome {
    let (ids, on) = (call.ids()?, call.flag("on"));
    let songs = if ids.is_empty() { vec![ask(|e| current(e))??] } else { pick(&ids)?.0 };
    ask(move |e| {
        let liked: Vec<&yt::Song> = songs
            .iter()
            .filter(|song| {
                let now = e.data.is_liked(&song.id).unwrap_or(false);
                let on = on.unwrap_or(!now);
                if on != now {
                    e.like(song);
                }
                on
            })
            .collect();
        json!({ "liked": liked.len(), "removed": songs.len() - liked.len() })
    })
}
