//! La console del DJ: regole, analisi, passaggi preparati, mosse a tempo e pilota automatico.
//! Una serata intera si scrive in due o tre richieste, e poi la suona il motore da solo: chi chiede non deve stare a guardare.

use super::*;
use kalulu_dj::{Analysis, Cue, Curves, Edit, Effect, EqCurve, Grid, Kind as Part, Look as Shape, Move, Style, VolumeCurve, When, camelot_distance, sections};
use kalulu_player::Separation;

const ACTIONS: &[&str] = &["help", "get", "set", "songs", "analyze", "arrange", "next", "edit", "review", "cues", "live", "autopilot", "parts", "release"];

pub(super) fn tool() -> Tool {
    Tool::new(
        "dj",
        "DJ console, runs on its own once planned: prefer one big plan to many live calls. Call help first (short guide with examples). get: state. set: mixing rules in set. songs: bpm, key, sections in bars for ids or the queue. analyze: prepare ids or the queue. arrange: order the upcoming songs, curve rise|wave|fall|flow. next: the coming transition. edit: transitions, one object or a list in edits. review: test the next transition and score it. cues: moves for whole songs, {id:[moves]}. live: moves now. autopilot: energy 0-1, or on false. parts: split stems of the current song. release: undo live moves.",
        ACTIONS,
        &[("ids", "strings"), ("limit", "integer"), ("offset", "integer"), ("set", "object"), ("curve", "string"), ("edits", "any"), ("cues", "object"), ("moves", "any"), ("energy", "number"), ("on", "boolean")],
        run,
    )
}

/// La guida: si legge una volta, e solo se serve.
const HELP: &str = r#"Bars count from 1 at the first strong beat. Everything lands on the beat by itself.
MOVES {"when":W,"do":D,...}. W: "beat"(default) | "bar" | "phrase"(4 bars) | {"at":BAR}, 17.5 = third beat of bar 17.
 loop beats,times (total rounds; song waits) | roll beats,slice (song slips on below) | gate beats,slice | brake beats | spinback beats | reverse beats | cut beats (silence) | jump bar
 turn knob,to,beats (0 = at once) | reset beats
KNOBS volume 0-1.5 | filter -1 (muffled) 0 (off) 1 (thin) | low mid high in dB -40..6 | echo 0-1 | reverb 0-1 | flanger 0-1 | phaser 0-1 | drums bass other voice 0-1.5 (need set.parts=true, computer only)
 Always end with reset, or the change stays until the next transition.
PLAN A NIGHT 1) queue the songs 2) analyze 3) songs 4) arrange or move them 5) edit all pairs in one call 6) cues for the songs that deserve it, autopilot for the rest.
 cues: {"cues":{"ID":[{"when":{"at":31},"do":"turn","knob":"filter","to":0.5,"beats":8},{"when":{"at":32.5},"do":"roll","beats":2,"slice":0.25},{"when":{"at":33},"do":"reset"}]}}; [] clears a song.
 edits: [{"from":"ID1","to":"ID2","bars":8,"look":"blend","exit":57,"entry":1}] exit/entry in bars, optional. look: fade rise blend wave melt slam echo. technique: drop (cut on a phrase, for far tempos) | mashup (old voice on the new beat, needs parts) | swap (the new song takes the drop). auto:true gives it back to the DJ. Without from/to: current and next song.
GOOD HABITS change on phrase starts (bars 1,5,9,17...), one bass and one voice at a time, keys within 1 step on the Camelot wheel, tempo within 8%, at most one trick every 16 bars, silence or a filter just before a drop, rolls rarely and mostly at two speeds (0.5 then 0.25). Use review on the transitions that matter.
SECTIONS come as [from,to,kind,level]: e empty (intro, break, build), b verse, p peak (chorus or drop)."#;

