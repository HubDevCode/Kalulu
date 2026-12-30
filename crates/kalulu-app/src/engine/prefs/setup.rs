//! La configurazione iniziale: le scelte che cambiano di più Kalulu, un passo alla volta. Le righe sono le
//! stesse delle impostazioni, così ciò che si sceglie qui vale subito e si ritrova là.

use kalulu_lang::{mark, tr};
use super::*;
use crate::{SetupStep, Pin, Start};

struct Step {
    kind: &'static str,
    title: &'static str,
    text: &'static str,
    /// La tinta della pagina. Dalla prima scelta in poi valgono i colori dell'app.
    hue: f32,
    /// Le righe delle impostazioni che la pagina cambia: quelle che non sono qui non rispondono.
    rows: &'static [&'static str],
}

const fn step(kind: &'static str, title: &'static str, text: &'static str, hue: f32, rows: &'static [&'static str]) -> Step {
    Step { kind, title, text, hue, rows }
}

const STEPS: [Step; 10] = [
    step("hello", mark("Hi, I'm Kalulu"), mark("All the music you love, in one place. This takes a minute."), 35.0, &[]),
    step("backup", mark("Have we met before?"), mark("If you had Kalulu or Meld, pick up where you left off: tap a backup and everything comes back."), 330.0, &[]),
    step("sources", mark("Many sources, one thread"), mark("YouTube Music, your Spotify playlists, your files and your podcasts play together."), 20.0, &[]),
    step("name", mark("A name born as a joke"), mark("We were talking about the idea with friends and someone said “Kalulu”, like the footballer who played for Milan. Much later the translator told us that in Nyanja it means rabbit. And here it is."), 75.0, &[]),
    step("follow", mark("It goes where you go"), mark("Pause on your phone and pick up on your computer. Or open a room and listen with your friends, at the same instant."), 190.0, &[]),
    step("language", mark("What language do we speak?"), mark("The language of the app, and the country of recommendations and charts."), 190.0, &["app-language", "content-country"]),
    step("look", mark("Make it yours"), "", 190.0, &["mode", "minimal"]),
    step("sound", mark("From one song to the next"), mark("With the DJ Mixer Kalulu joins the songs on the beat, by itself."), 190.0, &["quality"]),
    step("accounts", mark("Plug in your accounts"), mark("Only if you want to: Kalulu plays without them too."), 190.0, &[]),
    step("ready", mark("The thread is plugged in"), mark("Enjoy the music. You can change everything else in settings, whenever you like."), 190.0, &[]),
];

/// La prima pagina in cui si sceglie: da qui si può anche saltare alla fine.
const FIRST_CHOICE: &str = "language";

/// Solo da una AppImage che non è ancora al suo posto: senza rispondere non si va avanti.
const INSTALL: Step = step("install", mark("Install Kalulu"), mark("One click, and Kalulu is on your computer like any other app."), 28.0, &[]);

fn all_steps(asks: bool) -> impl Iterator<Item = &'static Step> {
    let (first, rest) = STEPS.split_at(1);
    first.iter().chain(asks.then_some(&INSTALL)).chain(rest)
}

/// I passi da fare qui.
fn steps(app: &App) -> impl Iterator<Item = &'static Step> {
    #[cfg(all(target_os = "linux", not(phone)))]
    let asks = app.global::<Start>().get_install() != 0 || (kalulu_desktop::appimage::file().is_some() && !kalulu_desktop::appimage::is_installed());
    #[cfg(not(all(target_os = "linux", not(phone))))]
    let asks = {
        let _ = app;
        false
    };
    all_steps(asks)
}

/// Il filo e le figure: servono anche senza motore.
fn draw(app: &App) {
    let start = app.global::<Start>();
    start.on_figures(|kind, shape| list(thread::figures(&kind, shape.max(0) as usize).iter().map(|p| Pin { x: p.0, y: p.1 }).collect()));
    start.on_thread(|count, w, h, shape, at, from, to| {
        let kinds: Vec<&str> = all_steps(count as usize > STEPS.len()).map(|s| s.kind).collect();
        thread::piece(&kinds, (w, h), shape.max(0) as usize, at, from, to).into()
    });
}

/// Il passo dell'installazione. In [`Start`]: 0 da scegliere, 1 al lavoro, 2 installato, 3 lasciato dov'è, 4 non riuscito.
pub(super) fn connect(app: &App) {
    draw(app);
    let start = app.global::<Start>();
    // Chi sceglie un colore vuole quello: gli altri modi di averne uno si spengono.
    start.on_paint(|i| {
        with(|e| {
            e.choose(|s| (s.choices.material_you, s.choices.matugen, s.choices.seed) = (false, false, i));
            e.show_setup();
        })
    });
    #[cfg(all(target_os = "linux", not(phone)))]
    connect_install(&start);
}

#[cfg(all(target_os = "linux", not(phone)))]
fn connect_install(start: &Start) {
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
    let start = app.global::<Start>();
    start.set_choices_from(steps(app).position(|s| s.kind == FIRST_CHOICE).unwrap_or(0) as i32);
    let words = |text: &'static str| if text.is_empty() { SharedString::new() } else { tr(text).into() };
    let steps = steps(app).zip(rows).map(|(s, rows)| SetupStep { kind: s.kind.into(), title: words(s.title), text: words(s.text), hue: s.hue, rows });
    start.set_steps(list(steps.collect()));
}

/// Senza motore: gli stessi passi, con qualche riga da guardare.
pub(super) fn sample(app: &App) {
    draw(app);
    let rows = |step: &Step| -> Vec<Setting> {
        let choice = |id: &str, title: &str, options: &[&str], chosen| Row::choice(id, title, "", options, chosen, |_, _| {});
        let rows = match step.kind {
            "language" => vec![choice("app-language", tr("App language"), &["English", "Italiano"], i32::from(!kalulu_lang::is_english())), choice("content-country", tr("Default country"), &[tr("Italy"); 20], 9)],
            "look" => vec![choice("mode", tr("Theme mode"), &[tr("Automatic"), tr("Light"), tr("Dark"), tr("Pure black")], 2)],
            "sound" => vec![choice("quality", tr("Audio quality"), &[tr("Low"), tr("Automatic"), tr("High")], 1)],
            _ => Vec::new(),
        };
        rows.into_iter().map(|r| r.data).collect()
    };
    show(app, steps(app).map(|s| list(rows(s))).collect());
    app.global::<Start>().set_covers(list(famous::records().map(|(artist, title, _)| {
        let (tint, shade) = colors(title);
        Song { id: title.into(), title: title.into(), artist: artist.into(), tint, shade, ..Default::default() }
    }).collect()));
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
        let start = app.global::<Start>();
        {
            let c = &self.saved.borrow().choices;
            start.set_seed(if c.material_you || c.matugen { -1 } else { c.seed });
        }
        if start.get_covers().row_count() == 0 {
            let covers = famous::records().map(|(artist, title, url)| {
                self.covers.borrow_mut().ask(&url, SMALL, true);
                self.look(title, title, artist.into(), Some(&url))
            });
            start.set_covers(list(covers.collect()));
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
        assert_eq!((STEPS[0].kind, STEPS[STEPS.len() - 1].kind), ("hello", "ready"));
        assert!(STEPS.iter().any(|s| s.kind == FIRST_CHOICE));
    }
}
