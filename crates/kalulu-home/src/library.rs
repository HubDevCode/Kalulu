//! La libreria unita: le cose di Spotify in mezzo a quelle di qui.

use kalulu_spotify::library::{Card, CardKind};
use kalulu_youtube::pages::Item;

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Spotify(Card),
    Own(Item),
}

/// Per nome si mescolano in ordine alfabetico. Sennò prima Spotify, che non dice quando una cosa è stata aggiunta.
/// I brani che piacciono stanno sempre in cima.
pub fn cells(own: Vec<Item>, spotify: Vec<Card>, by_name: bool, descending: bool) -> Vec<Cell> {
    if !by_name {
        return spotify
            .into_iter()
            .map(Cell::Spotify)
            .chain(own.into_iter().map(Cell::Own))
            .collect();
    }
    let (liked, mut rest): (Vec<_>, Vec<_>) =
        spotify.into_iter().partition(|c| c.kind == CardKind::Liked);
    rest.sort_by_key(|c| c.name.to_lowercase());
    if descending {
        rest.reverse();
    }
    let mut cells: Vec<Cell> = liked.into_iter().map(Cell::Spotify).collect();
    let mut rest = rest.into_iter().peekable();
    for item in own {
        let title = item.title().to_lowercase();
        let before = |c: &Card| {
            let name = c.name.to_lowercase();
            if descending {
                name > title
            } else {
                name < title
            }
        };
        while let Some(card) = rest.next_if(before) {
            cells.push(Cell::Spotify(card));
        }
        cells.push(Cell::Own(item));
    }
    cells.extend(rest.map(Cell::Spotify));
    cells
}

/// Le schede da mostrare insieme alla libreria, filtrate per nome.
pub fn cards(
    liked: Option<Card>,
    playlists: impl IntoIterator<Item = Card>,
    albums: impl IntoIterator<Item = Card>,
    artists: impl IntoIterator<Item = Card>,
    search: &str,
) -> Vec<Card> {
    let search = search.trim().to_lowercase();
    let all = liked
        .into_iter()
        .chain(playlists)
        .chain(albums)
        .chain(artists);
    kalulu_spotify::library::unique(all.filter(|c| c.name.to_lowercase().contains(&search)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::songs;

    #[test]
    fn mescola_per_nome() {
        let card = |name: &str, kind| Card {
            name: name.into(),
            id: name.into(),
            kind,
            ..Default::default()
        };
        let spotify = vec![
            card("delta", CardKind::Playlist),
            card("Zeta", CardKind::Liked),
            card("Beta", CardKind::Album),
        ];
        let show = |cells: Vec<Cell>| {
            let name = |c: Cell| match c {
                Cell::Spotify(c) => format!("+{}", c.name),
                Cell::Own(i) => i.title().to_string(),
            };
            cells.into_iter().map(name).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(
            show(cells(songs("alfa carta"), spotify.clone(), false, false)),
            "+delta +Zeta +Beta alfa carta"
        );
        assert_eq!(
            show(cells(songs("alfa carta"), spotify.clone(), true, false)),
            "+Zeta alfa +Beta carta +delta"
        );
        assert_eq!(
            show(cells(songs("carta alfa"), spotify.clone(), true, true)),
            "+Zeta +delta carta +Beta alfa"
        );
        assert_eq!(cards(None, spotify, None, None, " eta").len(), 2);
    }
}
