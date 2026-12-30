//! La finestra: pagine, player grande, schermo intero e avvisi.

use super::*;

/// Le pagine e i loro nomi.
const PAGES: [(&str, Page); 12] = [
    ("home", Page::Home),
    ("search", Page::Search),
    ("library", Page::Library),
    ("dj", Page::Dj),
    ("queue", Page::Queue),
    ("equalizer", Page::Equalizer),
    ("podcasts", Page::Podcasts),
    ("stats", Page::Stats),
    ("together", Page::Together),
    ("downloads", Page::Downloads),
    ("history", Page::History),
    ("import", Page::Imports),
];
/// La finestra piccola coi soli comandi è alta meno di così.
const SMALL: f32 = 300.0;
const TOAST: usize = 200;

pub(super) fn tool() -> Tool {
    Tool::new(
        "window",
        "What the user sees. page: name home|search|library|dj|queue|equalizer|podcasts|stats|together|downloads|history|import|settings|recap, or a settings page. open: an album, artist, playlist or podcast by id+kind. player (large), fullscreen, mini (small window), visualizer, video: on. back. toast: text shown briefly.",
        &["page", "open", "player", "fullscreen", "mini", "visualizer", "video", "back", "toast"],
        &[("name", "string"), ("id", "string"), ("kind", "string"), ("on", "boolean"), ("text", "string")],
        run,
    )
}

fn run(call: &Call) -> Outcome {
    match call.action() {
        "page" => {
            let name = call.need("name")?.to_lowercase();
            ask(move |e| go(e, &name))?
        }
        "open" => {
            let (id, kind) = (call.need("id")?, call.text("kind")?);
            if is_song(&id, kind.as_deref()) {
                return Err(Fault::rejected("A song has no page. Use player play."));
            }
            ask(move |e| {
                let (_, item) = spot(e, &id, kind.as_deref()).ok_or_else(|| no_kind(&id))?;
                leave(e);
                e.ui(|app| app.global::<Nav>().invoke_show(item));
                done()
            })?
        }
        "back" => {
            ask(|e| {
                leave(e);
                e.ui(|app| app.global::<Nav>().invoke_back());
            })?;
            done()
        }
        "toast" => {
            let text = call.long("text", TOAST)?.ok_or_else(|| missing("text"))?;
            // Una riga sola: non deve poter sembrare altro.
            let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
            ask(move |e| e.toast(&text))?;
            done()
        }
        _ => {
            let (what, on) = (call.action().to_owned(), call.flag("on"));
            ask(move |e| switch(e, &what, on))?
        }
    }
}

/// Toglie ciò che sta davanti alle pagine.
fn leave(e: &Engine) {
    e.close_prefs();
    e.set_show(false);
}

fn go(e: &Rc<Engine>, name: &str) -> Outcome {
    if name == "recap" {
        e.ui(|app| app.global::<Recap>().invoke_start());
        return done();
    }
    if let Some((_, page)) = PAGES.iter().find(|p| p.0 == name) {
        if *page == Page::Dj && e.minimal() {
            return Err(Fault::rejected("The DJ Mixer is off in the minimal app (setting \"minimal\")."));
        }
        leave(e);
        if *page == Page::Imports {
            e.open_import();
        } else {
            e.ui(|app| {
                let nav = app.global::<Nav>();
                nav.invoke_go(*page);
                nav.invoke_visited();
            });
        }
        return done();
    }
    let sheet = match name {
        "settings" => String::new(),
        _ if e.pages().iter().any(|p| p.id == name) => name.to_owned(),
        _ => return Err(Fault::rejected(format!("No such page. Use one of: {}, settings, recap.", PAGES.map(|p| p.0).join(", ")))),
    };
    e.set_show(false);
    e.open_prefs(&sheet);
    done()
}

fn switch(e: &Rc<Engine>, what: &str, on: Option<bool>) -> Outcome {
    let Some(app) = e.app.upgrade() else { return Err(Fault::rejected("Kalulu is closing.")) };
    let nav = app.global::<Nav>();
    let small = app.window().size().to_logical(app.window().scale_factor()).height < SMALL;
    let now = match what {
        "player" => nav.get_expanded(),
        "fullscreen" => nav.get_full(),
        "mini" => small,
        "visualizer" => app.global::<crate::Show>().get_full(),
        _ => app.global::<Player>().get_video_on(),
    };
    let on = on.unwrap_or(!now);
    if e.minimal() && on && matches!(what, "visualizer" | "video") {
        return Err(Fault::rejected("It is off in the minimal app (setting \"minimal\")."));
    }
    if on != now {
        match what {
            "player" => {
                leave(e);
                nav.set_expanded(on);
            }
            "fullscreen" => e.set_full(on),
            "mini" => nav.invoke_mini(on),
            "visualizer" => e.set_show(on),
            _ if on && !e.saved.borrow().motion.videos => return Err(Fault::rejected("Turn on the setting \"videos\" first.")),
            _ => e.set_video(on),
        }
    }
    Ok(json!({ "on": on }))
}
