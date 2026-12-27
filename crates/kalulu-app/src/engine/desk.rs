//! Kalulu comandato nel dettaglio da altri programmi: pochi strumenti, ognuno con il suo `action`.
//! Le richieste arrivano dai thread del server; il motore vive in quello della grafica, e ci si parla con [`ask`].
//! Ciò che va in rete si fa qui, nel thread di chi chiede: la grafica non aspetta mai.

use super::*;
use kalulu_remote::{Fault, Operation, Operations, Permits};
use serde_json::{Map, Value, json};
use std::sync::mpsc::{RecvTimeoutError, sync_channel};

mod around;
mod choices;
mod dj;
mod ears;
mod explore;
mod keep;
mod party;
mod play;
mod playlists;
mod queue;
mod remix;
mod shelf;
mod tones;
mod verses;
mod window;

/// Gli strumenti. Per averne uno in più basta una riga qui, con chi lo costruisce.
const TOOLS: &[fn() -> Tool] = &[
    play::tool,
    queue::tool,
    playlists::tool,
    shelf::tool,
    explore::tool,
    verses::tool,
    tones::tool,
    keep::tool,
    choices::tool,
    window::tool,
    around::tool,
    party::tool,
    ears::tool,
    dj::tool,
    remix::tool,
];

/// Quanto si aspetta la grafica, e quanto ciò che arriva dalla rete.
const WAIT: Duration = Duration::from_secs(10);
const LONG: Duration = Duration::from_secs(25);
/// Ogni quanto si riguarda se una cosa è arrivata.
const LOOK_AGAIN: Duration = Duration::from_millis(80);
/// I limiti di ciò che si accetta e di ciò che si risponde.
const WORDS: usize = 500;
const MANY: usize = 200;
const SHOWN: usize = 20;
const SHOWN_MOST: usize = 100;

pub(super) type Outcome = Result<Value, Fault>;
type Run = fn(&Call) -> Outcome;

/// Uno strumento: come si presenta e che cosa fa.
pub(super) struct Tool {
    info: Operation,
    actions: &'static [&'static str],
    run: Run,
}

impl Tool {
    /// `fields` sono nome e tipo degli argomenti oltre ad `action`: i nomi parlano da soli, il resto lo dice
    /// `about`. Più è corto, meno costa a chi lo legge a ogni conversazione.
    pub(super) fn new(name: &'static str, about: &'static str, actions: &'static [&'static str], fields: &[(&str, &str)], run: Run) -> Self {
        let mut properties = Map::from_iter([("action".to_owned(), json!({ "type": "string", "enum": actions }))]);
        for (field, kind) in fields {
            properties.insert((*field).into(), match *kind {
                "strings" => json!({ "type": "array", "items": { "type": "string" } }),
                "integers" => json!({ "type": "array", "items": { "type": "integer" } }),
                "any" => json!({}),
                kind => json!({ "type": kind }),
            });
        }
        let input = json!({ "type": "object", "properties": properties, "required": ["action"] });
        Self { info: Operation { name, description: about, input }, actions, run }
    }
}

/// Tutti gli strumenti insieme, come li vuole il server.
pub(super) struct Console {
    list: Vec<Operation>,
    tools: Vec<Tool>,
}

impl Console {
    pub fn new() -> Self {
        let tools: Vec<Tool> = TOOLS.iter().map(|make| make()).collect();
        Self { list: tools.iter().map(|t| t.info.clone()).collect(), tools }
    }
}

impl Operations for Console {
    fn list(&self) -> &[Operation] {
        &self.list
    }

    fn call(&self, name: &str, arguments: &Map<String, Value>, permits: Permits) -> Outcome {
        let Some(tool) = self.tools.iter().find(|t| t.info.name == name) else { return Err(Fault::Internal(format!("{name}: no tool"))) };
        let call = Call { arguments, permits, actions: tool.actions };
        if !tool.actions.contains(&call.action()) {
            return Err(call.unknown());
        }
        // Un errore del sistema può avere dentro il percorso di un file, e quindi il nome di chi usa il computer.
        let own = [Some(data_folder()), std::env::home_dir()].into_iter().flatten().map(|p| p.to_string_lossy().into_owned()).filter(|p| p.len() > 1);
        let own: Vec<String> = own.collect();
        let mut answer = (tool.run)(&call).map_err(|fault| match fault {
            Fault::Rejected(mut why, details) => {
                hide(&mut why, &own);
                Fault::Rejected(why, details)
            }
            fault => fault,
        })?;
        tidy(&mut answer, &own);
        Ok(answer)
    }
}

