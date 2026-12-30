//! La libreria: ciò che piace, ciò che si è scaricato, la cronologia, ciò che si è salvato e i numeri degli ascolti.

use super::*;
use kalulu_data::{Ranking, Stat, Stats as Numbers};

/// Quanta cronologia si può sfogliare.
const PAST: u32 = 5000;

pub(super) fn tool() -> Tool {
    Tool::new(
        "library",
        "The user's library. Lists with offset/limit: liked, downloaded, top, history, playlists, albums, artists, podcasts, search (query). save/unsave: id+kind of an album, artist (follow) or podcast; saving a playlist makes a local copy. forget: history entries by at (their \"entry\"); clear_history: both need permission. stats: period week|month|year|all, top songs, artists, albums and hours. recap: this year's summary.",
        &[
            "liked", "downloaded", "top", "history", "playlists", "albums", "artists", "podcasts", "search", "save", "unsave", "forget", "clear_history",
            "stats", "recap",
        ],
        &[("id", "string"), ("kind", "string"), ("query", "string"), ("at", "any"), ("period", "string"), ("offset", "integer"), ("limit", "integer")],
        run,
    )
}

fn run(call: &Call) -> Outcome {
    let data = ask(|e| e.data.clone())?;
    let songs = |found: kalulu_data::Result<Vec<StoredSong>>| {
        let all: Vec<yt::Song> = found.map_err(internal)?.into_iter().map(|s| s.song).collect();
        Ok(call.slice(&all, 0, song_json))
    };
    let saved = |found: kalulu_data::Result<Vec<kalulu_data::Saved>>| {
        let all: Vec<Found> = found.map_err(internal)?.into_iter().map(|s| of_saved(s.item)).collect();
        let out = call.slice(&all, 0, found_json);
        remember(all);
        Ok(out)
    };
    match call.action() {
        "liked" => songs(data.liked_songs(Sort::Added)),
        "downloaded" => songs(data.downloaded_songs(Sort::Added)),
        "search" => songs(data.search_library(&call.need("query")?)),
        "top" => Ok(call.slice(&data.top_of_days(TOP_DAYS).map_err(internal)?, 0, song_json)),
        "history" => {
            let query = call.text("query")?.unwrap_or_default();
            let all = data.history(&query, PAST, 0).map_err(internal)?;
            Ok(call.slice(&all, 0, |h| {
                let mut out = song_json(&h.song);
                out["entry"] = json!(h.id);
                out["at"] = json!(moment(h.at));
                out
            }))
        }
        "playlists" => {
            let all = data.playlists(false).map_err(internal)?;
            Ok(call.slice(&all, 0, |p| json!({ "id": p.id, "title": p.name, "songs": p.song_count, "read_only": (!p.editable).then_some(true) })))
        }
        "albums" => saved(data.saved_albums(false)),
        "artists" => saved(data.saved_artists(false)),
        "podcasts" => saved(data.saved_podcasts(false)),
        "save" | "unsave" => save(call),
        "forget" => {
            call.permits.may_delete()?;
            let entries: Vec<i64> = call.places()?.into_iter().filter_map(|n| i64::try_from(n).ok()).collect();
            data.delete_history(&entries).map_err(internal)?;
            seen_again()?;
            Ok(json!({ "removed": entries.len() }))
        }
        "clear_history" => {
            call.permits.may_delete()?;
            data.clear_history().map_err(internal)?;
            seen_again()?;
            done()
        }
        "stats" => stats(call, &data),
        "recap" => recap(&data),
        _ => Err(call.unknown()),
    }
}

/// La cronologia è cambiata sotto a chi la guarda.
fn seen_again() -> Result<(), Fault> {
    ask(|e| {
        e.load_past(200);
        e.home.contents_changed();
    })
}

fn of_saved(item: SavedItem) -> Found {
    match item {
        SavedItem::Album(a) => Found::Album(a),
        SavedItem::Artist(a) => Found::Artist(a),
        SavedItem::Podcast(p) => Found::Podcast(p),
    }
}

/// Data e ora di qui, come 2026-12-27 18:05.
fn moment(at: i64) -> String {
    format!("{} {}", past::day_of(at), past::clock_of(at))
}

