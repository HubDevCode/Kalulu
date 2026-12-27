//! I remix: uno spartito scritto da chi chiede, suonato in un file. Il lavoro lungo va in un thread suo, uno alla volta.

use super::*;
use kalulu_dj::Score;
use std::path::PathBuf;

const ACTIONS: &[&str] = &["help", "list", "get", "save", "render", "status", "cancel", "play", "delete"];
/// Quanti remix si tengono, e quanto può essere lungo uno spartito.
const KEPT: usize = 100;
const LENGTH: usize = 200_000;
/// Le registrazioni di ogni remix che restano: l'ultima e quella prima.
const TAKES: usize = 2;

pub(super) fn tool() -> Tool {
    Tool::new(
        "remix",
        "Multi-song remixes written as a score and rendered to a WAV in the music folder. Call help first. list, get: name. save: score (checked). render: name or score, runs in background. status: progress, then notes on what may sound wrong. cancel. play: name. delete: name, needs permission.",
        ACTIONS,
        &[("name", "string"), ("score", "object")],
        run,
    )
}

const HELP: &str = r#"A score places cuts of songs on one beat grid. All times are in beats (4 per bar), from 0. Songs are stretched to bpm, pitch stays.
{"name":"My mix","bpm":124,"songs":{"a":"VIDEO_ID","b":"VIDEO_ID"},"clips":[
 {"song":"a","at":0,"beats":32,"from":0,"parts":["drums"],"repeat":16},
 {"song":"a","at":32,"beats":64,"from":64,"lines":{"filter":[[56,0],[63,0.6]],"volume":[[0,0.6],[8,1]]},"moves":[{"do":"roll","at":60,"beats":4,"slice":0.25}]},
 {"song":"b","at":96,"beats":64,"from":128,"parts":["voice"],"gain":-1}],
 "master":{"volume":[[0,1],[150,1],[160,0]]}}
clip: song, at, beats | from = beat in the song, 0 = its first strong beat; bar N of dj songs is beat (N-1)*4 | repeat = loop the first N beats | parts any of drums bass other voice (omit = whole song) | gain dB | lines = curves of [beat in the clip, value] | moves inside the clip.
lines: volume 0-1.5, filter -1..1 (0 off, + thin, - muffled), low mid high dB, echo 0-1, drums bass other voice 0-1.5.
moves: roll, gate (with slice), brake, reverse, cut; each with at and beats.
A song at half or double tempo is counted in the beats of the remix.
Parts need them turned on (dj set {"parts":true}) and take about half the length of what is split. Up to 15 minutes, 400 clips.
RECIPE dj songs for bpm, key and sections -> pick bpm near the songs (within 8%) -> cut on section starts -> one bass and one voice at a time -> filter, roll or cut in the last bar before a drop -> render -> read notes in status, fix, render again."#;

/// Lo stato dell'ultimo lavoro.
#[derive(Clone, Default)]
struct Job {
    name: String,
    done: f64,
    running: bool,
    result: Option<Value>,
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);
static STOP: AtomicBool = AtomicBool::new(false);

fn job<T>(use_it: impl FnOnce(&mut Option<Job>) -> T) -> T {
    use_it(&mut JOB.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}

fn folder() -> Option<PathBuf> {
    Some(kalulu_files::local::music_folders().into_iter().next()?.join("Kalulu Remixes"))
}

/// Il nome come file: niente percorsi e niente caratteri strani.
fn file_name(name: &str) -> String {
    let clean: String = name.chars().map(|c| if c.is_alphanumeric() || " -_()&'".contains(c) { c } else { ' ' }).collect();
    let clean: String = clean.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
    if clean.is_empty() { "Remix".into() } else { clean }
}

/// Le registrazioni di un remix, dalla più vecchia.
fn takes(folder: &std::path::Path, name: &str) -> Vec<(u32, PathBuf)> {
    let start = format!("{} - take ", file_name(name));
    let mut all: Vec<(u32, PathBuf)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let file = f.file_name().into_string().ok()?;
            Some((file.strip_prefix(&start)?.strip_suffix(".wav")?.parse().ok()?, f.path()))
        })
        .collect();
    all.sort_unstable();
    all
}

