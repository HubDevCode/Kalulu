//! Le voci del menu laterale e le icone in alto sul telefono: quali ci sono le sceglie chi usa l'app.

use super::*;
use std::collections::BTreeMap;
use crate::{Spot, SpotGroup, Spots};

/// Id, nome e gruppo, nell'ordine in cui si vedono. Che icona hanno e dove portano sta in `spots.slint`.
pub(super) const ALL: [(&str, &str, &str); 19] = [
    ("home", "Home", "Scopri"),
    ("search", "Cerca", "Scopri"),
    ("radio", "Radio", "Scopri"),
    ("podcasts", "Podcast", "Scopri"),
    ("queue", "Coda", "La tua musica"),
    ("dj", "DJ Mixer", "La tua musica"),
    ("equalizer", "Equalizzatore", "La tua musica"),
    ("history", "Cronologia", "La tua musica"),
    ("together", "Ascolta insieme", "La tua musica"),
    ("stats", "I tuoi ascolti", "La tua musica"),
    ("library", "Playlist e album", "Libreria"),
    ("downloads", "Scaricati", "Libreria"),
    ("local", if cfg!(target_os = "android") { "Sul telefono" } else { "Sul computer" }, "Libreria"),
    ("sleep", "Timer di spegnimento", "Strumenti"),
    ("devices", "Dispositivi", "Strumenti"),
    ("visualizer", "Visualizer", "Strumenti"),
    ("import", "Importa playlist", "Strumenti"),
    ("settings", "Impostazioni", "Kalulu"),
    ("services", "Servizi collegati", "Kalulu"),
];
/// Nel menu ci sono solo se le si vuole.
const OUT: [&str; 7] = ["stats", "sleep", "devices", "visualizer", "import", "settings", "services"];
/// Le scelte di chi usa l'app; per le voci che mancano vale `OUT`.
pub(super) type Chosen = BTreeMap<String, bool>;

pub(super) fn shown(chosen: &Chosen, id: &str) -> bool {
    chosen.get(id).copied().unwrap_or(!OUT.contains(&id))
}

/// Quante icone stanno in alto accanto al logo.
pub(super) const ICONS: usize = 3;

pub(super) fn icons() -> Vec<String> {
    ["stats", "history"].map(Into::into).into()
}

fn spot(id: &str) -> Option<Spot> {
    ALL.iter().find(|s| s.0 == id).map(|(id, text, _)| Spot { id: (*id).into(), text: (*text).into() })
}

/// Sceglie l'icona di un posto; `None` lo lascia vuoto. La stessa icona non sta in due posti.
pub(super) fn place(icons: &mut Vec<String>, at: usize, id: Option<&str>) {
    icons.resize(ICONS, String::new());
    let id = id.unwrap_or_default();
    if let Some(old) = icons.iter().position(|i| !id.is_empty() && i == id) {
        // Era già in un altro posto: si scambiano.
        icons.swap(old, at);
    } else {
        icons[at] = id.into();
    }
}

pub(super) fn fill(app: &App, chosen: &Chosen, icons: &[String]) {
    let mut groups: Vec<(&str, Vec<Spot>)> = Vec::new();
    for (id, _, group) in ALL.iter().filter(|s| shown(chosen, s.0)) {
        let Some(spot) = spot(id) else { continue };
        match groups.iter_mut().find(|g| g.0 == *group) {
            Some(g) => g.1.push(spot),
            None => groups.push((group, vec![spot])),
        }
    }
    let spots = app.global::<Spots>();
    spots.set_groups(list(groups.into_iter().map(|(title, rows)| SpotGroup { title: title.into(), rows: list(rows) }).collect()));
    spots.set_icons(list(icons.iter().filter_map(|id| spot(id)).take(ICONS).collect()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_never_repeat_and_stay_three() {
        let mut all = icons();
        place(&mut all, 2, Some("settings"));
        assert_eq!(all, ["stats", "history", "settings"]);
        place(&mut all, 0, Some("settings"));
        assert_eq!(all, ["settings", "history", "stats"]);
        place(&mut all, 1, None);
        assert_eq!(all, ["settings", "", "stats"]);
        place(&mut all, 1, Some("queue"));
        assert_eq!(all, ["settings", "queue", "stats"]);
    }

    #[test]
    fn only_what_was_chosen_changes() {
        assert!(OUT.iter().all(|id| spot(id).is_some()));
        let mut chosen = Chosen::new();
        assert!(shown(&chosen, "radio") && !shown(&chosen, "stats"));
        chosen.insert("radio".into(), false);
        chosen.insert("stats".into(), true);
        assert!(!shown(&chosen, "radio") && shown(&chosen, "stats") && !shown(&chosen, "sleep"));
    }
}
