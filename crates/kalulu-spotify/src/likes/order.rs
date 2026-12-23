//! L'ordine dei brani che piacciono. YouTube dà solo una lista, Spotify le date:
//! una libreria copiata in blocco va rimessa al suo posto senza spostare i "mi piace" messi a mano.

use crate::dates::DAY;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Da dove viene un "mi piace". In ordine di forza: vince il più alto.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum Origin {
    #[default]
    Unknown,
    /// Copiato da Spotify.
    Copied,
    /// Messo quasi insieme sui due servizi: la sua data vale anche per i vicini.
    Anchor,
    /// Messo su YouTube per conto suo.
    Own,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Known {
    pub dates: HashMap<String, i64>,
    pub origins: HashMap<String, Origin>,
    /// Chi ascolta usava Spotify nei mesi prima di Kalulu.
    pub spotify_in_use: bool,
}

pub const ANCHOR_WINDOW: i64 = 7 * DAY;
/// Copie di fila che fanno una libreria copiata.
pub const BULK_RUN: usize = 10;
const DENSE_STRETCH: usize = 20;
const MIN_DENSE_LIKES: usize = 5;
const MAX_STRAYS_IN_A_ROW: usize = 3;
const STRAY_NEIGHBOURS: usize = 5;
const STRAY_REACH: usize = 15;

impl Known {
    fn is_copy(&self, id: &str) -> bool {
        let origin = self.origins.get(id).copied().unwrap_or_default();
        self.dates.contains_key(id) && matches!(origin, Origin::Copied | Origin::Unknown)
    }
}

/// `recency` è la lista di YouTube, dal più recente.
pub fn order(recency: &[String], known: &Known) -> Vec<String> {
    let dates = &known.dates;
    let end = known
        .spotify_in_use
        .then(|| library_end(recency, |id| known.is_copy(id)))
        .flatten();
    let past_end = |i: usize| end.is_some_and(|end| i > end);
    let own = |id: &str| known.origins.get(id) == Some(&Origin::Own) && dates.contains_key(id);
    let by_date = |i: usize, id: &str| known.is_copy(id) || past_end(i) && own(id);
    let mut copies: Vec<&String> = recency
        .iter()
        .enumerate()
        .filter(|(i, id)| by_date(*i, id))
        .map(|(_, id)| id)
        .collect();
    if copies.is_empty() {
        return recency.to_vec();
    }
    copies.sort_by_key(|id| -dates[*id]);
    let strays = strays_among_copies(recency, dates, |id| known.is_copy(id));
    let mut copies = copies.into_iter().peekable();
    let (mut result, mut under) = (Vec::with_capacity(recency.len()), Vec::new());
    let mut ceiling = i64::MAX;
    for (i, id) in recency
        .iter()
        .enumerate()
        .filter(|(i, id)| !by_date(*i, id))
    {
        if strays.contains(&i) || past_end(i) && !dates.contains_key(id) {
            under.push(id.clone());
            continue;
        }
        if known.origins.get(id) == Some(&Origin::Anchor) {
            ceiling = ceiling.min(dates.get(id).copied().unwrap_or(ceiling));
            while let Some(copy) = copies.next_if(|c| dates[*c] > ceiling) {
                result.push(copy.clone());
            }
        }
        result.push(id.clone());
    }
    result.extend(copies.cloned());
    result.extend(under);
    result
}

/// Si usava Spotify nei tre mesi prima che arrivasse la libreria?
pub fn spotify_was_in_use<'a>(dates: impl IntoIterator<Item = &'a i64>, came_at: i64) -> bool {
    came_at > 0
        && dates
            .into_iter()
            .any(|d| *d < came_at && *d >= came_at - 90 * DAY)
}

/// Ultimo posto della libreria copiata.
fn library_end(recency: &[String], is_copy: impl Fn(&str) -> bool) -> Option<usize> {
    let (mut end, mut row) = (None, 0);
    for (i, id) in recency.iter().enumerate() {
        row = if is_copy(id) { row + 1 } else { 0 };
        if row >= BULK_RUN {
            end = Some(i);
        }
    }
    end.or_else(|| recency.iter().rposition(|id| is_copy(id)))
}