fn hide(text: &mut String, own: &[String]) {
    for folder in own.iter().filter(|f| !f.is_empty()) {
        if text.contains(folder.as_str()) {
            *text = text.replace(folder.as_str(), "~");
        }
    }
}

/// Toglie i campi vuoti, perché chi legge paga ogni parola, e le cartelle di chi usa il computer.
fn tidy(value: &mut Value, own: &[String]) {
    match value {
        Value::Object(fields) => {
            fields.retain(|_, v| !v.is_null() && v.as_str() != Some(""));
            fields.values_mut().for_each(|v| tidy(v, own));
        }
        Value::Array(all) => all.iter_mut().for_each(|v| tidy(v, own)),
        Value::String(text) => hide(text, own),
        _ => {}
    }
}

/// Una richiesta: gli argomenti non sono fidati, e di qui escono già controllati.
pub(super) struct Call<'a> {
    arguments: &'a Map<String, Value>,
    pub permits: Permits,
    actions: &'static [&'static str],
}

impl Call<'_> {
    pub fn action(&self) -> &str {
        self.arguments.get("action").and_then(Value::as_str).unwrap_or_default()
    }

    pub fn unknown(&self) -> Fault {
        let action: String = self.action().chars().take(40).collect();
        Fault::rejected(format!("Unknown action \"{action}\". Use one of: {}.", self.actions.join(", ")))
    }

    pub fn value(&self, key: &str) -> Option<&Value> {
        self.arguments.get(key).filter(|v| !v.is_null())
    }

    /// Un testo lungo al massimo `limit`, senza spazi attorno. Vuoto è come non averlo.
    pub fn long(&self, key: &str, limit: usize) -> Result<Option<String>, Fault> {
        let text = match self.value(key) {
            None => return Ok(None),
            Some(Value::String(text)) => text.trim(),
            Some(Value::Number(number)) => return Ok(Some(number.to_string())),
            Some(_) => return Err(Fault::rejected(format!("{key} must be a string."))),
        };
        if text.len() > limit {
            return Err(Fault::rejected(format!("{key} is too long: at most {limit} bytes.")));
        }
        Ok((!text.is_empty()).then(|| text.to_owned()))
    }

    pub fn text(&self, key: &str) -> Result<Option<String>, Fault> {
        self.long(key, WORDS)
    }

    pub fn need(&self, key: &str) -> Result<String, Fault> {
        self.text(key)?.ok_or_else(|| missing(key))
    }

    pub fn number(&self, key: &str) -> Option<f64> {
        let number = match self.value(key)? {
            Value::String(text) => text.trim().parse().ok(),
            value => value.as_f64(),
        };
        number.filter(|n: &f64| n.is_finite())
    }

    /// Un posto in un elenco.
    pub fn place(&self, key: &str) -> Option<usize> {
        self.number(key).filter(|n| (0.0..1e9).contains(n)).map(|n| n as usize)
    }

    pub fn flag(&self, key: &str) -> Option<bool> {
        match self.value(key)? {
            Value::String(text) => text.trim().parse().ok(),
            value => value.as_bool(),
        }
    }

    /// I codici in `ids`, o quello solo in `id`.
    pub fn ids(&self) -> Result<Vec<String>, Fault> {
        let mut all = Vec::new();
        match self.value("ids") {
            None => all.extend(self.text("id")?),
            Some(Value::Array(ids)) if ids.len() > MANY => return Err(Fault::rejected(format!("Too many ids: at most {MANY}."))),
            Some(Value::Array(ids)) => {
                for id in ids {
                    match id.as_str().map(str::trim) {
                        Some(id) if id.len() > WORDS => return Err(Fault::rejected("An id is too long.")),
                        Some(id) if !id.is_empty() => all.push(id.to_owned()),
                        _ => return Err(Fault::rejected("ids must be non-empty strings.")),
                    }
                }
            }
            Some(_) => return Err(Fault::rejected("ids must be an array of strings.")),
        }
        Ok(all)
    }

    /// I posti in `at`, uno o più, senza doppioni e in ordine.
    pub fn places(&self) -> Result<Vec<usize>, Fault> {
        let wrong = || Fault::rejected("at must be a position or an array of positions, starting from 0.");
        let one = |v: &Value| v.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(wrong);
        let mut all = match self.value("at") {
            Some(Value::Array(all)) if all.len() <= 10_000 => all.iter().map(one).collect::<Result<Vec<_>, _>>()?,
            Some(value) => vec![one(value)?],
            None => return Err(missing("at")),
        };
        all.sort_unstable();
        all.dedup();
        if all.is_empty() { Err(wrong()) } else { Ok(all) }
    }

    /// Quanti elementi rispondere.
    pub fn limit(&self) -> usize {
        self.place("limit").unwrap_or(SHOWN).clamp(1, SHOWN_MOST)
    }

    /// Un pezzo di elenco, e da dove riprendere se non è finito.
    pub fn slice<T>(&self, all: &[T], start: usize, show: impl Fn(&T) -> Value) -> Value {
        let from = self.place("offset").unwrap_or(start).min(all.len());
        let to = (from + self.limit()).min(all.len());
        json!({
            "total": all.len(),
            "offset": (from > 0).then_some(from),
            "next": (to < all.len()).then_some(to),
            "items": all[from..to].iter().map(show).collect::<Vec<_>>(),
        })
    }
}

