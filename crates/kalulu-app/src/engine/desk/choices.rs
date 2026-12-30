//! Le impostazioni: le stesse righe che si vedono nella finestra, con la stessa azione.
//! Restano fuori questa porta, gli accessi, le chiavi, le copie, le cartelle e ciò che apre altri programmi.

use super::*;
use prefs::{Page as Sheet, Row as Line, Value as Touch};

/// Le pagine che non si vedono e non si toccano da qui: la porta stessa, i server, gli abbinamenti e i blocchi.
const CLOSED_PAGES: [&str; 6] = ["s:remote", "s:connect", "s:together-servers", "s:together-blocked", "s:together-log", "s:together-help"];
/// Le righe che portano dentro a un account, fuori da Kalulu o in una cartella.
/// Anche far entrare chiunque in una stanza resta a chi ascolta.
const CLOSED_ROWS: [&str; 7] = ["spotify-", "backup-", "remote-", "folder", "prompt", "discord-u", "together-joins"];
/// Dei comandi si offrono solo questi: uno nuovo resta fuori finché non lo si mette qui.
const PRESSED: [&str; 7] = ["clear-", "forget-lyrics", "covers-back", "library-hidden", "free:", "font:", "discord-again"];
/// Ridurre questi cancella i file più vecchi.
const SHRINKS: &str = "-cache";
/// Un testo scritto in un campo.
const FIELD: usize = 200;

pub(super) fn tool() -> Tool {
    Tool::new(
        "settings",
        "Every Kalulu setting. list: without arguments the pages; with page or query the settings with id, value and options. get: id, with its explanation. set: id and value (true/false, an option's text or number, a number, a text); move=-1|1 reorders a list row; actions take no value. Some need permission. Accounts, keys, folders and this API are not available.",
        &["list", "get", "set"],
        &[("page", "string"), ("query", "string"), ("id", "string"), ("value", "any"), ("move", "integer")],
        run,
    )
}

/// Se una riga si può mostrare e cambiare da fuori.
fn open(page: &str, row: &Setting) -> bool {
    let id = row.id.as_str();
    let starts = |all: &[&str]| all.iter().any(|p| id.starts_with(p));
    // Entrare e uscire da un servizio: `netease-in`, `qqmusic-out`.
    let account = id.ends_with("-in") || id.ends_with("-out") || page == "s:scrobble" && id.contains(':');
    if CLOSED_PAGES.contains(&page) || starts(&CLOSED_ROWS) || account {
        return false;
    }
    match row.kind {
        SettingKind::Toggle | SettingKind::Choice | SettingKind::Slider | SettingKind::Field | SettingKind::Colors => true,
        SettingKind::Action => starts(&PRESSED),
        SettingKind::Link | SettingKind::Info | SettingKind::Widget => false,
    }
}

/// Se cambiarla così cancella qualcosa.
fn erases(row: &Setting) -> bool {
    row.kind == SettingKind::Action && !row.confirm.is_empty() || row.id.ends_with(SHRINKS)
}

fn number(value: f32) -> f64 {
    (f64::from(value) * 1000.0).round() / 1000.0
}

fn options(row: &Setting) -> Vec<String> {
    row.options.iter().map(|o| o.to_string()).collect()
}

fn setting_json(row: &Setting) -> Value {
    let mut out = json!({ "id": row.id.as_str(), "title": row.title.as_str() });
    let (kind, value) = match row.kind {
        SettingKind::Toggle => ("toggle", json!(row.on)),
        SettingKind::Choice => ("choice", json!(options(row).get(row.chosen.max(0) as usize))),
        SettingKind::Colors => ("color", json!(row.chosen)),
        SettingKind::Slider => ("number", json!(number(row.value))),
        SettingKind::Field => ("text", json!(row.shown.as_str())),
        _ => ("action", Value::Null),
    };
    out["type"] = json!(kind);
    out["value"] = value;
    match row.kind {
        SettingKind::Choice => out["options"] = json!(options(row)),
        SettingKind::Colors => out["options"] = json!(format!("0-{}", crate::theme::SEEDS.len() - 1)),
        SettingKind::Slider => out["range"] = json!([number(row.from), number(row.to), number(row.step)]),
        _ => {}
    }
    out["off"] = json!((!row.enabled).then_some(true));
    out["movable"] = json!(row.movable.then_some(true));
    out["needs_permission"] = json!(erases(row).then_some(true));
    out
}