fn run(call: &Call) -> Outcome {
    match call.action() {
        "help" => Ok(json!({ "help": HELP })),
        "get" => get(),
        "set" => set(call),
        "songs" => songs(call),
        "analyze" => analyze(call),
        "arrange" => arrange(call),
        "next" => ask(next),
        "edit" => edit(call),
        "review" => review(),
        "cues" => cues(call),
        "live" => live(call),
        "autopilot" => {
            let energy = if call.flag("on") == Some(false) { None } else { Some(call.number("energy").unwrap_or(0.6).clamp(0.0, 1.0)) };
            ask(move |e| {
                if energy.is_some() && e.used().player.transition.mode != Mode::Dj {
                    return Err(Fault::rejected("The autopilot needs the DJ transitions: turn them on first with set {\"mode\":\"dj\"}."));
                }
                {
                    let mut saved = e.saved.borrow_mut();
                    saved.autopilot = energy.is_some();
                    saved.energy = energy.unwrap_or(saved.energy);
                }
                e.ui(|app| e.fill_player(app));
                e.steer();
                e.save_settings();
                Ok(json!({ "autopilot": energy }))
            })?
        }
        "parts" => ask(|e| {
            if !e.saved.borrow().parts {
                return Err(parts_off());
            }
            e.player.prepare_parts();
            Ok(json!({ "parts": "working", "note": "takes about as long as half the song; check with get" }))
        })?,
        "release" => ask(|e| {
            e.player.release_console();
            json!({ "ok": true })
        }),
        _ => Err(call.unknown()),
    }
}

fn parts_off() -> Fault {
    Fault::rejected("Separate parts are off. Turn them on with set {\"parts\":true}: the first time it downloads a 166 MB model. Computer only.")
}

fn tenth(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn name<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_value(value).ok().and_then(|v| v.as_str().map(str::to_lowercase)).unwrap_or_default()
}

/// Un nome scritto come viene, senza badare a maiuscole, trattini e spazi.
fn read<T: Copy>(text: &str, all: &[(&str, T)], what: &str) -> Result<T, Fault> {
    let plain = |s: &str| s.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase();
    let wanted = plain(text);
    all.iter().find(|(n, _)| plain(n) == wanted).map(|(_, v)| *v).ok_or_else(|| Fault::rejected(format!("Unknown {what} \"{}\". Use one of: {}.", text.chars().take(30).collect::<String>(), all.iter().map(|a| a.0).collect::<Vec<_>>().join(", "))))
}

const SHAPES: [(&str, Shape); 7] = [("fade", Shape::Fade), ("rise", Shape::Rise), ("blend", Shape::Blend), ("wave", Shape::Wave), ("melt", Shape::Melt), ("slam", Shape::Slam), ("echo", Shape::Echo)];
const STYLES: [(&str, Style); 3] = [("drop", Style::Drop), ("mashup", Style::Mashup), ("swap", Style::Swap)];
const VOLUMES: [(&str, VolumeCurve); 6] = [("smooth", VolumeCurve::Smooth), ("linear", VolumeCurve::Linear), ("in_then_out", VolumeCurve::InThenOut), ("overlap", VolumeCurve::Overlap), ("cut", VolumeCurve::Cut), ("end_cut", VolumeCurve::EndCut)];
const EQS: [(&str, EqCurve); 6] = [("none", EqCurve::None), ("center_swap", EqCurve::CenterSwap), ("start_swap", EqCurve::StartSwap), ("end_swap", EqCurve::EndSwap), ("gradual_swap", EqCurve::GradualSwap), ("all_bands", EqCurve::AllBands)];
const EFFECTS: [(&str, Effect); 6] = [("none", Effect::None), ("high_pass_out", Effect::HighPassOut), ("low_pass_in", Effect::LowPassIn), ("sweep", Effect::Sweep), ("low_pass_out", Effect::LowPassOut), ("echo", Effect::Echo)];
const MODES: [(&str, Mode); 3] = [("off", Mode::Off), ("crossfade", Mode::Crossfade), ("dj", Mode::Dj)];
const KINDS: [(&str, Preset); 6] = [("smooth", Preset::Smooth), ("beatmatch", Preset::BeatMatch), ("longmix", Preset::LongMix), ("quickmix", Preset::QuickMix), ("club", Preset::Club), ("manual", Preset::Manual)];
const CHOICES: [(&str, Pick); 3] = [("never", Pick::Never), ("loose", Pick::Loose), ("always", Pick::Always)];

