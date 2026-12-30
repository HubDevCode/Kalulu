//! Un link incollato nella ricerca: si apre invece di essere cercato come parole.

use kalulu_lang::{tr, trf};
use super::*;
use kalulu_desktop::Link;
use kalulu_import::{Error as Refused, Importer, One, Provider, Track as Wanted};
use kalulu_spotify::model::Track;
use kalulu_spotify::{Library as Shelves, Source, Target};

/// Chi scrive un link a mano non deve vederlo aprire a metà.
const WAIT: Duration = Duration::from_millis(350);
/// Il catalogo di Apple Music, se il link non dice di che paese è.
const COUNTRY: &str = "IT";
/// Quanti brani si cercano insieme.
const BATCH: usize = 4;
/// I siti che si riconoscono anche senza `https://`.
const SITES: [&str; 9] = ["spotify.com", "spotify.link", "spotify.app.link", "music.apple.com", "youtube.com", "youtu.be", "deezer.com", "deezer.page.link", "tidal.com"];

/// Che cosa si è incollato.
#[derive(Debug, Clone, PartialEq)]
enum Pasted {
    /// YouTube, un invito o un altro link nostro.
    Ours(Link),
    Spotify(Target),
    /// Un link accorciato di Spotify, da seguire.
    Short(String),
    /// Un brano o un artista di Apple Music.
    One(String),
    /// Una playlist o un album di Apple Music, Deezer, Tidal o Amazon Music.
    List(String),
    /// Un link che non porta a musica.
    Unknown,
}

/// Dove porta, letto dalla rete.
enum Reached {
    Track(Box<Track>),
    /// Una lista di Spotify, già pronta, col suo nome.
    List(Source, String),
    /// Una pagina di YouTube Music.
    Page(Found),
    /// Più cose fra cui scegliere.
    Several(String, Vec<Found>),
    /// Brani di un altro servizio, da trovare su YouTube Music.
    Songs(String, Option<Provider>, Vec<Wanted>),
}

pub(super) fn connect(app: &App) {
    app.global::<Catalog>().on_play_results(|at| with(|e| e.play_results(at.max(0) as usize)));
}

fn spotify(uri: &str) -> Pasted {
    match Target::parse(uri) {
        Target::Other => Pasted::Unknown,
        target => Pasted::Spotify(target),
    }
}

