//! La configurazione iniziale: le scelte che cambiano di più Kalulu, un passo alla volta. Le righe sono le
//! stesse delle impostazioni, così ciò che si sceglie qui vale subito e si ritrova là.

use kalulu_lang::{mark, tr};
use super::*;
use crate::{SetupStep, Start};

struct Step {
    kind: &'static str,
    title: &'static str,
    text: &'static str,
    rows: &'static [&'static str],
}

const fn step(kind: &'static str, title: &'static str, text: &'static str, rows: &'static [&'static str]) -> Step {
    Step { kind, title, text, rows }
}

const STEPS: [Step; 13] = [
    step("rabbit", mark("Welcome to Kalulu"), mark("A few choices, each with a preview, and you're off. You can change them anytime in settings."), &[]),
    step("language", mark("What music should I show you?"), mark("The language of the app, and the language and country of titles, recommendations and charts."), &["app-language", "content-language", "content-country"]),
    step("weight", mark("Complete or minimal?"), mark("Choose how much Kalulu asks of your device. You can change it anytime in Appearance."), &["minimal"]),
    step("theme", mark("Pick your colors"), mark("Light or dark, with the colors of the cover you're playing or the one you like best."), &["mode", "material-you", "dynamic", "seed", "palette", "rounder"]),
    step("player", mark("The player's style"), mark("Tap the options and watch it change."), &["backdrop", "slider", "thickness", "square-play", "mono"]),
    step("canvas", mark("Canvas and animated covers"), mark("The clips that move behind the song. They use more data than a still cover."), &["canvas", "canvas-only", "covers"]),
    step("visualizer", mark("The visualizer"), mark("The scene that moves to the beat."), &["show-style", "show-palette", "visualizer"]),
    step("lyrics", mark("The lyrics"), mark("How the words light up as they're sung."), &["effect", "align", "ink", "size", "blur"]),
    step("mix", mark("How do you go from one song to the next?"), mark("The DJ Mixer picks the right moment and joins the two songs on the beat."), &[]),
    step("sound", mark("How do you want to listen?"), mark("Quality, volume and what happens when the queue ends."), &["quality", "loudness", "skip-silence", "autoplay"]),
    step("phone", mark("Your habits"), mark("What opens first and how Kalulu behaves when you're not looking."), &["first-page", "density", "tray", "closing", "stop-on-close", "bluetooth", "like-first", "awake"]),
    step("accounts", mark("Your accounts"), mark("They're optional: you can listen without signing in."), &[]),
    step("rabbit", mark("You're all set"), mark("Setup complete. Start listening."), &[]),
];

/// Solo da una AppImage che non è ancora al suo posto: senza rispondere non si va avanti.
const INSTALL: Step = step("install", mark("Install Kalulu"), mark("One click, and Kalulu is on your computer like any other app."), &[]);

/// Nell'app minimale queste cose non ci sono: non si chiedono.
const HEAVY: [&str; 4] = ["player", "canvas", "visualizer", "mix"];

/// I passi da fare qui.
fn steps(app: &App) -> impl Iterator<Item = &'static Step> {
    #[cfg(target_os = "linux")]
    let asks = app.global::<Start>().get_install() != 0 || (kalulu_desktop::appimage::file().is_some() && !kalulu_desktop::appimage::is_installed());
    #[cfg(not(target_os = "linux"))]
    let asks = false;
    let light = app.global::<Look>().get_minimal();
    let (first, rest) = STEPS.split_at(1);
    first.iter().chain(asks.then_some(&INSTALL)).chain(rest).filter(move |s| !light || !HEAVY.contains(&s.kind))
}

/// Il passo dell'installazione. In [`Start`]: 0 da scegliere, 1 al lavoro, 2 installato, 3 lasciato dov'è, 4 non riuscito.
#[cfg(target_os = "linux")]
pub(super) fn connect(app: &App) {
    let start = app.global::<Start>();
    start.on_install_here(|| {
        with(|e| {
            e.ui(|app| app.global::<Start>().set_install(1));
            work(kalulu_desktop::appimage::install, |e, done| {
                let state = if done.is_ok() { 2 } else { 4 };
                if let Err(why) = done {
                    eprintln!("install: {why}");
                }
                e.ui(|app| app.global::<Start>().set_install(state));
                e.refresh_prefs();
            });
        })
    });
    start.on_leave_there(|| with(|e| e.ui(|app| app.global::<Start>().set_install(3))));
}

