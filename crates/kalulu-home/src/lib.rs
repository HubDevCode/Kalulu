//! La home: YouTube Music, Spotify e quello che si ascolta qui, con le regole di Meld.
//!
//! Le chiamate aspettano la rete: vanno fatte da un thread di lavoro. A ogni cambiamento arriva un segnale
//! da [`Home::subscribe`] e si rilegge [`Home::view`].

mod dial;
pub mod filter;
pub mod library;
mod policy;
mod shelves;

pub use dial::PLACES;
pub use policy::key;
pub use shelves::{Action, Shelf, Style, Titles, Visibility};

use dial::{Pool, Source};
use filter::Filter;
use kalulu_data::{Data, now_ms};
use kalulu_spotify::Library;
use kalulu_spotify::library::{Shelf as SpotifyShelf, UserOrder};
use kalulu_youtube::pages::{Chip, Item, Page, Playlist, Section, Song};
use kalulu_youtube::{Error, YouTube};
use policy::*;
use serde::{Deserialize, Serialize};
use shelves::{ChipFeed, Content};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

const DAY: i64 = 86_400_000;
const CHIP_FRESH_MS: i64 = 120_000;
const CHIPS_KEPT: usize = 6;
/// Quanto della home si tiene per mostrarla subito alla prossima apertura.
const KEPT_SECTIONS: usize = 8;
const KEPT_ITEMS: usize = 24;
const STORE: &str = "home";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub filter: filter::Options,
    /// Scelte rapide dalla cronologia di qui invece che da YouTube. Senza account è sempre così.
    pub classic_picks: bool,
    pub spotify: bool,
    /// Solo Spotify e le righe che nascono qui.
    pub spotify_only: bool,
    /// Il resto della home viene da un altro servizio: qui solo le righe che nascono da ciò che si ascolta.
    pub alone: bool,
    /// Mix e consigli da quello che si ascolta.
    pub from_listening: bool,
    pub shown: Visibility,
    pub spotify_order: UserOrder,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            filter: Default::default(),
            classic_picks: false,
            spotify: true,
            spotify_only: false,
            alone: false,
            from_listening: true,
            shown: Default::default(),
            spotify_order: Default::default(),
        }
    }
}

/// Quello che la grafica mostra.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct View {
    pub chips: Vec<Chip>,
    pub chosen: Option<Chip>,
    /// Vengono prima di quelle di YouTube.
    pub spotify: Vec<SpotifyShelf>,
    pub shelves: Vec<Shelf>,
    pub pinned: HashSet<String>,
    pub loading: bool,
    pub loading_more: bool,
    pub more: bool,
    pub error: Option<String>,
    pub spotify_error: Option<String>,
}

/// Una riga nelle impostazioni della home.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub key: String,
    pub title: String,
    pub items: usize,
    pub shown: bool,
}

#[derive(Debug, Clone, Default)]
struct Feed {
    chip: Option<Chip>,
    chips: Vec<Chip>,
    content: Content,
    /// L'ultima pagina letta, senza righe: serve solo per chiedere quella dopo.
    last: Page,
    used: HashSet<String>,
    pool: Option<Pool>,
    recommended: Vec<Item>,
    seed: Option<u64>,
    at: i64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    language: String,
    signed_in: bool,
    chips: Vec<Chip>,
    sections: Vec<Section>,
    speed_dial: Vec<Item>,
    quick_picks: Vec<Song>,
    keep_listening: Vec<Song>,
    forgotten_favorites: Vec<Song>,
}

#[derive(Default)]
struct State {
    feed: Feed,
    /// La home senza filtri, mentre se ne guarda uno.
    all: Option<Feed>,
    chips: Vec<Feed>,
    spotify: Vec<SpotifyShelf>,
    pinned: Vec<Item>,
    filter: Filter,
    loading: bool,
    loading_more: bool,
    error: Option<String>,
    spotify_error: Option<String>,
}

#[derive(Clone)]
pub struct Home(Arc<Inner>);

struct Inner {
    youtube: Arc<YouTube>,
    spotify: Option<Library>,
    data: Data,
    titles: Mutex<Titles>,
    options: Mutex<Options>,
    state: Mutex<State>,
    /// Cambia a ogni caricamento: le risposte di quello prima si buttano.
    turn: AtomicU64,
    listeners: Mutex<Vec<Sender<()>>>,
}

fn seed() -> u64 {
    now_ms() as u64 ^ 0x9e37_79b9_7f4a_7c15
}

fn endpoint(chip: &Chip) -> (&str, Option<&str>) {
    (
        chip.browse_id.as_deref().unwrap_or("FEmusic_home"),
        chip.params.as_deref(),
    )
}

/// I podcast hanno una pagina loro: nella home non si mescolano alla musica. Il nome cambia con la lingua.
fn is_podcasts(chip: &Chip) -> bool {
    let title = chip.title.to_lowercase();
    ["podcast", "pódcast", "подкаст", "подкасти", "ポッドキャスト", "팟캐스트", "播客"].iter().any(|word| title.contains(word))
}

