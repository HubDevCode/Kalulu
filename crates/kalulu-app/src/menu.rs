//! Le voci del menu coi tre puntini, nell'ordine di Meld: le azioni grandi e poi i gruppi.

use kalulu_lang::tr;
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
        when(song, entry(0, tr("Start radio"), Action::Radio)),
        when(!song, entry(3, tr("Shuffle"), Action::Shuffle)),
        when(!artist, entry(1, tr("Add to playlist"), Action::Add)),
        when(!about.own, entry(2, tr("Share"), Action::Share)),
    ];
    let queue = [when(!artist && !player, entry(4, tr("Play next"), Action::PlayNext)), when(!artist && !player, entry(5, tr("Add to queue"), Action::Enqueue))];
    let removal = [when(about.inside, entry(6, tr("Remove from playlist"), Action::Remove))];
    let download = if about.downloaded { entry(12, tr("Remove download"), Action::Download) } else { entry(11, tr("Download"), Action::Download) };
    let hide = if *library { tr("Hide from library") } else { tr("Hide from home") };
    let shelf = [
        when(true, entry(7, if about.pinned { tr("Remove from quick access") } else { tr("Pin to quick access") }, Action::Pin)),
        when(about.episode, entry(8, if about.later { tr("Remove from saved episodes") } else { tr("Save episode") }, Action::Later)),
        when(about.episode, entry(12, if about.played { tr("Mark as unplayed") } else { tr("Mark as played") }, Action::Played)),
        when(song && about.can_save, entry(8, if about.saved { tr("Remove from library") } else { tr("Add to library") }, Action::Save)),
        when(!artist, download),
        when(!song, entry(16, hide, Action::Hide)),
        when(song && !about.episode, noted(9, tr("Don't like"), tr("I won't recommend it again"), Action::BlockSong)),
        when(about.has_artist || artist, noted(10, tr("Block artist"), tr("Won't show up in recommendations anymore"), Action::BlockArtist)),
    ];
    let places = [when(about.has_artist, entry(13, tr("Go to artist"), Action::Artist)), when(about.has_album, entry(14, tr("Go to album"), Action::Album)), when(about.has_podcast, entry(27, tr("Go to podcast"), Action::Podcast))];
    let details = [
        when(about.versioned, noted(29, tr("Choose the YouTube version"), tr("If the wrong song plays"), Action::Version)),
        when(song, noted(15, tr("Details"), tr("Quality, file and song code"), Action::Details)),
    ];
    let list = [
        when(about.own || artist, entry(18, if artist { tr("Rename") } else { tr("Rename playlist") }, Action::Rename)),
        when(about.updatable, entry(28, tr("Add the new songs"), Action::Refresh)),
        when(about.convertible, entry(1, tr("Copy to your playlists"), Action::Convert)),
        when(*kind == Kind::Playlist, entry(17, tr("Export to a file"), Action::Export)),
        when(about.can_cover, entry(25, tr("Change cover"), Action::Cover)),
        when(about.covered, entry(26, tr("Restore the original cover"), Action::Uncover)),
        when(about.own, entry(19, tr("Delete playlist"), Action::Delete)),
    ];
    let mut groups: Vec<Vec<Option<MenuEntry>>> = if *player {
        // Nel player artista e album vengono prima, il suono per ultimo.
        let first = places.into_iter().chain(details).collect();
        vec![
            first,
            removal.into(),
            shelf.into(),
            vec![Some(noted(20, tr("Listen together"), tr("The same music with anyone you like"), Action::Together))],
            vec![
                Some(entry(21, tr("Equalizer"), Action::Equalizer)),
                Some(entry(24, "Visualizer", Action::Visualizer)),
                Some(entry(22, tr("Speed and pitch"), Action::Tempo)),
                Some(entry(23, tr("Sleep timer"), Action::Sleep)),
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
    fn only_spotify_songs_have_versions() {
        let spotify = About { versioned: true, ..Default::default() };
        for player in [false, true] {
            assert!(acts(Kind::Song, &spotify, player).1.concat().contains(&Action::Version));
            assert!(!acts(Kind::Song, &About::default(), player).1.concat().contains(&Action::Version));
        }
    }

    #[test]
    fn two_plain_entries_stand_side_by_side() {
        let (_, groups) = models(build(&Asked { kind: Kind::Song, about: &About::default(), player: false, library: false }));
        use slint::Model;
        assert!(groups.row_data(0).unwrap().pair);
        assert!(!groups.row_data(1).unwrap().pair);
    }
}