fn stored(name: &str) -> Result<Score, Fault> {
    let key = name.to_lowercase();
    let data = ask(|e| e.data.clone())?;
    data.get::<Score>("remix", &key).map_err(internal)?.ok_or_else(|| Fault::rejected(format!("No remix named \"{}\". See list.", name.chars().take(60).collect::<String>())))
}

/// Lo spartito scritto nella richiesta, controllato e messo da parte.
fn written(call: &Call) -> Result<Option<Score>, Fault> {
    let Some(value) = call.value("score") else { return Ok(None) };
    if value.to_string().len() > LENGTH {
        return Err(Fault::rejected("The score is too long."));
    }
    let mut score: Score = serde_json::from_value(value.clone()).map_err(|e| Fault::rejected(format!("score: {e}. See help.")))?;
    if let Some(name) = call.text("name")? {
        score.name = name;
    }
    score.name = score.name.trim().chars().take(80).collect();
    if score.name.is_empty() {
        return Err(Fault::rejected("The score needs a name."));
    }
    score.check().map_err(|e| Fault::rejected(format!("score: {e}.")))?;
    let (data, kept) = (ask(|e| e.data.clone())?, score.clone());
    let key = score.name.to_lowercase();
    let all = data.all::<Score>("remix").map_err(internal)?;
    if all.len() >= KEPT && !all.iter().any(|(k, _)| *k == key) {
        return Err(Fault::rejected(format!("There are already {KEPT} remixes: delete one first.")));
    }
    data.put("remix", &key, &kept).map_err(internal)?;
    Ok(Some(score))
}

fn run(call: &Call) -> Outcome {
    let named = || -> Result<Score, Fault> { stored(&call.need("name")?) };
    match call.action() {
        "help" => Ok(json!({ "help": HELP })),
        "list" => {
            let data = ask(|e| e.data.clone())?;
            let folder = folder();
            let all = data.all::<Score>("remix").map_err(internal)?;
            Ok(all.iter().map(|(_, s)| json!({ "name": s.name, "bpm": s.bpm, "seconds": s.seconds().round(), "clips": s.clips.len(), "rendered": folder.as_ref().is_some_and(|f| !takes(f, &s.name).is_empty()) })).collect())
        }
        "get" => serde_json::to_value(named()?).map_err(internal),
        "save" => {
            let score = written(call)?.ok_or_else(|| missing("score"))?;
            Ok(json!({ "saved": score.name, "seconds": score.seconds().round() }))
        }
        "render" => render(match written(call)? {
            Some(score) => score,
            None => named()?,
        }),
        "status" => job(|j| match j {
            None => Ok(json!({ "running": false, "note": "nothing rendered yet" })),
            Some(j) => Ok(json!({ "name": j.name, "running": j.running, "percent": j.running.then_some((j.done * 100.0).round()), "result": j.result })),
        }),
        "cancel" => {
            STOP.store(true, Relaxed);
            done()
        }
        "play" => play(&named()?.name),
        "delete" => {
            call.permits.may_delete()?;
            let score = named()?;
            let data = ask(|e| e.data.clone())?;
            data.delete("remix", Some(&score.name.to_lowercase())).map_err(internal)?;
            let files = folder().map(|f| takes(&f, &score.name)).unwrap_or_default();
            files.iter().for_each(|f| drop(std::fs::remove_file(&f.1)));
            Ok(json!({ "deleted": score.name }))
        }
        _ => Err(call.unknown()),
    }
}

fn render(score: Score) -> Outcome {
    let busy = job(|j| {
        if j.as_ref().is_some_and(|j| j.running) {
            return true;
        }
        *j = Some(Job { name: score.name.clone(), running: true, ..Default::default() });
        false
    });
    if busy {
        return Err(Fault::rejected("Another remix is being rendered. See status, or cancel it."));
    }
    STOP.store(false, Relaxed);
    let give_up = |fault: Fault| {
        job(|j| *j = None);
        Err(fault)
    };
    let folder = match folder().map(|f| std::fs::create_dir_all(&f).map(|()| f)) {
        Some(Ok(folder)) => folder,
        _ => return give_up(Fault::rejected("There is no music folder to save it in.")),
    };
    let (player, data, youtube) = match ask(|e| (e.player.clone(), e.data.clone(), e.youtube.clone())) {
        Ok(all) => all,
        Err(fault) => return give_up(fault),
    };
    let name = score.name.clone();
    std::thread::spawn(move || {
        // Un guasto non deve lasciare il lavoro «in corso» per sempre.
        let work = std::panic::AssertUnwindSafe(|| make(&score, &folder, &player, &data, &youtube));
        let result = std::panic::catch_unwind(work).unwrap_or_else(|_| Err("it broke while rendering".into()));
        let (text, value) = match result {
            Ok(value) => (trf!("Remix ready: {}", score.name), value),
            Err(why) => (trf!("The remix didn't work: {}", why), json!({ "error": why })),
        };
        job(|j| {
            if let Some(j) = j {
                (j.running, j.done, j.result) = (false, 1.0, Some(value));
            }
        });
        on_screen(move |e| e.toast(&text));
    });
    Ok(json!({ "rendering": name, "note": "check status every 20 s or so; with parts it can take minutes" }))
}