fn get() -> Outcome {
    // Lo stato della console aspetta il lettore: si chiede fuori dalla grafica.
    let player = ask(|e| e.player.clone())?;
    let booth = player.booth();
    let status = player.dj_status();
    let rules = ask(|e| {
        let saved = e.saved.borrow();
        let t = &saved.player.transition;
        json!({
            "mode": name(&t.mode), "preset": name(&t.preset), "pick": name(&t.pick), "crossfade": t.crossfade, "mix_length": t.mix_length, "beat_match": t.beat_match,
            "max_tempo_change": t.max_tempo_change, "harmonic": t.harmonic, "effects": t.effects, "intensity": t.intensity, "mid": t.mid, "outros": t.mix_outros,
            "skip_silence": t.skip_silence, "loudness_match": t.loudness_match, "technique": t.technique.map(|s| name(&s)), "parts": saved.parts,
        })
    })?;
    let knobs: Map<String, Value> = kalulu_dj::Knob::ALL.iter().filter(|k| (booth.playhead.levels.get(**k) - k.rest()).abs() > 0.005).map(|k| (name(k), json!((booth.playhead.levels.get(*k) * 100.0).round() / 100.0))).collect();
    let stems = |s: &Separation| match s {
        Separation::Unused => Value::Null,
        Separation::Working => json!("working"),
        Separation::Ready => json!("ready"),
        Separation::Failed(why) => json!(why),
    };
    Ok(json!({
        "rules": rules,
        "bpm": Some(tenth(booth.bpm)).filter(|b| *b > 0.0),
        "bar": Some(booth.bar).filter(|_| booth.bpm > 0.0),
        "beat": Some(booth.beat).filter(|_| booth.bpm > 0.0),
        "doing": booth.playhead.busy,
        "waiting_moves": Some(booth.playhead.waiting).filter(|n| *n > 0),
        "knobs": Some(knobs).filter(|k| !k.is_empty()),
        "stems": stems(&booth.stems),
        "mix_stems": stems(&status.separation),
        "autopilot": booth.autopilot,
        "note": (!booth.here).then_some("music plays on another device: the console works only here"),
    }))
}

fn set(call: &Call) -> Outcome {
    let Some(Value::Object(set)) = call.value("set").cloned() else { return Err(Fault::rejected("Pass the rules to change in set, for example {\"mode\":\"dj\",\"preset\":\"club\"}.")) };
    ask(move |e| {
        if e.minimal() {
            return Err(Fault::rejected("The DJ is off in the minimal app. Turn the minimal app off first (settings, id \"minimal\")."));
        }
        let mut parts = None;
        let mut t = e.saved.borrow().player.transition.clone();
        // Lo stile per primo: porta con sé dei valori, e gli altri campi li correggono.
        if let Some(v) = set.get("preset").and_then(Value::as_str) {
            t.apply_preset(read(v, &KINDS, "preset")?);
        }
        for (key, v) in &set {
            let number = || v.as_f64().filter(|n| n.is_finite()).ok_or_else(|| Fault::rejected(format!("{key} must be a number.")));
            let flag = || v.as_bool().ok_or_else(|| Fault::rejected(format!("{key} must be true or false.")));
            let word = || v.as_str().ok_or_else(|| Fault::rejected(format!("{key} must be a string.")));
            // Toccare una regolazione vuol dire non stare più in uno stile pronto.
            let tuned = matches!(key.as_str(), "mix_length" | "beat_match" | "max_tempo_change" | "harmonic" | "effects" | "intensity" | "technique");
            match key.as_str() {
                "preset" => {}
                "mode" => t.mode = read(word()?, &MODES, "mode")?,
                "pick" => t.pick = read(word()?, &CHOICES, "pick")?,
                "crossfade" => t.crossfade = number()?.clamp(1.0, 15.0),
                "mix_length" => t.mix_length = number()?.clamp(3.0, 64.0),
                "max_tempo_change" => t.max_tempo_change = number()?.clamp(0.0, 0.16),
                "intensity" => t.intensity = number()?.clamp(0.0, 1.0),
                "beat_match" => t.beat_match = flag()?,
                "harmonic" => t.harmonic = flag()?,
                "effects" => t.effects = flag()?,
                "mid" => t.mid = flag()?,
                "outros" => t.mix_outros = flag()?,
                "skip_silence" => t.skip_silence = flag()?,
                "loudness_match" => t.loudness_match = flag()?,
                "technique" => t.technique = if v.is_null() || v == "auto" { None } else { Some(read(word()?, &[("fade", Style::Fade), ("blend", Style::Blend), ("filter", Style::Filter), ("echo", Style::Echo), ("drop", Style::Drop), ("mashup", Style::Mashup), ("swap", Style::Swap)], "technique")?) },
                "parts" => parts = Some(flag()?),
                _ => return Err(Fault::rejected(format!("Unknown rule \"{}\". Use the names in get.", key.chars().take(40).collect::<String>()))),
            }
            if tuned {
                t.preset = Preset::Manual;
            }
        }
        e.saved.borrow_mut().player.transition = t;
        e.ui(|app| e.fill_player(app));
        e.apply_soon(0);
        e.refresh_prefs();
        if let Some(on) = parts {
            e.ui(|app| app.global::<Mix>().set_parts(on));
            e.switch_parts();
        }
        Ok(())
    })??;
    get()
}

