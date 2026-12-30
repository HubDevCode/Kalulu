//! La libreria: filtri, ordini e viste di Meld. Playlist, album, artisti e podcast di qui, più quelli di Spotify.

use kalulu_lang::tr;
use super::covered::special;
use super::*;
use kalulu_data::{PlayValues, Playlist};
use kalulu_home::library::{Cell as Spot, Rank, cells, in_manual_order, move_cell, ordered};
use kalulu_spotify::Source;

/// Come si ordina, con i nomi di Meld nelle impostazioni.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum By {
    Downloaded,
    Added,
    Name,
    Updated,
    Artist,
    Year,
    Count,
    Length,
    PlayTime,
    Manual,
    MostPlayed,
    LastUsed,
    LastPlayed,
}

const ALL: [By; 13] = [
    By::Downloaded, By::Added, By::Name, By::Updated, By::Artist, By::Year, By::Count, By::Length, By::PlayTime, By::Manual, By::MostPlayed,
    By::LastUsed, By::LastPlayed,
];

/// Quando è partita da qui l'ultima volta ogni lista di Spotify: la chiave è `Source` come testo.
const HEARD_LISTS: &str = "spotify-liste-ascoltate";

/// I filtri come li conta la pagina.
const PLAYLISTS: i32 = 0;
const ARTISTS: i32 = 1;
const ALBUMS: i32 = 2;
const PODCASTS: i32 = 3;
const KEPT: i32 = 4;
const LOVED: i32 = 5;
const TRACKS: i32 = 6;
/// Solo ciò che viene da Spotify.
const SPOTIFY: i32 = 7;

/// Con questi filtri si vedono i brani invece delle raccolte.
fn of_songs(filter: i32) -> bool {
    (KEPT..=TRACKS).contains(&filter)
}