fn missing(key: &str) -> Fault {
    Fault::rejected(format!("Missing required argument: {key}"))
}

/// Un guasto che chi chiede può leggere: rete assente, servizio che non risponde.
fn failed(what: impl std::fmt::Display) -> Fault {
    Fault::rejected(what.to_string())
}

fn internal(error: impl std::fmt::Display) -> Fault {
    Fault::Internal(error.to_string())
}

fn done() -> Outcome {
    Ok(json!({ "ok": true }))
}

/// Fa una cosa col motore, nel thread della grafica, e aspetta com'è andata.
pub(super) fn ask<T: Send + 'static>(job: impl FnOnce(&Rc<Engine>) -> T + Send + 'static) -> Result<T, Fault> {
    let (tell, answer) = sync_channel(1);
    let late = Arc::new(AtomicBool::new(false));
    let gone = late.clone();
    on_screen(move |e| {
        // Chi ha chiesto se n'è già andato: farlo adesso sarebbe una sorpresa.
        if !gone.load(Relaxed) {
            tell.send(job(e)).ok();
        }
    });
    answer.recv_timeout(WAIT).map_err(|why| {
        late.store(true, Relaxed);
        Fault::rejected(match why {
            RecvTimeoutError::Timeout => "Kalulu is busy and did not answer in time. Try again.",
            RecvTimeoutError::Disconnected => "Kalulu is closing.",
        })
    })
}

/// Riguarda finché non arriva qualcosa, o finché non passa troppo tempo.
fn until<T: Send + 'static>(limit: Duration, look: impl Fn(&Rc<Engine>) -> Option<T> + Clone + Send + 'static) -> Result<Option<T>, Fault> {
    let from = Instant::now();
    loop {
        let look = look.clone();
        if let Some(found) = ask(move |e| look(e))? {
            return Ok(Some(found));
        }
        if from.elapsed() > limit {
            return Ok(None);
        }
        std::thread::sleep(LOOK_AGAIN);
    }
}

// Brani e schede

fn song_json(song: &yt::Song) -> Value {
    json!({ "id": song.id, "title": song.title, "artists": song.artist_names(), "seconds": song.duration })
}

/// Come si chiama ogni tipo di scheda, uguale in ciò che si chiede e in ciò che si risponde.
fn kind_of(found: &Found) -> &'static str {
    match found {
        Found::Song(_) => "song",
        Found::Episode(_) => "episode",
        Found::Album(_) => "album",
        Found::Artist(_) => "artist",
        Found::Playlist(_) => "playlist",
        Found::Podcast(_) => "podcast",
        Found::Link(_) => "genre",
    }
}