/// I brani chiesti, o quello che suona e i prossimi.
fn wanted(call: &Call) -> Result<Vec<yt::Song>, Fault> {
    let ids = call.ids()?;
    if !ids.is_empty() {
        let (data, youtube) = ask(|e| (e.data.clone(), e.youtube.clone()))?;
        let mut known: Vec<yt::Song> = ids.iter().filter_map(|id| data.song(id).ok().flatten().map(|s| s.song)).collect();
        let missing: Vec<&str> = ids.iter().map(String::as_str).filter(|id| !known.iter().any(|s| s.id == *id)).collect();
        if !missing.is_empty() {
            known.extend(youtube.songs(&missing).map_err(failed)?);
        }
        return Ok(ids.iter().filter_map(|id| known.iter().find(|s| s.id == *id).cloned()).collect());
    }
    let (from, many) = (call.place("offset").unwrap_or(0), call.limit());
    ask(move |e| {
        let state = e.state.borrow();
        let at = state.queue.current_index().unwrap_or(0);
        state.queue.entries().iter().skip(at + from).take(many).map(|e| e.song.clone()).collect()
    })
}

/// Un brano com'è per chi deve mixarlo, in battute.
fn sheet(song: &yt::Song, a: Option<&Analysis>) -> Value {
    let Some(a) = a else { return json!({ "id": song.id, "title": song.title, "analyzed": false }) };
    let grid = Grid::of(a);
    let bar = |s: f64| grid.map_or(0, |g| ((g.beat(s) / 4.0).round() as i64 + 1).max(1));
    let forms: Vec<Value> = sections(a).iter().map(|s| json!([bar(s.start), bar(s.end), match s.kind { Part::Empty => "e", Part::Body => "b", Part::Peak => "p" }, (s.level * 100.0).round() / 100.0])).collect();
    json!({
        "id": song.id,
        "title": song.title,
        "bpm": tenth(a.bpm),
        "key": a.camelot(),
        "energy": (a.mean_energy * 100.0).round() / 100.0,
        "db": tenth(a.loudness_db),
        "bars": bar(a.last_sound),
        "sections": Some(forms).filter(|f| !f.is_empty()),
        "drops": Some(a.drops.iter().map(|d| bar(*d)).collect::<Vec<_>>()).filter(|d| !d.is_empty()),
        "weak_beat": (a.beat_confidence < 0.25).then_some(true),
    })
}

fn songs(call: &Call) -> Outcome {
    let all = wanted(call)?;
    let player = ask(|e| e.player.clone())?;
    Ok(all.iter().map(|s| sheet(s, player.analysis(&s.id).as_deref())).collect())
}

/// L'analisi in corso, se ce n'è una: quanti fatti, quanti in tutto, quanti non riusciti.
static WORK: Mutex<Option<(usize, usize, usize)>> = Mutex::new(None);