/// Ciò che nella finestra è disegnato a mano, e quindi non ha una riga.
fn drawn(e: &Engine) -> Sheet {
    let saved = e.saved.borrow();
    let c = &saved.choices;
    let shown = |id: &str, title: &str, on, set: fn(&crate::Show, bool)| {
        Line::switch(id, title, "", on, move |e, on| {
            e.ui(|app| {
                let show = app.global::<crate::Show>();
                set(&show, on);
                show.invoke_changed_look();
            })
        })
    };
    let look = |id: &str, title: &str, on, set: fn(&Look, bool)| {
        Line::switch(id, title, "", on, move |e, on| {
            e.ui(|app| set(&app.global::<Look>(), on));
            e.settings_changed();
        })
        .when(!c.minimal)
    };
    prefs::page("drawn", "Vinyl and visualizer", "", vec![prefs::group("", vec![
        look("vinyl", "Vinyl instead of the cover", saved.vinyl, |l, on| l.set_cover(if on { CoverStyle::Vinyl } else { CoverStyle::Rounded })),
        look("canvas-only", "Only the Canvas, without the cover", saved.canvas_only, |l, on| l.set_canvas_only(on)),
        shown("show-cover", "Cover in the visualizer", c.show_cover, |s, on| s.set_cover(on)),
        shown("show-dust", "Particles in the visualizer", c.show_dust, |s, on| s.set_dust(on)),
        Line::slider("show-power", "Visualizer strength", "", c.show_power, 1.0, (0.5, 1.5, 0.05), String::new(), |s, v| s.choices.show_power = v),
    ])])
}

/// Le pagine con le sole righe aperte.
fn sheets(e: &Engine) -> Vec<Sheet> {
    let mut all = e.pages();
    all.push(drawn(e));
    for sheet in &mut all {
        let page = sheet.id;
        sheet.groups.iter_mut().for_each(|g| g.rows.retain(|r| open(page, &r.data)));
    }
    all.retain(|s| s.groups.iter().any(|g| !g.rows.is_empty()));
    all
}

fn rows(sheet: &Sheet) -> impl Iterator<Item = &Setting> {
    sheet.groups.iter().flat_map(|g| &g.rows).map(|r| &r.data)
}

fn no_row(id: &str) -> Fault {
    let id: String = id.chars().take(60).collect();
    Fault::rejected(format!("No setting \"{id}\". Use list with a query to find it. Accounts, keys, folders and this API are not available."))
}

fn run(call: &Call) -> Outcome {
    match call.action() {
        "list" => {
            let (page, query) = (call.text("page")?, call.text("query")?);
            ask(move |e| list_all(e, page.as_deref(), query.as_deref()))?
        }
        "get" => {
            let id = call.need("id")?;
            ask(move |e| {
                let all = sheets(e);
                let found = all.iter().find_map(|s| rows(s).find(|r| r.id == id.as_str()).map(|r| (s, r)));
                let (sheet, row) = found.ok_or_else(|| no_row(&id))?;
                let mut out = setting_json(row);
                out["page"] = json!(sheet.id);
                out["about"] = json!(row.note.as_str());
                Ok(out)
            })?
        }
        "set" => set(call),
        _ => Err(call.unknown()),
    }
}

fn list_all(e: &Rc<Engine>, page: Option<&str>, query: Option<&str>) -> Outcome {
    let all = sheets(e);
    if page.is_none() && query.is_none() {
        let pages = all.iter().map(|s| json!({ "page": s.id, "title": s.title, "settings": rows(s).count() }));
        return Ok(json!({ "pages": pages.collect::<Vec<_>>() }));
    }
    if let Some(page) = page
        && !all.iter().any(|s| s.id == page)
    {
        return Err(Fault::rejected(format!("No such page. Use one of: {}.", all.iter().map(|s| s.id).collect::<Vec<_>>().join(", "))));
    }
    let wanted = all.iter().filter(|s| page.is_none_or(|p| s.id == p)).flat_map(|s| rows(s).map(move |r| (s, r)));
    let found = wanted.filter(|(s, r)| query.is_none_or(|q| prefs::matches(q, &[&r.id, &r.title, &r.note, s.title])));
    let found: Vec<Value> = found.take(SHOWN_MOST).map(|(_, r)| setting_json(r)).collect();
    Ok(json!({ "settings": found }))
}

/// Il valore chiesto, come lo vuole la riga.
fn touch(row: &Setting, value: Option<&Value>) -> Result<Touch, Fault> {
    let wrong = |what: &str| Fault::rejected(format!("value must be {what}."));
    Ok(match row.kind {
        SettingKind::Action => Touch::Press,
        SettingKind::Toggle => Touch::On(value.and_then(|v| v.as_bool().or_else(|| v.as_str()?.parse().ok())).ok_or_else(|| wrong("true or false"))?),
        SettingKind::Slider => {
            let asked = value.and_then(|v| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())).filter(|v| v.is_finite());
            let asked = asked.ok_or_else(|| wrong("a number"))? as f32;
            // Come trascinando: dentro ai limiti, sul passo più vicino.
            let steps = if row.step > 0.0 { ((asked - row.from) / row.step).round() * row.step + row.from } else { asked };
            Touch::Number(steps.clamp(row.from, row.to))
        }
        SettingKind::Choice => {
            let all = options(row);
            let by_name = |text: &str| all.iter().position(|o| o.to_lowercase() == text.trim().to_lowercase());
            let by_place = |n: u64| usize::try_from(n).ok().filter(|n| *n < all.len());
            let at = value.and_then(|v| v.as_u64().and_then(by_place).or_else(|| by_name(v.as_str()?)));
            // `2` può essere la scelta «2» e non la terza: il testo vince.
            let named = value.filter(|v| v.is_number()).and_then(|v| by_name(&v.to_string()));
            Touch::Pick(named.or(at).ok_or_else(|| wrong(&format!("one of: {}", all.join(", "))))?)
        }
        SettingKind::Colors => {
            let at = value.and_then(Value::as_u64).filter(|n| *n < crate::theme::SEEDS.len() as u64);
            Touch::Pick(at.ok_or_else(|| wrong("the number of a color"))? as usize)
        }
        _ => {
            let text = value.and_then(Value::as_str).ok_or_else(|| wrong("a string"))?;
            if text.len() > FIELD || text.chars().any(char::is_control) {
                return Err(wrong(&format!("one line of at most {FIELD} bytes")));
            }
            Touch::Text(text.to_owned())
        }
    })
}

