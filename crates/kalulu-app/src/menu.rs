//! Le voci del menu coi tre puntini, nell'ordine di Meld: le azioni grandi e poi i gruppi.

use crate::{About, Action, Kind, MenuEntry, MenuGroup};
use slint::{ModelRc, VecModel};

/// Che cosa c'è scritto e con che icona, dal nome in `MenuIcons`.
fn entry(icon: i32, text: &str, act: Action) -> MenuEntry {
    MenuEntry { icon, text: text.into(), note: "".into(), act }
}

fn noted(icon: i32, text: &str, note: &str, act: Action) -> MenuEntry {
    MenuEntry { note: note.into(), ..entry(icon, text, act) }
}

pub struct Asked<'a> {
    pub kind: Kind,
    pub about: &'a About,
    /// È il menu del player.
    pub player: bool,
    /// Si è aperto dalla libreria.
    pub library: bool,
}

pub fn build(asked: &Asked) -> (Vec<MenuEntry>, Vec<Vec<MenuEntry>>) {
    let Asked { kind, about, player, library } = asked;
    let (song, artist) = (*kind == Kind::Song, *kind == Kind::Artist);
    let when = |on: bool, e: MenuEntry| on.then_some(e);
    let tiles = [
        when(song, entry(0, "Avvia radio", Action::Radio)),
        when(!song, entry(3, "Casuale", Action::Shuffle)),
        when(!artist, entry(1, "Aggiungi a playlist", Action::Add)),
        when(!about.own, entry(2, "Condividi", Action::Share)),
    ];
    let queue = [when(!artist && !player, entry(4, "Riproduci dopo", Action::PlayNext)), when(!artist && !player, entry(5, "Aggiungi alla coda", Action::Enqueue))];
    let removal = [when(about.inside, entry(6, "Rimuovi dalla playlist", Action::Remove))];
    let download = if about.downloaded { entry(12, "Rimuovi il download", Action::Download) } else { entry(11, "Scarica", Action::Download) };
    let hide = if *library { "Nascondi dalla libreria" } else { "Nascondi dalla home" };
    let shelf = [
        when(true, entry(7, if about.pinned { "Togli dall'accesso rapido" } else { "Fissa nell'accesso rapido" }, Action::Pin)),
        when(about.episode, entry(8, if about.later { "Rimuovi dagli episodi salvati" } else { "Salva episodio" }, Action::Later)),
        when(about.episode, entry(12, if about.played { "Segna come non riprodotto" } else { "Segna come riprodotto" }, Action::Played)),
        when(song && about.can_save, entry(8, if about.saved { "Togli dalla libreria" } else { "Aggiungi alla libreria" }, Action::Save)),
        when(!artist, download),
        when(!song, entry(16, hide, Action::Hide)),
        when(song && !about.episode, noted(9, "Non mi piace", "Non te lo consiglio più", Action::BlockSong)),
        when(about.has_artist || artist, noted(10, "Blocca l'artista", "Non compare più tra i consigli", Action::BlockArtist)),
    ];
    let places = [when(about.has_artist, entry(13, "Mostra artista", Action::Artist)), when(about.has_album, entry(14, "Mostra album", Action::Album)), when(about.has_podcast, entry(27, "Vedi podcast", Action::Podcast))];
    let details = [when(song, noted(15, "Dettagli", "Qualità, file e codice del brano", Action::Details))];
    let list = [
        when(about.own || artist, entry(18, if artist { "Cambia nome" } else { "Rinomina la playlist" }, Action::Rename)),
        when(about.convertible, entry(1, "Copia tra le tue playlist", Action::Convert)),
        when(*kind == Kind::Playlist, entry(17, "Esporta in un file", Action::Export)),
        when(about.can_cover, entry(25, "Cambia copertina", Action::Cover)),
        when(about.covered, entry(26, "Rimetti la copertina originale", Action::Uncover)),
        when(about.own, entry(19, "Elimina la playlist", Action::Delete)),
    ];
    let mut groups: Vec<Vec<Option<MenuEntry>>> = if *player {
        // Nel player artista e album vengono prima, il suono per ultimo.
        let first = places.into_iter().chain(details).collect();
        vec![
            first,
            removal.into(),
            shelf.into(),
            vec![Some(noted(20, "Ascolta insieme", "La stessa musica con chi vuoi", Action::Together))],
            vec![
                Some(entry(21, "Equalizzatore", Action::Equalizer)),
                Some(entry(24, "Visualizer", Action::Visualizer)),
                Some(entry(22, "Velocità e tonalità", Action::Tempo)),
                Some(entry(23, "Timer di spegnimento", Action::Sleep)),
            ],
        ]
    } else {
        vec![queue.into(), removal.into(), shelf.into(), places.into(), list.into(), details.into()]
    };
    let mut groups: Vec<Vec<MenuEntry>> = groups.drain(..).map(|g| g.into_iter().flatten().collect()).collect();
    groups.retain(|g| !g.is_empty());
    (tiles.into_iter().flatten().collect(), groups)
}

/// Due sole voci senza spiegazione stanno una accanto all'altra.
pub fn models((tiles, groups): (Vec<MenuEntry>, Vec<Vec<MenuEntry>>)) -> (ModelRc<MenuEntry>, ModelRc<MenuGroup>) {
    let group = |rows: Vec<MenuEntry>| MenuGroup { pair: rows.len() == 2 && rows.iter().all(|r| r.note.is_empty()), rows: ModelRc::new(VecModel::from(rows)) };
    (ModelRc::new(VecModel::from(tiles)), ModelRc::new(VecModel::from(groups.into_iter().map(group).collect::<Vec<_>>())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acts(kind: Kind, about: &About, player: bool) -> (usize, Vec<Vec<Action>>) {
        let (tiles, groups) = build(&Asked { kind, about, player, library: false });
        (tiles.len(), groups.into_iter().map(|g| g.into_iter().map(|e| e.act).collect()).collect())
    }

    #[test]
    fn every_menu_has_only_what_it_can_do() {
        let known = About { has_artist: true, has_album: true, inside: true, ..Default::default() };
        let (tiles, groups) = acts(Kind::Song, &known, false);
        assert_eq!(tiles, 3);
        assert_eq!(groups[0], [Action::PlayNext, Action::Enqueue]);
        assert_eq!(groups[1], [Action::Remove]);
        assert_eq!(groups[3], [Action::Artist, Action::Album]);
        let (_, player) = acts(Kind::Song, &known, true);
        assert_eq!(player[0], [Action::Artist, Action::Album, Action::Details]);
        assert_eq!(player.last().unwrap(), &[Action::Equalizer, Action::Visualizer, Action::Tempo, Action::Sleep]);
        assert!(!player.concat().contains(&Action::PlayNext));

        let (tiles, artist) = acts(Kind::Artist, &About::default(), false);
        assert_eq!(tiles, 2);
        assert!(!artist.concat().contains(&Action::Enqueue) && artist.concat().contains(&Action::Rename));
        let own = acts(Kind::Playlist, &About { own: true, ..Default::default() }, false).1.concat();
        assert!(own.contains(&Action::Delete) && !own.contains(&Action::Share));
    }

    #[test]
    fn two_plain_entries_stand_side_by_side() {
        let (_, groups) = models(build(&Asked { kind: Kind::Song, about: &About::default(), player: false, library: false }));
        use slint::Model;
        assert!(groups.row_data(0).unwrap().pair);
        assert!(!groups.row_data(1).unwrap().pair);
    }
}