fn analyze(call: &Call) -> Outcome {
    if let Some((done, total, bad)) = *WORK.lock().unwrap_or_else(std::sync::PoisonError::into_inner) {
        return Ok(json!({ "working": true, "done": done, "total": total, "failed": bad }));
    }
    let player = ask(|e| e.player.clone())?;
    let mut missing: Vec<yt::Song> = wanted(call)?.into_iter().filter(|s| player.analysis(&s.id).is_none()).collect();
    let mut seen = HashSet::new();
    missing.retain(|s| seen.insert(s.id.clone()));
    if missing.is_empty() {
        return Ok(json!({ "ready": true }));
    }
    let total = missing.len();
    *WORK.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some((0, total, 0));
    std::thread::spawn(move || {
        let put = |v| *WORK.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = v;
        let mut bad = 0;
        // Uno alla volta: la musica e il resto del computer vengono prima.
        for (i, song) in missing.into_iter().enumerate() {
            bad += player.analyze(song).is_err() as usize;
            put(Some((i + 1, total, bad)));
        }
        put(None);
    });
    Ok(json!({ "working": true, "total": total, "note": "about 5-10 s per song; call analyze again to check" }))
}

/// L'ordine migliore: ogni brano va d'accordo con quello prima, e l'energia segue la curva chiesta.
fn best_order(first: Option<&Analysis>, all: &[Arc<Analysis>], curve: &str, rules: &kalulu_dj::Settings) -> Vec<usize> {
    let n = all.len();
    // Energia e tempo insieme: è quello che si sente salire.
    let raw: Vec<f64> = all.iter().map(|a| a.mean_energy + (a.loudness_db + 14.0) / 20.0 + (a.bpm - 115.0) / 90.0).collect();
    let mut sorted: Vec<usize> = (0..n).collect();
    sorted.sort_by(|a, b| raw[*a].total_cmp(&raw[*b]));
    let mut heat = vec![0.0; n];
    for (rank, i) in sorted.iter().enumerate() {
        heat[*i] = rank as f64 / (n.max(2) - 1) as f64;
    }
    let goal = |k: usize| {
        let t = k as f64 / (n.max(2) - 1) as f64;
        match curve {
            "rise" => Some(t),
            "fall" => Some(1.0 - t),
            // Due onde, la seconda più alta.
            "wave" => Some((0.2 + 0.5 * t + 0.35 * (t * 4.0 * std::f64::consts::PI - 1.6).sin()).clamp(0.0, 1.0)),
            _ => None,
        }
    };
    let mut left: Vec<usize> = (0..n).collect();
    let mut out: Vec<usize> = Vec::with_capacity(n);
    while !left.is_empty() {
        let before = out.last().map(|i| &*all[*i]).or(first);
        let cost = |i: usize| {
            let near = before.map_or(0.0, |b| 1.0 - kalulu_dj::affinity(b, &all[i], rules));
            near + goal(out.len()).map_or(0.0, |g| 2.2 * (heat[i] - g).abs())
        };
        let (at, _) = left.iter().enumerate().map(|(at, i)| (at, cost(*i))).min_by(|a, b| a.1.total_cmp(&b.1)).expect("non è vuoto");
        out.push(left.remove(at));
    }
    out
}

fn arrange(call: &Call) -> Outcome {
    let curve = call.text("curve")?.unwrap_or_else(|| "flow".into()).to_lowercase();
    if !["rise", "wave", "fall", "flow"].contains(&curve.as_str()) {
        return Err(Fault::rejected("curve must be rise, wave, fall or flow."));
    }
    let (player, now, upcoming, rules, from) = ask(|e| {
        let state = e.state.borrow();
        let at = state.queue.current_index().map_or(0, |i| i + 1);
        let songs: Vec<(u64, yt::Song)> = state.queue.upcoming().iter().take(MANY).map(|e| (e.key, e.song.clone())).collect();
        (e.player.clone(), state.song.clone(), songs, e.saved.borrow().player.transition.clone(), at)
    })?;
    let (known, unknown): (Vec<_>, Vec<_>) = upcoming.into_iter().map(|(key, song)| (key, player.analysis(&song.id), song)).partition(|s| s.1.is_some());
    if known.len() < 2 {
        return Err(Fault::rejected("Fewer than two upcoming songs are analyzed. Call analyze first."));
    }
    let sheets: Vec<Arc<Analysis>> = known.iter().filter_map(|s| s.1.clone()).collect();
    let first = now.and_then(|s| player.analysis(&s.id));
    let order = best_order(first.as_deref(), &sheets, &curve, &rules);
    let left = unknown.len();
    let keys: Vec<u64> = order.iter().map(|i| known[*i].0).chain(unknown.iter().map(|s| s.0)).collect();
    let mut last = first;
    let list: Vec<Value> = order.iter().map(|i| {
        let (a, song) = (&sheets[*i], &known[*i].2);
        let step = last.as_ref().map(|l| camelot_distance(l, a));
        last = Some(a.clone());
        json!([song.id, song.title, tenth(a.bpm), a.camelot(), step])
    }).collect();
    ask(move |e| e.player.arrange(from, keys))?;
    Ok(json!({ "order": list, "columns": ["id", "title", "bpm", "key", "key steps from the song before"], "not_analyzed": Some(left).filter(|n| *n > 0) }))
}

