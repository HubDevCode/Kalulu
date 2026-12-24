//! Le voci del menu laterale e le icone in alto sul telefono: quali ci sono le sceglie chi usa l'app.

use super::*;
use crate::{Spot, SpotGroup, Spots};

/// Id, nome e gruppo, nell'ordine in cui si vedono. Che icona hanno e dove portano sta in `spots.slint`.
pub(super) const ALL: [(&str, &str, &str); 15] = [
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
    ("local", "Sul computer", "Libreria"),
    ("settings", "Impostazioni", "Kalulu"),
    ("services", "Servizi collegati", "Kalulu"),
];
/// Queste si raggiungono toccando il profilo: nel menu ci sono solo se le si vuole.
const OUT: [&str; 3] = ["stats", "settings", "services"];
/// Quante icone stanno in alto accanto al logo.
pub(super) const ICONS: usize = 3;

pub(super) fn hidden() -> Vec<String> {
    OUT.map(Into::into).into()
}

pub(super) fn icons() -> Vec<String> {
    ["stats", "history"].map(Into::into).into()
}

fn spot(id: &str) -> Option<Spot> {
    ALL.iter().find(|s| s.0 == id).map(|(id, text, _)| Spot { id: (*id).into(), text: (*text).into() })
}

/// Mette o toglie una voce del menu.
pub(super) fn show(hidden: &mut Vec<String>, id: &str, on: bool) {
    hidden.retain(|h| h != id);
    if !on {
        hidden.push(id.into());
    }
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

pub(super) fn fill(app: &App, hidden: &[String], icons: &[String]) {
    let mut groups: Vec<(&str, Vec<Spot>)> = Vec::new();
    for (id, _, group) in ALL.iter().filter(|s| !hidden.iter().any(|h| h == s.0)) {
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
    fn entries_come_and_go() {
        let mut gone = hidden();
        assert!(gone.iter().all(|id| spot(id).is_some()));
        show(&mut gone, "stats", true);
        show(&mut gone, "radio", false);
        show(&mut gone, "radio", false);
        assert_eq!(gone, ["settings", "services", "radio"]);
    }
}