fn make(score: &Score, folder: &std::path::Path, player: &sound::Player, data: &Data, youtube: &YouTube) -> Result<Value, String> {
    let ids: Vec<&str> = score.songs.values().map(String::as_str).collect();
    let mut songs: HashMap<String, yt::Song> = ids.iter().filter_map(|id| data.song(id).ok().flatten().map(|s| (s.song.id.clone(), s.song))).collect();
    let missing: Vec<&str> = ids.iter().copied().filter(|id| !songs.contains_key(*id)).collect();
    if !missing.is_empty() {
        songs.extend(youtube.songs(&missing).map_err(|e| e.to_string())?.into_iter().map(|s| (s.id.clone(), s)));
    }
    let progress = |done: f64| {
        job(|j| {
            if let Some(j) = j {
                j.done = done;
            }
        });
        !STOP.load(Relaxed)
    };
    let (frames, report) = player.render_remix(score, songs, &progress).map_err(|e| e.to_string())?;
    let old = takes(folder, &score.name);
    let take = old.last().map_or(1, |t| t.0 + 1);
    let path = folder.join(format!("{} - take {take}.wav", file_name(&score.name)));
    kalulu_player::write_wav(&path, &frames).map_err(|e| e.to_string())?;
    drop(frames);
    // Le registrazioni vecchie dello stesso remix pesano decine di mega l'una.
    let extra = (old.len() + 1).saturating_sub(TAKES);
    old.iter().take(extra).for_each(|t| drop(std::fs::remove_file(&t.1)));
    Ok(json!({ "file": path.file_name().map(|f| f.to_string_lossy()), "folder": "Kalulu Remixes", "seconds": report.seconds, "peak_db": report.peak_db, "notes": report.notes }))
}

fn play(name: &str) -> Outcome {
    let path = folder().and_then(|f| takes(&f, name).pop()).ok_or_else(|| Fault::rejected("This remix has not been rendered yet: use render."))?.1;
    let name = name.to_owned();
    // Si legge il file fuori dalla grafica.
    let files = ask(|e| kalulu_files::LocalFiles::new(e.data.clone(), e.covers.borrow().folder()))?;
    let song = files.song_at(&path).map_err(internal)?.ok_or_else(|| Fault::rejected("The file can't be read."))?;
    ask(move |e| {
        e.player.play(vec![yt::Song { title: name.clone(), ..song }], 0, None);
        json!({ "playing": name })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_leave_the_folder() {
        assert_eq!(file_name("../../etc/passwd"), "etc passwd");
        assert_eq!(file_name("  Notte / Alba: (2) "), "Notte Alba (2)");
        assert_eq!(file_name("///"), "Remix");
    }

    #[test]
    fn the_score_in_the_guide_works() {
        let start = HELP.find("{\"name\"").unwrap();
        let end = HELP.find("\nclip:").unwrap();
        let score: Score = serde_json::from_str(&HELP[start..end]).unwrap();
        score.check().unwrap();
        assert!(score.uses_parts() && score.beats() == 160.0);
    }

    #[test]
    fn the_last_take_is_found() {
        let dir = std::env::temp_dir().join(format!("kalulu-remix-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["Alba - take 2.wav", "Alba - take 10.wav", "Alba due - take 11.wav", "Alba - take x.wav"] {
            std::fs::write(dir.join(f), b"").unwrap();
        }
        assert_eq!(takes(&dir, "Alba").iter().map(|t| t.0).collect::<Vec<_>>(), [2, 10]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