/// Il passaggio che sta per arrivare, in battute.
fn next(e: &Rc<Engine>) -> Value {
    let state = e.state.borrow();
    let (Some(a), Some(b)) = (state.song.clone(), state.queue.upcoming().first().map(|e| e.song.clone())) else { return json!({ "next": null, "note": "nothing after this song" }) };
    let edited = e.edits.borrow().contains_key(&(a.id.clone(), b.id.clone()));
    let Some(t) = e.player.next_transition() else { return json!({ "from": a.title, "to": b.title, "plan": null, "note": "no mix planned yet: it appears when both songs are loaded, and only with the DJ or the crossfade on" }) };
    let bar = |id: &str, s: f64| e.player.analysis(id).and_then(|a| Grid::of(&a)).map(|g| tenth(g.beat(s) / 4.0 + 1.0));
    let at = t.out_start.unwrap_or(state.duration_ms as f64 / 1000.0 - t.length);
    json!({
        "from": a.title,
        "to": b.title,
        "style": name(&t.style),
        "bars": Some(t.beats / 4).filter(|b| *b > 0),
        "seconds": tenth(t.length),
        "exit": bar(&a.id, at),
        "entry": bar(&b.id, t.in_offset),
        "starts_in": tenth((at - e.position().ms as f64 / 1000.0).max(0.0)),
        "tempo_change": Some(((t.in_rate - 1.0) * 1000.0).round() / 10.0).filter(|c| *c != 0.0).map(|c| format!("{c:+}%")),
        "stems": t.parts.then_some(true),
        "autopilot_touch": t.accent.as_ref().map(|a| name(&a.trick)),
        "edited": edited.then_some(true),
    })
}