fn is_filter(chip: &Chip) -> bool {
    chip.params.is_some() || endpoint(chip).0 != "FEmusic_home"
}

/// Scelte rapide dalla cronologia: i consigli più qualche preferito dimenticato.
fn classic_picks(
    picks: Vec<Song>,
    forgotten: &[Song],
    shorts: &HashSet<String>,
    filter: &Filter,
) -> Vec<Song> {
    let music = |songs: Vec<Song>| {
        let mut songs = filter.songs(songs);
        songs.retain(|s| !s.is_podcast() && !filter::is_other_video(s) && !shorts.contains(&s.id));
        songs
    };
    let mut seen = HashSet::new();
    let forgotten = music(forgotten.to_vec()).into_iter().take(8);
    let mut all: Vec<Song> = music(picks)
        .into_iter()
        .chain(forgotten)
        .filter(|s| seen.insert(s.id.clone()))
        .collect();
    dial::shuffle(&mut all, seed());
    all.truncate(20);
    all
}

impl Home {
    /// Mostra subito la home dell'ultima volta; poi va chiamato [`Home::load`].
    pub fn new(
        youtube: Arc<YouTube>,
        spotify: Option<Library>,
        data: Data,
        titles: Titles,
        options: Options,
    ) -> Self {
        let mut state = State {
            filter: Filter::load(&data, options.filter.clone()).unwrap_or_default(),
            pinned: data.speed_dial().unwrap_or_default(),
            ..Default::default()
        };
        let kept: Option<Kept> = data.get(STORE, "ultima").ok().flatten();
        let signed_in = youtube.is_authenticated();
        if let Some(kept) =
            kept.filter(|k| k.language == youtube.locale().language && k.signed_in == signed_in)
        {
            state.feed.chips = kept.chips;
            state.feed.recommended = kept.speed_dial;
            state.feed.content = Content {
                sections: kept.sections,
                quick_picks: kept.quick_picks,
                keep_listening: kept.keep_listening,
                forgotten_favorites: kept.forgotten_favorites,
                ..Default::default()
            };
        }
        let home = Self(Arc::new(Inner {
            youtube,
            spotify,
            data,
            titles: Mutex::new(titles),
            options: Mutex::new(options),
            state: Mutex::new(state),
            turn: AtomicU64::new(0),
            listeners: Mutex::default(),
        }));
        home.dial(&mut home.0.state.lock().unwrap());
        home
    }

    pub fn subscribe(&self) -> Receiver<()> {
        let (sender, receiver) = channel();
        self.0.listeners.lock().unwrap().push(sender);
        receiver
    }

    fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let result = change(&mut self.0.state.lock().unwrap());
        self.0
            .listeners
            .lock()
            .unwrap()
            .retain(|l| l.send(()).is_ok());
        result
    }

    fn options(&self) -> Options {
        self.0.options.lock().unwrap().clone()
    }

    /// Le opzioni nuove valgono subito su quello che c'è; `load` serve solo se si accende Spotify.
    pub fn set_options(&self, options: Options) {
        *self.0.options.lock().unwrap() = options;
        self.contents_changed();
    }

    /// Da chiamare quando cambiano i blocchi o le cose fissate.
    pub fn contents_changed(&self) {
        let filter = Filter::load(&self.0.data, self.options().filter);
        let pinned = self.0.data.speed_dial();
        self.change(|state| {
            if let Ok(filter) = filter {
                state.filter = filter;
            }
            if let Ok(pinned) = pinned {
                state.pinned = pinned;
            }
            self.dial(state);
        });
    }

    pub fn filter(&self) -> Filter {
        self.0.state.lock().unwrap().filter.clone()
    }

    /// Ricompone l'accesso rapido con le cose fissate e quelle consigliate.
    fn dial(&self, state: &mut State) {
        let shown = self.options().shown;
        let State {
            feed,
            filter,
            pinned,
            ..
        } = state;
        if feed.chip.is_some() {
            feed.content.speed_dial.clear();
            return;
        }
        if let Some(mut pool) = feed.pool.clone() {
            let titles = &*self.0.titles.lock().unwrap();
            let keep = shown.shows("keep_listening", &titles.keep_listening);
            let picks = shown.shows("quick_picks", &titles.quick_picks);
            pool.listen_again.iter_mut().for_each(|s| s.visible &= keep);
            pool.quick_picks.iter_mut().for_each(|s| s.visible &= picks);
            if let [listened, picked] = pool.history.as_mut_slice() {
                (listened.visible, picked.visible) = (keep, picks);
            }
            let own = &feed.content.own_playlists;
            let hidden = feed.content.switched_off(titles, &shown);
            feed.recommended = pool.candidates(&hidden, |i| {
                filter.blocks(i)
                    || filter.hides(i)
                    || (matches!(i, Item::Playlist(_)) && own.contains(&key(i)))
            });
            if let Some(seed) = feed.seed {
                let pinned = pinned.iter().map(key).collect();
                dial::shuffle_visible(&mut feed.recommended, &pinned, seed);
            }
        }
        feed.content.speed_dial = dial::fill(pinned.clone(), &feed.recommended);
        feed.content.pinned = pinned.iter().map(|i| i.id().to_string()).collect();
    }

    pub fn view(&self) -> View {
        let options = self.options();
        let state = self.0.state.lock().unwrap();
        let feed = &state.feed;
        let filter = &state.filter;
        let mut content = feed.content.clone();
        // Si filtra qui, così sbloccare qualcosa la fa tornare senza ricaricare.
        let songs = |songs: Vec<Song>| {
            let mut songs = filter.songs(songs);
            songs.retain(|s| !filter.hides(&Item::Song(s.clone())));
            songs
        };
        content.sections = filter.home(content.sections);
        content.quick_picks = songs(content.quick_picks);
        content.keep_listening = songs(content.keep_listening);
        content.forgotten_favorites = songs(content.forgotten_favorites);
        content.editorial_playlists = filter.items(content.editorial_playlists);
        let pinned = content.pinned.clone();
        content
            .speed_dial
            // Con un altro servizio da solo, i consigli di YouTube non c'entrano.
            .retain(|i| {
                let stranger = options.alone && !kalulu_youtube::elsewhere::is_chinese(i.id());
                pinned.contains(i.id()) || !(stranger || filter.blocks(i) || filter.hides(i))
            });
        for feed in &mut content.chip_feeds {
            feed.sections = filter.home(std::mem::take(&mut feed.sections));
        }
        let mut shelves = content.shelves(&self.0.titles.lock().unwrap(), Some(&options.shown));
        let order = &options.spotify_order;
        let mut spotify = if options.spotify {
            state.spotify.clone()
        } else {
            Vec::new()
        };
        spotify = order.apply(spotify, |s| &s.order_name);
        spotify.retain(|s| !order.is_off(&s.order_name));
        let only = options.alone || options.spotify_only && options.spotify && !spotify.is_empty();
        if only {
            shelves.retain(|s| {
                ["speed_dial", "keep_listening", "forgotten_favorites"].contains(&s.key.as_str())
            });
        }
        View {
            chips: if only { Vec::new() } else { feed.chips.clone() },
            chosen: feed.chip.clone(),
            spotify: if feed.chip.is_none() {
                spotify
            } else {
                Vec::new()
            },
            shelves,
            pinned,
            loading: state.loading,
            loading_more: state.loading_more,
            more: !only && (feed.last.next.is_some() || chip_page(feed).is_some()),
            error: state.error.clone(),
            spotify_error: state.spotify_error.clone().filter(|_| options.spotify),
        }
    }

    /// Tutte le righe, anche quelle spente, per le impostazioni.
    /// Cambiata la lingua, le righe nostre cambiano nome.
    pub fn set_titles(&self, titles: Titles) {
        *self.0.titles.lock().unwrap() = titles;
        self.contents_changed();
    }

    pub fn rows(&self) -> Vec<Row> {
        let shown = self.options().shown;
        let content = self.0.state.lock().unwrap().feed.content.clone();
        let row = |s: Shelf| Row {
            shown: shown.shows(&s.visibility, &s.title),
            key: s.visibility,
            title: s.title,
            items: s.items.len(),
        };
        content
            .shelves(&self.0.titles.lock().unwrap(), None)
            .into_iter()
            .map(row)
            .collect()
    }

    /// Carica la home. Le prime righe si vedono appena arrivano, poi si aggiunge il resto.
    /// Con `refresh` l'accesso rapido cambia.
    pub fn load(&self, refresh: bool) -> Result<(), Error> {
        let chip = self.0.state.lock().unwrap().feed.chip.clone();
        std::thread::scope(|s| {
            s.spawn(|| self.load_spotify());
            self.load_feed(chip, refresh)
        })
    }

    fn load_spotify(&self) {
        let options = self.options();
        let Some(library) = self.0.spotify.as_ref().filter(|_| options.spotify) else {
            return;
        };
        let zone = std::fs::read_link("/etc/localtime").ok();
        let zone = zone
            .as_ref()
            .and_then(|p| p.to_str()?.split_once("zoneinfo/"))
            .map_or("UTC", |(_, z)| z);
        let loaded = library.home(zone, options.from_listening);
        self.change(|state| match loaded {
            Ok(shelves) => (state.spotify, state.spotify_error) = (shelves, None),
            Err(kalulu_spotify::model::Error::NotLoggedIn) => {
                (state.spotify, state.spotify_error) = (Vec::new(), None);
            }
            // Spento mentre si leggeva: le righe di prima servono a quando si riaccende.
            Err(kalulu_spotify::model::Error::Off) => state.spotify_error = None,
            Err(error) => state.spotify_error = Some(error.to_string()),
        });
    }

    fn load_feed(&self, chip: Option<Chip>, refresh: bool) -> Result<(), Error> {
        let turn = self.0.turn.fetch_add(1, SeqCst) + 1;
        let current = || self.0.turn.load(SeqCst) == turn;
        self.change(|s| (s.loading, s.loading_more, s.error) = (true, false, None));
        let result = self.read_feed(chip, refresh, &current);
        if current() {
            self.change(|s| {
                s.loading = false;
                if let Err(error) = &result {
                    s.error = Some(error.to_string());
                }
            });
        }
        result?;
        if current() && self.0.state.lock().unwrap().feed.chip.is_none() {
            // La seconda pagina serve quasi sempre: si chiede subito.
            self.load_next_page().ok();
        }
        Ok(())
    }

    fn read_feed(
        &self,
        chip: Option<Chip>,
        refresh: bool,
        current: &dyn Fn() -> bool,
    ) -> Result<(), Error> {
        let (youtube, data) = (&*self.0.youtube, &self.0.data);
        let signed_in = youtube.is_authenticated();
        let filtered = chip.is_some();
        let read = |chip: &Chip| match endpoint(chip) {
            ("FEmusic_home", params) => youtube.home(params),
            (id, params) => youtube.page(id, params),
        };
        std::thread::scope(|s| {
            let explore = s.spawn(|| {
                let wanted = !filtered && !signed_in;
                wanted
                    .then(|| youtube.page("FEmusic_explore", None).ok())
                    .flatten()
                    .map(|p| p.sections)
                    .unwrap_or_default()
            });
            let mut page = read(&chip.clone().unwrap_or_default())?;
            if !current() {
                return Ok(());
            }
            let sections = without_regional_charts(std::mem::take(&mut page.sections), signed_in);
            let sections = without_other_videos(self.known(sections));
            let own_playlists = self.own_playlists();
            let editorial = |sections: &[Section]| {
                let rows = sections.iter().filter(|s| from(s, "FEmusic_community"));
                let items = rows
                    .flat_map(|s| &s.items)
                    .filter(|i| matches!(i, Item::Playlist(_)));
                unique(items.cloned())
            };
            let first = merge(sections.clone(), &own_playlists);
            self.change(|state| {
                if filtered && state.feed.chip.is_none() {
                    state.all = Some(std::mem::take(&mut state.feed));
                }
                let chips = if page.chips.is_empty() {
                    state.feed.chips.clone()
                } else {
                    page.chips.clone()
                };
                let chips = state
                    .all
                    .as_ref()
                    .filter(|_| filtered)
                    .map_or(chips, |all| all.chips.clone());
                let old = std::mem::take(&mut state.feed);
                state.feed = Feed {
                    content: Content {
                        quick_picks: quick_picks_of(&first),
                        keep_listening: songs_of(&first, "FEmusic_listen_again"),
                        forgotten_favorites: songs_of(&first, "FEmusic_forgotten_favorites"),
                        editorial_playlists: editorial(&first),
                        sections: first,
                        own_playlists: own_playlists.clone(),
                        ..Default::default()
                    },
                    chip: chip.clone(),
                    chips,
                    last: page.clone(),
                    recommended: old.recommended,
                    at: now_ms(),
                    ..Default::default()
                };
                self.dial(state);
            });

            let explore = without_other_videos(self.known(explore.join().unwrap_or_default()));
            let local = |read: kalulu_data::Result<Vec<Song>>| {
                if filtered {
                    Vec::new()
                } else {
                    read.unwrap_or_default()
                }
            };
            let picks = local(data.quick_picks());
            let forgotten = local(data.forgotten_favorites());
            let now = now_ms();
            let played = data.most_played(now - 30 * DAY, now, 20, true);
            let keep = local(played.map(|all| all.into_iter().map(|s| s.song).collect()));
            let community = editorial(&explore);
            let rows = merge(
                sections.iter().cloned().chain(explore).collect(),
                &own_playlists,
            );
            let or =
                |found: Vec<Song>, local: Vec<Song>| if found.is_empty() { local } else { found };
            let shorts = shorts_keys(&rows);
            let theirs = quick_picks_of(&rows);
            let classic = (self.options().classic_picks || !signed_in) && !filtered;
            let mut quick_picks = if classic {
                or(
                    classic_picks(picks.clone(), &forgotten, &shorts, &self.filter()),
                    theirs,
                )
            } else {
                or(theirs, picks.clone())
            };
            quick_picks.retain(|s| !shorts.contains(&s.id));
            let items = |songs: Vec<Song>| songs.into_iter().map(Item::Song).collect::<Vec<_>>();
            let pool = (!filtered).then(|| {
                let useful = sections.iter().filter(|s| !is_library(s, &own_playlists));
                let shorts = shorts_keys(&sections);
                let shown = self.options().shown;
                let source = |s: &Section| Source {
                    visible: shown.shows(
                        &shelves::visibility(s),
                        s.title.as_deref().unwrap_or_default(),
                    ),
                    items: s.items.clone(),
                };
                let mut pool = Pool::default();
                for section in useful {
                    let mut source = source(section);
                    if is_quick_picks(section) {
                        source
                            .items
                            .retain(|i| matches!(i, Item::Song(_)) && !shorts.contains(&key(i)));
                        pool.quick_picks.push(source);
                    } else if from(section, "FEmusic_listen_again") {
                        pool.listen_again.push(source);
                    } else {
                        pool.others.push(source);
                    }
                }
                pool.history = [items(keep.clone()), items(picks)]
                    .map(|items| Source {
                        items,
                        visible: true,
                    })
                    .into();
                pool
            });
            if !current() {
                return Ok(());
            }
            self.change(|state| {
                let feed = &mut state.feed;
                feed.content.quick_picks = quick_picks;
                feed.content.keep_listening = or(songs_of(&rows, "FEmusic_listen_again"), keep);
                feed.content.forgotten_favorites =
                    or(songs_of(&rows, "FEmusic_forgotten_favorites"), forgotten);
                if !community.is_empty() {
                    feed.content.editorial_playlists = community;
                }
                feed.content.sections = rows;
                feed.pool = pool;
                feed.seed = refresh.then(seed);
                self.dial(state);
                if let Some(chip) = &chip {
                    let feed = state.feed.clone();
                    state.chips.retain(|f| {
                        f.chip
                            .as_ref()
                            .is_some_and(|c| endpoint(c) != endpoint(chip))
                    });
                    state.chips.push(feed);
                    let extra = state.chips.len().saturating_sub(CHIPS_KEPT);
                    state.chips.drain(..extra);
                }
            });
            self.add_moods();
            if !filtered {
                self.keep();
            }
            Ok(())
        })
    }

    /// Completa i brani con quello che si sa già dalla libreria.
    fn known(&self, mut sections: Vec<Section>) -> Vec<Section> {
        for item in sections.iter_mut().flat_map(|s| &mut s.items) {
            if let Item::Song(song) = item
                && (song.duration.is_none() || song.album.is_none())
                && let Ok(Some(stored)) = self.0.data.song(&song.id)
            {
                *song = dial::complete_song(std::mem::take(song), &stored.song);
            }
        }
        sections
    }

    fn own_playlists(&self) -> HashSet<String> {
        let own = self.0.data.playlists(false).unwrap_or_default().into_iter();
        let id = |id: String| {
            key(&Item::Playlist(Playlist {
                id,
                ..Default::default()
            }))
        };
        own.map(|p| id(p.remote_id.unwrap_or(p.id)))
            .chain([id("LM".into())])
            .collect()
    }

    fn keep(&self) {
        let youtube = &self.0.youtube;
        let state = self.0.state.lock().unwrap();
        let content = &state.feed.content;
        let cut = |s: &Section| {
            let items = s.items.iter().take(KEPT_ITEMS).cloned().collect();
            Section {
                items,
                next: None,
                ..s.clone()
            }
        };
        let songs = |songs: &[Song]| songs.iter().take(KEPT_ITEMS).cloned().collect();
        let kept = Kept {
            language: youtube.locale().language,
            signed_in: youtube.is_authenticated(),
            chips: state.feed.chips.clone(),
            sections: content
                .sections
                .iter()
                .take(KEPT_SECTIONS)
                .map(cut)
                .collect(),
            speed_dial: state
                .feed
                .recommended
                .iter()
                .take(KEPT_ITEMS)
                .cloned()
                .collect(),
            quick_picks: songs(&content.quick_picks),
            keep_listening: songs(&content.keep_listening),
            forgotten_favorites: songs(&content.forgotten_favorites),
        };
        drop(state);
        self.0.data.put(STORE, "ultima", &kept).ok();
    }

    /// Con l'account la home può finire senza umori e generi: si prendono da "Esplora".
    fn add_moods(&self) {
        let missing = || {
            let feed = &self.0.state.lock().unwrap().feed;
            feed.chip.is_none()
                && feed.last.next.is_none()
                && !feed.content.sections.iter().any(is_moods)
        };
        if !self.0.youtube.is_authenticated() || !missing() {
            return;
        }
        let Ok(page) = self.0.youtube.page("FEmusic_explore", None) else {
            return;
        };
        let mut moods: Vec<Section> = page.sections.into_iter().filter(is_moods).collect();
        moods
            .iter_mut()
            .for_each(|s| s.items.retain(|i| matches!(i, Item::Link(_))));
        if missing() && !moods.is_empty() {
            self.change(|state| {
                state
                    .feed
                    .content
                    .sections
                    .extend(merge(moods, &HashSet::new()))
            });
        }
    }

    /// Carica altre righe: prima quelle della home, poi quelle di un filtro alla volta.
    pub fn load_more(&self) -> Result<(), Error> {
        let options = self.options();
        if options.alone {
            return Ok(());
        }
        if options.spotify_only
            && options.spotify
            && !self.0.state.lock().unwrap().spotify.is_empty()
        {
            return Ok(());
        }
        if self.load_next_page()? {
            return Ok(());
        }
        self.load_next_chip()
    }

    fn busy(&self) -> bool {
        self.change(|s| s.loading || std::mem::replace(&mut s.loading_more, true))
    }

    /// Falso se la home era finita.
    fn load_next_page(&self) -> Result<bool, Error> {
        let turn = self.0.turn.load(SeqCst);
        let last = self.0.state.lock().unwrap().feed.last.clone();
        let Some(token) = last.next.clone() else {
            return Ok(false);
        };
        if self.busy() {
            return Ok(true);
        }
        let read = self.0.youtube.more_sections(&last);
        let signed_in = self.0.youtube.is_authenticated();
        let read = read.map(|mut page| {
            let sections = without_regional_charts(std::mem::take(&mut page.sections), signed_in);
            (without_other_videos(self.known(sections)), page)
        });
        self.change(|state| {
            if self.0.turn.load(SeqCst) != turn {
                return Ok(true);
            }
            state.loading_more = false;
            let (sections, page) = read?;
            let feed = &mut state.feed;
            feed.used.insert(token);
            // Una pagina già vista vorrebbe dire girare in tondo.
            feed.last = Page {
                next: page.next.filter(|n| !feed.used.contains(n)),
                ..page
            };
            let content = &mut feed.content;
            let all = std::mem::take(&mut content.sections)
                .into_iter()
                .chain(sections)
                .collect();
            content.sections = merge(all, &content.own_playlists);
            let rows = &content.sections;
            let classic = !signed_in || self.0.options.lock().unwrap().classic_picks;
            let picks = quick_picks_of(rows);
            if !picks.is_empty() && (content.quick_picks.is_empty() || !classic) {
                content.quick_picks = picks;
            }
            for (songs, page) in [
                (&mut content.keep_listening, "FEmusic_listen_again"),
                (
                    &mut content.forgotten_favorites,
                    "FEmusic_forgotten_favorites",
                ),
            ] {
                let found = songs_of(rows, page);
                if !found.is_empty() {
                    *songs = found;
                }
            }
            Ok(true)
        })
        .inspect(|_| self.add_moods())
    }

    fn load_next_chip(&self) -> Result<(), Error> {
        let turn = self.0.turn.load(SeqCst);
        let Some(chip) = chip_page(&self.0.state.lock().unwrap().feed) else {
            return Ok(());
        };
        if self.busy() {
            return Ok(());
        }
        let (youtube, next) = (&self.0.youtube, chip.next);
        let page = match (&next, endpoint(&chip.chip)) {
            (Some(_), _) => youtube.more_sections(&Page {
                next: next.clone(),
                ..Default::default()
            }),
            (None, ("FEmusic_home", params)) => youtube.home(params),
            (None, (id, params)) => youtube.page(id, params),
        };
        let signed_in = youtube.is_authenticated();
        let page = page.map(|p| {
            let sections = without_regional_charts(self.known(p.sections), signed_in);
            (without_other_videos(sections), p.next)
        });
        self.change(|state| {
            if self.0.turn.load(SeqCst) != turn {
                return Ok(());
            }
            state.loading_more = false;
            let (sections, after) = page?;
            add_chip_page(&mut state.feed.content, chip.chip, sections, next, after);
            Ok(())
        })
    }

    /// Sceglie un filtro della home; `None` torna a tutto. Quello che si era già visto torna subito.
    /// Le righe dei podcast da scoprire.
    pub fn podcasts(&self) -> Result<Vec<Section>, Error> {
        let find = |chips: &[Chip]| chips.iter().find(|c| is_podcasts(c)).cloned();
        let youtube = &self.0.youtube;
        let mut chip = find(&self.0.state.lock().unwrap().feed.chips);
        if chip.is_none() {
            // La home può non essere ancora arrivata.
            chip = find(&youtube.home(None)?.chips);
        }
        let Some(chip) = chip else { return Ok(Vec::new()) };
        let page = match endpoint(&chip) {
            ("FEmusic_home", params) => youtube.home(params)?,
            (id, params) => youtube.page(id, params)?,
        };
        Ok(self.0.state.lock().unwrap().filter.home(page.sections))
    }

    pub fn choose(&self, chip: Option<Chip>) -> Result<(), Error> {
        let fresh = self.change(|state| {
            if state.feed.chip == chip {
                return true;
            }
            self.0.turn.fetch_add(1, SeqCst);
            (state.loading, state.loading_more, state.error) = (false, false, None);
            let Some(chip) = &chip else {
                if let Some(all) = state.all.take() {
                    state.feed = all;
                    self.dial(state);
                }
                return !state.feed.content.sections.is_empty();
            };
            let old = state.chips.iter().find(|f| {
                f.chip
                    .as_ref()
                    .is_some_and(|c| endpoint(c) == endpoint(chip))
            });
            let new = old.cloned().unwrap_or_else(|| Feed {
                chip: Some(chip.clone()),
                chips: state.feed.chips.clone(),
                ..Default::default()
            });
            let fresh = now_ms() - new.at < CHIP_FRESH_MS;
            let before = std::mem::replace(&mut state.feed, new);
            if before.chip.is_none() {
                state.all = Some(before);
            }
            fresh
        });
        if fresh {
            Ok(())
        } else {
            self.load_feed(chip, false)
        }
    }

    // ---- Accesso rapido ----

    pub fn pin(&self, item: &Item) -> kalulu_data::Result<()> {
        self.0.data.pin(item.id(), item)?;
        self.contents_changed();
        Ok(())
    }

    pub fn unpin(&self, id: &str) -> kalulu_data::Result<()> {
        self.0.data.unpin(id)?;
        self.contents_changed();
        Ok(())
    }

    /// Sposta di un posto una cosa fissata.
    pub fn move_pin(&self, id: &str, earlier: bool) -> kalulu_data::Result<()> {
        let pins: Vec<Item> = self.0.data.speed_dial()?;
        let mut ids: Vec<String> = pins.iter().map(|i| i.id().to_string()).collect();
        let Some(at) = ids.iter().position(|i| i == id) else {
            return Ok(());
        };
        let to = if earlier {
            at.checked_sub(1)
        } else {
            Some(at + 1).filter(|to| *to < ids.len())
        };
        if let Some(to) = to {
            ids.swap(at, to);
            self.0.data.order_pins(&ids)?;
            self.contents_changed();
        }
        Ok(())
    }

    /// La sorpresa dell'accesso rapido: un brano a caso tra quelli della home.
    pub fn surprise(&self) -> Option<Song> {
        let view = self.view();
        let songs: Vec<&Song> = view
            .shelves
            .iter()
            .flat_map(|s| &s.items)
            .filter_map(Item::song)
            .collect();
        let playable: Vec<&&Song> = songs
            .iter()
            .filter(|s| !s.unavailable && !s.is_podcast())
            .collect();
        playable
            .get(seed() as usize % playable.len().max(1))
            .map(|s| (**s).clone())
    }
}

