//! La configurazione iniziale: le scelte che cambiano di più Kalulu, un passo alla volta. Le righe sono le
//! stesse delle impostazioni, così ciò che si sceglie qui vale subito e si ritrova là.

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

const STEPS: [Step; 12] = [
    step("rabbit", "Benvenuto in Kalulu", "Qualche scelta, con l'anteprima di ognuna, e si comincia. Puoi cambiarle quando vuoi dalle impostazioni.", &[]),
    step("language", "Che musica ti mostro?", "Lingua e paese di titoli, consigli e classifiche. I menu di Kalulu per ora sono solo in italiano.", &["content-language", "content-country"]),
    step("theme", "Scegli i colori", "Chiaro o scuro, con i colori della copertina che ascolti o con quello che preferisci tu.", &["mode", "material-you", "dynamic", "seed", "palette", "rounder"]),
    step("player", "Lo stile del lettore", "Tocca le scelte e guarda come cambia.", &["backdrop", "slider", "thickness", "square-play", "mono"]),
    step("canvas", "Canvas e copertine animate", "I filmati che si muovono dietro al brano. Usano più dati di una copertina ferma.", &["canvas", "canvas-only", "covers"]),
    step("visualizer", "Il visualizer", "La scena che si muove a tempo con la musica.", &["show-style", "show-palette", "visualizer"]),
    step("lyrics", "I testi", "Come si accendono le parole mentre si cantano.", &["effect", "align", "ink", "size", "blur"]),
    step("mix", "Come passi da un brano all'altro?", "Il DJ Mixer sceglie il punto giusto e unisce i due brani a tempo.", &[]),
    step("sound", "Come vuoi ascoltare", "Qualità, volume e che cosa succede quando finisce la coda.", &["quality", "loudness", "skip-silence", "autoplay"]),
    step("phone", "Le tue abitudini", "Che cosa si apre per primo e come si comporta Kalulu quando non lo guardi.", &["first-page", "density", "tray", "closing", "stop-on-close", "bluetooth", "like-first", "awake"]),
    step("accounts", "I tuoi account", "Sono facoltativi: la musica si ascolta anche senza accedere.", &[]),
    step("rabbit", "È tutto pronto", "Configurazione completata. Comincia ad ascoltare.", &[]),
];

fn show(app: &App, steps: Vec<ModelRc<Setting>>) {
    let steps = STEPS.iter().zip(steps).map(|(s, rows)| SetupStep { kind: s.kind.into(), title: s.title.into(), text: s.text.into(), rows });
    app.global::<Start>().set_steps(list(steps.collect()));
}

/// Senza motore: gli stessi passi, con qualche riga da guardare.
pub(super) fn sample(app: &App) {
    let rows = |step: &Step| -> Vec<Setting> {
        let choice = |id: &str, title: &str, options: &[&str], chosen| Row::choice(id, title, "", options, chosen, |_, _| {});
        let rows = match step.kind {
            "language" => vec![choice("content-language", "Lingua dei contenuti", &["Italiano"; 20], 9)],
            "theme" => vec![choice("mode", "Modalità tema", &["Automatica", "Chiaro", "Scuro", "Nero puro"], 2)],
            "player" => vec![choice("backdrop", "Sfondo", &["Gradiente", "Copertina sfocata", "Liquido", "Tinta unita"], 2), choice("slider", "Stile cursore", &["Ondulato", "Dritto"], 0)],
            "canvas" => vec![Row::toggle("canvas", "Canvas", "Il filmato del brano al posto dello sfondo", true, |_, _| {}), Row::toggle("canvas-only", "Solo Canvas", "", false, |_, _| {})],
            "visualizer" => vec![choice("show-style", "Stile del visualizer", &crate::visualizer::STYLES, 0)],
            "lyrics" => vec![choice("effect", "Animazione testo per parola", &["Apple Music", "Braccato", "Espressiva", "Semplice", "Nessuna"], 0)],
            _ => Vec::new(),
        };
        rows.into_iter().map(|r| r.data).collect()
    };
    show(app, STEPS.iter().map(|s| list(rows(s))).collect());
}

impl Engine {
    /// Apre la configurazione dal primo passo.
    pub(in crate::engine) fn begin_setup(&self) {
        self.ui(|app| {
            let nav = app.global::<Nav>();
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
        for step in &STEPS {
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
            if app.global::<Start>().get_steps().row_count() == STEPS.len() {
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