fn show(app: &App, rows: Vec<ModelRc<Setting>>) {
    let steps = steps(app).zip(rows).map(|(s, rows)| SetupStep { kind: s.kind.into(), title: tr(s.title).into(), text: tr(s.text).into(), rows });
    app.global::<Start>().set_steps(list(steps.collect()));
}

/// Senza motore: gli stessi passi, con qualche riga da guardare.
pub(super) fn sample(app: &App) {
    let rows = |step: &Step| -> Vec<Setting> {
        let choice = |id: &str, title: &str, options: &[&str], chosen| Row::choice(id, title, "", options, chosen, |_, _| {});
        let rows = match step.kind {
            "language" => vec![choice("app-language", tr("App language"), &["English", "Italiano"], i32::from(!kalulu_lang::is_english())), choice("content-language", tr("Content language"), &[tr("Italian"); 20], 9)],
            "weight" => vec![Row::toggle("minimal", tr("Minimal app"), "", false, |_, _| {})],
            "theme" => vec![choice("mode", tr("Theme mode"), &[tr("Automatic"), tr("Light"), tr("Dark"), tr("Pure black")], 2)],
            "player" => vec![choice("backdrop", tr("Background"), &[tr("Gradient"), tr("Blurred cover"), tr("Liquid"), tr("Solid color")], 2), choice("slider", tr("Slider style"), &[tr("Wavy"), tr("Straight")], 0)],
            "canvas" => vec![Row::toggle("canvas", "Canvas", tr("The song's clip instead of the background"), true, |_, _| {}), Row::toggle("canvas-only", tr("Canvas only"), "", false, |_, _| {})],
            "visualizer" => vec![choice("show-style", tr("Visualizer style"), &crate::visualizer::STYLES.map(tr), 0)],
            "lyrics" => vec![choice("effect", tr("Word-by-word animation"), &["Apple Music", tr("Tight"), tr("Expressive"), tr("Simple"), tr("None")], 0)],
            _ => Vec::new(),
        };
        rows.into_iter().map(|r| r.data).collect()
    };
    show(app, steps(app).map(|s| list(rows(s))).collect());
}

impl Engine {
    /// Apre la configurazione dal primo passo.
    pub(in crate::engine) fn begin_setup(&self) {
        self.ui(|app| {
            let nav = app.global::<Nav>();
            app.global::<Start>().set_install(0);
            nav.set_setup_step(0);
            nav.set_setup(true);
        });
        self.show_setup();
    }

    /// Scrive le righe dei passi. Quelle uguali si cambiano dove stanno, così chi trascina non perde il cursore.
    pub(in crate::engine) fn show_setup(&self) {
        let Some(app) = self.app.upgrade() else { return };
        if !app.global::<Nav>().get_setup() {
            return;
        }
        let mut all: HashMap<String, Row> =
            self.pages().into_iter().flat_map(|p| p.groups).flat_map(|g| g.rows).map(|r| (r.data.id.to_string(), r)).collect();
        let mut acts = self.prefs.rows.borrow_mut();
        let mut fresh = Vec::new();
        for step in steps(&app) {
            let mut data = Vec::new();
            for id in step.rows {
                // Le righe che qui non hanno senso, come quelle solo del telefono, non ci sono.
                if let Some(row) = all.remove(*id) {
                    acts.insert((*id).into(), row.act);
                    data.push(row.data);
                }
            }
            fresh.push(data);
        }
        let mut steps = self.prefs.steps.borrow_mut();
        let count = fresh.len();
        let same = |old: &Rc<VecModel<Setting>>, new: &[Setting]| old.row_count() == new.len() && old.iter().zip(new).all(|(a, b)| a.id == b.id);
        if steps.len() == fresh.len() {
            for (old, new) in steps.iter().zip(fresh) {
                if same(old, &new) {
                    for (i, row) in new.into_iter().enumerate() {
                        if old.row_data(i).as_ref() != Some(&row) {
                            old.set_row_data(i, row);
                        }
                    }
                } else {
                    old.set_vec(new);
                }
            }
            if app.global::<Start>().get_steps().row_count() == count {
                return;
            }
        } else {
            *steps = fresh.into_iter().map(|rows| Rc::new(VecModel::from(rows))).collect();
        }
        show(&app, steps.iter().map(|rows| rows.clone().into()).collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_is_asked_only_once() {
        let mut seen = HashSet::new();
        assert!(STEPS.iter().flat_map(|s| s.rows).all(|id| seen.insert(id)));
        assert_eq!((STEPS[0].kind, STEPS[STEPS.len() - 1].kind), ("rabbit", "rabbit"));
    }
}