struct ChipPage {
    chip: Chip,
    next: Option<String>,
}

/// Il prossimo pezzo di un filtro da mettere in fondo, se la home è finita.
fn chip_page(feed: &Feed) -> Option<ChipPage> {
    if feed.chip.is_some() || feed.last.next.is_some() || feed.content.sections.is_empty() {
        return None;
    }
    let feeds = &feed.content.chip_feeds;
    if let Some(last) = feeds.last().filter(|f| f.next.is_some()) {
        return Some(ChipPage {
            chip: last.chip.clone(),
            next: last.next.clone(),
        });
    }
    let unused =
        |c: &&Chip| is_filter(c) && !is_podcasts(c) && !feeds.iter().any(|f| endpoint(&f.chip) == endpoint(c));
    let left: Vec<&Chip> = feed.chips.iter().filter(unused).collect();
    // Uno a caso, ma sempre lo stesso finché la home è questa.
    let chip = left.get(feed.at as usize % left.len().max(1))?;
    Some(ChipPage {
        chip: (*chip).clone(),
        next: None,
    })
}

/// Aggiunge le righe di un filtro che non ci sono già, uguali, da un'altra parte.
fn add_chip_page(
    content: &mut Content,
    chip: Chip,
    sections: Vec<Section>,
    asked: Option<String>,
    after: Option<String>,
) {
    let keys = |s: &Section| -> HashSet<String> { s.items.iter().map(key).collect() };
    let shown = content
        .sections
        .iter()
        .chain(content.chip_feeds.iter().flat_map(|f| &f.sections));
    let mut shown: Vec<HashSet<String>> = shown.map(keys).collect();
    let mut new = Vec::new();
    for mut section in sections {
        section.items = unique(section.items);
        let mine = keys(&section);
        if !mine.is_empty() && !shown.contains(&mine) {
            shown.push(mine);
            new.push(section);
        }
    }
    let feeds = &mut content.chip_feeds;
    let at = feeds
        .iter()
        .position(|f| endpoint(&f.chip) == endpoint(&chip))
        .unwrap_or_else(|| {
            feeds.push(ChipFeed {
                chip,
                ..Default::default()
            });
            feeds.len() - 1
        });
    let feed = &mut feeds[at];
    feed.used.extend(asked);
    feed.sections.extend(new);
    feed.next = after.filter(|n| !feed.used.contains(n));
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalulu_youtube::Locale;
    use kalulu_youtube::pages::{Album, Link};

    pub fn songs(ids: &str) -> Vec<Item> {
        let song = |id: &str| {
            Item::Song(Song {
                id: id.into(),
                title: id.into(),
                ..Default::default()
            })
        };
        ids.split_whitespace().map(song).collect()
    }

    pub fn album(id: &str) -> Item {
        Item::Album(Album {
            id: id.into(),
            title: id.into(),
            ..Default::default()
        })
    }

    pub fn playlist(id: &str, editable: bool) -> Item {
        Item::Playlist(Playlist {
            id: id.into(),
            title: id.into(),
            editable,
            ..Default::default()
        })
    }

    pub fn link(id: &str) -> Item {
        Item::Link(Link {
            id: id.into(),
            title: id.into(),
            ..Default::default()
        })
    }

    pub fn ids(items: &[Item]) -> String {
        items.iter().map(Item::id).collect::<Vec<_>>().join(" ")
    }

    fn row(title: &str, items: &str) -> Section {
        Section {
            title: Some(title.into()),
            items: songs(items),
            ..Default::default()
        }
    }

    fn home(data: &Data, options: Options) -> Home {
        let youtube = Arc::new(YouTube::new(Locale::system(), None));
        Home::new(youtube, None, data.clone(), Titles::current(), options)
    }

    fn show(view: &View) -> Vec<String> {
        view.shelves
            .iter()
            .map(|s| format!("{}: {}", s.title, ids(&s.items)))
            .collect()
    }

    #[test]
    fn si_apre_con_quella_dell_ultima_volta() {
        let data = Data::in_memory().unwrap();
        let first = home(&data, Options::default());
        first.change(|s| {
            s.feed.content.sections = vec![row("Mix", "a b c")];
            s.feed.recommended = songs("a z");
        });
        first.keep();
        first.pin(&songs("p").remove(0)).unwrap();
        let again = home(&data, Options::default());
        assert_eq!(show(&again.view()), ["Quick access: p a z", "Mix: a b c"]);
        assert!(again.view().pinned.contains("p"));
        again.pin(&songs("q").remove(0)).unwrap();
        again.move_pin("q", true).unwrap();
        assert_eq!(show(&again.view())[0], "Quick access: q p a z");
        again.unpin("p").unwrap();
        assert_eq!(show(&again.view())[0], "Quick access: q a z");
        // Bloccare e sbloccare vale subito, senza ricaricare.
        let Item::Song(blocked) = songs("a").remove(0) else {
            unreachable!()
        };
        filter::block_song(&data, &blocked).unwrap();
        again.contents_changed();
        assert_eq!(show(&again.view()), ["Quick access: q z", "Mix: b c"]);
        filter::unblock_song(&data, "a").unwrap();
        again.contents_changed();
        assert_eq!(show(&again.view())[1], "Mix: a b c");
        assert!(again.surprise().is_some());
    }

    #[test]
    fn le_righe_si_spengono_dalle_impostazioni() {
        let data = Data::in_memory().unwrap();
        let home = home(&data, Options::default());
        home.change(|s| s.feed.content.sections = vec![row("Mix", "a"), row("More", "b")]);
        let rows = home.rows();
        assert_eq!(rows.len(), 2);
        let mut options = Options::default();
        options.shown.0.insert(rows[0].key.clone(), false);
        home.set_options(options);
        assert_eq!(show(&home.view()), ["More: b"]);
        assert_eq!(
            home.rows().iter().map(|r| r.shown).collect::<Vec<_>>(),
            [false, true]
        );
    }

    #[test]
    fn finita_la_home_si_passa_ai_filtri() {
        let chip = |title: &str| Chip {
            title: title.into(),
            params: Some(title.into()),
            ..Default::default()
        };
        let mut feed = Feed {
            chips: vec![Chip::default(), chip("a"), chip("b")],
            ..Default::default()
        };
        assert!(chip_page(&feed).is_none());
        feed.content.sections = vec![row("Mix", "a b")];
        feed.last.next = Some("1".into());
        assert!(chip_page(&feed).is_none());
        feed.last.next = None;
        let page = chip_page(&feed).unwrap();
        assert_eq!(page.chip.title, "a");
        let content = &mut feed.content;
        add_chip_page(
            content,
            page.chip,
            vec![row("Uguale", "b a"), row("Nuova", "c")],
            None,
            Some("2".into()),
        );
        assert_eq!(content.chip_feeds[0].sections.len(), 1);
        let page = chip_page(&feed).unwrap();
        assert_eq!(
            (page.chip.title.as_str(), page.next.as_deref()),
            ("a", Some("2"))
        );
        add_chip_page(
            &mut feed.content,
            page.chip,
            vec![],
            page.next,
            Some("2".into()),
        );
        assert_eq!(chip_page(&feed).unwrap().chip.title, "b");
    }

    /// Dal vivo, senza account: `cargo test -p kalulu-home -- --ignored --nocapture`.
    #[test]
    #[ignore = "usa la rete"]
    fn dal_vivo() {
        let data = Data::in_memory().unwrap();
        let home = home(&data, Options::default());
        let started = std::time::Instant::now();
        home.load(false).unwrap();
        println!("{:?}", started.elapsed());
        let more = home.load_more();
        let view = home.view();
        for shelf in &view.shelves {
            println!(
                "{:?} {:?} {} {}",
                shelf.style,
                shelf.action,
                shelf.title,
                shelf.items.len()
            );
        }
        println!("{more:?} filtri {} altro {}", view.chips.len(), view.more);
        assert!(view.shelves.len() > 2);
    }
}