/// `None` se il testo non è, tutto intero, un link.
fn read(text: &str) -> Option<Pasted> {
    let text = text.trim().trim_matches(['"', '\'', '<', '>']);
    if text.is_empty() || text.contains(char::is_whitespace) {
        return None;
    }
    if let Some(link) = Link::parse(text) {
        return Some(Pasted::Ours(link));
    }
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("spotify:") {
        return Some(spotify(&format!("spotify:{}", &text["spotify:".len()..])));
    }
    if ["kalulu://", "metrolist://"].iter().any(|s| lower.starts_with(s)) {
        return Some(Pasted::Unknown);
    }
    let start = ["https://", "http://"].into_iter().find(|s| lower.starts_with(s)).map_or(0, str::len);
    let address = &text[start..];
    let (host, path) = address.split_at(address.find(['/', '?', '#']).unwrap_or(address.len()));
    let host = host.to_ascii_lowercase();
    let within = |site: &str| host.strip_suffix(site).is_some_and(|before| before.is_empty() || before.ends_with('.'));
    let known = SITES.into_iter().any(within) || host.contains("music.amazon.");
    if start == 0 && (!known || path.len() < 2) {
        return None;
    }
    let link = format!("https://{address}");
    let (path, query) = path.split('#').next().unwrap_or_default().split_once('?').unwrap_or((path, ""));
    let path = path.split('#').next().unwrap_or_default();
    let mut steps = path.split('/').filter(|s| !s.is_empty()).peekable();
    Some(if within("spotify.link") || within("spotify.app.link") {
        Pasted::Short(link)
    } else if within("spotify.com") {
        while steps.next_if(|s| s.starts_with("intl-") || *s == "embed").is_some() {}
        spotify(&format!("spotify:{}", steps.collect::<Vec<_>>().join(":")))
    } else if within("music.apple.com") {
        steps.next_if(|s| s.len() == 2);
        let song = query.split('&').filter_map(|p| p.strip_prefix("i=")).any(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
        match steps.next().unwrap_or_default() {
            "album" if song => Pasted::One(link),
            "song" | "artist" => Pasted::One(link),
            "album" | "playlist" => Pasted::List(link),
            _ => Pasted::Unknown,
        }
    } else {
        match kalulu_import::provider_of(&link) {
            Some(Provider::Deezer | Provider::Tidal | Provider::Amazon) if known => Pasted::List(link),
            _ => Pasted::Unknown,
        }
    })
}

fn unknown() -> String {
    tr("Kalulu can't open this link. It opens songs, albums, artists and playlists from YouTube Music, Spotify and Apple Music, and invitations to listen together.").into()
}

fn refused(why: Refused) -> String {
    if why == Refused::BadLink { unknown() } else { imports::capital(&why.to_string()) }
}

/// Segue il link fino a ciò che c'è da mostrare. Aspetta la rete.
fn reach(pasted: Pasted, importer: &Importer, shelves: &Shelves, youtube: &YouTube) -> Result<Reached, String> {
    let wrong = |why: kalulu_spotify::model::Error| imports::capital(&why.to_string());
    match pasted {
        Pasted::Ours(_) | Pasted::Unknown | Pasted::Spotify(Target::Other) => Err(unknown()),
        Pasted::Short(link) => match importer.follow(&link).as_deref().and_then(read) {
            Some(found @ Pasted::Spotify(_)) => reach(found, importer, shelves, youtube),
            _ => Err(unknown()),
        },
        // Anche senza account: le pagine pubbliche di Spotify si leggono lo stesso.
        Pasted::Spotify(Target::Track(id)) => shelves.track(&id).map(|t| Reached::Track(Box::new(t))).map_err(wrong),
        Pasted::Spotify(Target::List(source)) => {
            let open = shelves.open(&source);
            let ready = open.info().is_some() || !open.tracks.state().items.is_empty();
            let first = if ready { Ok(true) } else { open.tracks.load_more() };
            match first {
                Ok(_) => Ok(Reached::List(source, open.info().unwrap_or_default().title)),
                // Spento nelle impostazioni: non gli si chiede niente per nessuna strada.
                Err(why @ kalulu_spotify::model::Error::Off) => Err(wrong(why)),
                // La pagina che Spotify fa vedere negli altri siti può andare quando il resto no.
                Err(why) => read_list(&format!("spotify:{source}"), importer).map_err(|_| wrong(why)),
            }
        }
        Pasted::One(link) => match importer.apple(&link, COUNTRY).map_err(refused)? {
            One::Song(song) => Ok(Reached::Songs(Provider::AppleMusic.name().into(), Some(Provider::AppleMusic), vec![song])),
            One::Artist(name) => find_artist(&name, youtube),
        },
        Pasted::List(link) => read_list(&link, importer),
    }
}

/// Di un album si apre quello di YouTube Music, se c'è; di tutto il resto si cercano i brani.
fn read_list(link: &str, importer: &Importer) -> Result<Reached, String> {
    let source = importer.read(link, COUNTRY, &mut |_, _| true).map_err(refused)?;
    if imports::is_album(link)
        && let Ok(album) = importer.album(&source)
    {
        return Ok(Reached::Page(Found::Album(album)));
    }
    Ok(Reached::Songs(source.title, source.provider, source.tracks))
}

fn find_artist(name: &str, youtube: &YouTube) -> Result<Reached, String> {
    let found = youtube.search_only(name, yt::Filter::Artists).map_err(|e| problem(&e))?.items;
    match found.first() {
        None => Err(tr("No results").into()),
        Some(Found::Artist(a)) if a.title.trim().to_lowercase() == name.trim().to_lowercase() => Ok(Reached::Page(found[0].clone())),
        Some(_) => Ok(Reached::Several(name.into(), found)),
    }
}

impl Engine {
    /// Se il testo cercato è un link se ne occupa da qui in poi, e risponde vero.
    pub(super) fn open_pasted(self: &Rc<Self>, text: &str) -> bool {
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_results_title(SharedString::new());
            catalog.set_results_note(SharedString::new());
            catalog.set_link_problem(SharedString::new());
        });
        let Some(pasted) = read(text) else { return false };
        // Le risposte di ciò che si cercava prima non servono più.
        let turn = self.searching.get() + 1;
        self.searching.set(turn);
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_results(Default::default());
            catalog.set_suggestions(Default::default());
            catalog.set_searching(true);
        });
        self.search_timer.start(TimerMode::SingleShot, WAIT, move || {
            let pasted = pasted.clone();
            with(move |e| e.follow_pasted(pasted, turn));
        });
        true
    }

    fn follow_pasted(self: &Rc<Self>, pasted: Pasted, turn: u64) {
        if self.searching.get() != turn {
            return;
        }
        match pasted {
            Pasted::Ours(link) => {
                self.leave_pasted();
                if matches!(link, Link::Song { .. }) {
                    self.toast(tr("Opening the link…"));
                }
                self.open_link(link);
            }
            Pasted::Unknown => self.pasted_failed(&unknown()),
            other => {
                let (importer, shelves, youtube) = (self.importer.clone(), self.reader.library.clone(), self.youtube.clone());
                work(
                    move || reach(other, &importer, &shelves, &youtube),
                    move |e, reached| {
                        if e.searching.get() == turn {
                            e.arrive(reached, turn);
                        }
                    },
                );
            }
        }
    }

    fn arrive(self: &Rc<Self>, reached: Result<Reached, String>, turn: u64) {
        // Chi intanto è andato altrove non va riportato indietro.
        if !self.app.upgrade().is_some_and(|app| app.global::<Nav>().get_page() == Page::Search) {
            return self.leave_pasted();
        }
        match reached {
            Err(why) => self.pasted_failed(&why),
            Ok(Reached::Track(track)) => {
                self.leave_pasted();
                self.show_scanned(*track);
            }
            Ok(Reached::List(source, title)) => {
                self.leave_pasted();
                self.show_list(&source, &title);
            }
            Ok(Reached::Page(found)) => {
                self.leave_pasted();
                self.show(found);
            }
            Ok(Reached::Several(title, found)) => {
                let items = self.items(&found);
                self.ui(|app| {
                    let catalog = app.global::<Catalog>();
                    catalog.set_results_title(title.into());
                    catalog.set_results(items);
                    catalog.set_searching(false);
                });
            }
            Ok(Reached::Songs(title, provider, tracks)) => self.find_pasted(title, provider, tracks, turn),
        }
    }

    /// Il link è aperto: il campo torna vuoto, e tornando indietro si ritrova la ricerca pulita.
    fn leave_pasted(self: &Rc<Self>) {
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_typed(SharedString::new());
            catalog.set_seeking(false);
        });
        self.search("");
    }

    fn pasted_failed(&self, why: &str) {
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_results_title(SharedString::new());
            catalog.set_link_problem(why.into());
            catalog.set_searching(false);
        });
    }

    /// Trova i brani pochi alla volta, in ordine, e li mostra appena ci sono. Non salva niente.
    fn find_pasted(&self, title: String, provider: Option<Provider>, mut tracks: Vec<Wanted>, turn: u64) {
        let total = tracks.len();
        tracks.truncate(STEP);
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_results_title(title.into());
            catalog.set_results_note(tr("Looking for the songs on YouTube Music").into());
        });
        let (importer, stop) = (self.importer.clone(), Arc::new(AtomicBool::new(false)));
        std::thread::spawn(move || {
            #[cfg(target_os = "android")]
            crate::phone::step_aside();
            let mut done = 0;
            for batch in tracks.chunks(BATCH) {
                if stop.load(Relaxed) {
                    return;
                }
                done += batch.len();
                let found = importer.look_for(batch, provider);
                let (over, stop) = (found.is_err() || done == tracks.len(), stop.clone());
                on_screen(move |e| {
                    if e.searching.get() == turn {
                        e.pasted_arrived(found, done, total, over);
                    } else {
                        stop.store(true, Relaxed);
                    }
                });
                if over {
                    return;
                }
            }
        });
    }

    fn pasted_arrived(&self, found: Result<Vec<Option<yt::Song>>, Refused>, done: usize, total: usize, over: bool) {
        let (songs, why) = match found {
            Ok(songs) => (songs, None),
            Err(why) => (Vec::new(), Some(refused(why))),
        };
        let new: Vec<Item> = songs.into_iter().flatten().map(|s| self.item(&Found::Song(s))).collect();
        let Some(app) = self.app.upgrade() else { return };
        let catalog = app.global::<Catalog>();
        let shown = catalog.get_results();
        // Le righe che ci sono già restano ferme.
        match shown.as_any().downcast_ref::<VecModel<Item>>() {
            Some(rows) => new.into_iter().for_each(|row| rows.push(row)),
            None if !new.is_empty() => catalog.set_results(list(new)),
            None => {}
        }
        let here = catalog.get_results().row_count();
        if over && here == 0 {
            let nothing = if total == 1 { tr("I can't find this song on YouTube Music") } else { tr("None of these songs are on YouTube Music") };
            return self.pasted_failed(why.as_deref().unwrap_or(nothing));
        }
        if let Some(why) = &why {
            self.toast(why);
        }
        catalog.set_results_note(if !over { trf!("{done} of {total}", done = done, total = total) } else if here == total { lists::quantity(here) } else { trf!("{found} of {total} songs", found = here, total = total) }.into());
        catalog.set_searching(!over);
    }

    /// Suona i brani di un link da quello toccato in poi.
    fn play_results(&self, at: usize) {
        let Some(app) = self.app.upgrade() else { return };
        let rows: Vec<Item> = app.global::<Catalog>().get_results().iter().collect();
        let found: Vec<Found> = rows.iter().map(|i| self.found(i)).collect();
        let start = songs_of(&found[..at.min(found.len())]).len();
        let songs = songs_of(&found);
        if !songs.is_empty() {
            self.deck.play(songs, start, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "4aawyAB9vmqN3uQ7FjRGTy";

    #[test]
    fn spotify_in_every_form() {
        let track = Some(Pasted::Spotify(Target::Track(ID.into())));
        for link in [
            format!("https://open.spotify.com/track/{ID}?si=abc"),
            format!(" \"https://open.spotify.com/intl-it/track/{ID}\" "),
            format!("open.spotify.com/embed/track/{ID}#x"),
            format!("HTTPS://Open.Spotify.com/track/{ID}/"),
            format!("spotify:track:{ID}"),
        ] {
            assert_eq!(read(&link), track, "{link}");
        }
        let list = |source: Source| Some(Pasted::Spotify(Target::List(source)));
        assert_eq!(read(&format!("https://open.spotify.com/intl-de/album/{ID}")), list(Source::Album(ID.into())));
        assert_eq!(read(&format!("https://open.spotify.com/artist/{ID}")), list(Source::Artist(ID.into())));
        assert_eq!(read(&format!("https://open.spotify.com/user/x/playlist/{ID}?si=1")), list(Source::Playlist(ID.into())));
        assert_eq!(read("https://spotify.link/AbC"), Some(Pasted::Short("https://spotify.link/AbC".into())));
        for link in [format!("https://open.spotify.com/episode/{ID}"), "https://open.spotify.com/track/abc".into(), "https://open.spotify.com".into(), "spotify:track:".into()] {
            assert_eq!(read(&link), Some(Pasted::Unknown), "{link}");
        }
    }

    #[test]
    fn apple_music_and_the_others() {
        for link in ["https://music.apple.com/it/album/uno/12?i=77", "https://music.apple.com/it/album/uno/12?uo=4&i=77#x", "https://geo.music.apple.com/us/song/uno/77", "https://music.apple.com/artist/mina/5"] {
            assert_eq!(read(link), Some(Pasted::One(link.into())), "{link}");
        }
        for link in ["https://music.apple.com/it/album/uno/12", "https://music.apple.com/us/playlist/hits/pl.f4d1", "https://www.deezer.com/playlist/3155776842", "https://tidal.com/browse/album/1", "https://music.amazon.it/playlists/B012345"] {
            assert_eq!(read(link), Some(Pasted::List(link.into())), "{link}");
        }
        assert_eq!(read("music.apple.com/it/album/uno/12"), Some(Pasted::List("https://music.apple.com/it/album/uno/12".into())));
        assert_eq!(read("https://music.apple.com/it/browse"), Some(Pasted::Unknown));
    }

    #[test]
    fn ours_and_what_leads_nowhere() {
        assert!(matches!(read("https://youtu.be/R93xV3v718s?si=x"), Some(Pasted::Ours(Link::Song { .. }))));
        assert!(matches!(read(&kalulu_together::invitation("ROOM1234")), Some(Pasted::Ours(Link::Room(_)))));
        for link in ["https://example.com/", "https://example.com/?to=tidal.com", "https://www.youtube.com/feed/library", "kalulu://qualcosa", "https://notspotify.com/track/x"] {
            assert_eq!(read(link), Some(Pasted::Unknown), "{link}");
        }
    }

    #[test]
    fn words_are_still_searched() {
        for words in ["", "Mina", "AC/DC", "feat.mina", "spotify.com", "Mina https://youtu.be/R93xV3v718s", ID, "P!nk", "什么/是", "24/7?"] {
            assert_eq!(read(words), None, "{words}");
        }
    }
}