/// Brani senza data finiti in mezzo alle copie: arrivati con loro, non messi a mano.
fn strays_among_copies(
    recency: &[String],
    dates: &HashMap<String, i64>,
    is_copy: impl Fn(&str) -> bool,
) -> HashSet<usize> {
    let copy_at: Vec<usize> = (0..recency.len())
        .filter(|i| is_copy(&recency[*i]))
        .collect();
    let mut found = HashSet::new();
    if copy_at.len() < BULK_RUN {
        return found;
    }
    let date = |i: &usize| dates[&recency[*i]];
    let (mut above_count, mut start) = (0usize, 0);
    while start < recency.len() {
        if is_copy(&recency[start]) {
            above_count += 1;
        }
        if dates.contains_key(&recency[start]) {
            start += 1;
            continue;
        }
        let end = (start..recency.len())
            .find(|i| dates.contains_key(&recency[*i]))
            .unwrap_or(recency.len());
        let between = start > 0
            && end < recency.len()
            && is_copy(&recency[start - 1])
            && is_copy(&recency[end]);
        if between && end - start <= MAX_STRAYS_IN_A_ROW {
            let above = copy_at[above_count.saturating_sub(STRAY_NEIGHBOURS)..above_count].iter();
            let above = above.filter(|i| start - **i <= STRAY_REACH);
            let below =
                copy_at[above_count..copy_at.len().min(above_count + STRAY_NEIGHBOURS)].iter();
            let newest_below = below
                .filter(|i| **i - end < STRAY_REACH)
                .map(date)
                .max()
                .unwrap_or(i64::MIN);
            // Se sopra ci sono copie più vecchie di quelle sotto, l'ordine non è quello di chi ascolta.
            if above.filter(|i| date(i) < newest_below).count() >= 2 {
                found.extend(start..end);
            }
        }
        start = end;
    }
    found
}

/// Un "mi piace" di cui non si sa l'origine.
#[derive(Debug, Clone)]
pub struct Unresolved {
    pub youtube: String,
    pub liked_at: i64,
    pub matched_at: Option<i64>,
}

/// Il giorno in cui è arrivata la libreria: tanti abbinamenti insieme di brani piaciuti molto prima.
pub fn estimate_first_import(likes: &[Unresolved]) -> Option<i64> {
    let mut late: Vec<i64> = likes
        .iter()
        .filter_map(|l| l.matched_at.filter(|at| at - l.liked_at > ANCHOR_WINDOW))
        .collect();
    late.sort_unstable();
    late.windows(BULK_RUN)
        .find(|w| w[BULK_RUN - 1] - w[0] <= DAY)
        .map(|w| w[0])
}