fn edit(call: &Call) -> Outcome {
    let list = match call.value("edits") {
        Some(Value::Array(all)) if all.len() <= MANY => all.clone(),
        Some(one @ Value::Object(_)) => vec![one.clone()],
        _ => return Err(Fault::rejected("Pass edits: one object or a list, like [{\"from\":\"ID\",\"to\":\"ID\",\"bars\":8,\"look\":\"blend\"}].")),
    };
    let count = ask(move |e| -> Result<usize, Fault> {
        let mut ready = Vec::new();
        for (i, one) in list.iter().enumerate() {
            let bad = |why: String| Fault::rejected(format!("edits[{i}]: {why}"));
            let one = one.as_object().ok_or_else(|| bad("must be an object".into()))?;
            const FIELDS: [&str; 10] = ["from", "to", "bars", "look", "volume", "eq", "effect", "technique", "exit", "entry"];
            if let Some(odd) = one.keys().find(|k| !FIELDS.contains(&k.as_str()) && *k != "auto") {
                return Err(bad(format!("unknown field \"{}\"", odd.chars().take(30).collect::<String>())));
            }
            let text = |key: &str| one.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty() && s.len() <= WORDS);
            let pair = match (text("from"), text("to")) {
                (Some(a), Some(b)) => (a.to_owned(), b.to_owned()),
                (None, None) => e.pair().ok_or_else(|| bad("there is no next song".into()))?,
                _ => return Err(bad("pass both from and to, or neither".into())),
            };
            if pair.0.contains('|') || pair.1.contains('|') {
                return Err(bad("wrong id".into()));
            }
            if one.get("auto").and_then(Value::as_bool) == Some(true) {
                ready.push((pair, None));
                continue;
            }
            let old = e.edits.borrow().get(&pair).cloned();
            let mut new = old.unwrap_or(Edit { bars: 8, curves: Shape::Blend.curves(), ..Default::default() });
            let explain = |f: Fault| match f {
                Fault::Rejected(why, _) => bad(why),
                f => f,
            };
            if let Some(b) = one.get("bars") {
                new.bars = b.as_u64().filter(|b| (1..=32).contains(b)).ok_or_else(|| bad("bars must be 1 to 32".into()))? as u32;
            }
            if let Some(look) = text("look") {
                (new.curves, new.technique) = (read(look, &SHAPES, "look").map_err(explain)?.curves(), None);
            }
            let Curves { volume, eq, effect } = &mut new.curves;
            if let Some(v) = text("volume") {
                *volume = read(v, &VOLUMES, "volume").map_err(explain)?;
            }
            if let Some(v) = text("eq") {
                *eq = read(v, &EQS, "eq").map_err(explain)?;
            }
            if let Some(v) = text("effect") {
                *effect = read(v, &EFFECTS, "effect").map_err(explain)?;
            }
            if let Some(v) = text("technique") {
                new.technique = Some(read(v, &STYLES, "technique").map_err(explain)?);
            }
            // Le battute diventano secondi coi battiti del loro brano.
            let seconds = |key: &str, id: &str| -> Result<Option<f64>, Fault> {
                let Some(v) = one.get(key) else { return Ok(None) };
                let bar = v.as_f64().filter(|b| (1.0..10_000.0).contains(b)).ok_or_else(|| bad(format!("{key} must be a bar, from 1")))?;
                let a = e.player.analysis(id).ok_or_else(|| bad(format!("{key} needs the song analyzed: call analyze first")))?;
                let g = Grid::of(&a).ok_or_else(|| bad(format!("{key}: this song has no clear beat")))?;
                let s = g.seconds((bar - 1.0) * 4.0);
                if s >= a.duration { Err(bad(format!("{key}: the song has {} bars", g.bar(a.duration)))) } else { Ok(Some(s.max(0.0))) }
            };
            new.start = seconds("exit", &pair.0)?.or(new.start);
            new.entry = seconds("entry", &pair.1)?.or(new.entry);
            ready.push((pair, Some(new)));
        }
        let count = ready.len();
        for (pair, edit) in ready {
            e.keep_edit(pair, edit);
        }
        Ok(count)
    })??;
    let off = ask(|e| e.saved.borrow().player.transition.mode != Mode::Dj)?;
    Ok(json!({ "saved": count, "note": off.then_some("edits play only with mode dj: use set") }))
}

fn review() -> Outcome {
    // Si suona tutto il passaggio in memoria: qualche secondo, qui e non nella grafica.
    let player = ask(|e| e.player.clone())?;
    let (plan, r) = player.review_next().map_err(failed)?;
    Ok(json!({ "score": r.score, "problems": Some(r.notes).filter(|n| !n.is_empty()), "style": name(&plan.style), "seconds": tenth(plan.length), "dip_db": r.dip_db, "bass_db": r.bass_db }))
}

/// Le mosse scritte da chi chiede, controllate una per una.
fn moves(value: &Value, what: &str) -> Result<Vec<Cue>, Fault> {
    const MOST: usize = 200;
    let one;
    let all = match value {
        Value::Array(all) if all.len() <= MOST => all,
        Value::Array(_) => return Err(Fault::rejected(format!("{what}: at most {MOST} moves."))),
        single => {
            one = vec![single.clone()];
            &one
        }
    };
    all.iter()
        .enumerate()
        .map(|(i, v)| {
            let cue: Result<Cue, String> = serde_json::from_value(v.clone()).map_err(|e| e.to_string()).and_then(Cue::checked);
            cue.map_err(|why| Fault::rejected(format!("{what}[{i}]: {why}. See help.")))
        })
        .collect()
}

