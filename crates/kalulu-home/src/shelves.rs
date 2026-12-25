//! Le righe della home nell'ordine di Meld, senza ripetere due volte la stessa cosa.

use kalulu_lang::tr;
use crate::policy::*;
use kalulu_youtube::pages::{Chip, Item, Section, Song};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const MIN_KEEP_LISTENING: usize = 5;

/// I nomi delle righe, nella lingua di chi ascolta: YouTube li manda già tradotti e servono per riconoscerli.
#[derive(Debug, Clone, PartialEq)]
pub struct Titles {
    pub speed_dial: String,
    pub keep_listening: String,
    pub quick_picks: String,
    pub forgotten_favorites: String,
    pub new_releases: String,
    pub charts: String,
    pub album_charts: String,
    pub editorial_playlists: String,
    pub recap_playlists: String,
    pub podcasts: String,
    pub moods: String,
    pub similar_to: String,
}

impl Titles {
    pub fn current() -> Self {
        Self {
            speed_dial: tr("Quick access").into(),
            keep_listening: tr("Keep listening").into(),
            quick_picks: tr("Quick picks").into(),
            forgotten_favorites: tr("Forgotten favorites").into(),
            new_releases: tr("New releases").into(),
            charts: tr("Most watched music videos").into(),
            album_charts: tr("Albums").into(),
            editorial_playlists: tr("Featured playlists").into(),
            recap_playlists: tr("Recap playlists").into(),
            podcasts: tr("Podcasts for you").into(),
            moods: tr("Moods and genres").into(),
            similar_to: tr("Similar to").into(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Style {
    SpeedDial,
    #[default]
    Carousel,
    SongGrid,
    SongList,
    AlbumCarousel,
    Similar,
    Moods,
}

/// Il tasto accanto al titolo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Action {
    #[default]
    None,
    /// Apre `browse_id`.
    Browse,
    /// Mostra tutta la riga, che c'è solo qui.
    Local,
    PlayAll,
    Shuffle,
    Library,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shelf {
    pub key: String,
    /// Il nome con cui si accende e si spegne nelle impostazioni.
    pub visibility: String,
    pub title: String,
    /// La scritta piccola sopra al titolo.
    pub label: Option<String>,
    pub items: Vec<Item>,
    pub style: Style,
    pub action: Action,
    pub rows: u32,
    pub compact: bool,
    pub browse_id: Option<String>,
    pub params: Option<String>,
    /// Per caricare altri elementi della riga.
    pub next: Option<String>,
    pub personal: bool,
    pub thumbnail: Option<String>,
    /// L'artista di "Simile a".
    pub header: Option<String>,
    pub artist_id: Option<String>,
    /// Da mostrare sopra alla riga: comincia un altro filtro.
    pub chip: Option<String>,
    /// Elementi da non far tornare quando si carica il resto della riga.
    pub excluded: HashSet<String>,
}

/// Quali righe si vogliono vedere. Quelle che non ci sono si vedono.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Visibility(pub HashMap<String, bool>);

impl Visibility {
    /// Il titolo vale per le impostazioni di Meld più vecchie, che usavano quello.
    pub fn shows(&self, key: &str, title: &str) -> bool {
        self.0
            .get(key)
            .or_else(|| self.0.get(title))
            .copied()
            .unwrap_or(true)
    }

    fn shows_section(&self, section: &Section) -> bool {
        let title = section.title.as_deref().unwrap_or_default();
        self.0
            .get(&legacy_visibility(section))
            .copied()
            .map_or_else(
                || self.shows(&visibility(section), title),
                |old| self.0.get(&visibility(section)).copied().unwrap_or(old),
            )
    }
}

fn visibility_base(section: &Section) -> &str {
    let title = section.title.as_deref().unwrap_or_default();
    section
        .browse_id
        .as_deref()
        .or(section.title_browse_id.as_deref())
        .unwrap_or(title)
}

pub fn visibility(section: &Section) -> String {
    format!(
        "section:{}:{}",
        visibility_base(section),
        section.title.as_deref().unwrap_or_default()
    )
}

fn legacy_visibility(section: &Section) -> String {
    format!(
        "section:{}:{}",
        visibility_base(section),
        section.params.as_deref().unwrap_or_default()
    )
}

/// Le righe aggiunte in fondo da un altro filtro della home.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChipFeed {
    pub chip: Chip,
    pub sections: Vec<Section>,
    pub next: Option<String>,
    pub used: HashSet<String>,
}

/// Quello che si sa per comporre la home.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Content {
    /// Le righe di YouTube, già unite.
    pub sections: Vec<Section>,
    pub speed_dial: Vec<Item>,
    pub pinned: HashSet<String>,
    pub quick_picks: Vec<Song>,
    pub keep_listening: Vec<Song>,
    pub forgotten_favorites: Vec<Song>,
    pub editorial_playlists: Vec<Item>,
    /// Playlist proprie, senza `VL`.
    pub own_playlists: HashSet<String>,
    pub chip_feeds: Vec<ChipFeed>,
}

fn lower(text: &str) -> String {
    text.trim().to_lowercase()
}

impl Content {
    fn items_of(&self, prefix: &str, wanted: impl Fn(&Item) -> bool) -> Vec<Item> {
        let rows = self.sections.iter().filter(|s| from(s, prefix));
        rows.flat_map(|s| &s.items)
            .filter(|i| wanted(i))
            .cloned()
            .collect()
    }

    fn songs_as_items(songs: &[Song]) -> Vec<Item> {
        songs.iter().cloned().map(Item::Song).collect()
    }

    /// Le righe con un posto fisso, nell'ordine in cui si riempiono.
    fn fixed(&self, titles: &Titles) -> Vec<Shelf> {
        let album = |i: &Item| matches!(i, Item::Album(_));
        let playlist = |i: &Item| matches!(i, Item::Playlist(_));
        let shelf =
            |key: &str, title: &str, style, action, rows, browse: Option<&str>, items| Shelf {
                key: key.into(),
                visibility: key.into(),
                title: title.into(),
                style,
                action,
                rows,
                browse_id: browse.map(Into::into),
                items,
                ..Default::default()
            };
        let new_albums = self.sections.iter().filter(|s| {
            from(s, "FEmusic_new_releases")
                && !s
                    .browse_id
                    .as_ref()
                    .is_some_and(|id| id.ends_with("_videos"))
        });
        let new_albums = new_albums
            .flat_map(|s| &s.items)
            .filter(|i| album(i))
            .cloned()
            .collect();
        let mut keep = Self::songs_as_items(&self.keep_listening);
        let rest = uncategorized(&self.sections);
        keep.extend(
            rest.iter()
                .filter(|s| from(s, "FEmusic_listen_again"))
                .flat_map(|s| s.items.clone()),
        );
        let again = self.sections.iter().find(|s| {
            from(s, "FEmusic_listen_again") && s.items.iter().any(|i| matches!(i, Item::Song(_)))
        });
        let mut keep_listening = shelf(
            "keep_listening",
            &titles.keep_listening,
            Style::Carousel,
            if again.is_some() {
                Action::Browse
            } else {
                Action::Local
            },
            1,
            again.and_then(|s| s.browse_id.as_deref()),
            keep,
        );
        keep_listening.params = again.and_then(|s| s.params.clone());
        let mut all = vec![
            keep_listening,
            shelf(
                "quick_picks",
                &titles.quick_picks,
                Style::SongGrid,
                Action::PlayAll,
                4,
                None,
                Self::songs_as_items(&self.quick_picks),
            ),
            shelf(
                "forgotten_favorites",
                &titles.forgotten_favorites,
                Style::Carousel,
                Action::Shuffle,
                1,
                Some("FEmusic_forgotten_favorites"),
                Self::songs_as_items(&self.forgotten_favorites),
            ),
            shelf(
                "new_releases",
                &titles.new_releases,
                Style::Carousel,
                Action::Browse,
                1,
                Some("FEmusic_new_releases"),
                new_albums,
            ),
            shelf(
                "trending",
                &titles.charts,
                Style::Carousel,
                Action::None,
                1,
                Some("FEmusic_charts"),
                self.items_of("FEmusic_charts", |i| matches!(i, Item::Song(_))),
            ),
            shelf(
                "album_charts",
                &titles.album_charts,
                Style::AlbumCarousel,
                Action::None,
                1,
                Some("FEmusic_charts"),
                self.items_of("FEmusic_charts", album),
            ),
        ];
        for (i, section) in self
            .sections
            .iter()
            .filter(|s| from(s, "FEmusic_similar"))
            .enumerate()
        {
            let name = section.title.as_deref().unwrap_or_default();
            let artist = section.title_browse_id.as_deref().unwrap_or_default();
            all.push(Shelf {
                key: format!("similar_{artist}_{i}"),
                visibility: format!("similar_{artist}"),
                title: format!("{} {name}", titles.similar_to),
                label: Some(
                    section
                        .subtitle
                        .clone()
                        .unwrap_or(titles.similar_to.clone()),
                ),
                items: section.items.clone(),
                style: Style::Similar,
                action: Action::Browse,
                rows: 1,
                browse_id: section.browse_id.clone(),
                params: section.params.clone(),
                thumbnail: section.thumbnail.clone(),
                header: Some(name.into()),
                artist_id: artist.starts_with("UC").then(|| artist.into()),
                ..Default::default()
            });
        }
        all.push(shelf(
            "community_playlists",
            &titles.editorial_playlists,
            Style::Carousel,
            Action::Browse,
            1,
            Some("FEmusic_community"),
            self.editorial_playlists.clone(),
        ));
        all.push(shelf(
            "recap_playlists",
            &titles.recap_playlists,
            Style::Carousel,
            Action::None,
            1,
            Some("FEmusic_listening_review"),
            self.items_of("FEmusic_listening_review", playlist),
        ));
        all.push(shelf(
            "podcasts",
            &titles.podcasts,
            Style::SongGrid,
            Action::Browse,
            2,
            Some("FEmusic_immersive"),
            self.items_of("FEmusic_immersive", |i| matches!(i, Item::Podcast(_))),
        ));
        all
    }

    /// Elementi delle righe spente: non devono rispuntare nell'accesso rapido.
    pub fn switched_off(&self, titles: &Titles, shown: &Visibility) -> HashSet<String> {
        let rows = self
            .sections
            .iter()
            .filter(|s| s.title.is_some() && !shown.shows_section(s));
        let fixed = self.fixed(titles);
        let named = [
            "keep_listening",
            "quick_picks",
            "forgotten_favorites",
            "new_releases",
            "trending",
            "album_charts",
            "community_playlists",
        ];
        let fixed = fixed
            .iter()
            .filter(|s| named.contains(&s.key.as_str()) && !shown.shows(&s.visibility, &s.title));
        rows.flat_map(|s| &s.items)
            .chain(fixed.flat_map(|s| &s.items))
            .map(key)
            .collect()
    }

    /// Le righe da mostrare. Con `shown` a `None` ci sono anche quelle spente, per le impostazioni.
    pub fn shelves(&self, titles: &Titles, shown: Option<&Visibility>) -> Vec<Shelf> {
        let visible = |key: &str, title: &str| shown.is_none_or(|s| s.shows(key, title));
        let visible_section = |s: &Section| shown.is_none_or(|v| v.shows_section(s));
        let feeds = self.chip_feeds.iter().flat_map(|f| &f.sections);
        let shorts: HashSet<String> = self
            .sections
            .iter()
            .chain(feeds)
            .filter(|s| is_shorts(s))
            .flat_map(|s| &s.items)
            .map(key)
            .collect();
        let is_picks = |s: &Section| {
            is_quick_picks(s)
                || s.title
                    .as_ref()
                    .is_some_and(|t| lower(t) == lower(&titles.quick_picks))
        };
        let mut seen: HashSet<String> = HashSet::new();
        let mut names: HashSet<String> = HashSet::new();
        let mut all: Vec<Shelf> = Vec::new();

        if visible("speed_dial", &titles.speed_dial) {
            let off = shown
                .map(|s| self.switched_off(titles, s))
                .unwrap_or_default();
            let mine = |i: &Item| matches!(i, Item::Playlist(p) if p.editable || self.own_playlists.contains(&key(i)));
            let good =
                |i: &Item| self.pinned.contains(i.id()) || (!mine(i) && !off.contains(&key(i)));
            let items = unique(self.speed_dial.iter().filter(|i| good(i)).cloned());
            if !items.is_empty() {
                names.insert(lower(&titles.speed_dial));
                all.push(Shelf {
                    key: "speed_dial".into(),
                    visibility: "speed_dial".into(),
                    title: titles.speed_dial.clone(),
                    items,
                    style: Style::SpeedDial,
                    rows: 3,
                    ..Default::default()
                });
            }
        }

        for mut shelf in self.fixed(titles) {
            if !visible(&shelf.visibility, &shelf.title) {
                continue;
            }
            let picks = shelf.key == "quick_picks";
            shelf.items = unique(shelf.items);
            shelf
                .items
                .retain(|i| !seen.contains(&key(i)) && !(picks && shorts.contains(&key(i))));
            let least = if shelf.key == "keep_listening" {
                MIN_KEEP_LISTENING
            } else {
                1
            };
            // Quello che non basta per una riga resta libero per le altre.
            if shelf.items.len() < least || !names.insert(lower(&shelf.title)) {
                continue;
            }
            seen.extend(shelf.items.iter().map(key));
            if picks {
                shelf.excluded.clone_from(&shorts);
            }
            all.push(shelf);
        }

        let rest = uncategorized(&self.sections);
        let shown_rows = rest
            .iter()
            .filter(|s| s.title.is_some() && !from(s, "FEmusic_listen_again") && visible_section(s))
            .enumerate();
        for (i, section) in shown_rows {
            let title = lower(section.title.as_deref().unwrap_or_default());
            let same = all.iter().position(|s| {
                lower(&s.title) == title
                    && s.browse_id == section.browse_id
                    && s.params == section.params
            });
            let picks = is_picks(section) || same.is_some_and(|i| all[i].key == "quick_picks");
            let mut items = unique(section.items.iter().cloned());
            items.retain(|i| !(picks && shorts.contains(&key(i))) && seen.insert(key(i)));
            if items.is_empty() {
                continue;
            }
            let excluded = if picks {
                shorts.clone()
            } else {
                HashSet::new()
            };
            if let Some(same) = same {
                all[same].items.extend(items);
                all[same].excluded.extend(excluded);
                continue;
            }
            names.insert(title);
            let place = section
                .browse_id
                .as_deref()
                .or(section.title.as_deref())
                .unwrap_or_default();
            all.push(Shelf {
                excluded,
                ..self.shelf(section, format!("section_{place}_{i}"), items, titles)
            });
        }

        let mut moods = Vec::new();
        for item in self
            .sections
            .iter()
            .filter(|s| is_moods(s))
            .flat_map(|s| &s.items)
        {
            if matches!(item, Item::Link(_)) && !moods.contains(item) {
                moods.push(item.clone());
            }
        }
        if !moods.is_empty() && names.insert(lower(&titles.moods)) {
            all.push(Shelf {
                key: "moods".into(),
                visibility: "moods".into(),
                title: titles.moods.clone(),
                items: moods,
                style: Style::Moods,
                action: Action::Browse,
                rows: 1,
                browse_id: Some("FEmusic_moods_and_genres".into()),
                ..Default::default()
            });
        }

        let mut placed: Vec<(usize, Shelf)> =
            all.into_iter().map(|s| self.place(s, &rest)).collect();
        placed.sort_by_key(|(rank, _)| *rank);
        let mut shelves: Vec<Shelf> = placed.into_iter().map(|(_, s)| s).collect();
        shelves.retain(
            |s| match self.sections.iter().find(|x| visibility(x) == s.visibility) {
                Some(section) => visible_section(section),
                None => visible(&s.visibility, &s.title),
            },
        );

        for (feed_index, feed) in self.chip_feeds.iter().enumerate() {
            let mut first = true;
            for section in feed.sections.iter().filter(|s| visible_section(s)) {
                let picks = is_picks(section);
                let mut items = section.items.clone();
                items.retain(|i| !(picks && shorts.contains(&key(i))));
                if items.is_empty() {
                    continue;
                }
                let mut shelf = self.shelf(
                    section,
                    format!("chip_{feed_index}_{}", shelves.len()),
                    items,
                    titles,
                );
                shelf.chip = std::mem::take(&mut first).then(|| feed.chip.title.clone());
                if picks {
                    shelf.excluded.clone_from(&shorts);
                }
                if shelf.action == Action::None && shelf.browse_id.is_some() {
                    shelf.action = Action::Browse;
                }
                shelves.push(shelf);
            }
        }
        shelves
    }

    fn shelf(&self, section: &Section, key: String, items: Vec<Item>, titles: &Titles) -> Shelf {
        let title = section.title.clone().unwrap_or_default();
        let is = |name: &str| lower(&title) == lower(name);
        let similar_name = lower(&title).starts_with(&format!("{} ", lower(&titles.similar_to)));
        let similar = from(section, "FEmusic_similar") || similar_name;
        let forgotten = is(&titles.forgotten_favorites);
        let shuffled = is(&titles.quick_picks) || forgotten;
        let several = section.rows.is_some_and(|r| r > 1);
        let style = if from(section, "FEmusic_forgotten_favorites") || forgotten {
            Style::Carousel
        } else if shuffled || several || section.is_grid {
            Style::SongGrid
        } else if similar {
            Style::Similar
        } else if section.is_list {
            Style::SongList
        } else {
            Style::Carousel
        };
        let library = is_library(section, &self.own_playlists);
        let opens = [
            &titles.keep_listening,
            &titles.new_releases,
            &titles.podcasts,
            &titles.moods,
            &titles.editorial_playlists,
        ];
        let action =
            if library && section.browse_id.is_some() && section.items.iter().any(Item::is_podcast)
            {
                Action::Browse
            } else if library {
                Action::Library
            } else if is_quick_picks(section) || is(&titles.quick_picks) {
                Action::PlayAll
            } else if forgotten {
                Action::Shuffle
            } else if opens.into_iter().any(|t| is(t)) || similar_name {
                Action::Browse
            } else {
                Action::None
            };
        let header = similar.then(|| {
            let skipped = if similar_name {
                titles.similar_to.chars().count() + 1
            } else {
                0
            };
            title.chars().skip(skipped).collect()
        });
        Shelf {
            key,
            visibility: visibility(section),
            label: section
                .subtitle
                .clone()
                .or_else(|| similar.then(|| titles.similar_to.clone())),
            items,
            style,
            action,
            rows: section.rows.unwrap_or(if shuffled { 4 } else { 1 }),
            compact: section.is_grid,
            browse_id: section.browse_id.clone(),
            params: section.params.clone(),
            next: section.next.clone(),
            personal: section.personal,
            thumbnail: section.thumbnail.clone(),
            header,
            artist_id: section
                .title_browse_id
                .clone()
                .filter(|id| id.starts_with("UC")),
            title,
            ..Default::default()
        }
    }

    /// Rimette la riga dove l'aveva messa YouTube, con il suo titolo.
    fn place(&self, mut shelf: Shelf, rest: &[Section]) -> (usize, Shelf) {
        let last = self.sections.len();
        match shelf.style {
            Style::SpeedDial => return (0, shelf),
            Style::Moods => return (last + 2, shelf),
            _ => {}
        }
        let Some(at) = self.source_of(&shelf, rest) else {
            return (last + 1, shelf);
        };
        let source = &self.sections[at];
        shelf.title = source.title.clone().unwrap_or(shelf.title);
        shelf.rows = source.rows.unwrap_or(shelf.rows);
        shelf.compact = source.is_grid;
        shelf.label = source.subtitle.clone().or(shelf.label);
        shelf.thumbnail = source.thumbnail.clone().or(shelf.thumbnail);
        shelf.artist_id = source
            .title_browse_id
            .clone()
            .filter(|id| id.starts_with("UC"))
            .or(shelf.artist_id);
        if shelf.action == Action::None && source.browse_id.is_some() {
            shelf.action = Action::Browse;
        }
        shelf.browse_id = source.browse_id.clone().or(shelf.browse_id);
        shelf.params = source.params.clone().or(shelf.params);
        shelf.next.clone_from(&source.next);
        shelf.personal = source.personal;
        (at + 1, shelf)
    }

    /// La riga di YouTube da cui viene questa, solo se non ci sono dubbi.
    fn source_of(&self, shelf: &Shelf, rest: &[Section]) -> Option<usize> {
        let title = Some(shelf.title.as_str());
        let mine: HashSet<String> = shelf.items.iter().map(key).collect();
        let theirs = |s: &Section| -> HashSet<String> { s.items.iter().map(key).collect() };
        let named = |s: &Section| s.title.is_some();
        if shelf.key == "quick_picks" {
            let holds = |s: &Section| named(s) && mine.is_subset(&theirs(s));
            let same_title = self
                .sections
                .iter()
                .position(|s| s.title.as_deref() == title && holds(s));
            return same_title.or_else(|| {
                self.sections
                    .iter()
                    .position(|s| is_quick_picks(s) && holds(s))
            });
        }
        fn only<'a>(mut found: impl Iterator<Item = &'a usize>) -> Option<usize> {
            found.next().filter(|_| found.next().is_none()).copied()
        }
        let mut exact = rest.iter().filter(|s| {
            s.title.as_deref() == title
                && s.browse_id == shelf.browse_id
                && s.params == shelf.params
                && (s.subtitle == shelf.label
                    || shelf.style == Style::Similar && s.subtitle.is_none())
                && mine.is_subset(&theirs(s))
        });
        if let (Some(section), None) = (exact.next(), exact.next()) {
            let same = |s: &Section| {
                (&s.title, &s.browse_id, &s.params, &s.subtitle)
                    == (
                        &section.title,
                        &section.browse_id,
                        &section.params,
                        &section.subtitle,
                    )
            };
            return self.sections.iter().position(same);
        }
        let near: Vec<usize> = (0..self.sections.len())
            .filter(|i| named(&self.sections[*i]) && !mine.is_disjoint(&theirs(&self.sections[*i])))
            .collect();
        let params = |s: &Section| shelf.params.is_none() || s.params == shelf.params;
        let by_page = only(near.iter().filter(|i| {
            let s = &self.sections[**i];
            shelf.browse_id.is_some() && s.browse_id == shelf.browse_id && params(s)
        }));
        by_page.or_else(|| {
            only(near.iter().filter(|i| {
                let s = &self.sections[**i];
                s.title.as_deref() == title
                    && (shelf.label.is_none() || s.subtitle == shelf.label)
                    && params(s)
            }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album, ids, link, playlist, songs};

    fn section(title: &str, browse: &str, items: Vec<Item>) -> Section {
        let some = |s: &str| Some(s.to_string()).filter(|s| !s.is_empty());
        Section {
            title: some(title),
            browse_id: some(browse),
            items,
            ..Default::default()
        }
    }

    fn as_songs(text: &str) -> Vec<Song> {
        songs(text)
            .into_iter()
            .filter_map(|i| i.song().cloned())
            .collect()
    }

    fn show(shelves: &[Shelf]) -> Vec<String> {
        shelves
            .iter()
            .map(|s| format!("{}: {}", s.key, ids(&s.items)))
            .collect()
    }

    #[test]
    fn ogni_cosa_una_volta_sola_e_nell_ordine_di_youtube() {
        let titles = Titles::current();
        let sections = vec![
            section(
                "Nuovi album",
                "FEmusic_new_releases",
                vec![album("n1"), album("n2")],
            ),
            section(
                "Mix per te",
                "",
                vec![playlist("RD1", false), playlist("RD2", false)],
            ),
            section(
                "Umori",
                "FEmusic_moods_and_genres",
                vec![link("rock"), link("pop")],
            ),
            section("Ascoltati in Shorts", "", songs("s1 s2")),
            section("Subito", "FEmusic_quickpicks", songs("q1 q2 k1")),
        ];
        let content = Content {
            sections,
            speed_dial: songs("k1 d1"),
            quick_picks: as_songs("q1 q2 k1 s1"),
            keep_listening: as_songs("k1 k2 k3 k4 k5"),
            forgotten_favorites: as_songs("f1 q1"),
            ..Default::default()
        };
        let shelves = content.shelves(&titles, Some(&Visibility::default()));
        assert_eq!(
            show(&shelves),
            [
                "speed_dial: k1 d1",
                "new_releases: n1 n2",
                "section_Mix per te_0: RD1 RD2",
                "section_Ascoltati in Shorts_1: s1 s2",
                "quick_picks: q1 q2",
                "keep_listening: k1 k2 k3 k4 k5",
                "forgotten_favorites: f1",
                "moods: rock pop",
            ]
        );
        assert_eq!(
            (shelves[1].title.as_str(), shelves[4].title.as_str()),
            ("Nuovi album", "Subito")
        );
        assert_eq!(
            (shelves[4].action, shelves[5].action),
            (Action::PlayAll, Action::Local)
        );
    }

    #[test]
    fn pochi_ascolti_non_fanno_una_riga() {
        let content = Content {
            keep_listening: as_songs("a b c"),
            quick_picks: as_songs("a d"),
            ..Default::default()
        };
        assert_eq!(
            show(&content.shelves(&Titles::current(), None)),
            ["quick_picks: a d"]
        );
    }

    #[test]
    fn le_righe_spente_spariscono_anche_dall_accesso_rapido() {
        let mix = section("Mix", "FEmusic_mix", songs("m1 m2"));
        let content = Content {
            speed_dial: songs("m1 f1 d1 p1"),
            pinned: HashSet::from(["f1".into()]),
            forgotten_favorites: as_songs("f1 f2 p1"),
            sections: vec![mix.clone()],
            ..Default::default()
        };
        let mut shown = Visibility::default();
        shown.0.insert(visibility(&mix), false);
        shown.0.insert("forgotten_favorites".into(), false);
        let titles = Titles::current();
        assert_eq!(
            show(&content.shelves(&titles, Some(&shown))),
            ["speed_dial: f1 d1"]
        );
        assert_eq!(content.shelves(&titles, None).len(), 3);
        // Anche le chiavi vecchie di Meld valgono.
        let old = Visibility(HashMap::from([("Mix".to_string(), false)]));
        assert_eq!(show(&content.shelves(&titles, Some(&old))).len(), 2);
    }

    #[test]
    fn simili_e_filtri_in_fondo() {
        let mut similar = section("Muse", "FEmusic_similar_x", songs("a b"));
        similar.title_browse_id = Some("UCmuse".into());
        let feed = ChipFeed {
            chip: Chip {
                title: "Energia".into(),
                ..Default::default()
            },
            sections: vec![
                section("Earlier", "", songs("a")),
                section("Seconda", "FEx", songs("z")),
            ],
            ..Default::default()
        };
        let content = Content {
            sections: vec![similar],
            chip_feeds: vec![feed],
            ..Default::default()
        };
        let shelves = content.shelves(&Titles::current(), None);
        assert_eq!(
            (shelves[0].style, shelves[0].header.as_deref()),
            (Style::Similar, Some("Muse"))
        );
        assert_eq!(shelves[0].artist_id.as_deref(), Some("UCmuse"));
        assert_eq!(
            (shelves[1].chip.as_deref(), shelves[2].chip.as_deref()),
            (Some("Energia"), None)
        );
        assert_eq!(
            (ids(&shelves[1].items).as_str(), shelves[2].action),
            ("a", Action::Browse)
        );
    }

    #[test]
    fn unisce_le_righe_che_portano_nello_stesso_posto() {
        let none = HashSet::new();
        let rows = merge(
            vec![
                section("Uno", "FEa", songs("a b")),
                section("La mia libreria", "FEmusic_library_x", vec![album("l1")]),
                section("Uno di nuovo", "FEa", songs("b c")),
                section("Piaciuti", "FEmusic_liked_x", vec![album("l2")]),
                section(" uno ", "", songs("d")),
                section("Uno", "FEb", songs("e")),
                section("Vuota", "", vec![]),
            ],
            &none,
        );
        let show: Vec<String> = rows.iter().map(|r| ids(&r.items)).collect();
        assert_eq!(show, ["a b c d", "l1 l2", "e"]);
    }

    #[test]
    fn riconosce_shorts() {
        let named = |title: &str| is_shorts(&section(title, "", songs("a")));
        assert!(named("Heard in Shorts") && named("ショート動画") && named("Shorts"));
        assert!(!named("Shortshorts") && !named("Short songs") && !named("Boxershorts"));
        assert!(!is_shorts(&section(
            "Shorts",
            "FEmusic_similar",
            songs("a")
        )));
    }
}
