//! Che cosa c'è dietro a una scheda: YouTube Music, questo computer o Spotify.

use kalulu_lang::{tr, trf};
use super::*;
use kalulu_spotify::library::{Card, CardKind, Info, unique};
use kalulu_spotify::model::{Album, Entry, Playlist, Track};
use kalulu_spotify::{Resolver, Source};

pub(super) const LOCAL: &str = "local";
pub(super) const RADIO: &str = "radio";
const SPOTIFY: &str = "spotify:";
/// Una riga della home aperta per intero.
pub(super) const SHELF: &str = "riga:";

#[derive(Clone, PartialEq)]
pub(super) enum Place {
    Here(Found),
    Track(Track),
    Spotify(Source, Card),
    Folder(String),
    Shelf(Vec<Found>),
}

/// Legge le pagine. Va usato fuori dal thread della grafica.
#[derive(Clone)]
pub(super) struct Reader {
    pub youtube: YouTube,
    pub data: Data,
    pub library: kalulu_spotify::Library,
    pub resolver: Resolver,
    pub covers: PathBuf,
    pub cache: AudioCache,
    pub china: kalulu_cina::China,
}

pub(super) fn track_key(track: &Track) -> String {
    format!("{SPOTIFY}track:{}", track.id)
}

pub(super) fn card_key(card: &Card) -> String {
    match card.source() {
        Some(source) => format!("{SPOTIFY}{source}"),
        None => format!("{SPOTIFY}folder:{}", card.id),
    }
}

fn tracks(entries: Vec<Entry>) -> Vec<Track> {
    entries.into_iter().filter_map(|e| e.track).collect()
}

fn mistake(error: kalulu_spotify::model::Error) -> String {
    error.to_string()
}

impl Reader {
    pub fn contents(&self, place: &Place) -> Result<Contents, String> {
        match place {
            Place::Here(Found::Playlist(p)) if p.id == LOCAL => {
                #[cfg(target_os = "android")]
                if !pocket::allowed("music") {
                    return Err(tr("Kalulu can only read the music on your phone if you allow it").into());
                }
                let files = kalulu_files::LocalFiles::new(self.data.clone(), self.covers.clone());
                let songs = files.scan(&music_folders(), |_, _| true).map_err(|e| e.to_string())?;
                Ok(Contents { songs, ..Default::default() })
            }
            Place::Here(Found::Playlist(p)) if p.id == covered::CACHED => Ok(Contents { songs: covered::cached(&self.data, &self.cache), ..Default::default() }),
            Place::Here(Found::Playlist(p)) if p.id == RADIO => self.stations(),
            Place::Here(found) => china::contents(&self.china, &self.data, found)
                .unwrap_or_else(|| contents(&self.youtube, &self.data, found).map_err(|e| problem(&e))),
            Place::Shelf(items) => {
                let songs = songs_of(items);
                let rest: Vec<_> = items.iter().filter(|i| !matches!(i, Found::Song(_))).cloned().collect();
                let related = vec![yt::Section { items: rest, ..Default::default() }];
                Ok(Contents { songs, related, ..Default::default() })
            }
            Place::Track(track) => Ok(Contents { tracks: vec![track.clone()], ..Default::default() }),
            Place::Folder(id) => {
                let items = self.library.playlists(Some(id)).load_all().map_err(mistake)?;
                Ok(Contents { cards: vec![(tr("Inside the folder").into(), items.iter().map(Card::from).collect())], ..Default::default() })
            }
            Place::Spotify(source, card) => {
                let open = self.library.open(source);
                // La prima pagina si vede subito: il resto arriva con `rest`.
                if open.tracks.state().items.is_empty() && open.info().is_none() {
                    open.tracks.load_more().map_err(mistake)?;
                }
                let state = open.tracks.state();
                let info: Info = open.info().unwrap_or_default();
                let songs = if state.complete && let Source::Playlist(id) = source {
                    self.library.local_songs(id)
                } else {
                    Vec::new()
                };
                let mut card = card.clone();
                if !info.title.is_empty() {
                    card.name = info.title;
                }
                card.image = info.image.or(card.image);
                let artist = matches!(source, Source::Artist(_));
                let monthly = info.monthly_listeners.map(|n| trf!("Monthly listeners: {n}", n = kalulu_lang::thousands(n)));
                card.detail = info.owner.or(monthly).or(card.detail);
                card.count = info.track_count.or(card.count);
                let row = |title: &str, cards: Vec<Card>| (title.to_owned(), unique(cards));
                let releases = |all: &[Album]| all.iter().map(Card::from).collect::<Vec<_>>();
                let lists = |all: &[Playlist]| all.iter().map(Card::from).collect::<Vec<_>>();
                Ok(Contents {
                    tracks: tracks(state.items.clone()),
                    unfinished: !state.complete,
                    songs,
                    card: Some(card),
                    // Le righe vuote non si mostrano.
                    cards: vec![
                        row(tr("Albums"), releases(&info.albums)),
                        row(tr("Singles and EPs"), releases(&info.singles)),
                        row(tr("Compilations"), releases(&info.compilations)),
                        row(tr("Artist playlists"), lists(&info.playlists)),
                        row(tr("Featured on"), lists(&info.featured_on)),
                        row(tr("Appears on"), releases(&info.appears_on)),
                        row(tr("Similar artists"), info.related.iter().map(Card::from).collect()),
                    ],
                    biography: info.description.filter(|_| artist),
                    ..Default::default()
                })
            }
        }
    }