fn cues(call: &Call) -> Outcome {
    let Some(Value::Object(all)) = call.value("cues") else { return Err(Fault::rejected("Pass cues: {\"SONG_ID\":[moves]}.")) };
    if all.len() > 100 {
        return Err(Fault::rejected("At most 100 songs per call."));
    }
    let mut ready = Vec::new();
    for (id, value) in all {
        let list = moves(value, &format!("cues.{}", id.chars().take(20).collect::<String>()))?;
        // Preparate prima, le mosse sanno solo la battuta: «il prossimo battito» non vuol dire niente.
        if list.iter().any(|c| !matches!(c.when, When::At(_))) {
            return Err(Fault::rejected("cues need \"when\":{\"at\":BAR}. For moves at the next beat use live."));
        }
        ready.push((id.clone(), list));
    }
    let parts = ready.iter().flat_map(|r| &r.1).any(Cue::uses_parts);
    let count: usize = ready.iter().map(|r| r.1.len()).sum();
    ask(move |e| {
        if parts && !e.saved.borrow().parts {
            return Err(parts_off());
        }
        let songs = ready.len();
        for (id, list) in ready {
            // Un elenco vuoto vuol dire «qui non toccare», anche col pilota automatico.
            e.player.set_cues(&id, Some(list));
        }
        Ok(json!({ "songs": songs, "moves": count }))
    })?
}

fn live(call: &Call) -> Outcome {
    let list = moves(call.value("moves").ok_or_else(|| missing("moves"))?, "moves")?;
    ask(move |e| {
        if !e.state.borrow().playing {
            return Err(Fault::rejected("Nothing is playing."));
        }
        if list.iter().any(Cue::uses_parts) && !e.saved.borrow().parts {
            return Err(parts_off());
        }
        let known = e.state.borrow().song.as_ref().is_some_and(|s| e.player.analysis(&s.id).is_some());
        let jumps = list.iter().any(|c| matches!(c.action, Move::Jump { .. }));
        if !known && jumps {
            return Err(Fault::rejected("This song is not analyzed yet: jump needs its bars. Call analyze."));
        }
        let count = list.len();
        list.into_iter().for_each(|c| e.player.cue(c));
        Ok(json!({ "moves": count, "note": (!known).then_some("the song is not analyzed yet: moves are not on the beat") }))
    })?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(bpm: f64, energy: f64) -> Arc<Analysis> {
        Arc::new(Analysis { duration: 200.0, bpm, beat_confidence: 0.9, key_confidence: 0.9, mean_energy: energy, loudness_db: -12.0, last_sound: 199.0, ..Default::default() })
    }

    #[test]
    fn the_night_rises_or_falls_as_asked() {
        let all = [song(128.0, 0.9), song(100.0, 0.3), song(124.0, 0.7), song(110.0, 0.5)];
        let rules = kalulu_dj::Settings { mode: Mode::Dj, ..Default::default() };
        assert_eq!(best_order(None, &all, "rise", &rules), [1, 3, 2, 0]);
        assert_eq!(best_order(None, &all, "fall", &rules), [0, 2, 3, 1]);
        let mut flow = best_order(Some(&all[1]), &all, "flow", &rules);
        flow.sort_unstable();
        assert_eq!(flow, [0, 1, 2, 3], "un brano perso o doppio");
    }

    #[test]
    fn moves_are_read_and_mistakes_explained() {
        let good = moves(&json!([{ "when": { "at": 33 }, "do": "loop", "beats": 4, "times": 2 }, { "do": "reset" }]), "moves").unwrap();
        assert_eq!((good.len(), good[0].when), (2, When::At(33.0)));
        let Err(Fault::Rejected(why, _)) = moves(&json!([{ "do": "dance" }]), "moves") else { panic!("accettata") };
        assert!(why.starts_with("moves[0]") && why.contains("dance"), "{why}");
        assert!(moves(&json!({ "do": "roll", "beats": -1, "slice": 0.5 }), "moves").is_err());
    }

    #[test]
    fn every_example_in_the_guide_works() {
        let start = HELP.find("{\"cues\"").unwrap();
        let end = HELP[start..].find("]}}").unwrap() + start + 3;
        let cues: Value = serde_json::from_str(&HELP[start..end]).unwrap();
        assert_eq!(moves(&cues["cues"]["ID"], "cues").unwrap().len(), 3);
        for (name, _) in SHAPES {
            assert!(HELP.contains(name));
        }
    }
}