fn found_json(found: &Found) -> Value {
    let names = |all: &[yt::ArtistRef]| all.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
    let mut out = match found {
        Found::Song(s) | Found::Episode(s) => song_json(s),
        Found::Album(a) => json!({ "id": a.id, "title": a.title, "artists": names(&a.artists), "year": a.year }),
        Found::Playlist(p) => json!({ "id": p.id, "title": p.title, "by": p.author.as_ref().map(|a| &a.name) }),
        Found::Podcast(p) => json!({ "id": p.id, "title": p.title, "by": p.author }),
        found => json!({ "id": key(found), "title": found.title() }),
    };
    out["kind"] = json!(kind_of(found));
    out
}

fn card_json(card: &Card) -> Value {
    let kind = match card.kind {
        CardKind::Album => "album",
        CardKind::Artist => "artist",
        _ => "playlist",
    };
    json!({ "id": places::card_key(card), "title": card.name, "by": card.detail, "kind": kind })
}

/// Un codice che può essere solo di un brano.
fn is_song(id: &str, kind: Option<&str>) -> bool {
    match kind {
        Some(kind) => matches!(kind, "song" | "episode" | "video"),
        None => id.starts_with("spotify:track:") || id.starts_with("local_") || (id.len() == 11 && kalulu_import::video_id(id).is_some()),
    }
}

/// La scheda di un codice mai visto: il tipo lo dice chi chiede, o la forma del codice.
fn unseen(id: &str, kind: Option<&str>) -> Option<Found> {
    let (id, title) = (id.to_owned(), String::new());
    let guess = || match id.as_str() {
        i if i.contains('?') || i.starts_with("FEmusic_moods") => "genre",
        i if yt::is_podcast_page(i) => "podcast",
        i if yt::is_album_id(i) => "album",
        i if i.starts_with("UC") || i.starts_with("MPLA") => "artist",
        _ => "playlist",
    };
    Some(match kind.unwrap_or_else(guess) {
        "album" => Found::Album(yt::Album { id, title, ..Default::default() }),
        "artist" => Found::Artist(yt::Artist { id, title, ..Default::default() }),
        "playlist" => Found::Playlist(yt::Playlist { id: id.strip_prefix("VL").unwrap_or(&id).into(), title, ..Default::default() }),
        "podcast" => Found::Podcast(yt::Podcast { id, title, ..Default::default() }),
        "genre" => {
            let (id, params) = id.split_once('?').map_or((id.as_str(), ""), |(id, params)| (id, params));
            let params = Some(params.to_owned()).filter(|p| !p.is_empty());
            Found::Link(yt::Link { id: id.into(), title, params, ..Default::default() })
        }
        _ => return None,
    })
}

/// Il posto e la scheda di `id`, come se ci si fosse arrivati toccandola.
fn spot(e: &Engine, id: &str, kind: Option<&str>) -> Option<(Place, Item)> {
    let bare = |kind| Item { kind, song: Song { id: id.into(), ..Default::default() } };
    let fixed = [LIKED, DOWNLOADED, TOP, HISTORY, places::LOCAL, places::RADIO, covered::CACHED, covered::UPLOADED, covered::NEW_EPISODES, covered::LATER];
    if fixed.contains(&id) {
        let item = e.item(&covered::special(id, None));
        return Some((e.place(&item), item));
    }
    if id.starts_with("spotify:") {
        let place = e.place(&bare(Kind::Playlist));
        let item = match &place {
            Place::Spotify(source, card) if card.id.is_empty() => {
                use kalulu_spotify::Source;
                let (kind, id) = match source {
                    Source::Album(id) => (CardKind::Album, id.clone()),
                    Source::Artist(id) => (CardKind::Artist, id.clone()),
                    Source::Playlist(id) => (CardKind::Playlist, id.clone()),
                    Source::Mix(id) => (CardKind::Mix, id.clone()),
                    Source::Liked => (CardKind::Liked, String::new()),
                };
                e.card(&Card { kind, id, ..Default::default() })
            }
            Place::Spotify(_, card) => e.card(card),
            _ => bare(Kind::Playlist),
        };
        // Un codice scritto male diventerebbe una playlist che non esiste.
        return (!matches!(place, Place::Here(_))).then_some((place, item));
    }
    let known = e.known.borrow().get(id).cloned();
    let found = match known {
        Some(found) => found,
        None => match e.data.playlist(id).ok().flatten() {
            Some(own) => Found::Playlist(yt::Playlist { id: own.id, title: own.name, thumbnail: own.cover, ..Default::default() }),
            None => unseen(id, kind)?,
        },
    };
    let item = e.item(&found);
    Some((e.place(&item), item))
}