fn set(call: &Call) -> Outcome {
    let (id, value, by) = (call.need("id")?, call.value("value").cloned(), call.number("move"));
    let permits = call.permits;
    ask(move |e| {
        let mut all = sheets(e);
        let found = all.iter_mut().flat_map(|s| &mut s.groups).find_map(|g| g.rows.iter().position(|r| r.data.id == id.as_str()).map(|at| g.rows.remove(at)));
        let row = found.ok_or_else(|| no_row(&id))?;
        if !row.data.enabled {
            return Err(Fault::rejected("This setting is off because another one it depends on is off."));
        }
        if erases(&row.data) {
            permits.may_delete()?;
        }
        let touched = match by {
            Some(_) if !row.data.movable => return Err(Fault::rejected("This row can't be moved.")),
            Some(by) => Touch::Shift(if by < 0.0 { -1 } else { 1 }),
            None => touch(&row.data, value.as_ref())?,
        };
        row.touch(e, touched);
        e.refresh_prefs();
        e.show_setup();
        // Com'è adesso: la scelta può averne portate altre con sé.
        let now = sheets(e).iter().find_map(|s| rows(s).find(|r| r.id == id.as_str()).map(setting_json));
        Ok(now.unwrap_or_else(|| json!({ "ok": true })))
    })?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: SettingKind, id: &str) -> Setting {
        Setting { id: id.into(), kind, enabled: true, ..Default::default() }
    }

    #[test]
    fn what_must_stay_closed_does() {
        let toggle = |page, id: &str| open(page, &row(SettingKind::Toggle, id));
        assert!(toggle("player", "autoplay") && toggle("s:spotify", "push-likes") && toggle("s:netease", "netease-on"));
        assert!(!toggle("s:remote", "remote-on") && !toggle("altro", "remote-delete") && !toggle("s:connect", "connect-on"));
        assert!(!toggle("s:scrobble", "on:lastfm:nome") && !toggle("s:together", "together-joins"));
        let action = |page, id: &str| open(page, &row(SettingKind::Action, id));
        for id in ["spotify-in", "netease-out", "backup-restore", "folder", "font-import", "uninstall-app", "donate", "pair:x", "server:wss://x", "nuova"] {
            assert!(!action("x", id), "{id}");
        }
        assert!(action("privacy", "clear-history") && action("fonts", "font:Lexend"));
        assert!(!open("x", &row(SettingKind::Widget, "w:clients")) && !open("x", &row(SettingKind::Info, "This device")));
    }

    #[test]
    fn deleting_asks_for_permission() {
        let mut clear = row(SettingKind::Action, "clear-audio");
        assert!(!erases(&clear));
        clear.confirm = "Sicuro?".into();
        assert!(erases(&clear) && erases(&row(SettingKind::Choice, "audio-cache")) && !erases(&row(SettingKind::Choice, "quality")));
    }

    #[test]
    fn values_become_what_the_row_wants() {
        let mut slider = row(SettingKind::Slider, "speed");
        (slider.from, slider.to, slider.step) = (0.5, 2.0, 0.05);
        let number = |v: Value| if let Ok(Touch::Number(n)) = touch(&slider, Some(&v)) { Some(n) } else { None };
        assert_eq!((number(json!(9)), number(json!("1.26")).map(|n| (n * 100.0).round()), number(json!([]))), (Some(2.0), Some(125.0), None));
        let mut choice = row(SettingKind::Choice, "columns");
        choice.options = list(["Automatic", "2", "3"].map(SharedString::from).to_vec());
        let pick = |v: Value| if let Ok(Touch::Pick(n)) = touch(&choice, Some(&v)) { Some(n) } else { None };
        assert_eq!([json!("automatic"), json!(0), json!(2), json!("3"), json!(7), json!("boh")].map(pick), [Some(0), Some(0), Some(1), Some(2), None, None]);
        let text = row(SettingKind::Field, "together-name");
        assert!(touch(&text, Some(&json!("Ada"))).is_ok() && touch(&text, Some(&json!("a\nb"))).is_err() && touch(&text, None).is_err());
        assert!(touch(&row(SettingKind::Toggle, "x"), Some(&json!(1))).is_err());
    }
}