impl By {
    fn title(self) -> &'static str {
        match self {
            By::Downloaded => tr("Date downloaded"),
            By::Added => tr("Recently added"),
            By::Name => tr("Name"),
            By::Updated => tr("Last updated"),
            By::Artist => tr("Artist"),
            By::Year => tr("Year"),
            By::Count => tr("Number of songs"),
            By::Length => tr("Duration"),
            By::PlayTime => tr("Time played"),
            By::Manual => tr("Manual order"),
            By::MostPlayed => tr("Most played"),
            By::LastUsed => tr("Last used"),
            By::LastPlayed => tr("Recently played"),
        }
    }

    fn fits(self, filter: i32) -> bool {
        let filter = if filter == SPOTIFY { PLAYLISTS } else { filter };
        match self {
            By::Downloaded => filter >= KEPT,
            By::Length => filter == ALBUMS || filter == KEPT,
            By::Artist | By::Year => filter == ALBUMS,
            By::Count => (-1..=ALBUMS).contains(&filter),
            By::PlayTime => (-1..=ALBUMS).contains(&filter) || filter == TRACKS,
            By::MostPlayed => filter == TRACKS || filter == LOVED,
            By::LastUsed => filter == LOVED,
            By::LastPlayed => filter == ALBUMS || filter == PLAYLISTS,
            // I brani non si spostano a mano.
            By::Manual => filter < KEPT,
            By::Added | By::Name | By::Updated => true,
        }
    }

    /// Le date e gli ascolti partono dai più alti.
    fn ascending(self) -> bool {
        !matches!(self, By::Added | By::Updated | By::Downloaded | By::MostPlayed | By::LastUsed | By::LastPlayed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Sorting {
    by: By,
    up: bool,
}

impl Default for Sorting {
    fn default() -> Self {
        Self { by: By::Added, up: false }
    }
}

/// Le scelte che restano da una volta all'altra.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct View {
    grid: bool,
    from_songs: bool,
    sorts: HashMap<i32, Sorting>,
    /// Ciò che non si vuole vedere qui.
    pub hidden: HashSet<String>,
    /// Le copertine scelte da chi usa l'app: codice della raccolta e file.
    pub covers: HashMap<String, String>,
}

/// Un elemento della libreria e ciò che serve per metterlo in ordine.
#[derive(Clone, Default)]
struct Own {
    item: Option<Found>,
    added: i64,
    updated: i64,
    count: Option<i64>,
    length: Option<i64>,
    heard: Option<i64>,
    last: Option<i64>,
}

#[derive(Default)]
pub(super) struct Shelves {
    /// Le raccolte che si fanno da sole, sempre in cima.
    fixed: Vec<Found>,
    own: Vec<Own>,
    from_songs: Vec<Own>,
    cards: Vec<Card>,
    /// L'ultimo ascolto da qui delle liste di Spotify.
    heard: HashMap<String, i64>,
    songs: Vec<(StoredSong, PlayValues)>,
    ready: bool,
}

/// Il dato con cui si mette in ordine una cosa di qui.
fn rank(o: &Own, by: By) -> Option<Rank> {
    let album = if let Some(Found::Album(a)) = &o.item { Some(a) } else { None };
    let text = |t: &str| Rank::Text(t.to_lowercase());
    match by {
        By::Name => o.item.as_ref().map(|i| text(i.title())),
        By::Updated => Some(Rank::Number(o.updated)),
        By::Artist => album?.artists.first().map(|a| text(&a.name)),
        By::Year => album?.year.as_ref()?.parse().ok().map(Rank::Number),
        By::Count => o.count.map(Rank::Number),
        By::Length => o.length.map(Rank::Number),
        By::PlayTime => o.heard.map(Rank::Number),
        By::LastPlayed => o.last.map(Rank::Number),
        _ => Some(Rank::Number(o.added)),
    }
}

/// Lo stesso per una scheda di Spotify. Durata e tempo d'ascolto non si sanno.
fn card_rank(card: &Card, by: By, heard: &HashMap<String, i64>) -> Option<Rank> {
    let text = |t: &str| Rank::Text(t.to_lowercase());
    match by {
        By::Name => Some(text(&card.name)),
        // Quando è cambiata Spotify non lo dice: resta il giorno in cui è entrata in libreria, come per gli album di qui.
        By::Added | By::Updated => card.added.map(Rank::Number),
        By::Artist => card.detail.as_deref().filter(|_| card.kind == CardKind::Album).map(text),
        By::Year => card.year.map(Rank::Number),
        // Di una cartella si sa quante playlist ha, non quanti brani.
        By::Count => card.count.filter(|_| card.kind != CardKind::Folder).map(|n| Rank::Number(n.into())),
        By::LastPlayed => {
            let here = card.source().and_then(|s| heard.get(&s.to_string()).copied());
            here.max(card.played).map(Rank::Number)
        }
        _ => None,
    }
}

fn sort_own(items: &mut [Own], sorting: Sorting) {
    ordered(items, sorting.up, |o| rank(o, sorting.by));
}

fn sort_songs(items: &mut [&(StoredSong, PlayValues)], filter: i32, sorting: Sorting) {
    let up = sorting.up;
    match sorting.by {
        By::Downloaded => ordered(items, up, |s| s.0.downloaded_at),
        By::Name => ordered(items, up, |s| Some(s.0.song.title.to_lowercase())),
        By::Length => ordered(items, up, |s| s.0.song.duration),
        By::PlayTime => ordered(items, up, |s| Some(s.0.play_ms.max(s.1.heard_ms))),
        By::MostPlayed => ordered(items, up, |s| Some(s.1.plays)),
        By::LastUsed => ordered(items, up, |s| Some(s.1.last_at).filter(|at| *at > 0)),
        _ => ordered(items, up, |s| match filter {
            KEPT => s.0.downloaded_at,
            LOVED => s.0.liked_at,
            _ => s.0.library_at.or(s.0.liked_at).or(s.0.downloaded_at),
        }),
    }
}

/// Ascolti e durata di un gruppo di brani.
fn weigh(own: &mut Own, songs: &[yt::Song], plays: &HashMap<String, PlayValues>) {
    if songs.is_empty() {
        return;
    }
    let heard = songs.iter().filter_map(|s| plays.get(&s.id));
    own.heard = Some(heard.clone().map(|p| p.heard_ms).sum());
    own.last = heard.map(|p| p.last_at).max().filter(|at| *at > 0);
    own.length = Some(songs.iter().filter_map(|s| s.duration).map(i64::from).sum());
}

/// Le raccolte da mostrare, nell'ordine di Meld.
#[derive(Clone, Default)]
struct Wanted {
    liked: bool,
    downloaded: bool,
    top: bool,
    /// Quanti brani ci sono nella cache, se la si vuole.
    cached: Option<usize>,
    uploaded: bool,
}

fn read(data: &Data, wanted: &Wanted) -> Shelves {
    let plays = data.play_values().unwrap_or_default();
    let heard = log("libreria", data.all(HEARD_LISTS)).unwrap_or_default().into_iter().collect();
    let mut shelves = Shelves { ready: true, heard, ..Default::default() };
    // Lo stesso brano può piacere ed essere scaricato: si tiene una volta.
    let mut seen = HashSet::new();
    let lists = [data.library_songs(Sort::Added), data.liked_songs(Sort::Added), data.downloaded_songs(Sort::Added)];
    for song in lists.into_iter().flat_map(|l| log("libreria", l).unwrap_or_default()) {
        // Gli episodi per dopo stanno tra i podcast.
        let set_aside = song.song.is_podcast() && song.liked_at.is_none() && song.downloaded_at.is_none();
        if !set_aside && seen.insert(song.song.id.clone()) {
            let values = plays.get(&song.song.id).copied().unwrap_or_default();
            shelves.songs.push((song, values));
        }
    }
    let many = |has: &dyn Fn(&StoredSong) -> bool| Some(shelves.songs.iter().filter(|s| has(&s.0)).count());
    let mut fixed = Vec::new();
    if wanted.liked {
        fixed.push(special(LIKED, many(&|s| s.liked_at.is_some())));
    }
    if wanted.downloaded {
        fixed.push(special(DOWNLOADED, many(&|s| s.downloaded_at.is_some())));
    }
    if wanted.top {
        fixed.push(special(TOP, Some(data.top_of_days(TOP_DAYS).unwrap_or_default().len())));
    }
    if wanted.cached.is_some() {
        fixed.push(special(covered::CACHED, wanted.cached));
    }
    if wanted.uploaded {
        fixed.push(special(covered::UPLOADED, None));
    }

    for p in data.playlists(false).unwrap_or_default() {
        let Playlist { id, name, cover, previews, song_count, created_at, updated_at, .. } = p;
        let songs: Vec<_> = data.playlist_songs(&id).unwrap_or_default().into_iter().map(|e| e.song).collect();
        let mut own = Own { added: created_at, updated: updated_at.max(created_at), count: Some(song_count.into()), ..Default::default() };
        weigh(&mut own, &songs, &plays);
        own.item = Some(Found::Playlist(yt::Playlist {
            id,
            title: name,
            thumbnail: cover.or_else(|| crate::covers::mosaic(previews)),
            subtitle: Some(count(song_count as usize)),
            ..Default::default()
        }));
        shelves.own.push(own);
    }
    let mut saved = data.saved_albums(false).unwrap_or_default();
    saved.extend(data.saved_artists(false).unwrap_or_default());
    saved.extend(data.saved_podcasts(false).unwrap_or_default());
    for s in saved {
        let mut own = Own { added: s.at, updated: s.at, ..Default::default() };
        own.item = Some(match s.item {
            SavedItem::Album(a) => {
                let songs = data.album_songs(&a.id).unwrap_or_default();
                weigh(&mut own, &songs, &plays);
                own.count = a.song_count.map(i64::from).or(Some(songs.len() as i64).filter(|n| *n > 0));
                Found::Album(a)
            }
            SavedItem::Artist(a) => {
                let songs: Vec<_> =
                    shelves.songs.iter().map(|s| &s.0.song).filter(|s| s.artists.iter().any(|b| b.id.as_ref() == Some(&a.id))).cloned().collect();
                weigh(&mut own, &songs, &plays);
                own.count = Some(songs.len() as i64);
                Found::Artist(a)
            }
            SavedItem::Podcast(p) => Found::Podcast(p),
        });
        shelves.own.push(own);
    }

    // Gli album dei brani che si hanno, anche se non salvati.
    let mut albums: Vec<(yt::Album, Vec<yt::Song>, i64)> = Vec::new();
    let mut places: HashMap<String, usize> = HashMap::new();
    for (s, _) in &shelves.songs {
        let Some(album) = &s.song.album else { continue };
        let Some(id) = &album.id else { continue };
        let at = s.library_at.or(s.liked_at).or(s.downloaded_at).unwrap_or(0);
        let place = *places.entry(id.clone()).or_insert_with(|| {
            let found = yt::Album {
                id: id.clone(),
                title: album.name.clone(),
                thumbnail: s.song.thumbnail.clone(),
                artists: s.song.artists.iter().take(1).cloned().collect(),
                ..Default::default()
            };
            albums.push((found, Vec::new(), at));
            albums.len() - 1
        });
        albums[place].1.push(s.song.clone());
        albums[place].2 = albums[place].2.max(at);
    }
    shelves.from_songs = albums
        .into_iter()
        .map(|(album, songs, at)| {
            let mut own = Own { added: at, updated: at, count: Some(songs.len() as i64), ..Default::default() };
            weigh(&mut own, &songs, &plays);
            own.item = Some(Found::Album(album));
            own
        })
        .collect();
    shelves.fixed = fixed;
    shelves
}

pub(super) fn connect(app: &App) {
    let library = app.global::<Library>();
    library.on_changed(|| {
        with(|e| {
            e.ui(|app| {
                let page = app.global::<Library>();
                let view = &mut e.saved.borrow_mut().library;
                (view.grid, view.from_songs) = (page.get_grid(), page.get_from_songs());
            });
            e.save_settings();
            e.show_cells();
        })
    });
    library.on_sort_by(|at| {
        with(|e| {
            let filter = e.library_filter();
            let Some(by) = ALL.into_iter().filter(|b| b.fits(filter)).nth(at.max(0) as usize) else { return };
            e.saved.borrow_mut().library.sorts.insert(filter, Sorting { by, up: by.ascending() });
            e.save_settings();
            e.show_cells();
        })
    });
    library.on_flip(|| {
        with(|e| {
            let filter = e.library_filter();
            let sorting = e.library_sorting(filter);
            e.saved.borrow_mut().library.sorts.insert(filter, Sorting { up: !sorting.up, ..sorting });
            e.save_settings();
            e.show_cells();
        })
    });
    library.on_move(|from, to| with(|e| e.move_cell(from.max(0) as usize, to.max(0) as usize)));
    library.on_play(|at| {
        with(|e| {
            let songs = e.shown_songs();
            e.deck.play(songs, at.max(0) as usize, None);
        })
    });
    library.on_create(|name| {
        with(|e| {
            if !name.trim().is_empty() {
                e.create_playlist(name.trim().to_owned(), Vec::new());
            }
        })
    });
}

impl Engine {
    pub(super) fn load_library(&self) {
        let (data, spotify) = (self.data.clone(), self.spotify.is_logged_in().then(|| self.reader.library.clone()));
        let shown = {
            let c = &self.saved.borrow().choices;
            let cached = c.show_cached.then(|| self.online.cache.ids().len());
            Wanted { liked: c.show_liked, downloaded: c.show_downloaded, top: c.show_top, cached, uploaded: c.show_uploaded }
        };
        self.again.reading.set(self.again.reading.get() + 1);
        work(
            move || {
                let shelves = read(&data, &shown);
                // Spotify ci può mettere un po': intanto si vede il resto.
                if let Some(library) = spotify {
                    let own = read(&data, &shown);
                    on_screen(move |e| {
                        let cards = std::mem::take(&mut e.shelves.borrow_mut().cards);
                        e.shelves.replace(Shelves { cards, ..own });
                        e.show_cells();
                    });
                    let cards = kalulu_home::library::cards(
                        Some(Card { kind: CardKind::Liked, ..Default::default() }),
                        library.playlists(None).load_all().unwrap_or_default().iter().map(Card::from),
                        library.albums().load_all().unwrap_or_default().iter().map(Card::from),
                        library.artists().load_all().unwrap_or_default().iter().map(Card::from),
                        "",
                    );
                    return Shelves { cards, ..shelves };
                }
                shelves
            },
            |e, mut shelves| {
                e.again.reading.set(e.again.reading.get().saturating_sub(1));
                // Intanto può essere stato spento.
                if !e.spotify.is_logged_in() {
                    shelves.cards.clear();
                }
                e.shelves.replace(shelves);
                e.show_cells();
                e.show_podcasts();
            },
        );
    }

    fn library_filter(&self) -> i32 {
        self.app.upgrade().map_or(-1, |app| app.global::<Library>().get_filter())
    }

    fn library_query(&self) -> String {
        self.app.upgrade().map_or(String::new(), |app| app.global::<Library>().get_query().trim().to_lowercase())
    }

    fn library_sorting(&self, filter: i32) -> Sorting {
        self.saved.borrow().library.sorts.get(&filter).copied().filter(|s| s.by.fits(filter)).unwrap_or_default()
    }

    /// I brani del filtro scelto, nell'ordine in cui si vedono.
    fn shown_songs(&self) -> Vec<yt::Song> {
        let (filter, query) = (self.library_filter(), self.library_query());
        let shelves = self.shelves.borrow();
        let has = |s: &yt::Song| query.is_empty() || s.title.to_lowercase().contains(&query) || s.artists.iter().any(|a| a.name.to_lowercase().contains(&query));
        let mut songs: Vec<_> = shelves
            .songs
            .iter()
            .filter(|s| match filter {
                KEPT => s.0.downloaded_at.is_some(),
                LOVED => s.0.liked_at.is_some(),
                _ => true,
            })
            .filter(|s| has(&s.0.song))
            .collect();
        sort_songs(&mut songs, filter, self.library_sorting(filter));
        songs.into_iter().map(|s| s.0.song.clone()).collect()
    }

    /// Quante raccolte fisse ci sono in cima, e tutte le caselle.
    fn shown_cells(&self) -> (usize, Vec<Spot>) {
        let (filter, query) = (self.library_filter(), self.library_query());
        let sorting = self.library_sorting(filter);
        let saved = self.saved.borrow();
        let shelves = self.shelves.borrow();
        let has = |name: &str| query.is_empty() || name.to_lowercase().contains(&query);
        let seen = |cell: &Spot| !saved.library.hidden.contains(&cell.key());
        let fixed: Vec<Spot> = shelves
            .fixed
            .iter()
            .filter(|_| filter <= PLAYLISTS)
            .cloned()
            .chain([covered::NEW_EPISODES, covered::LATER].into_iter().filter(|_| filter == PODCASTS).map(|id| special(id, None)))
            .filter(|f| has(f.title()))
            .map(Spot::Own)
            .filter(seen)
            .collect();
        let source = if filter == ALBUMS && saved.library.from_songs { &shelves.from_songs } else { &shelves.own };
        let mut own: Vec<Own> = source
            .iter()
            .filter(|o| o.item.as_ref().is_some_and(|i| has(i.title())))
            .filter(|o| match (filter, &o.item) {
                (PLAYLISTS, i) => matches!(i, Some(Found::Playlist(_))),
                (ARTISTS, i) => matches!(i, Some(Found::Artist(_))),
                (ALBUMS, i) => matches!(i, Some(Found::Album(_))),
                (PODCASTS, i) => matches!(i, Some(Found::Podcast(_))),
                (SPOTIFY, _) => false,
                _ => true,
            })
            .cloned()
            .collect();
        // Spotify può stare solo col suo filtro.
        let apart = !saved.choices.spotify_in_library && filter != SPOTIFY;
        let cards = shelves.cards.iter().filter(|c| match filter {
            _ if apart => false,
            PLAYLISTS => !matches!(c.kind, CardKind::Album | CardKind::Artist),
            ARTISTS => c.kind == CardKind::Artist,
            ALBUMS => c.kind == CardKind::Album && !saved.library.from_songs,
            PODCASTS => false,
            _ => true,
        });
        let cards = cards.filter(|c| has(&c.name)).cloned();
        let mut rest = if sorting.by == By::Manual {
            // Chi non è mai stato spostato: prima Spotify, poi le cose di qui.
            sort_own(&mut own, sorting);
            cards.map(Spot::Spotify).chain(own.into_iter().filter_map(|o| o.item).map(Spot::Own)).collect()
        } else {
            let own = own.into_iter().filter_map(|o| {
                let rank = rank(&o, sorting.by);
                Some((o.item?, rank))
            });
            let cards = cards.map(|c| {
                let rank = card_rank(&c, sorting.by, &shelves.heard);
                (c, rank)
            });
            cells(own.collect(), cards.collect(), sorting.up)
        };
        rest.retain(seen);
        if sorting.by == By::Manual {
            rest = log("libreria", in_manual_order(&self.data, rest.clone())).unwrap_or(rest);
        }
        let first = fixed.len();
        (first, fixed.into_iter().chain(rest).collect())
    }

    /// Via le schede di Spotify già lette.
    pub(super) fn forget_cards(&self) {
        self.shelves.borrow_mut().cards.clear();
    }

    /// Una lista di Spotify è partita: si ricorda quando, per l'ordine «Ascoltati di recente».
    pub(super) fn list_started(&self, source: &Source) {
        if self.saved.borrow().choices.pause_history {
            return;
        }
        let (key, now) = (source.to_string(), kalulu_data::now_ms());
        log("libreria", self.data.put(HEARD_LISTS, &key, &now));
        self.shelves.borrow_mut().heard.insert(key, now);
        if self.library_sorting(self.library_filter()).by == By::LastPlayed {
            on_screen(|e| e.show_cells());
        }
    }

    pub(super) fn show_cells(&self) {
        // Senza Spotify il suo filtro non c'è più: si torna a vedere tutto.
        if self.library_filter() == SPOTIFY && !self.spotify.is_logged_in() {
            self.ui(|app| app.global::<Library>().set_filter(-1));
        }
        let filter = self.library_filter();
        let sorting = self.library_sorting(filter);
        let sorts: Vec<By> = ALL.into_iter().filter(|b| b.fits(filter)).collect();
        let (songs, (fixed, shown)) = if of_songs(filter) { (self.shown_songs(), (0, Vec::new())) } else { (Vec::new(), self.shown_cells()) };
        let shown = shown.iter().map(|c| match c {
            Spot::Own(item) => self.item(item),
            Spot::Spotify(card) => self.card(card),
        });
        let shown = list(shown.collect());
        let songs = songs.iter().map(|s| {
            self.ask(s);
            self.song(s)
        });
        let songs = list(songs.collect());
        self.ui(|app| {
            let page = app.global::<Library>();
            page.set_sorts(list(sorts.iter().map(|b| b.title().into()).collect()));
            page.set_sort(sorts.iter().position(|b| *b == sorting.by).unwrap_or(0) as i32);
            page.set_ascending(sorting.up);
            page.set_manual(sorting.by == By::Manual);
            page.set_spotify(self.spotify.is_logged_in());
            page.set_loading(!self.shelves.borrow().ready);
            page.set_fixed(fixed as i32);
            page.set_songs(songs);
            page.set_items(shown);
        });
    }

    pub(super) fn apply_library(&self, app: &App) {
        let saved = self.saved.borrow();
        let page = app.global::<Library>();
        page.set_grid(saved.library.grid);
        page.set_from_songs(saved.library.from_songs);
    }

    fn move_cell(&self, from: usize, to: usize) {
        let (_, all) = self.shown_cells();
        if let (Some(a), Some(b)) = (all.get(from), all.get(to))
            && from != to
        {
            log("libreria", move_cell(&self.data, &all, &all, &a.key(), &b.key()));
            self.show_cells();
        }
    }

    /// Toglie una casella dalla libreria senza cancellare niente.
    pub(super) fn hide_from_library(&self, item: &Item) {
        let (_, all) = self.shown_cells();
        let Some(key) = all
            .iter()
            .find(|c| match c {
                Spot::Own(own) => self.item(own).song.id == item.song.id,
                Spot::Spotify(card) => self.card(card).song.id == item.song.id,
            })
            .map(Spot::key)
        else {
            return;
        };
        self.saved.borrow_mut().library.hidden.insert(key.clone());
        self.save_settings();
        self.show_cells();
        self.toast_with(tr("Hidden from your library"), tr("Undo"), move |e| {
            e.saved.borrow_mut().library.hidden.remove(&key);
            e.save_settings();
            e.show_cells();
        });
    }

    pub(super) fn show_hidden_cells(&self) {
        self.saved.borrow_mut().library.hidden.clear();
        self.save_settings();
        self.show_cells();
        self.toast(tr("Everything shows in your library again"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn album(name: &str, year: Option<&str>, added: i64) -> Own {
        let item = Found::Album(yt::Album { id: name.into(), title: name.into(), year: year.map(Into::into), ..Default::default() });
        Own { item: Some(item), added, updated: added, ..Default::default() }
    }

    #[test]
    fn what_is_unknown_goes_last_both_ways() {
        let names = |all: &[Own]| all.iter().map(|o| o.item.as_ref().unwrap().title().to_owned()).collect::<String>();
        let mut all = vec![album("a", None, 1), album("b", Some("1999"), 3), album("c", Some("2020"), 2)];
        sort_own(&mut all, Sorting { by: By::Year, up: true });
        assert_eq!(names(&all), "bca");
        sort_own(&mut all, Sorting { by: By::Year, up: false });
        assert_eq!(names(&all), "cba");
        sort_own(&mut all, Sorting::default());
        assert_eq!(names(&all), "bca");
    }

    #[test]
    fn spotify_lists_have_their_own_ranks() {
        let card = Card { id: "a".into(), kind: CardKind::Album, detail: Some("Mina".into()), count: Some(9), year: Some(1999), added: Some(5), played: Some(7), ..Default::default() };
        let mut heard = HashMap::new();
        assert_eq!(card_rank(&card, By::LastPlayed, &heard), Some(Rank::Number(7)));
        heard.insert("album:a".to_owned(), 9);
        assert_eq!(card_rank(&card, By::LastPlayed, &heard), Some(Rank::Number(9)));
        assert_eq!(card_rank(&card, By::Artist, &heard), Some(Rank::Text("mina".into())));
        assert_eq!(card_rank(&card, By::Year, &heard), Some(Rank::Number(1999)));
        assert_eq!(card_rank(&card, By::Added, &heard), Some(Rank::Number(5)));
        assert_eq!(card_rank(&card, By::PlayTime, &heard), None);
        // Il proprietario di una playlist non è un artista, e una cartella non dice quanti brani ha.
        assert_eq!(card_rank(&Card { kind: CardKind::Playlist, ..card.clone() }, By::Artist, &heard), None);
        assert_eq!(card_rank(&Card { kind: CardKind::Folder, ..card }, By::Count, &heard), None);
    }

    #[test]
    fn reads_everything_that_was_kept() {
        let data = Data::in_memory().unwrap();
        let song = |id: &str, album: &str| yt::Song {
            id: id.into(),
            title: id.into(),
            duration: Some(100),
            album: Some(yt::AlbumRef { id: Some(album.into()), name: album.into() }),
            ..Default::default()
        };
        let (a, b, c) = (song("a", "x"), song("b", "x"), song("c", "y"));
        data.set_liked(&a, true).unwrap();
        data.set_in_library(&a, true).unwrap();
        data.set_in_library(&b, true).unwrap();
        data.set_liked(&c, true).unwrap();
        data.create_playlist("Prova", &[a, c]).unwrap();
        let shelves = read(&data, &Wanted { liked: true, downloaded: true, top: true, cached: Some(0), uploaded: true });
        assert_eq!(shelves.songs.len(), 3);
        let names: Vec<_> = shelves.fixed.iter().map(Found::id).collect();
        assert_eq!(names, [LIKED, DOWNLOADED, TOP, covered::CACHED, covered::UPLOADED]);
        assert_eq!((shelves.own.len(), shelves.own[0].count, shelves.own[0].length), (1, Some(2), Some(200)));
        assert_eq!(shelves.from_songs.iter().map(|a| a.count.unwrap()).max(), Some(2));
        assert!(By::Year.fits(ALBUMS) && !By::Year.fits(TRACKS) && !By::Manual.fits(LOVED));
    }
}
