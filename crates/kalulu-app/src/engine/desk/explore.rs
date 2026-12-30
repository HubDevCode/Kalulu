//! Cercare e sfogliare ciò che non è ancora in libreria.

use super::*;
use kalulu_youtube::pages::{Filter, Section};

/// Quante righe di una pagina si rispondono, e quanti elementi di ognuna.
const ROWS: usize = 12;
const PER_ROW: usize = 6;

pub(super) fn tool() -> Tool {
    Tool::new(
        "explore",
        "Find music. search: query, kind song|video|album|artist|playlist|podcast|episode (omit for all). open: songs and sections of an album, artist, playlist, podcast or genre by id+kind. home: the user's home shelves. genres: moods and genres to open. similar: related to a song or artist id (default the current song). ids work in every other tool.",
        &["search", "open", "home", "genres", "similar"],
        &[("query", "string"), ("id", "string"), ("kind", "string"), ("offset", "integer"), ("limit", "integer")],
        run,
    )
}

fn row(title: &str, items: &[Found], most: usize) -> Value {
    json!({ "title": title, "items": items.iter().take(most).map(found_json).collect::<Vec<_>>() })
}

fn rows(sections: &[Section]) -> Vec<Value> {
    let full = sections.iter().filter(|s| !s.items.is_empty());
    full.take(ROWS).map(|s| row(s.title.as_deref().unwrap_or_default(), &s.items, PER_ROW)).collect()
}

fn items_of(sections: &[Section]) -> Vec<Found> {
    sections.iter().flat_map(|s| s.items.iter().cloned()).collect()
}

fn run(call: &Call) -> Outcome {
    match call.action() {
        "search" => search(call),
        "open" => {
            let id = call.need("id")?;
            let kind = call.text("kind")?;
            if is_song(&id, kind.as_deref()) {
                return Ok(song_json(&pick(&[id])?.0[0]));
            }
            let (place, reader) = reached(&id, kind)?;
            open(call, &place, &reader)
        }
        "home" => {
            let home = ask(|e| e.home.clone())?;
            let view = home.view();
            let out = call.slice(&view.shelves, 0, |s| row(&s.title, &s.items, PER_ROW));
            remember(view.shelves.iter().flat_map(|s| s.items.iter().cloned()).collect());
            Ok(out)
        }
        "genres" => {
            let youtube = ask(|e| e.youtube.clone())?;
            let all = items_of(&youtube.page("FEmusic_moods_and_genres", None).map_err(|e| failed(problem(&e)))?.sections);
            let limit = if call.value("limit").is_some() { call.limit() } else { SHOWN_MOST };
            let from = call.place("offset").unwrap_or(0).min(all.len());
            let shown: Vec<Value> = all.iter().skip(from).take(limit).map(|g| json!({ "id": key(g), "title": g.title() })).collect();
            remember(all);
            Ok(json!({ "kind": "genre", "items": shown }))
        }
        "similar" => similar(call),
        _ => Err(call.unknown()),
    }
}

fn search(call: &Call) -> Outcome {
    let query = call.need("query")?;
    let filter = match call.text("kind")?.as_deref() {
        None | Some("all") => None,
        Some("song") => Some(Filter::Songs),
        Some("video") => Some(Filter::Videos),
        Some("album") => Some(Filter::Albums),
        Some("artist") => Some(Filter::Artists),
        Some("playlist") => Some(Filter::Playlists),
        Some("podcast") => Some(Filter::Podcasts),
        Some("episode") => Some(Filter::Episodes),
        Some(_) => return Err(Fault::rejected("kind must be song, video, album, artist, playlist, podcast or episode.")),
    };
    let (youtube, home) = ask(|e| (e.youtube.clone(), e.home.clone()))?;
    let found = match filter {
        Some(filter) => youtube.search_only(&query, filter).map(|f| f.items),
        None => youtube.search(&query).map(|all| all.into_iter().flat_map(|g| g.items).collect()),
    };
    let found = home.filter().items(found.map_err(|e| failed(problem(&e)))?);
    let out = call.slice(&found, 0, found_json);
    remember(found);
    Ok(out)
}

fn open(call: &Call, place: &Place, reader: &Reader) -> Outcome {
    let mut c = reader.contents(place).map_err(failed)?;
    // La pagina porta i primi brani: gli altri si leggono solo se si chiedono.
    if c.more.is_some() && call.place("offset").unwrap_or(0) + call.limit() > c.songs.len() {
        c.songs = reader.all_songs(place).map_err(failed)?;
        c.more = None;
    }
    let mut out = if c.tracks.is_empty() {
        let mut out = call.slice(&c.songs, 0, song_json);
        if c.more.is_some() {
            out["total"] = json!(format!("{}+", c.songs.len()));
        }
        out
    } else {
        let all = c.tracks.clone();
        // Perché `player` e `queue` li ritrovino dal loro codice.
        on_screen(move |e| e.tracks.borrow_mut().extend(all.into_iter().map(|t| (places::track_key(&t), t))));
        call.slice(&c.tracks, 0, |t| {
            let artists = t.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
            json!({ "id": places::track_key(t), "title": t.name, "artists": artists, "seconds": t.duration_ms / 1000 })
        })
    };
    let about = match (&c.item, &c.card, place) {
        (Some(found), ..) => Some(found_json(found)),
        (_, Some(card), _) => Some(card_json(card)),
        (_, _, Place::Here(found)) if !found.title().is_empty() => Some(found_json(found)),
        _ => None,
    };
    let mut sections = rows(&c.related);
    let cards = c.cards.iter().filter(|(_, all)| !all.is_empty());
    sections.extend(cards.map(|(title, all)| json!({ "title": title, "items": all.iter().take(PER_ROW).map(card_json).collect::<Vec<_>>() })));
    out["about"] = json!(about);
    out["sections"] = json!((!sections.is_empty()).then_some(sections));
    remember(c.songs.into_iter().map(Found::Song).chain(items_of(&c.related)).chain(c.item).collect());
    Ok(out)
}

fn similar(call: &Call) -> Outcome {
    let (id, kind) = (call.text("id")?, call.text("kind")?);
    let id = match id {
        Some(id) => id,
        None => ask(|e| e.state.borrow().song.as_ref().map(|s| s.id.clone()))?.ok_or_else(|| missing("id"))?,
    };
    let (youtube, reader) = ask(|e| (e.youtube.clone(), e.reader.clone()))?;
    let sections = if is_song(&id, kind.as_deref()) {
        let song = pick(&[id])?.0.remove(0);
        let web = |e: Error| failed(problem(&e));
        let page = youtube.song_tabs(&song.id).map_err(web)?.related.ok_or_else(|| Fault::rejected("Nothing similar was found."))?;
        youtube.page(&page, None).map_err(web)?.sections
    } else {
        // Per artisti e album ciò che somiglia sta nella loro pagina.
        let wanted = id.clone();
        let place = ask(move |e| spot(e, &wanted, kind.as_deref()).map(|(place, _)| place))?.ok_or_else(|| no_kind(&id))?;
        reader.contents(&place).map_err(failed)?.related
    };
    let out = json!({ "sections": rows(&sections) });
    remember(items_of(&sections));
    Ok(out)
}