    /// Radio dai brani che si ascoltano di più, e per umore.
    fn stations(&self) -> Result<Contents, String> {
        let now = kalulu_data::now_ms();
        let played = self.data.most_played(now - 60 * DAY_MS, now, 12, true).unwrap_or_default();
        let row = |title: &str, songs: Vec<yt::Song>| yt::Section {
            title: Some(title.into()),
            items: songs.into_iter().map(Found::Song).collect(),
            ..Default::default()
        };
        let mut related = vec![
            row(tr("Radio from what you play"), played.into_iter().map(|s| s.song).collect()),
            row(tr("Radio from forgotten favorites"), self.data.forgotten_favorites().unwrap_or_default()),
        ];
        match self.youtube.page("FEmusic_moods_and_genres", None) {
            Ok(mut page) => {
                page.sections.iter_mut().for_each(|s| genres::dress(&self.data, &mut s.items));
                related.extend(page.sections);
            }
            Err(e) if related.iter().all(|s| s.items.is_empty()) => return Err(problem(&e)),
            Err(_) => {}
        }
        Ok(Contents { related, ..Default::default() })
    }

    /// Tutti i brani, trovando su YouTube Music quelli di Spotify.
    pub(super) fn all_songs(&self, place: &Place) -> Result<Vec<yt::Song>, String> {
        match place {
            Place::Here(Found::Playlist(p)) => {
                let c = self.contents(place)?;
                if matches!(c.more, Some(Continuation::List(_))) {
                    return self.youtube.playlist_songs(&p.id, |_| true).map_err(|e| problem(&e));
                }
                Ok(c.songs)
            }
            Place::Here(_) => Ok(self.contents(place)?.songs),
            Place::Shelf(items) => Ok(songs_of(items)),
            Place::Track(track) => Ok(self.resolver.resolve(track).song().cloned().into_iter().collect()),
            Place::Folder(_) => Ok(Vec::new()),
            Place::Spotify(source, _) => {
                let (tracks, own) = self.library.content(source).map_err(mistake)?;
                let mut songs = self.resolver.resolve_list(&tracks, |_, _| true).unwrap_or_default().songs;
                songs.extend(own);
                Ok(songs)
            }
        }
    }
}

impl Engine {
    pub(super) fn place(&self, item: &Item) -> Place {
        let id = item.song.id.as_str();
        if let Some(track) = self.tracks.borrow().get(id) {
            return Place::Track(track.clone());
        }
        if let Some(key) = id.strip_prefix(SHELF) {
            let shelf = self.home.view().shelves.into_iter().find(|s| s.key == key);
            return Place::Shelf(shelf.map(|s| s.items).unwrap_or_default());
        }
        if let Some(folder) = id.strip_prefix("spotify:folder:") {
            return Place::Folder(folder.into());
        }
        if let Some(source) = id.strip_prefix(SPOTIFY).and_then(|s| s.parse().ok()) {
            let card = self.cards.borrow().get(id).cloned().unwrap_or_default();
            return Place::Spotify(source, card);
        }
        Place::Here(self.found(item))
    }

    pub(super) fn card(&self, card: &Card) -> Item {
        let id = card_key(card);
        let count = card.count.map(|n| if n == 1 { tr("1 song").to_owned() } else { trf!("{n} songs", n = n) });
        let (kind, name) = match card.kind {
            CardKind::Album => (Kind::Album, tr("Album")),
            CardKind::Artist => (Kind::Artist, tr("Artist")),
            CardKind::Folder => (Kind::Playlist, tr("Folder")),
            CardKind::Mix => (Kind::Playlist, tr("Mix")),
            CardKind::Playlist | CardKind::Liked => (Kind::Playlist, "Spotify"),
        };
        let note = join([Some(name.into()), card.detail.clone(), count.filter(|_| card.kind != CardKind::Folder)]);
        let title = if card.kind == CardKind::Liked { tr("Spotify favorites") } else { &card.name };
        let art = self.own_cover(&id).or_else(|| card.image.clone());
        if let Some(url) = &art {
            self.covers.borrow_mut().ask(url, self.card_side(), false);
        }
        let song = Song { spotify: true, ..self.look(&id, title, note, art.as_deref()) };
        self.cards.borrow_mut().insert(id, card.clone());
        Item { kind, song }
    }