fn no_kind(id: &str) -> Fault {
    let id: String = id.chars().take(60).collect();
    Fault::rejected(format!("Can't open \"{id}\": pass kind (album, artist, playlist, podcast, genre) and an id from explore or library."))
}

/// Tiene ciò che si è appena mostrato, per ritrovarlo dal suo codice con titolo e copertina.
fn remember(all: Vec<Found>) {
    on_screen(move |e| {
        let mut known = e.known.borrow_mut();
        for found in all {
            // Chi era arrivato col solo codice adesso ha anche il nome.
            let bare = known.get(&key(&found)).is_none_or(|old| old.title().is_empty());
            if bare {
                known.insert(key(&found), found);
            }
        }
    });
}

/// I brani di questi codici nello stesso ordine, e quelli che non ci sono. Va in rete solo per chi manca.
fn pick(ids: &[String]) -> Result<(Vec<yt::Song>, Vec<String>), Fault> {
    if ids.is_empty() {
        return Err(missing("ids"));
    }
    let wanted = ids.to_vec();
    let (mut have, tracks, data, youtube, resolver) = ask(move |e| {
        let (known, tracks) = (e.known.borrow(), e.tracks.borrow());
        let have: HashMap<String, yt::Song> = wanted.iter().filter_map(|id| Some((id.clone(), known.get(id)?.song()?.clone()))).collect();
        let tracks: Vec<_> = wanted.iter().filter_map(|id| tracks.get(id).cloned()).collect();
        (have, tracks, e.data.clone(), e.youtube.clone(), e.reader.resolver.clone())
    })?;
    for track in &tracks {
        if let Some(song) = resolver.resolve(track).song() {
            have.insert(places::track_key(track), song.clone());
        }
    }
    for id in ids {
        if !have.contains_key(id)
            && let Some(stored) = data.song(id).map_err(internal)?
        {
            have.insert(id.clone(), stored.song);
        }
    }
    let rest: Vec<&str> = ids.iter().map(String::as_str).filter(|id| !have.contains_key(*id) && kalulu_import::video_id(id).is_some()).collect();
    if !rest.is_empty() {
        let found = youtube.songs(&rest).map_err(|e| failed(problem(&e)))?;
        have.extend(found.into_iter().map(|s| (s.id.clone(), s)));
    }
    let lost = ids.iter().filter(|id| !have.contains_key(*id)).cloned().collect();
    let songs: Vec<yt::Song> = ids.iter().filter_map(|id| have.get(id).cloned()).filter(|s| !s.unavailable).collect();
    if songs.is_empty() {
        return Err(Fault::rejected("None of these ids is a playable song."));
    }
    Ok((songs, lost))
}

/// I brani di una richiesta: quelli in `ids`, o tutti quelli di una raccolta in `id`.
fn wanted(call: &Call) -> Result<(Vec<yt::Song>, Vec<String>), Fault> {
    let kind = call.text("kind")?;
    match call.text("id")? {
        Some(id) if call.value("ids").is_none() && !is_song(&id, kind.as_deref()) => {
            let (place, reader) = reached(&id, kind)?;
            let songs = reader.all_songs(&place).map_err(failed)?;
            if songs.is_empty() { Err(Fault::rejected("There are no songs in it.")) } else { Ok((songs, Vec::new())) }
        }
        _ => pick(&call.ids()?),
    }
}

