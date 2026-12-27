//! Le voci del menu laterale e le icone in alto nella Home: quali ci sono le sceglie chi usa l'app.

use kalulu_lang::{mark, tr};
use super::*;
use std::collections::BTreeMap;
use crate::{Spot, SpotGroup, Spots};

/// Id, nome e gruppo, nell'ordine in cui si vedono. Che icona hanno e dove portano sta in `spots.slint`.
pub(super) const ALL: [(&str, &str, &str); 19] = [
    ("home", mark("Home"), mark("Discover")),
    ("search", mark("Search"), mark("Discover")),
    ("radio", mark("Radio"), mark("Discover")),
    ("podcasts", mark("Podcasts"), mark("Discover")),
    ("queue", mark("Queue"), mark("Your music")),
    ("dj", "DJ Mixer", mark("Your music")),
    ("equalizer", mark("Equalizer"), mark("Your music")),
    ("history", mark("History"), mark("Your music")),
    ("together", mark("Listen together"), mark("Your music")),
    ("stats", mark("Your listening"), mark("Your music")),
    ("library", mark("Playlists and albums"), mark("Library")),
    ("downloads", mark("Downloaded"), mark("Library")),
    ("local", if cfg!(target_os = "android") { mark("On this phone") } else { mark("On this computer") }, mark("Library")),
    ("sleep", mark("Sleep timer"), mark("Tools")),
    ("devices", mark("Devices"), mark("Tools")),
    ("visualizer", "Visualizer", mark("Tools")),
    ("import", mark("Import playlists"), mark("Tools")),
    ("settings", mark("Settings"), "Kalulu"),
    ("services", mark("Connected services"), "Kalulu"),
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
    ALL.iter().find(|s| s.0 == id).map(|(id, text, _)| Spot { id: (*id).into(), text: tr(text).into() })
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

/// Nell'app minimale visualizer e DJ non ci sono.
fn off(id: &str) -> bool {
    crate::still() && ["visualizer", "dj"].contains(&id)
}

pub(super) fn fill(app: &App, chosen: &Chosen, icons: &[String]) {
    let mut groups: Vec<(&str, Vec<Spot>)> = Vec::new();
    for (id, _, group) in ALL.iter().filter(|s| shown(chosen, s.0) && !off(s.0)) {
        let Some(spot) = spot(id) else { continue };
        match groups.iter_mut().find(|g| g.0 == tr(group)) {
            Some(g) => g.1.push(spot),
            None => groups.push((tr(group), vec![spot])),
        }
    }
    let spots = app.global::<Spots>();
    spots.set_groups(list(groups.into_iter().map(|(title, rows)| SpotGroup { title: title.into(), rows: list(rows) }).collect()));
    spots.set_icons(list(icons.iter().filter(|id| !off(id)).filter_map(|id| spot(id)).take(ICONS).collect()));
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
