//! La libreria unita: le cose di Spotify in mezzo a quelle di qui.

use kalulu_data::{Data, Result};
use kalulu_spotify::library::{Card, CardKind};
use kalulu_youtube::pages::Item;
use std::cmp::Ordering;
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

/// Il dato con cui una casella si mette in ordine.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    Number(i64),
    Text(String),
}

/// Mette in ordine `items`. Chi non ha il dato va in fondo, da qualunque parte si guardi.
pub fn ordered<T, K: Ord>(items: &mut [T], up: bool, value: impl Fn(&T) -> Option<K>) {
    items.sort_by(|a, b| match (value(a), value(b)) {
        (None, None) => Ordering::Equal,
        (None, _) => Ordering::Greater,
        (_, None) => Ordering::Less,
        (Some(a), Some(b)) if up => a.cmp(&b),
        (Some(a), Some(b)) => b.cmp(&a),
    });
}

/// Le cose di Spotify e quelle di qui in un ordine solo, ognuna col suo dato. A pari dato prima quelle di qui,
/// come sono arrivate. I brani che piacciono su Spotify stanno sempre in cima.
pub fn cells(own: Vec<(Item, Option<Rank>)>, spotify: Vec<(Card, Option<Rank>)>, up: bool) -> Vec<Cell> {
    let (liked, rest): (Vec<_>, Vec<_>) =
        spotify.into_iter().partition(|c| c.0.kind == CardKind::Liked);
    let mut all: Vec<(Cell, Option<Rank>)> = own
        .into_iter()
        .map(|(item, rank)| (Cell::Own(item), rank))
        .chain(rest.into_iter().map(|(card, rank)| (Cell::Spotify(card), rank)))
        .collect();
    ordered(&mut all, up, |c| c.1.clone());
    liked
        .into_iter()
        .map(|c| Cell::Spotify(c.0))
        .chain(all.into_iter().map(|c| c.0))
        .collect()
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

    fn card(name: &str, kind: CardKind) -> Card {
        Card {
            name: name.into(),
            id: name.into(),
            kind,
            ..Default::default()
        }
    }

    fn show(cells: Vec<Cell>) -> String {
        let name = |c: Cell| match c {
            Cell::Spotify(c) => format!("+{}", c.name),
            Cell::Own(i) => i.title().to_string(),
        };
        cells.into_iter().map(name).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn mescola_per_nome() {
        let spotify = vec![
            card("delta", CardKind::Playlist),
            card("Zeta", CardKind::Liked),
            card("Beta", CardKind::Album),
        ];
        let text = |name: &str| Some(Rank::Text(name.to_lowercase()));
        let mixed = |up| {
            let own = songs("carta alfa").into_iter().map(|i| {
                let rank = text(i.title());
                (i, rank)
            });
            let cards = spotify.iter().map(|c| (c.clone(), text(&c.name)));
            show(cells(own.collect(), cards.collect(), up))
        };
        assert_eq!(mixed(true), "+Zeta alfa +Beta carta +delta");
        assert_eq!(mixed(false), "+Zeta +delta carta +Beta alfa");
        assert_eq!(cards(None, spotify, None, None, " eta").len(), 2);
    }

    #[test]
    fn mescola_per_numero_e_chi_non_lo_ha_va_in_fondo() {
        let mixed = |up| {
            let own = songs("a b c").into_iter().zip([Some(30), None, Some(10)]);
            let spotify = [("d", Some(20)), ("e", None), ("f", Some(30)), ("g", None)]
                .map(|(name, n)| {
                    let kind = if name == "g" { CardKind::Liked } else { CardKind::Playlist };
                    (card(name, kind), n.map(Rank::Number))
                });
            let own = own.map(|(i, n)| (i, n.map(Rank::Number))).collect();
            show(cells(own, spotify.into(), up))
        };
        assert_eq!(mixed(false), "+g a +f +d c b +e");
        assert_eq!(mixed(true), "+g c +d a +f b +e");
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