/// Decide l'origine guardando la forma della lista: chi sta in un blocco è copiato, chi sta sotto è di prima.
pub fn resolve_origins(
    recency: &[String],
    unresolved: &[Unresolved],
    dated: &HashSet<String>,
    copied: &HashSet<String>,
    first_import: Option<i64>,
) -> HashMap<String, Origin> {
    if unresolved.is_empty() {
        return HashMap::new();
    }
    let by_id: HashMap<&str, &Unresolved> =
        unresolved.iter().map(|l| (l.youtube.as_str(), l)).collect();
    let older = |l: &Unresolved| first_import.is_some_and(|at| l.liked_at < at - ANCHOR_WINDOW);
    let mut bulk = vec![false; recency.len()];
    let mut lowest = None;
    let mut start = 0;
    while start < recency.len() {
        if !dated.contains(&recency[start]) {
            start += 1;
            continue;
        }
        let end = (start..recency.len())
            .find(|i| !dated.contains(&recency[*i]))
            .unwrap_or(recency.len());
        let old = |i: &usize| {
            let id = &recency[*i];
            copied.contains(id) || by_id.get(id.as_str()).is_some_and(|l| older(l))
        };
        let olds: Vec<usize> = (start..end).filter(old).collect();
        if olds.len() >= BULK_RUN {
            let last = olds[olds.len() - 1];
            bulk[olds[0]..=last].fill(true);
            lowest = Some(last);
        }
        start = end;
    }
    // Sotto al blocco la libreria continua finché metà dei brani ha una data.
    while let Some(bottom) = lowest {
        let from = bottom + 1;
        let to = recency.len().min(from + DENSE_STRETCH);
        let likes: Vec<usize> = (from..to)
            .filter(|i| dated.contains(&recency[*i]))
            .collect();
        if likes.len() < MIN_DENSE_LIKES || likes.len() * 2 < to - from {
            break;
        }
        lowest = likes.last().copied();
        if to == recency.len() {
            break;
        }
    }
    let lowest = lowest.or_else(|| recency.iter().rposition(|id| copied.contains(id)));
    let place = |(i, id): (usize, &String)| {
        let like = by_id.get(id.as_str())?;
        let origin = if bulk[i] {
            Origin::Copied
        } else if !older(like) {
            Origin::Anchor
        } else if lowest.is_some_and(|lowest| lowest < i) {
            Origin::Own
        } else {
            Origin::Copied
        };
        Some((id.clone(), origin))
    };
    recency.iter().enumerate().filter_map(place).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(ids: &str) -> Vec<String> {
        ids.split_whitespace().map(String::from).collect()
    }

    /// L'origine è nella prima lettera: a = àncora, o = suo, u = ignota, altro = copiato.
    fn known(songs: &[(&str, i64)]) -> Known {
        let origin = |id: &str| match id.as_bytes()[0] {
            b'a' => Origin::Anchor,
            b'o' => Origin::Own,
            b'u' => Origin::Unknown,
            _ => Origin::Copied,
        };
        Known {
            dates: songs.iter().map(|(id, at)| (id.to_string(), *at)).collect(),
            origins: songs
                .iter()
                .map(|(id, _)| (id.to_string(), origin(id)))
                .collect(),
            spotify_in_use: false,
        }
    }

    #[test]
    fn mette_le_copie_al_loro_posto() {
        for (recency, songs, expected) in [
            ("y1 y2", &[][..], "y1 y2"),
            (
                "a2 y1 o1 a1",
                &[("a2", 200), ("o1", 5), ("a1", 100)],
                "a2 y1 o1 a1",
            ),
            (
                "c2 c3 c1 y3 y2 y1",
                &[("c1", 100), ("c2", 200), ("c3", 300)],
                "y3 y2 y1 c3 c2 c1",
            ),
            (
                "y9 a3 y8 a2 c5 c1 c4 y1",
                &[
                    ("a3", 900),
                    ("a2", 800),
                    ("c5", 850),
                    ("c1", 100),
                    ("c4", 400),
                ],
                "y9 a3 y8 c5 a2 y1 c4 c1",
            ),
            (
                "a2 o1 a1 c1",
                &[("a2", 900), ("o1", 10), ("a1", 800), ("c1", 100)],
                "a2 o1 a1 c1",
            ),
            (
                "a2 a1 c9 c3",
                &[("a2", 500), ("a1", 700), ("c9", 600), ("c3", 300)],
                "c9 a2 a1 c3",
            ),
            (
                "u1 y1 u3 u2",
                &[("u1", 5), ("u2", 5), ("u3", 7)],
                "y1 u3 u1 u2",
            ),
        ] {
            assert_eq!(order(&list(recency), &known(songs)), list(expected));
        }
    }

    fn like(id: &str, day: i64, matched_after: Option<i64>) -> Unresolved {
        Unresolved {
            youtube: id.into(),
            liked_at: day * DAY,
            matched_at: matched_after.map(|d| (day + d) * DAY),
        }
    }

    fn ids(likes: &[Unresolved]) -> Vec<String> {
        likes.iter().map(|l| l.youtube.clone()).collect()
    }

    fn origins(
        recency: &[String],
        likes: &[Unresolved],
        first: Option<i64>,
    ) -> HashMap<String, Origin> {
        resolve_origins(
            recency,
            likes,
            &ids(likes).into_iter().collect(),
            &HashSet::new(),
            first,
        )
    }

    fn with(likes: &[Unresolved], origins: HashMap<String, Origin>) -> Known {
        let dates = likes
            .iter()
            .map(|l| (l.youtube.clone(), l.liked_at))
            .collect();
        Known {
            dates,
            origins,
            spotify_in_use: false,
        }
    }

    #[test]
    fn riconosce_la_libreria_arrivata_in_blocco() {
        let mut likes = vec![like("p2", 1000, Some(0)), like("p1", 990, Some(-3))];
        let mix = [7, 2, 12, 5, 9, 1, 11, 4, 8, 3, 10, 6];
        likes.extend(mix.map(|i| like(&format!("b{i}"), i, Some(900 - i))));
        likes.push(like("d1", 50, Some(850)));
        let block = mix.map(|i| format!("b{i}")).join(" ");
        let recency = list(&format!("p2 y9 p1 {block} y2 d1 y1"));
        let first = estimate_first_import(&likes);
        assert_eq!(first, Some(900 * DAY));
        let found = origins(&recency, &likes, first);
        assert_eq!(
            (found["p2"], found["p1"], found["d1"]),
            (Origin::Anchor, Origin::Anchor, Origin::Own)
        );
        assert!(
            mix.iter()
                .all(|i| found[&format!("b{i}")] == Origin::Copied)
        );
        let sorted = (1..=12)
            .rev()
            .map(|i| format!("b{i}"))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(
            order(&recency, &with(&likes, found)),
            list(&format!("p2 y9 p1 y2 d1 y1 {sorted}"))
        );
    }

    #[test]
    fn senza_una_libreria_copiata_ogni_mi_piace_e_un_ancora() {
        let likes = [
            like("n2", 500, Some(1)),
            like("n1", 400, Some(0)),
            like("m1", 20, None),
            like("via", 0, Some(0)),
        ];
        assert_eq!(estimate_first_import(&likes), None);
        let found = origins(&list("n2 y1 n1 m1"), &likes, None);
        assert_eq!(found.len(), 3);
        assert!(found.values().all(|o| *o == Origin::Anchor));
    }

    /// Una libreria mescolata in cui un brano ogni `stray` non ha la data.
    fn old_library(size: usize, stray: usize) -> (Vec<String>, Vec<Unresolved>) {
        let mut sent: Vec<usize> = (1..=size).collect();
        let mut seed = 11u64;
        for i in (1..size).rev() {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            sent.swap(i, (seed >> 33) as usize % (i + 1));
        }
        let name = |i: &usize| {
            if i.is_multiple_of(stray) {
                format!("s{i}")
            } else {
                format!("b{i}")
            }
        };
        let likes = sent
            .iter()
            .filter(|i| *i % stray != 0)
            .map(|i| like(&format!("b{i}"), *i as i64, None));
        (sent.iter().map(name).collect(), likes.collect())
    }

    #[test]
    fn una_libreria_spezzata_da_brani_senza_data_e_una_sola() {
        let (block, old) = old_library(240, 7);
        let recent: Vec<_> = (1..=5)
            .map(|i| like(&format!("p{i}"), 2000 - i, None))
            .collect();
        let recency: Vec<String> = [ids(&recent), block, list("y3 y2 y1")].concat();
        let likes = [recent.clone(), old.clone()].concat();
        let found = origins(&recency, &likes, Some(2000 * DAY));
        assert!(recent.iter().all(|l| found[&l.youtube] == Origin::Anchor));
        assert!(old.iter().all(|l| found[&l.youtube] == Origin::Copied));
        let shown = order(&recency, &with(&likes, found));
        let copies: Vec<i64> = shown
            .iter()
            .filter_map(|id| id.strip_prefix('b'))
            .map(|n| n.parse().unwrap())
            .collect();
        assert!(copies.is_sorted_by(|a, b| a > b) && copies.len() == old.len());
        assert_eq!(shown[..5], ids(&recent));
        assert_eq!(shown.len(), recency.len());
        let own: Vec<String> = shown
            .iter()
            .filter(|s| s.starts_with('y'))
            .cloned()
            .collect();
        assert_eq!(own, list("y3 y2 y1"));
    }

    #[test]
    fn i_mi_piace_di_youtube_sotto_la_libreria_restano_suoi() {
        let (block, old) = old_library(60, 9);
        let tail: Vec<String> = (1..=80)
            .map(|i| {
                if i % 4 == 0 {
                    format!("d{i}")
                } else {
                    format!("y{i}")
                }
            })
            .collect();
        let own: Vec<_> = tail
            .iter()
            .filter(|t| t.starts_with('d'))
            .map(|t| like(t, 10, None))
            .collect();
        let recency = [block, tail.clone()].concat();
        let likes = [old, own.clone()].concat();
        let found = origins(&recency, &likes, Some(2000 * DAY));
        assert!(own.iter().all(|l| found[&l.youtube] == Origin::Own));
        let shown = order(&recency, &with(&likes, found.clone()));
        let left: Vec<String> = shown
            .into_iter()
            .filter(|s| s.starts_with(['y', 'd']))
            .collect();
        assert_eq!(left, tail);
        // Chi usava Spotify vede per data anche quelli vecchi, e in fondo quelli senza data.
        let shown = order(
            &recency,
            &Known {
                spotify_in_use: true,
                ..with(&likes, found)
            },
        );
        assert!(shown.last().unwrap().starts_with('y'));
    }

    #[test]
    fn piccole_regole() {
        assert!(spotify_was_in_use(&[100 * DAY, 991 * DAY], 1000 * DAY));
        assert!(!spotify_was_in_use(&[800 * DAY, 1200 * DAY], 1000 * DAY));
        assert!(!spotify_was_in_use(&[991 * DAY], 0));
        let copy = |id: &str| id.starts_with('c');
        let run: Vec<String> = (1..=12).map(|i| format!("c{i}")).collect();
        assert_eq!(
            library_end(&[list("y1"), run, list("y2 c20 y3")].concat(), copy),
            Some(12)
        );
        assert_eq!(library_end(&list("y1 c1 y2 c2 y3"), copy), Some(3));
        assert_eq!(library_end(&list("y1 y2"), copy), None);
        // Una libreria piccola si riconosce dalle copie fatte da qui.
        let copied: HashSet<String> = list("c1 c2 c3").into_iter().collect();
        let dated = list("c1 c2 c3 d1").into_iter().collect();
        let unknown = [like("d1", 5, Some(900))];
        let found = resolve_origins(
            &list("c3 c2 c1 y1 d1"),
            &unknown,
            &dated,
            &copied,
            Some(905 * DAY),
        );
        assert_eq!(found["d1"], Origin::Own);
    }
}