    pub(super) fn track(&self, track: &Track) -> Song {
        let id = track_key(track);
        let artists = track.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
        let image = track.album.as_ref().and_then(|a| a.image.as_deref());
        if let Some(url) = image {
            self.covers.borrow_mut().ask(url, SMALL, false);
        }
        let mut song = self.look(&id, &track.name, artists, image);
        song.length = tone::clock(track.duration_ms / 1000).into();
        song.gone = track.playable == Some(false);
        self.tracks.borrow_mut().insert(id, track.clone());
        song
    }

    pub(super) fn card_rows(&self, rows: &[(String, Vec<Card>)]) -> Vec<Row> {
        let rows = rows.iter().filter(|r| !r.1.is_empty());
        rows.map(|(title, cards)| Row { title: title.into(), items: list(cards.iter().map(|c| self.card(c)).collect()) }).collect()
    }

    /// Tutti i brani di una scheda, anche quelli da cercare in rete.
    pub(super) fn gather(self: &Rc<Self>, item: &Item, done: impl FnOnce(&Rc<Engine>, Vec<yt::Song>) + Send + 'static) {
        if item.song.id == chosen::KEY {
            return self.gather_chosen(done);
        }
        self.gather_place(self.place(item), done);
    }

    pub(super) fn gather_place(self: &Rc<Self>, place: Place, done: impl FnOnce(&Rc<Engine>, Vec<yt::Song>) + Send + 'static) {
        if let Place::Here(found) = &place
            && let Some(song) = found.song()
        {
            return done(self, vec![song.clone()]);
        }
        let reader = self.reader.clone();
        work(
            move || reader.all_songs(&place),
            move |e, songs| match songs {
                Ok(songs) if songs.is_empty() => e.toast(tr("I can't find it on YouTube Music")),
                Ok(songs) => done(e, songs),
                Err(why) => e.toast(&why),
            },
        );
    }

    /// Suona una lista di Spotify: parte subito il brano scelto, gli altri si trovano man mano.
    pub(super) fn play_spotify(&self, source: &Source, title: &str, c: Contents, start: usize) {
        let more: Option<kalulu_spotify::Pages> = c.unfinished.then(|| {
            let (open, mut from) = (self.reader.library.open(source), Some(c.tracks.len()));
            Box::new(move || {
                let Some(known) = from else { return Ok(None) };
                let all = match open.tracks.load_all() {
                    // Spento: la coda finisce con i brani che ci sono già.
                    Err(kalulu_spotify::model::Error::Off) => return Ok(None),
                    all => tracks(all?),
                };
                from = None;
                Ok(Some(all.into_iter().skip(known).collect()))
            }) as kalulu_spotify::Pages
        });
        self.list_started(source);
        self.playback.play(kalulu_spotify::Request {
            tracks: c.tracks,
            start,
            title: Some(title.into()),
            shuffle: false,
            then: c.songs,
            origin: Some(source.to_string()),
            more,
        });
    }

    /// Finisce di leggere la lista di Spotify aperta.
    pub(super) fn read_rest(&self, source: &Source, turn: u64) {
        let (reader, source) = (self.reader.clone(), source.clone());
        work(
            move || {
                let all = reader.library.open(&source).tracks.load_all();
                let own = if let Source::Playlist(id) = &source { reader.library.local_songs(id) } else { Vec::new() };
                (all, own)
            },
            move |e, (all, own)| {
                if e.opening.get() != turn {
                    return;
                }
                if let Some(all) = log("spotify", all) {
                    let mut o = e.opened.borrow_mut();
                    (o.tracks, o.songs, o.unfinished) = (tracks(all), own, false);
                }
                e.show_songs();
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_leads_back_to_its_list() {
        let card = |kind| Card { kind, id: "37i9".into(), ..Default::default() };
        for kind in [CardKind::Playlist, CardKind::Album, CardKind::Artist, CardKind::Mix, CardKind::Liked] {
            let card = card(kind);
            let back: Source = card_key(&card).strip_prefix(SPOTIFY).unwrap().parse().unwrap();
            assert_eq!(Some(back), card.source());
        }
        assert_eq!(card_key(&card(CardKind::Folder)), "spotify:folder:37i9");
    }
}