fn save(call: &Call) -> Outcome {
    let (id, kind, on) = (call.need("id")?, call.text("kind")?, call.action() == "save");
    let (wanted, asked) = (id.clone(), kind.clone());
    let found = ask(move |e| {
        spot(e, &wanted, asked.as_deref()).map(|(place, item)| {
            let known = !item.song.title.is_empty();
            (place, item.song.title.to_string(), known, e.reader.clone(), e.data.clone(), e.playlists.clone())
        })
    })?;
    let (place, title, known, reader, data, playlists) = found.ok_or_else(|| no_kind(&id))?;
    let mut found = match place.clone() {
        Place::Here(found @ (Found::Album(_) | Found::Artist(_) | Found::Podcast(_))) => found,
        place @ (Place::Here(Found::Playlist(_)) | Place::Spotify(..)) if on => {
            let songs = reader.all_songs(&place).map_err(failed)?;
            let name = if title.is_empty() { "Playlist" } else { &title };
            let made = playlists.create(name, &songs, false).map_err(|e| failed(e.to_string()))?.playlist;
            ask(|e| e.playlists_changed())?;
            return Ok(json!({ "copied": name, "id": made, "songs": songs.len() }));
        }
        _ => return Err(Fault::rejected("Only albums, artists and podcasts can be saved here. For playlists use the playlists tool.")),
    };
    // Di un codice mai visto non si sa il nome: lo dice la sua pagina.
    if on && !known {
        match reader.contents(&place).map_err(failed)?.item {
            Some(full) => found = full,
            None => return Err(Fault::rejected("Open it with explore first, so its title is known.")),
        }
    }
    let item = lists::saved_item(&found).ok_or_else(|| no_kind(&id))?;
    if data.is_saved(&item).map_err(internal)? != on {
        ask(move |e| e.switch_saved(&item))?;
    }
    Ok(json!({ "saved": on, "title": found.title() }))
}

/// I primi di una classifica, coi minuti ascoltati.
fn ranked(all: &[Stat], limit: usize) -> Vec<Value> {
    let one = |s: &Stat| json!({ "id": s.id, "name": s.name, "artists": (!s.artists.is_empty()).then(|| s.artists.join(", ")), "plays": s.plays, "minutes": s.heard_ms / 60_000 });
    all.iter().take(limit).map(one).collect()
}

fn numbers(n: &Numbers, limit: usize) -> Value {
    let songs = n.songs.iter().take(limit).map(|s| {
        json!({ "id": s.is_playable().then_some(&s.song.id), "title": s.song.title, "artists": s.song.artist_names(), "plays": s.plays, "minutes": s.heard_ms / 60_000 })
    });
    let hour = (0..24).filter(|h| n.hours[*h] > 0).max_by_key(|h| n.hours[*h]);
    json!({
        "plays": n.plays,
        "hours": (n.heard_ms as f64 / 360_000.0).round() / 10.0,
        "favorite_hour": hour,
        "longest_session_minutes": n.longest_session.map(|s| s.heard_ms / 60_000),
        "songs": songs.collect::<Vec<_>>(),
        "artists": ranked(&n.artists, limit),
        "albums": ranked(&n.albums, limit),
    })
}

fn stats(call: &Call, data: &Data) -> Outcome {
    let days = match call.text("period")?.as_deref() {
        Some("week") => Some(7),
        None | Some("month") => Some(30),
        Some("year") => Some(365),
        Some("all") => None,
        _ => return Err(Fault::rejected("period must be week, month, year or all.")),
    };
    let now = kalulu_data::now_ms();
    let found = data.stats_with(days.map_or(0, |d| now - d * DAY_MS), now + 1, Ranking::Time, &[]).map_err(internal)?;
    let limit = if call.value("limit").is_some() { call.limit() } else { 5 };
    Ok(numbers(&found, limit))
}

/// I numeri del riepilogo, senza aprire la storia.
fn recap(data: &Data) -> Outcome {
    let youtube = ask(|e| e.youtube.clone())?;
    let told = kalulu_core::Recap::build(data, Some(&youtube), &[], kalulu_data::now_ms()).map_err(internal)?;
    let Some(told) = told else { return Err(Fault::rejected("Nothing was played this year yet.")) };
    let mut out = numbers(&told.stats, 5);
    out["year"] = json!(told.year);
    out["different_songs"] = json!(told.stats.songs.len());
    out["different_artists"] = json!(told.stats.artists.len());
    out["streak"] = json!(told.streak.map(|(from, to, days)| json!({ "from": from, "to": to, "days": days })));
    out["biggest_day"] = json!(told.biggest_day.map(|(day, plays)| json!({ "day": day, "plays": plays })));
    out["listening_age"] = json!(told.age.map(|a| a.age));
    Ok(out)
}