/// La raccolta di un codice, e chi la legge.
fn reached(id: &str, kind: Option<String>) -> Result<(Place, Reader), Fault> {
    let wanted = id.to_owned();
    let found = ask(move |e| spot(e, &wanted, kind.as_deref()).map(|(place, _)| (place, e.reader.clone())))?;
    found.ok_or_else(|| no_kind(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(arguments: Value) -> impl Fn(&dyn Fn(&Call)) {
        let arguments = arguments.as_object().unwrap().clone();
        move |test| test(&Call { arguments: &arguments, permits: Permits::default(), actions: &["get"] })
    }

    #[test]
    fn the_list_stays_small_and_clear() {
        let console = Console::new();
        let names: HashSet<_> = console.list().iter().map(|o| o.name).collect();
        assert_eq!(names.len(), console.list().len());
        assert!((10..=16).contains(&names.len()));
        let size: usize = console.list().iter().map(|o| o.name.len() + o.description.len() + o.input.to_string().len()).sum();
        assert!(size < 13_000, "{size} byte: troppi per chi li legge ogni volta");
        for tool in &console.tools {
            assert!(!tool.actions.is_empty() && tool.info.input["properties"]["action"]["enum"].as_array().unwrap().len() == tool.actions.len());
        }
    }

    #[test]
    fn wrong_arguments_get_an_answer() {
        let console = Console::new();
        let ask = |name: &str, arguments: Value| console.call(name, arguments.as_object().unwrap(), Permits::default()).unwrap_err();
        for tool in &console.tools {
            for arguments in [json!({}), json!({ "action": "boh" }), json!({ "action": 3 })] {
                let Fault::Rejected(why, _) = ask(tool.info.name, arguments) else { panic!("{}", tool.info.name) };
                assert!(why.contains("Use one of"), "{why}");
            }
        }
    }

    #[test]
    fn arguments_are_checked() {
        let long = "x".repeat(WORDS + 1);
        call(json!({ "a": " ciao ", "n": "2.5", "neg": -1, "nan": "NaN", "on": "true", "id": long, "at": [3, 1, 3], "s": {} }))(&|c| {
            assert_eq!(c.text("a").unwrap().as_deref(), Some("ciao"));
            assert_eq!((c.number("n"), c.place("neg"), c.number("nan"), c.flag("on")), (Some(2.5), None, None, Some(true)));
            assert!(c.text("id").is_err() && c.ids().is_err() && c.text("s").is_err());
            assert_eq!(c.places().unwrap(), [1, 3]);
            assert!(c.need("manca").is_err());
        });
        call(json!({ "ids": ["a", 3] }))(&|c| assert!(c.ids().is_err()));
        call(json!({ "ids": vec!["a"; MANY + 1] }))(&|c| assert!(c.ids().is_err()));
        call(json!({ "at": -1 }))(&|c| assert!(c.places().is_err()));
    }

    #[test]
    fn long_lists_come_in_pieces() {
        let all: Vec<u32> = (0..50).collect();
        call(json!({ "limit": 10, "offset": 45 }))(&|c| {
            let mut out = c.slice(&all, 0, |n| json!(n));
            tidy(&mut out, &[]);
            assert_eq!(out, json!({ "total": 50, "offset": 45, "items": [45, 46, 47, 48, 49] }));
        });
        call(json!({ "limit": 9999, "offset": 1e8 }))(&|c| assert_eq!(c.slice(&all, 0, |n| json!(n))["items"], json!([])));
        call(json!({}))(&|c| assert_eq!(c.slice(&all, 5, |n| json!(n))["next"], 25));
    }

    #[test]
    fn empty_fields_are_left_out() {
        let mut out = json!({ "a": null, "b": "", "c": [{ "d": null, "e": 0 }], "f": [], "why": "/casa/ada/x: no" });
        tidy(&mut out, &["/casa/ada".into()]);
        assert_eq!(out, json!({ "c": [{ "e": 0 }], "f": [], "why": "~/x: no" }));
    }

    #[test]
    fn codes_say_what_they_are() {
        let kind = |id: &str| unseen(id, None).map(|f| kind_of(&f)).unwrap();
        let ids = ["MPREb_abc", "UCabc", "PLabc", "MPSPabc", "FEmusic_moods_and_genres_category?ggM"];
        assert_eq!(ids.map(kind), ["album", "artist", "playlist", "podcast", "genre"]);
        assert!(unseen("abc", Some("boh")).is_none());
        assert!(is_song("dQw4w9WgXcQ", None) && !is_song("PLabc", None) && !is_song("dQw4w9WgXcQ", Some("playlist")));
        let genre = unseen("FEx?abc", None).unwrap();
        assert_eq!(key(&genre), "FEx?abc");
    }
}
