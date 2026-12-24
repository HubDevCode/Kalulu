//! La libreria unita: le cose di Spotify in mezzo a quelle di qui.

use kalulu_data::{Data, Result};
use kalulu_spotify::library::{Card, CardKind};
use kalulu_youtube::pages::Item;
use std::collections::{HashMap, HashSet};

const ORDER: &str = "ordine della libreria";

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Spotify(Card),
    Own(Item),
}

impl Cell {
    /// Riconosce la casella nell'ordine scelto a mano.
    pub fn key(&self) -> String {
        match self {
            Self::Spotify(card) => format!("spotify:{:?}:{}", card.kind, card.id),
            Self::Own(item) => crate::key(item),
        }
    }
}

/// Le caselle nell'ordine scelto a mano. Quelle nuove vanno in fondo, come sono arrivate.
pub fn in_manual_order(data: &Data, mut cells: Vec<Cell>) -> Result<Vec<Cell>> {
    let order: Vec<String> = data.get(ORDER, "")?.unwrap_or_default();
    let places: HashMap<&str, usize> = order
        .iter()
        .enumerate()
        .map(|(place, key)| (key.as_str(), place))
        .collect();
    cells.sort_by_key(|c| places.get(c.key().as_str()).copied().unwrap_or(usize::MAX));
    Ok(cells)
}

/// Porta la casella `from` al posto di `to`. `all` è la libreria intera in quest'ordine, `visible` quello che
/// il filtro lascia vedere: le caselle nascoste tengono il loro posto.
pub fn move_cell(data: &Data, all: &[Cell], visible: &[Cell], from: &str, to: &str) -> Result<()> {
    let mut order: Vec<String> = data.get(ORDER, "")?.unwrap_or_default();
    let mut known: HashSet<String> = order.iter().cloned().collect();
    order.extend(
        all.iter()
            .map(Cell::key)
            .filter(|k| known.insert(k.clone())),
    );
    let visible: HashSet<String> = visible.iter().map(Cell::key).collect();
    let mut moved: Vec<String> = order
        .iter()
        .filter(|k| visible.contains(*k))
        .cloned()
        .collect();
    let place = |key: &str| moved.iter().position(|k| k == key);
    let (Some(old), Some(new)) = (place(from), place(to)) else {
        return Ok(());
    };
    let cell = moved.remove(old);
    moved.insert(new, cell);
    let mut moved = moved.into_iter();
    for key in order.iter_mut().filter(|k| visible.contains(*k)) {
        *key = moved.next().unwrap_or_default();
    }
    data.put(ORDER, "", &order)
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

    #[test]
    fn ordine_a_mano() {
        let data = Data::in_memory().unwrap();
        let own = |id: &str| {
            Cell::Own(Item::Playlist(kalulu_youtube::pages::Playlist {
                id: id.into(),
                ..Default::default()
            }))
        };
        let ids = |cells: &[Cell]| -> String {
            let id = |c: &Cell| match c {
                Cell::Own(item) => item.id().to_string(),
                Cell::Spotify(card) => card.id.clone(),
            };
            cells.iter().map(id).collect()
        };
        let all: Vec<Cell> = ["a", "b", "c", "d"].map(own).into();
        let sorted = |cells: &[Cell]| in_manual_order(&data, cells.to_vec()).unwrap();
        assert_eq!(ids(&sorted(&all)), "abcd");
        move_cell(&data, &all, &all, &all[3].key(), &all[0].key()).unwrap();
        assert_eq!(ids(&sorted(&all)), "dabc");
        // Con "a" nascosta dal filtro, "a" resta al secondo posto.
        let visible = [all[3].clone(), all[1].clone(), all[2].clone()];
        move_cell(&data, &all, &visible, &all[3].key(), &all[2].key()).unwrap();
        assert_eq!(ids(&sorted(&all)), "bacd");
        // Una casella nuova va in fondo; una tolta e rimessa ritrova il suo posto.
        let more = [own("e"), all[2].clone(), all[1].clone()];
        assert_eq!(ids(&sorted(&more)), "bce");
        move_cell(&data, &all, &all, "manca", &all[0].key()).unwrap();
        assert_eq!(ids(&sorted(&all)), "bacd");
    }
}
