//! Collega l'interfaccia al motore: player, YouTube e libreria.
//! Le richieste lente girano in altri thread e tornano qui, nel thread della grafica.

use kalulu_lang::{tr, trf};
mod accounts;
mod back;
mod china;
mod chosen;
#[cfg(not(target_os = "android"))]
mod copies;
mod corner;
mod covered;
mod desk;
mod desktop;
mod devices;
mod fresh;
mod updating;
mod versions;
mod genres;
mod gift;
mod hearing;
mod scanning;
mod imports;
mod library;
mod lists;
mod mini;
mod minimal;
mod singers;
mod motion;
mod outside;
mod past;
mod places;
#[cfg(not(target_os = "android"))]
mod habits;
#[cfg(target_os = "android")]
mod pocket;
mod pasted;
mod podcasts;
mod prefs;
mod presence;
mod pulse;
mod recap;
mod reel;
mod rooms;
pub(crate) mod share;
mod site;
mod spots;
mod spotify_switch;
pub(crate) mod stage;
mod stats;
mod tone;
mod track;
mod tour;
mod trail;
mod words;

use crate::covers::{Covers, HERO, HERO_FIRST, LARGE, SMALL};
use crate::*;
use chrono::Timelike;
use kalulu_data::Data;
use kalulu_data::{Aliases, SavedItem, SettingsFile, Sort, StoredSong};
use crate::mixing::{self, View};
#[cfg(target_os = "android")]
pub use pocket::{seen, touched};
use accounts::{Access, Choices};
use chosen::Order;
use devices::Deck;
use kalulu_core::{Listening, SpotifyDownloads, Votes};
use kalulu_files::Downloads;
use kalulu_spotify::library::{Card, CardKind};
use places::{Place, Reader};
use kalulu_home::Style as ShelfStyle;
use kalulu_dj::{Analysis, Edit, Mode, Pick, Preset, Style};
use kalulu_player::cache::AudioCache;
use kalulu_player::{self as sound, SystemOutput, Continuation, Event, Online, Output, Preferences, Repeat, Separation, Silent, Status};
use kalulu_youtube::pages::{self as yt, Item as Found};
use kalulu_youtube::{Error, YouTube};
use serde::{Deserialize, Serialize};
use slint::{Color, ModelRc, SharedString, Timer, TimerMode, VecModel, Weak};
#[cfg(not(target_os = "android"))]
use kalulu_player::Controls;
#[cfg(not(target_os = "android"))]
use kalulu_stems as stems;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// Brani mostrati alla volta in una pagina lunga.
const STEP: usize = 100;
/// Copertine chieste in anticipo per la coda.
const AHEAD: usize = 50;
/// Di quanti giorni sono i brani più ascoltati.
const TOP_DAYS: i64 = 365;
const DAY_MS: i64 = 86_400_000;
/// Righe della home caricate da YouTube.
const HOME_ROWS: usize = 12;
/// Le stesse due cose nell'app minimale: il resto arriva scorrendo.
const AHEAD_LIGHT: usize = 8;
const HOME_ROWS_LIGHT: usize = 5;
const COVERS_AT_REST: usize = 40;
const COVERS_WAIT: Duration = Duration::from_millis(120);
const PRESETS: [Preset; 6] =
    [Preset::Smooth, Preset::BeatMatch, Preset::LongMix, Preset::QuickMix, Preset::Club, Preset::Manual];

/// Nell'ordine dei pulsanti; il primo, "Automatica", è `None`.
const TECHNIQUES: [Style; 7] =
    [Style::Blend, Style::Drop, Style::Mashup, Style::Filter, Style::Echo, Style::Fade, Style::Swap];

const PICKS: [Pick; 3] = [Pick::Never, Pick::Loose, Pick::Always];

const LIKED: &str = "liked";
const DOWNLOADED: &str = "downloaded";
const TOP: &str = "top";
const HISTORY: &str = "history";

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    player: sound::Settings,
    volume: f32,
    vinyl: bool,
    /// Col Canvas acceso, sul computer, niente copertina né vinile.
    canvas_only: bool,
    wavy: bool,
    setup_done: bool,
    /// Il giro è stato visto o saltato, e non si riapre più da solo. Chi aggiorna da una versione che non
    /// l'aveva non ha questo segno: lo vede una volta. Non dipende dal numero di versione.
    tour_seen: bool,
    /// Voce e base separate nei mix.
    parts: bool,
    /// Il DJ fa da solo le sue mosse, e quanto si fa sentire da 0 a 1.
    autopilot: bool,
    energy: f64,
    download_likes: bool,
    lyrics: kalulu_lyrics::Options,
    style: words::Style,
    choices: Choices,
    motion: kalulu_visuals::Settings,
    remote: kalulu_remote::Settings,
    library: library::View,
    /// Le scelte per condividere una cosa, e quelle per una frase.
    poster: kalulu_share::Style,
    phrase: kalulu_share::Style,
}

impl Default for Saved {
    fn default() -> Self {
        let mut player = sound::Settings::default();
        player.transition.mode = Mode::Dj;
        Self {
            player,
            volume: 1.0,
            vinyl: true,
            canvas_only: false,
            wavy: true,
            setup_done: false,
            tour_seen: false,
            parts: false,
            autopilot: false,
            energy: 0.6,
            download_likes: false,
            lyrics: Default::default(),
            style: Default::default(),
            choices: Default::default(),
            motion: Default::default(),
            remote: Default::default(),
            library: Default::default(),
            poster: kalulu_share::Style::bare(),
            phrase: kalulu_share::Style::phrase(),
        }
    }
}

/// La pagina aperta.
#[derive(Default)]
struct Opened {
    /// Che cosa si cerca nella lista e in che ordine la si guarda.
    query: String,
    sort: Order,
    place: Option<Place>,
    songs: Vec<yt::Song>,
    /// I brani di una lista di Spotify; `songs` sono quelli da suonare dopo.
    tracks: Vec<kalulu_spotify::model::Track>,
    unfinished: bool,
    more: Option<Continuation>,
    shown: usize,
}

/// Ciò che arriva aprendo un album, una playlist, un artista o un genere.
#[derive(Default)]
struct Contents {
    item: Option<Found>,
    songs: Vec<yt::Song>,
    more: Option<Continuation>,
    related: Vec<yt::Section>,
    /// L'immagine larga di un artista.
    banner: Option<String>,
    // Da Spotify.
    tracks: Vec<kalulu_spotify::model::Track>,
    unfinished: bool,
    card: Option<kalulu_spotify::library::Card>,
    cards: Vec<(String, Vec<kalulu_spotify::library::Card>)>,
    /// Chi è l'artista, in fondo alla sua pagina.
    biography: Option<String>,
}

pub struct Engine {
    app: Weak<App>,
    player: sound::Player,
    /// Il player di qui o il dispositivo che suona al suo posto.
    deck: Deck,
    caster: kalulu_cast::Caster,
    seen_devices: RefCell<Option<(Arc<kalulu_connect::State>, Arc<kalulu_cast::State>)>>,
    visuals: kalulu_visuals::Visuals,
    reel: RefCell<Option<motion::Reel>>,
    /// Il filmato del giro iniziale.
    tour: RefCell<Option<motion::Reel>>,
    pulse: pulse::Pulse,
    sharing: RefCell<share::Sharing>,
    /// Ciò che un altro Kalulu ha pronto per questo telefono.
    gift: RefCell<Option<kalulu_desktop::Gift>>,
    theatre: stage::Theatre,
    sites: site::Sites,
    discords: presence::Discords,
    rooms: rooms::Rooms,
    channels: RefCell<Vec<kalulu_youtube::Profile>>,
    /// Si guardano i videoclip al posto delle copertine; di quale brano, e come fermarlo.
    watching: Cell<bool>,
    /// Il video lo ha chiesto chi ascolta, non il cambio di brano.
    asked_video: Cell<bool>,
    /// Il Canvas è stato appena acceso: se il brano non ne ha uno va detto.
    asked_canvas: Cell<bool>,
    watched: RefCell<String>,
    video: RefCell<Option<Arc<AtomicBool>>>,
    beat: motion::Beat,
    /// L'immagine e il filmato in cima alla pagina di un artista.
    portrait: RefCell<Vec<String>>,
    /// Quale si vede, contando anche la misura: non si torna mai a una peggiore.
    portrait_rank: Cell<usize>,
    /// Quanti pixel veri ci sono in uno dell'interfaccia.
    dense: Cell<f32>,
    artist_reel: RefCell<Option<motion::Reel>>,
    remote: kalulu_remote::Remote,
    /// Fino a quando cercare TV e casse per un programma che le ha chieste, anche a elenco chiuso.
    look_around: Cell<Option<Instant>>,
    crashes: kalulu_desktop::Crashes,
    shortcuts: RefCell<kalulu_desktop::Shortcuts>,
    #[cfg(unix)]
    colors: RefCell<Option<kalulu_desktop::matugen::Watch>>,
    /// Il volume prima di togliere l'audio.
    loud: Cell<f32>,
    /// Il riepilogo aperto, la coda da rimettere alla fine e il brano che fa sentire.
    told: RefCell<Option<recap::Told>>,
    fade: recap::Fade,
    before_recap: RefCell<Option<(sound::Session, bool)>>,
    recap_song: RefCell<Option<String>>,
    /// I nomi degli artisti cambiati a mano.
    aliases: RefCell<Aliases>,
    /// Gli artisti tra cui si sta scegliendo.
    singing: RefCell<Vec<yt::ArtistRef>>,
    /// La libreria com'è mostrata.
    shelves: RefCell<library::Shelves>,
    youtube: YouTube,
    data: Data,
    settings_file: SettingsFile<Saved>,
    session_file: SettingsFile<sound::Session>,
    saved: RefCell<Saved>,
    covers: RefCell<Covers>,
    online: Arc<Online>,
    /// Che cosa non far mai suonare da sola alla radio.
    filter: Arc<Mutex<kalulu_home::filter::Options>>,
    home: kalulu_home::Home,
    finder: kalulu_lyrics::Finder,
    words: words::Words,
    levels: Rc<VecModel<f32>>,
    /// L'equalizzatore da disegnare.
    tone: Rc<RefCell<kalulu_player::Equalizer>>,
    downloads: Arc<Downloads>,
    spotify_downloads: Arc<SpotifyDownloads>,
    spotify: kalulu_spotify::Spotify,
    china: kalulu_cina::China,
    china_rows: RefCell<Vec<(kalulu_cina::Service, kalulu_cina::Row, yt::Section)>>,
    china_error: RefCell<Option<String>>,
    /// Che cosa cerca ogni filtro.
    scopes: RefCell<Vec<china::Scope>>,
    playback: kalulu_spotify::Playback,
    likes: kalulu_spotify::Likes,
    reader: Reader,
    votes: Votes,
    playlists: kalulu_core::Playlists,
    importer: kalulu_import::Importer,
    /// Che cosa si sta scegliendo di importare.
    desk: RefCell<imports::Desk>,
    /// Il brano di Spotify di cui si sceglie la versione di YouTube.
    versions: RefCell<versions::Desk>,
    auto_backup: kalulu_data::AutoBackup,
    /// La cartella scelta per le copie, letta anche da chi le fa.
    outside: Arc<std::sync::Mutex<String>>,
    /// L'ultima volta non ci si è riusciti a scrivere.
    outside_trouble: Cell<bool>,
    /// Le copie mostrate, nell'ordine in cui si vedono.
    copies: RefCell<Vec<copies::Found>>,
    /// La copia scelta, finché non si dice se sostituire o unire.
    restoring: RefCell<Option<PathBuf>>,
    scrobbler: Arc<kalulu_services::Scrobbler>,
    listening: Listening,
    together: kalulu_together::Together,
    recognizer: Arc<kalulu_services::Recognizer>,
    hearing: RefCell<Option<Arc<AtomicBool>>>,
    /// La fotocamera che cerca un codice, e quante volte si è cominciato a leggerne uno.
    scanner: RefCell<Option<scanning::Scanner>>,
    reading: Cell<u64>,
    /// Il brano riconosciuto, finché lo si guarda.
    matched: RefCell<Option<kalulu_services::Recognized>>,
    /// I brani che somigliano a ciò che si è canticchiato, con la percentuale.
    hummed: RefCell<Vec<hearing::Guess>>,
    access: Access,
    /// I brani scelti nella lista aperta.
    chosen: RefCell<HashSet<String>>,
    /// La grandezza della finestra prima di rimpicciolirla.
    big: Cell<slint::PhysicalSize>,
    /// Come annullare l'ultima cosa fatta.
    undo: RefCell<Option<lists::Undo>>,
    /// Liste e brani di Spotify mostrati.
    cards: RefCell<HashMap<String, kalulu_spotify::library::Card>>,
    tracks: RefCell<HashMap<String, kalulu_spotify::model::Track>>,
    /// Tutto ciò che è stato mostrato, per ritrovarlo dal suo codice quando lo si tocca.
    known: RefCell<HashMap<String, Found>>,
    opened: RefCell<Opened>,
    state: RefCell<Arc<sound::State>>,
    playing: RefCell<String>,
    /// La transizione mostrata nel DJ Mixer.
    view: Rc<RefCell<Option<View>>>,
    edits: RefCell<HashMap<(String, String), Edit>>,
    /// Il secondo brano della coppia mostrata nel DJ Mixer.
    shown_next: RefCell<Option<String>>,
    /// La coppia mostrata resta ferma: si sta mescolando o ha appena finito.
    frozen: Cell<bool>,
    mix_ended: Cell<Option<Instant>>,
    /// Dove sta il modello che separa le voci, e lo scaricamento in corso.
    #[cfg(not(target_os = "android"))]
    models: PathBuf,
    #[cfg(not(target_os = "android"))]
    fetching: RefCell<Option<Arc<AtomicBool>>>,
    /// Quanti cambi ci sono stati: una risposta vecchia non sostituisce quella nuova.
    opening: Cell<u64>,
    counting: Cell<u64>,
    searching: Cell<u64>,
    search_timer: Timer,
    settings_timer: Timer,
    podcast_timer: Timer,
    shows: podcasts::Shows,
    again: fresh::Again,
    updating: updating::Updating,
    /// Di chi è lo sfondo sfocato.
    hazed: RefCell<String>,
    prefs: prefs::Prefs,
    trail: RefCell<trail::Trail>,
    /// Le righe della home e la loro impronta, per cambiare solo quelle nuove.
    home_rows: Rc<VecModel<HomeShelf>>,
    home_prints: RefCell<Vec<String>>,
    /// Le righe della home smontate perché lontane, nell'app minimale.
    home_far: RefCell<HashSet<usize>>,
    /// Gli ascolti letti dalla cronologia.
    heard: RefCell<past::Heard>,
    /// Quanto occupano scarichi e copie, contato l'ultima volta.
    space: Cell<accounts::Space>,
    /// La grandezza di tutto rispetto a quella dello schermo.
    density: Cell<f32>,
    fonts: RefCell<Vec<String>>,
    timers: RefCell<Vec<Timer>>,
    #[cfg(not(target_os = "android"))]
    _controls: Option<Controls>,
    #[cfg(not(target_os = "android"))]
    habits: habits::Habits,
    #[cfg(not(target_os = "android"))]
    corner: corner::Desk,
}

thread_local! {
    static ENGINE: RefCell<Option<Rc<Engine>>> = const { RefCell::new(None) };
}

/// Fa qualcosa col motore dal thread della grafica, da qualunque thread si parta.
fn on_screen(job: impl FnOnce(&Rc<Engine>) + Send + 'static) {
    slint::invoke_from_event_loop(move || with(job)).ok();
}

fn with(job: impl FnOnce(&Rc<Engine>)) {
    if let Some(engine) = ENGINE.with_borrow(Clone::clone) {
        job(&engine);
    }
}

/// Lavora in un altro thread e usa il risultato qui.
fn work<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(&Rc<Engine>, T) + Send + 'static,
) {
    std::thread::spawn(move || {
        #[cfg(target_os = "android")]
        crate::phone::step_aside();
        let result = job();
        on_screen(move |e| done(e, result));
    });
}

fn log<T, E: std::fmt::Display>(what: &str, result: Result<T, E>) -> Option<T> {
    result.map_err(|e| eprintln!("{what}: {e}")).ok()
}

fn dir(variable: &str, fallback: &str) -> PathBuf {
    let base = std::env::var_os(variable).map(PathBuf::from).filter(|p| p.is_absolute());
    #[cfg(windows)]
    if base.is_none() {
        use kalulu_windows::{Folder, folder};
        // Le impostazioni possono seguire l'utente da un computer all'altro, il resto no.
        let own = folder(if variable == "XDG_CONFIG_HOME" { Folder::Roaming } else { Folder::Local }).unwrap_or_default().join("Kalulu");
        return if variable == "XDG_CACHE_HOME" { own.join("cache") } else { own };
    }
    base.unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join(fallback)).join("kalulu")
}

/// Dove Kalulu tiene libreria, accessi e font.
pub(crate) fn data_folder() -> PathBuf {
    dir("XDG_DATA_HOME", ".local/share")
}

/// Menu e icone di partenza, per le schermate.
pub fn sample_spots(app: &App) {
    spots::fill(app, &Default::default(), &spots::icons());
}

/// Una raccolta d'esempio, per le schermate.
pub fn sample_collection(cover: &str) -> crate::Item {
    covered::sample(cover)
}

/// Impostazioni d'esempio, per le schermate.
pub fn sample_prefs(app: &App) {
    prefs::sample(app);
    tour::sample(app);
    updating::sample(app);
}

/// Dove sta la musica che c'è già.
pub(crate) fn music_folders() -> Vec<PathBuf> {
    #[cfg(target_os = "android")]
    return crate::phone::music_folders();
    #[cfg(not(target_os = "android"))]
    kalulu_files::local::music_folders()
}

fn default_downloads() -> PathBuf {
    #[cfg(target_os = "android")]
    let folder = crate::phone::shared_folder("downloads");
    #[cfg(not(target_os = "android"))]
    let folder = music_folders().into_iter().next();
    folder.unwrap_or_else(data_folder).join("Kalulu")
}

/// Apre l'app vera.
pub fn start(app: &App) -> Result<(), Box<dyn std::error::Error>> {
    let (config, data_dir, cache) =
        (dir("XDG_CONFIG_HOME", ".config"), data_folder(), dir("XDG_CACHE_HOME", ".cache"));
    std::fs::create_dir_all(&data_dir)?;
    let settings_file = SettingsFile::<Saved>::new(config.join("impostazioni.json"));
    let session_file = SettingsFile::<sound::Session>::new(data_dir.join("coda.json"));
    let mut saved = settings_file.load();
    // La prima volta si racconta nella lingua del dispositivo, se c'è: si cambia nella configurazione. Chi ha già
    // Kalulu resta com'è.
    if !saved.setup_done && saved.choices.app_language.is_empty() {
        let tag = crate::fonts::system_language();
        saved.choices.app_language = tag.split(['-', '_', '.']).next().unwrap_or_default().to_lowercase();
    }
    updating::speak(&saved.choices.app_language);
    let data = Data::open(&data_dir.join("kalulu.db"))?;
    std::fs::create_dir_all(&config)?;
    let crashes = kalulu_desktop::Crashes::new(data_dir.join("errori"));
    crashes.install(env!("CARGO_PKG_VERSION"));
    let (pairs, clients) = (data_dir.join("dispositivi.json"), data_dir.join("programmi.json"));
    let speakers = data_dir.join("sendspin.json");

    let youtube = YouTube::new(saved.choices.locale(), Some(cache.join("youtube")));
    youtube.warm();
    youtube.set_token_provider(Some(kalulu_token::PageTokens::beside_app()));
    let access = Access::load(data_dir.join("accessi.json"));
    youtube.set_account(access.google());
    let filter = Arc::new(Mutex::new(saved.choices.filter.clone()));
    let (files, blocked, rules) = (data.clone(), data.clone(), filter.clone());
    let library = Online::new(
        youtube.clone(),
        AudioCache::new(cache.join("audio")),
        Box::new(move |song| kalulu_files::find(&files, song)),
        Box::new(move |songs| {
            let rules = rules.lock().unwrap().clone();
            match kalulu_home::filter::Filter::load(&blocked, rules) {
                Ok(filter) => filter.songs(songs),
                Err(_) => songs,
            }
        }),
    );
    library.set_preferences(saved.choices.preferences());
    // Senza audio l'app si apre lo stesso, per sfogliare.
    let output: Box<dyn Output> = match SystemOutput::open(None) {
        Ok(output) => Box::new(output),
        Err(e) => {
            eprintln!("audio: {e}");
            Box::new(Silent::new(1.0, false))
        }
    };
    let progress = data.clone();
    library.set_resume(Box::new(move |song| podcasts::resume(&progress, song)));
    let player = sound::Player::new(library.clone(), output, saved.used().player);
    player.set_volume(saved.volume);
    let events = player.subscribe();
    #[cfg(not(target_os = "android"))]
    let controls = Controls::start(
        player.clone(),
        || on_screen(|e| e.bring_window()),
        || {
            slint::invoke_from_event_loop(|| slint::quit_event_loop().unwrap_or(())).ok();
        },
    );

    let (covers, backups) = (data_dir.join("copertine"), data_dir.join("copie"));
    let folder = if saved.choices.folder.is_empty() { default_downloads() } else { PathBuf::from(&saved.choices.folder) };
    let downloads = Arc::new(Downloads::new(library.clone(), data.clone(), folder.clone(), covers.clone()));
    let china = kalulu_cina::China::new(youtube.clone(), data.clone());
    for (service, account) in access.china() {
        china.set_account(service, Some(account));
    }
    china.set_alone(!saved.choices.china_only().is_empty());
    library.set_elsewhere(Box::new(china.clone()));
    let words = china.clone();
    let finder = kalulu_lyrics::Finder::new(youtube.clone(), data.clone(), saved.lyrics.clone());
    finder.set_elsewhere(Box::new(move |id| {
        let found = words.words(id).map_err(|e| e.to_string())?;
        Ok(found.map(|w| kalulu_lyrics::Raw { lines: w.lines, timed: w.timed, translated: w.translated }))
    }));
    let spotify = access.spotify();
    // Prima di qualunque richiesta.
    spotify.set_enabled(saved.choices.use_spotify);
    let resolver = kalulu_spotify::Resolver::new(Arc::new(youtube.clone()), data.clone());
    let shelves = kalulu_spotify::Library::new(spotify.clone(), data.clone(), resolver.clone());
    let changed = shelves.clone();
    let likes = kalulu_spotify::Likes::new(
        Arc::new(spotify.clone()),
        resolver.clone(),
        data.clone(),
        saved.choices.likes(),
        Box::new(move |added, removed| changed.liked_changed(added, removed)),
    );
    likes.set_link(if spotify.is_enabled() { access.link() } else { kalulu_spotify::Link::Paused });
    let to_spotify = likes.clone();
    let votes = Votes::new(youtube.clone(), data.clone(), move |id, liked| to_spotify.voted(id, liked));
    votes.set_options(saved.choices.votes());
    let read = shelves.clone();
    let spotify_downloads =
        SpotifyDownloads::new(resolver.clone(), downloads.clone(), move |s| read.content(s).map(|c| c.0));
    spotify_downloads.start();
    let (scrobbler, expired) = kalulu_services::Scrobbler::new(data.clone(), access.keys());
    let scrobbler = Arc::new(scrobbler);
    let (discord, discord_news) = kalulu_services::Discord::new();
    discord.set_account(access.discord().map(|a| a.tokens));
    let listening = Listening::new(
        player.clone(),
        youtube.clone(),
        data.clone(),
        scrobbler.clone(),
        discord.clone(),
        Default::default(),
        saved.choices.listening(access.scrobble()),
    );
    let (together, room) = kalulu_together::Together::new(player.clone(), data.clone());
    let home = kalulu_home::Home::new(
        Arc::new(youtube.clone()),
        Some(shelves.clone()),
        data.clone(),
        kalulu_home::Titles::current(),
        saved.choices.home(),
    );

    let playlists = kalulu_core::Playlists::new(youtube.clone(), data.clone());
    let importer = kalulu_import::Importer::new(
        youtube.clone(),
        data.clone(),
        kalulu_files::LocalFiles::new(data.clone(), covers.clone()),
        playlists.clone(),
        votes.clone(),
        || on_screen(|e| e.show_import()),
    );
    let settings = config.join("impostazioni.json");
    let outside = Arc::new(std::sync::Mutex::new(saved.choices.backup_folder.clone()));
    let auto_backup = kalulu_data::AutoBackup::start(
        data.clone(),
        backups,
        saved.choices.auto_backup(),
        move || std::fs::read_to_string(&settings).unwrap_or_else(|_| "{}".into()),
        {
            let (data, outside) = (data.clone(), outside.clone());
            move |made| {
                let made = log("automatic backup", made);
                let to = outside.lock().unwrap().clone();
                copies::deliver(&data, made.as_deref(), &to);
            }
        },
    );
    if saved.choices.auto_backup().is_some() && !saved.choices.backup_folder.is_empty() {
        // L'ultima può non esserci arrivata: il disco era staccato, o Kalulu si è chiuso prima.
        let (data, here, to) = (data.clone(), auto_backup.folder().to_path_buf(), saved.choices.backup_folder.clone());
        std::thread::spawn(move || copies::deliver(&data, copies::newest(&here).as_deref(), &to));
    }

    let account = if youtube.is_authenticated() { kalulu_connect::Account::Unresolved } else { kalulu_connect::Account::Anonymous };
    let connect_to = kalulu_connect::Connect::new(player.clone(), pairs, account);
    let visuals =
        kalulu_visuals::Visuals::new(youtube.clone(), data.clone(), cache.join("filmati"), Box::new(|| on_screen(|e| e.show_clip())));
    if spotify.has_account() {
        visuals.set_spotify(Some(spotify.clone()));
    }
    let remote = kalulu_remote::Remote::with_desk(
        kalulu_remote::Parts {
            youtube: youtube.clone(),
            data: data.clone(),
            files: kalulu_files::LocalFiles::new(data.clone(), covers.clone()),
            playlists: playlists.clone(),
            votes: votes.clone(),
            deck: Box::new(player.clone()),
        },
        clients,
        Arc::new(desk::Console::new()),
    );

    minimal::settle(saved.choices.minimal);
    let engine = Rc::new(Engine {
        deck: Deck::new(player.clone(), connect_to),
        caster: kalulu_cast::Caster::new(player.clone(), kalulu_cast::DEFAULT_PORT, Some(speakers)),
        seen_devices: Default::default(),
        visuals,
        reel: Default::default(),
        tour: Default::default(),
        pulse: Default::default(),
        sharing: Default::default(),
            gift: Default::default(),
        theatre: Default::default(),
        sites: Default::default(),
        discords: presence::Discords::new(discord),
        rooms: Default::default(),
        channels: Default::default(),
        watching: Default::default(),
        asked_video: Default::default(),
        asked_canvas: Default::default(),
        watched: Default::default(),
        video: Default::default(),
        beat: Arc::new(Mutex::new((0, Instant::now(), false))),
        portrait: Default::default(),
        portrait_rank: Default::default(),
        dense: Cell::new(app.global::<Look>().get_dense()),
        artist_reel: Default::default(),
        remote,
        look_around: Default::default(),
        crashes,
        shortcuts: Default::default(),
        #[cfg(unix)]
        colors: Default::default(),
        loud: Cell::new(1.0),
        told: Default::default(),
        fade: Default::default(),
        before_recap: Default::default(),
        recap_song: Default::default(),
        singing: Default::default(),
        aliases: RefCell::new(log("artist names", data.aliases()).unwrap_or_default()),
        shelves: Default::default(),
        playlists,
        importer,
        desk: Default::default(),
        versions: Default::default(),
        auto_backup,
        outside,
        outside_trouble: Default::default(),
        copies: Default::default(),
        restoring: Default::default(),
        online: library.clone(),
        filter,
        home,
        finder,
        words: Default::default(),
        levels: Rc::new(VecModel::from(vec![0.0; kalulu_player::equalizer::SPECTRUM.len()])),
        tone: Default::default(),
        downloads,
        spotify_downloads,
        spotify,
        china: china.clone(),
        china_rows: Default::default(),
        china_error: Default::default(),
        scopes: Default::default(),
        playback: kalulu_spotify::Playback::new(resolver.clone(), player.clone(), data.clone()),
        likes,
        reader: Reader { youtube: youtube.clone(), data: data.clone(), library: shelves, resolver, covers, cache: library.cache.clone(), china },
        votes,
        scrobbler,
        listening,
        together,
        recognizer: Arc::new(kalulu_services::Recognizer::new(youtube.clone(), data.clone())),
        hearing: Default::default(),
        scanner: Default::default(),
        reading: Default::default(),
        hummed: Default::default(),
        matched: Default::default(),
        access,
        undo: Default::default(),
        chosen: Default::default(),
        big: Default::default(),
        cards: Default::default(),
        tracks: Default::default(),
        podcast_timer: Default::default(),
        shows: Default::default(),
        again: Default::default(),
        updating: updating::Updating::new(data.clone(), &cache),
        hazed: Default::default(),
        app: app.as_weak(),
        player,
        youtube,
        data,
        settings_file,
        session_file,
        saved: RefCell::new(saved),
        covers: RefCell::new(Covers::new(cache.join("copertine"), || on_screen(|e| e.covers_ready()))),
        known: Default::default(),
        opened: Default::default(),
        state: Default::default(),
        playing: Default::default(),
        view: Default::default(),
        edits: Default::default(),
        shown_next: Default::default(),
        frozen: Default::default(),
        mix_ended: Default::default(),
        #[cfg(not(target_os = "android"))]
        models: cache.join("modelli"),
        #[cfg(not(target_os = "android"))]
        fetching: Default::default(),
        opening: Default::default(),
        counting: Default::default(),
        searching: Default::default(),
        search_timer: Default::default(),
        settings_timer: Default::default(),
        prefs: Default::default(),
        trail: Default::default(),
        home_rows: Default::default(),
        home_prints: Default::default(),
        home_far: Default::default(),
        heard: Default::default(),
        space: Default::default(),
        density: Cell::new(1.0),
        fonts: RefCell::new(crate::fonts::load()),
        timers: Default::default(),
        #[cfg(not(target_os = "android"))]
        _controls: log("desktop controls", controls),
        #[cfg(not(target_os = "android"))]
        habits: Default::default(),
        #[cfg(not(target_os = "android"))]
        corner: Default::default(),
    });
    ENGINE.set(Some(engine.clone()));
    #[cfg(target_os = "android")]
    {
        pocket::connect(app);
        pocket::explain(&engine.saved.borrow().choices.phone);
        pocket::leap(&engine.saved.borrow().choices);
        if engine.minimal() {
            pocket::calm(true);
        }
        pocket::follow(engine.deck.clone(), &engine.player, engine.data.clone());
    }
    #[cfg(not(target_os = "android"))]
    {
        habits::connect();
        engine.show_icon();
    }
    app.global::<Sound>().set_levels(engine.levels.clone().into());
    app.global::<Catalog>().set_shelves(engine.home_rows.clone().into());
    #[cfg(unix)]
    engine.watch_colors();
    engine.fill(app);
    engine.fill_motion(app);
    engine.fill_outside(app);
    engine.tell_account();
    engine.invite_recap();
    engine.tell_crash();
    engine.use_choices();
    engine.start_clocks();
    connect(app);
    app.global::<Nav>().set_page([Page::Home, Page::Search, Page::Library][engine.saved.borrow().choices.first_page.clamp(0, 2) as usize]);
    std::thread::spawn(move || {
        for event in events {
            on_screen(move |e| e.heard(event));
        }
    });
    engine.load_edits();
    engine.switch_parts();
    engine.steer();
    engine.wake();
    let reader = engine.reader.clone();
    engine.playback.resume(move |origin| {
        let source = origin.parse().map_err(|()| kalulu_spotify::model::Error::NotLoggedIn)?;
        reader.library.content(&source)
    });
    engine.follow_room(room);
    engine.follow_downloads();
    presence::follow(discord_news);
    engine.follow(expired, |e, _| e.toast(tr("Your sign-in to the listening profile has expired: do it again from settings")));
    engine.follow(engine.likes.subscribe(), |e, _| e.show_accounts());
    engine.follow(engine.home.subscribe(), |e, ()| e.show_home());
    engine.search("");
    engine.show_setup();
    engine.show_podcasts();
    // Serve solo a condividere: nell'app minimale si aspetta di averne bisogno.
    if !crate::still() {
        std::thread::spawn(kalulu_share::families);
    }
    engine.show_downloads();
    engine.sync_votes();
    engine.find_photo();
    engine.load_home(false);
    engine.load_library();
    engine.first_look();
    let data = engine.data.clone();
    work(move || kalulu_home::filter::refresh_ai_list(&data, false), |e, new| {
        if new {
            e.home.contents_changed();
        }
    });
    Ok(())
}

/// L'icona di sistema e la chiusura, per chi ha una finestra vera.
#[cfg(not(target_os = "android"))]
pub fn dock() {
    with(|e| e.dock());
}

/// Kalulu è stato riaperto, magari con un link.
pub fn called(link: Option<String>) {
    on_screen(move |e| {
        #[cfg(not(target_os = "android"))]
        e.bring_window();
        #[cfg(target_os = "android")]
        e.ui(|app| {
            log("finestra", app.show());
            app.window().set_minimized(false);
        });
        if let Some(link) = link {
            match kalulu_desktop::Link::parse(&link) {
                Some(link) => e.open_link(link),
                None => e.toast(tr("This isn't a Kalulu link")),
            }
        }
    });
}

/// Da chiamare quando la finestra si chiude.
pub fn stop() {
    with(|e| {
        e.saved.borrow_mut().choices.was_playing = e.state.borrow().playing;
        e.save_session();
        e.save_settings();
        e.player.stop();
        e.discords.link.close();
        #[cfg(not(target_os = "android"))]
        e.leave_tray();
    });
    ENGINE.set(None);
}

fn connect(app: &App) {
    accounts::connect(app);
    copies::connect(app);
    mini::connect(app);
    site::connect(app);
    desktop::connect(app);
    devices::connect(app);
    hearing::connect(app);
    scanning::connect(app);
    singers::connect(app);
    chosen::connect(app);
    imports::connect(app);
    library::connect(app);
    lists::connect(app);
    motion::connect(app);
    past::connect(app);
    pasted::connect(app);
    podcasts::connect(app);
    prefs::connect(app);
    presence::connect(app);
    outside::connect(app);
    recap::connect(app);
    rooms::connect(app);
    share::connect(app);
    gift::connect(app);
    stage::connect(app);
    stats::connect(app);
    tone::connect(app);
    tour::connect(app);
    trail::connect(app);
    fresh::connect(app);
    updating::connect(app);
    versions::connect(app);
    words::connect(app);
    let (player, catalog, nav) = (app.global::<Player>(), app.global::<Catalog>(), app.global::<Nav>());
    player.on_toggle(|| with(|e| e.deck.toggle()));
    player.on_seek(|at| {
        with(|e| {
            let length = e.position().duration_ms;
            e.deck.seek((f64::from(at) * length as f64) as u64);
        })
    });
    player.on_play(|at| with(|e| e.deck.play_index(at.max(0) as usize)));
    player.on_skip(|by| with(|e| e.skip(by)));
    player.on_change(|by| with(|e| e.change_song(by)));
    player.on_like(|| {
        with(|e| {
            let song = e.state.borrow().song.clone();
            if let Some(song) = song {
                e.like(&song);
            }
        })
    });
    player.on_toggle_shuffle(|| with(|e| e.deck.toggle_shuffle()));
    player.on_cycle_repeat(|| with(|e| e.deck.cycle_repeat()));
    player.on_set_volume(|v| {
        with(|e| {
            if e.deck.remote().is_none() {
                e.saved.borrow_mut().volume = v;
            }
            e.deck.set_volume(v);
            #[cfg(not(target_os = "android"))]
            e.heed_volume(v);
        })
    });
    player.on_start(|item| with(|e| e.start_item(&item)));
    player.on_radio(|song| with(|e| e.with_song(&song, |e, s| e.deck.play_radio(s))));
    player.on_play_next(|song| with(|e| e.with_song(&song, |e, s| e.deck.play_next(vec![s]))));
    player.on_enqueue(|song| with(|e| e.with_song(&song, |e, s| e.deck.add_to_queue(vec![s]))));

    let mix = app.global::<Mix>();
    mix.on_parts_changed(|| with(|e| e.switch_parts()));

    let mixing = app.global::<Mixing>();
    let view = ENGINE.with_borrow(|e| e.as_ref().map(|e| e.view.clone())).unwrap_or_default();
    mixing.on_shape(move |deck, lane, w, h, _| {
        view.borrow().as_ref().map(|v| v.shape(deck as usize, lane, w, h)).unwrap_or_default().into()
    });
    mixing.on_set_bars(|bars| with(|e| e.change_mix(|edit, _| edit.bars = bars.clamp(1, 32) as u32)));
    mixing.on_choose_look(|i| {
        with(|e| match usize::try_from(i - 1).ok().and_then(|i| kalulu_dj::Look::ALL.get(i)) {
            Some(look) => e.change_mix(|edit, _| (edit.curves, edit.technique) = (look.curves(), None)),
            // I punti di prima non vanno bene per queste: li sceglie il DJ.
            None if i > 0 => {
                let style = match i as usize - kalulu_dj::Look::ALL.len() {
                    1 => Style::Drop,
                    2 => Style::Mashup,
                    _ => Style::Swap,
                };
                e.set_edit(Some(Edit { bars: 16, technique: Some(style), ..Default::default() }))
            }
            None => e.set_edit(None),
        })
    });
    mixing.on_choose(|lane, i| with(|e| e.change_mix(|edit, _| {
        edit.technique = None;
        mixing::choose(&mut edit.curves, lane, i as usize)
    })));
    mixing.on_nudge(|deck, beats| with(|e| e.change_mix(|edit, view| view.nudge(edit, deck as usize, beats))));
    mixing.on_listen(|| {
        with(|e| {
            if let Some(v) = e.view.borrow().as_ref() {
                e.deck.seek((v.before() * 1000.0) as u64);
                e.deck.resume();
            }
        })
    });

    catalog.on_search(|text| with(|e| e.search(text.trim())));
    catalog.on_retry(|| with(|e| e.load_home(true)));
    catalog.on_search_podcasts(|text| with(|e| e.search_podcasts(text.trim())));
    catalog.on_shelf_action(|key| with(|e| e.shelf_action(&key)));
    catalog.on_load_more_home(|| with(|e| e.load_more_home()));
    catalog.on_shelf_near(|at, near| with(|e| e.shelf_near(at as usize, near)));
    catalog.on_home_rested(|| with(|e| e.home_rested()));
    catalog.on_surprise(|| {
        with(|e| match e.home.surprise() {
            Some(song) => e.deck.play_radio(song),
            None => e.toast(tr("Home isn't ready yet")),
        })
    });
    catalog.on_open(|item| with(|e| e.open(&item)));
    catalog.on_play(|at| with(|e| e.play_opened(at.max(0) as usize)));
    catalog.on_more(|| {
        with(|e| {
            e.opened.borrow_mut().shown += STEP;
            e.show_songs();
        })
    });
    catalog.on_save(|| with(|e| e.save_opened()));

    nav.on_hide_bars(|hide| {
        #[cfg(target_os = "android")]
        kalulu_phone::ask("bars", if hide { "hide" } else { "" });
        #[cfg(not(target_os = "android"))]
        let _ = hide;
    });
    nav.on_settings_changed(|| with(|e| e.settings_changed()));
    nav.on_setup_done(|| {
        with(|e| {
            e.saved.borrow_mut().setup_done = true;
            e.ui(|app| app.global::<crate::Start>().set_covers(Default::default()));
            e.save_settings();
            if !e.minimal() {
                e.begin_tour();
            }
        })
    });
    app.global::<Look>().on_rescaled(|| with(|e| e.rescaled()));
    nav.on_show_artists(|item| with(|e| e.show_artists_of(&item)));
    nav.on_show_artist(|song| {
        with(|e| {
            e.with_song(&song, |e, s| {
                if let Some(artist) = s.artists.into_iter().find(|a| a.id.is_some()) {
                    let found = yt::Artist { id: artist.id.unwrap_or_default(), title: artist.name, ..Default::default() };
                    let item = e.item(&Found::Artist(found));
                    e.ui(|app| app.global::<Nav>().invoke_show(item));
                }
            })
        })
    });
}

impl Engine {
    fn ui(&self, job: impl FnOnce(&App)) {
        if let Some(app) = self.app.upgrade() {
            job(&app);
        }
    }

    /// Porta nel thread della grafica ciò che arriva da un altro pezzo del motore.
    fn follow<T: Send + 'static>(&self, all: std::sync::mpsc::Receiver<T>, job: fn(&Rc<Engine>, T)) {
        std::thread::spawn(move || {
            while let Ok(mut last) = all.recv() {
                // Se ne sono arrivati tanti insieme basta l'ultimo.
                std::thread::sleep(Duration::from_millis(30));
                while let Ok(newer) = all.try_recv() {
                    last = newer;
                }
                on_screen(move |e| job(e, last));
            }
        });
    }

    /// Mette nell'interfaccia le impostazioni salvate.
    fn fill(&self, app: &App) {
        let (saved, nav) = (self.saved.borrow().clone(), app.global::<Nav>());
        self.fill_player(app);
        app.global::<Player>().set_volume(saved.volume);
        self.apply_library(app);
        nav.set_setup(!saved.setup_done);
        if saved.setup_done && !saved.tour_seen && !saved.choices.minimal {
            self.begin_tour();
        }
        nav.set_greeting(
            match chrono::Local::now().hour() {
                5..=12 => tr("Good morning"),
                13..=17 => tr("Good afternoon"),
                _ => tr("Good evening"),
            }
            .into(),
        );
        self.fill_words(app);
        self.fill_options(app);
        self.show_tone();
    }

    /// Com'è il player e come si passa da un brano all'altro.
    fn fill_player(&self, app: &App) {
        let saved = self.used();
        let (look, mix) = (app.global::<Look>(), app.global::<Mix>());
        look.set_minimal(saved.choices.minimal);
        let transition = &saved.player.transition;
        look.set_canvas_only(saved.canvas_only);
        look.set_cover(if saved.vinyl { CoverStyle::Vinyl } else { CoverStyle::Rounded });
        mix.set_mode(match transition.mode {
            Mode::Off => Transition::None,
            Mode::Crossfade => Transition::Crossfade,
            Mode::Dj => Transition::Dj,
        });
        mix.set_preset(PRESETS.iter().position(|p| *p == transition.preset).unwrap_or(2) as i32);
        mix.set_crossfade(((transition.crossfade - 1.0) / 14.0) as f32);
        mix.set_skip_fade(saved.player.skip_fade);
        mix.set_skip_length(((saved.player.skip_fade_length - 1.0) / 14.0) as f32);
        mix.set_skip_after((saved.player.skip_fade_after / 120.0) as f32);
        mix.set_skip_silence(transition.skip_silence);
        mix.set_loudness(transition.loudness_match);
        mix.set_outros(transition.mix_outros);
        mix.set_mid(transition.mid);
        mix.set_pick(PICKS.iter().position(|p| *p == transition.pick).unwrap_or(1) as i32);
        mix.set_gapless(saved.player.gapless_albums);
        mix.set_parts(saved.parts);
        mix.set_autopilot(saved.autopilot);
        mix.set_energy(saved.energy as f32);
        show_tuning(&mix, transition);
    }

    /// Ritrova la coda dell'ultima volta e, se si vuole, la fa ripartire.
    fn wake(&self) {
        let (restore, resume, was_playing) = {
            let c = &self.saved.borrow().choices;
            (c.restore_queue, c.resume, c.was_playing)
        };
        if !restore {
            return;
        }
        let session = self.session_file.load();
        let empty = session.queue.is_empty();
        self.player.restore_session(session);
        match resume {
            1 if was_playing && !empty => self.player.resume(),
            2 if was_playing && !empty => self.toast_with(tr("The music had stopped when Kalulu closed"), tr("Resume"), |e| e.deck.resume()),
            _ => {}
        }
    }

    fn start_clocks(&self) {
        let every = |ms, job: fn(&Rc<Engine>)| {
            let timer = Timer::default();
            timer.start(TimerMode::Repeated, Duration::from_millis(ms), move || with(job));
            self.timers.borrow_mut().push(timer);
        };
        let light = self.minimal();
        // Mentre suona ci pensa l'orologio della musica.
        every(if light { 1000 } else { 200 }, |e| {
            if !e.beating() {
                e.show_position();
            }
        });
        every(if light { 1500 } else { 300 }, |e| {
            e.show_devices();
            e.rest_portrait();
        });
        // Il controllo da solo si fa al massimo una volta all'ora: qui si guarda se è il momento.
        every(60_000, |e| {
            e.look_for_updates();
            if e.minimal() {
                minimal::give_back();
            }
        });
        every(15_000, |e| {
            e.watch_window();
            if e.state.borrow().playing {
                e.save_session();
            }
        });
    }

    fn settings_changed(&self) {
        self.ui(|app| {
            let (look, mix) = (app.global::<Look>(), app.global::<Mix>());
            let mut saved = self.saved.borrow_mut();
            // Ciò che l'app minimale tiene spento non è una scelta: quella di prima resta.
            let minimal = saved.choices.minimal;
            if !minimal {
                saved.vinyl = look.get_cover() == CoverStyle::Vinyl;
                saved.canvas_only = look.get_canvas_only();
            }
            let transition = &mut saved.player.transition;
            transition.mode = match mix.get_mode() {
                Transition::None => Mode::Off,
                Transition::Crossfade if minimal && transition.mode == Mode::Dj => Mode::Dj,
                Transition::Crossfade => Mode::Crossfade,
                Transition::Dj => Mode::Dj,
            };
            if !minimal {
                transition.skip_silence = mix.get_skip_silence();
                transition.pick = PICKS[(mix.get_pick().max(0) as usize).min(PICKS.len() - 1)];
            }
            transition.loudness_match = mix.get_loudness();
            transition.mix_outros = mix.get_outros();
            transition.mid = mix.get_mid();
            let preset = PRESETS[(mix.get_preset().max(0) as usize).min(PRESETS.len() - 1)];
            if preset != transition.preset {
                transition.apply_preset(preset);
            }
            if preset == Preset::Manual {
                read_tuning(&mix, transition);
            } else {
                show_tuning(&mix, transition);
            }
            saved.autopilot = mix.get_autopilot();
            // Il cursore è in virgola corta: arrotondato non cambia da solo.
            saved.energy = (f64::from(mix.get_energy()) * 100.0).round() / 100.0;
            let transition = &mut saved.player.transition;
            transition.crossfade = 1.0 + 14.0 * f64::from(mix.get_crossfade());
            saved.player.gapless_albums = mix.get_gapless();
            saved.player.skip_fade = mix.get_skip_fade();
            saved.player.skip_fade_length = (1.0 + 14.0 * f64::from(mix.get_skip_length())).round();
            saved.player.skip_fade_after = (f64::from(mix.get_skip_after()) * 24.0).round() * 5.0;
        });
        self.apply_soon(250);
        self.refresh_prefs();
    }

    /// Trascinando un cursore i cambiamenti sono tanti: dopo `ms` si applica l'ultimo.
    fn apply_soon(&self, ms: u64) {
        self.settings_timer.start(TimerMode::SingleShot, Duration::from_millis(ms), || {
            with(|e| {
                e.player.set_settings(e.used().player);
                e.steer();
                e.save_settings();
            })
        });
    }

    /// Il pilota automatico vale solo col DJ acceso: senza, i brani non si analizzano.
    fn steer(&self) {
        self.player.set_autopilot(self.autopilot());
        self.note_autopilot();
    }

    /// L'energia, se è acceso.
    fn autopilot(&self) -> Option<f64> {
        let saved = self.used();
        (saved.autopilot && saved.player.transition.mode == Mode::Dj).then_some(saved.energy.clamp(0.0, 1.0))
    }

    /// Che cosa farà sul brano che suona.
    fn note_autopilot(&self) {
        let Some(energy) = self.autopilot() else { return };
        let song = self.state.borrow().song.as_ref().map(|s| s.id.clone());
        let analysis = song.as_ref().and_then(|id| self.player.analysis(id));
        let note = match (&song, &analysis) {
            _ if self.deck.remote().is_some() || !self.player.can_mix() => tr("On, but it only works for music playing on this device").to_owned(),
            (None, _) => tr("On: it starts with the next song").into(),
            (_, None) => tr("On: listening to the song to find the right moments").into(),
            (_, Some(a)) => {
                let next = self.player.next_transition();
                let to = next.as_ref().and_then(|t| t.out_start).unwrap_or(f64::MAX);
                let flight = kalulu_dj::Flight { energy, stems: self.used().parts, from: 0.0, to };
                let mut names: Vec<&str> = Vec::new();
                for m in kalulu_dj::moments(a, &flight) {
                    let name = gesture(m.trick);
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
                let song = if names.is_empty() { tr("On: this song is better left alone").to_owned() } else { trf!("On, in this song: {}", names.join(", ")) };
                match next.and_then(|t| t.accent) {
                    Some(x) => format!("{song}. {}", trf!("In the next mix: {}", gesture(x.trick))),
                    None => song,
                }
            }
        };
        self.ui(|app| app.global::<Mix>().set_autopilot_note(note.into()));
    }

    /// Il modello è troppo pesante per un telefono.
    #[cfg(target_os = "android")]
    fn switch_parts(&self) {
        self.saved.borrow_mut().parts = false;
        self.ui(|app| app.global::<Mix>().set_parts(false));
        self.note_parts(tr("Only on a computer: the phone can't handle it"));
    }

    /// Accende o spegne la separazione di voce e base; se manca il modello lo scarica.
    #[cfg(not(target_os = "android"))]
    fn switch_parts(&self) {
        let Some(app) = self.app.upgrade() else { return };
        let mix = app.global::<Mix>();
        if self.minimal() {
            if let Some(stop) = self.fetching.take() {
                stop.store(true, Relaxed);
            }
            return self.player.set_splitter(None);
        }
        let on = mix.get_parts();
        self.saved.borrow_mut().parts = on;
        self.save_settings();
        if let Some(stop) = self.fetching.take() {
            stop.store(true, Relaxed);
        }
        let ready = |e: &Engine, model: stems::Model| {
            e.player.set_splitter(Some(Arc::new(model)));
            e.note_parts(tr("Ready. It works on your computer and sends nothing online"));
        };
        if !on {
            self.player.set_splitter(None);
            self.note_parts(tr("Real mashups and never two voices at once. Downloads a 166 MB model once"));
            return;
        }
        if let Some(model) = stems::Model::find(&self.models) {
            return ready(self, model);
        }
        self.note_parts(tr("Downloading the model…"));
        let stop = Arc::new(AtomicBool::new(false));
        self.fetching.replace(Some(stop.clone()));
        let dir = self.models.clone();
        std::thread::spawn(move || {
            let mut shown = 0;
            let result = stems::Model::download(&dir, |part| {
                let percent = (part * 100.0) as i32;
                if percent > shown && !stop.load(Relaxed) {
                    shown = percent;
                    on_screen(move |e| e.note_parts(&trf!("Downloading the model: {percent}%", percent = percent)));
                }
                !stop.load(Relaxed)
            });
            on_screen(move |e| {
                if stop.load(Relaxed) {
                    return;
                }
                e.fetching.take();
                match result {
                    Ok(model) => ready(e, model),
                    Err(error) => {
                        eprintln!("model: {error}");
                        e.saved.borrow_mut().parts = false;
                        e.save_settings();
                        e.ui(|app| app.global::<Mix>().set_parts(false));
                        e.note_parts(tr("Couldn't download the model. Try again later"));
                    }
                }
            });
        });
    }

    fn note_parts(&self, text: &str) {
        self.ui(|app| app.global::<Mix>().set_parts_note(text.into()));
    }

    fn save_settings(&self) {
        log("impostazioni", self.settings_file.save(&self.saved.borrow()));
    }

    fn save_session(&self) {
        // Durante il riepilogo suona la sua colonna sonora: conta la coda di prima.
        let before = self.before_recap.borrow().as_ref().map(|b| b.0.clone());
        log("coda", self.session_file.save(&before.unwrap_or_else(|| self.player.session())));
    }

    // Player

    fn heard(self: &Rc<Self>, event: Event) {
        match event {
            // Se suona un altro dispositivo si vede il suo stato.
            Event::State(state) if self.deck.remote().is_none() => self.show_state(state),
            Event::State(_) => {}
            Event::Started { song, .. } => {
                self.save_session();
                self.learn(song);
            }
            // Cronologia e statistiche le tiene `Listening`.
            Event::Listened { .. } => {}
            Event::Dj => self.show_decks(),
        }
    }

    /// Chiede i brani simili: da qui nascono le scelte rapide.
    fn learn(&self, song: yt::Song) {
        let (youtube, data) = (self.youtube.clone(), self.data.clone());
        std::thread::spawn(move || {
            if !data.has_related(&song.id).unwrap_or(true)
                && let Ok(tabs) = youtube.song_tabs(&song.id)
                && let Some(related) = tabs.related
                && let Ok(page) = youtube.page(&related, None)
            {
                let songs = page.sections.into_iter().find_map(|s| Some(songs_of(&s.items)).filter(|s| !s.is_empty()));
                log("similar songs", data.save_songs(std::slice::from_ref(&song)));
                log("similar songs", data.set_related(&song.id, &songs.unwrap_or_default()));
            }
        });
    }

    fn show_state(&self, state: Arc<sound::State>) {
        let old = self.state.replace(state.clone());
        let current = state.queue.current_index().unwrap_or(0);
        self.ui(|app| {
            let ui = app.global::<Player>();
            if !Arc::ptr_eq(&old.queue, &state.queue) {
                let entries = state.queue.entries();
                for e in entries.iter().skip(current).take(if crate::still() { AHEAD_LIGHT } else { AHEAD }) {
                    self.ask(&e.song);
                }
                ui.set_songs(list(entries.iter().map(|e| self.song(&e.song)).collect()));
                ui.set_current(current as i32);
                ui.set_shuffle(state.queue.is_shuffled());
            }
            ui.set_playing(state.playing);
            ui.set_repeat(match state.repeat {
                Repeat::Off => 0,
                Repeat::All => 1,
                Repeat::One => 2,
            });
            ui.set_note(note(&state.status).into());
            ui.set_waiting(matches!(state.status, Status::Loading | Status::Buffering | Status::Reconnecting));
            ui.set_seconds((state.duration_ms / 1000) as i32);
            // Cambiato da fuori, per esempio dai controlli del desktop.
            let mut saved = self.saved.borrow_mut();
            if self.deck.remote().is_some() {
                ui.set_volume(state.volume);
            } else if saved.volume != state.volume {
                saved.volume = state.volume;
                ui.set_volume(state.volume);
            }
            let song = state.song.as_ref();
            let id = song.map_or("", |s| &s.id);
            let changed = *self.playing.borrow() != id;
            if changed {
                self.playing.replace(id.into());
                ui.set_liked(self.data.is_liked(id).unwrap_or(false));
                if let Some(url) = song.and_then(|s| s.thumbnail.as_deref()) {
                    self.covers.borrow_mut().ask(url, LARGE, true);
                }
                self.show_cover(app);
                self.find_lyrics(false);
                self.show_follow(app);
            }
        });
        // Chiuso il player, riaprendo l'app non deve tornare la coda di prima.
        if state.song.is_none() && old.song.is_some() && self.deck.remote().is_none() {
            self.save_session();
        }
        #[cfg(not(target_os = "android"))]
        self.tell_tray();
        self.pace();
        self.show_position();
        self.show_decks();
        self.show_motion();
    }

    fn show_position(&self) {
        let at = self.position();
        self.mark_episode(&at);
        self.keep_beat(at.ms, self.state.borrow().playing);
        self.ui(|app| {
            let ui = app.global::<Player>();
            if !ui.get_dragging() {
                let seconds = at.ms as f64 / 1000.0;
                let mixing = app.global::<Mixing>();
                let playhead = |v: &View| at.mix.map_or_else(|| if mixing.get_live() { v.mixing(1.0) } else { v.playhead(seconds) }, |p| v.mixing(f64::from(p)));
                mixing.set_playhead(self.view.borrow().as_ref().map_or(-1.0, playhead));
                ui.set_progress(if at.duration_ms == 0 { 0.0 } else { at.ms as f32 / at.duration_ms as f32 });
            }
            let mini = app.global::<crate::Mini>();
            mini.set_loaded(at.loaded as f32);
            mini.set_mix(at.mix.unwrap_or(0.0));
        });
        self.ui(|app| self.show_sleep(app, at.sleep_left));
        // Finita la transizione si passa alla prossima coppia.
        if self.frozen.get() && at.mix.is_none() {
            self.show_decks();
        }
    }

    /// Se continuare a mostrare la stessa coppia: finché i brani si mescolano e ancora un secondo.
    /// `is_next` dice se quello in ascolto è già il secondo della coppia.
    fn keep_pair(&self, is_next: bool) -> bool {
        const REST: Duration = Duration::from_secs(1);
        let mixing = self.position().mix.is_some();
        let keep = if mixing {
            self.mix_ended.set(None);
            self.shown_next.borrow().is_some()
        } else {
            let ended = self.mix_ended.get().unwrap_or_else(Instant::now);
            self.mix_ended.set(Some(ended));
            // Se si è saltati a un altro brano non c'è niente da aspettare.
            self.frozen.get() && is_next && ended.elapsed() < REST
        };
        self.frozen.set(keep);
        keep
    }

    /// Che cosa sa il DJ dei due brani e come li unirà.
    fn show_decks(&self) {
        let state = self.state.borrow();
        let is_next = {
            let shown = self.shown_next.borrow();
            shown.is_some() && state.song.as_ref().map(|s| &s.id) == shown.as_ref()
        };
        let frozen = self.keep_pair(is_next);
        self.ui(|app| {
            let mixing = app.global::<Mixing>();
            if mixing.get_live() && !frozen && is_next {
                mixing.set_playhead(-1.0);
                mixing.set_moves(mixing.get_moves().wrapping_add(1));
            }
            mixing.set_live(frozen && is_next);
        });
        if frozen {
            return;
        }
        self.note_autopilot();
        self.shown_next.replace(state.queue.upcoming().first().map(|e| e.song.id.clone()));
        let analysis = |id: Option<&str>| id.and_then(|id| self.player.analysis(id));
        let now = analysis(state.song.as_ref().map(|s| s.id.as_str()));
        let next = analysis(state.queue.upcoming().first().map(|e| e.song.id.as_str()));
        let mix = self.player.next_transition().filter(|_| self.deck.remote().is_none());
        self.ui(|app| {
            let ui = app.global::<Player>();
            let marks = match (&mix, &now, &next) {
                (Some(t), Some(a), Some(b)) => (
                    t.out_start.unwrap_or(a.duration - t.length) / a.duration.max(1.0),
                    t.in_end() / b.duration.max(1.0),
                ),
                _ => (1.0, 0.0),
            };
            ui.set_deck(mixing::deck(now.as_deref(), marks.0));
            ui.set_next_deck(mixing::deck(next.as_deref(), marks.1));
            let (title, mut about) = match (&mix, &now, &next) {
                (Some(t), Some(a), Some(b)) => describe(t, a, b),
                _ => Default::default(),
            };
            let wanted = self.pair().and_then(|p| self.edits.borrow().get(&p).and_then(|e| e.technique));
            if wanted == Some(Style::Mashup) && mix.as_ref().is_some_and(|t| t.style != Style::Mashup) {
                about = if app.global::<Mix>().get_parts() {
                    tr("A mashup needs close tempos and a moment to separate vocals and backing: here's this one meanwhile")
                } else {
                    tr("For mashups turn on \"Separate vocals and backing\" below: here's this one meanwhile")
                }
                .into();
            }
            ui.set_mix_title(title.into());
            ui.set_mix_note(about.into());
            let facts = match (&mix, &now, &next) {
                (Some(t), Some(a), Some(b)) => self.mix_facts(t, a, b),
                _ => Vec::new(),
            };
            ui.set_mix_facts(list(facts));
            app.global::<Mixing>().set_missing(self.no_mix(&state, now.is_some() && next.is_some()).into());
            let new = match (mix, now, next) {
                (Some(t), Some(a), Some(b)) => Some(View::new(t, a, b)),
                _ => None,
            };
            if *self.view.borrow() != new {
                let edited = self.pair().and_then(|p| self.edits.borrow().get(&p).cloned());
                mixing::show(&app.global::<Mixing>(), new.as_ref(), edited.as_ref());
                self.view.replace(new);
                let mixing = app.global::<Mixing>();
                mixing.set_revision(mixing.get_revision().wrapping_add(1));
            }
        });
    }

    /// Perché non c'è ancora un passaggio da mostrare.
    fn no_mix(&self, state: &sound::State, analyzed: bool) -> &'static str {
        let next = state.queue.upcoming().first().map(|e| &e.song);
        let same = state.song.as_ref().zip(next).is_some_and(|(a, b)| kalulu_player::gain::same_album(a, b));
        if self.deck.remote().is_some() || !self.player.can_mix() {
            tr("The device you're listening on plays the songs by itself, so they can't be mixed. Mixes work on this device, on Music Assistant and on Sendspin speakers")
        } else if same && self.used().player.gapless_albums {
            tr("These two songs are from the same album: they follow each other without a mix")
        } else if analyzed {
            tr("Getting the next song ready: the transition is about to appear")
        } else {
            tr("The transition appears once the current song and the next one have been analyzed")
        }
    }

    /// Perché questa coppia, dove si passa e che cosa fa il modello.
    fn mix_facts(&self, t: &kalulu_dj::Transition, a: &Analysis, b: &Analysis) -> Vec<slint::SharedString> {
        let status = self.player.dj_status();
        let saved = self.saved.borrow();
        let mut facts = vec![trf!("Match {}%", format_args!("{:.0}", kalulu_dj::affinity(a, b, &saved.player.transition) * 100.0))];
        let end = if a.last_sound > 0.0 { a.last_sound } else { a.duration };
        let leaves = t.out_start.unwrap_or(end - t.length) + t.length;
        if leaves < end - 25.0 {
            facts.push(trf!("Mid-song, {}:{}", leaves as u32 / 60, format_args!("{:02}", leaves as u32 % 60)));
        }
        if status.brought.is_some() && self.shown_next.borrow().as_ref() == status.brought.as_ref() {
            facts.push(tr("Picked by the DJ").into());
        }
        if saved.parts {
            match &status.separation {
                Separation::Working => facts.push(tr("Separating vocals and backing…").into()),
                Separation::Ready => facts.push(tr("Separate vocals and backing").into()),
                Separation::Failed(_) => facts.push(tr("Couldn't separate vocals and backing").into()),
                Separation::Unused => {}
            }
        }
        if self.autopilot().is_some() {
            facts.push(tr("Autopilot on").into());
        }
        if status.choosing {
            facts.push(tr("Listening to the next songs…").into());
        }
        facts.into_iter().map(Into::into).collect()
    }

    // Transizioni fatte a mano

    /// Il brano in ascolto e il prossimo.
    fn pair(&self) -> Option<(String, String)> {
        let state = self.state.borrow();
        Some((state.song.as_ref()?.id.clone(), state.queue.upcoming().first()?.song.id.clone()))
    }

    fn load_edits(&self) {
        let all = self.data.all::<Edit>("mix").unwrap_or_default();
        let edits: HashMap<_, _> = all
            .into_iter()
            .filter_map(|(key, edit)| key.split_once('|').map(|(a, b)| ((a.into(), b.into()), edit)))
            .collect();
        self.player.set_edits(edits.clone());
        self.edits.replace(edits);
    }

    /// Cambia la transizione che si vede. Se era automatica si parte da come l'ha fatta il DJ.
    fn change_mix(&self, change: impl FnOnce(&mut Edit, &View)) {
        let view = self.view.borrow().clone();
        let (Some(pair), Some(view)) = (self.pair(), view) else { return };
        let old = self.edits.borrow().get(&pair).cloned();
        let mut edit = old.unwrap_or_else(|| view.as_edit());
        change(&mut edit, &view);
        self.set_edit(Some(edit));
    }

    fn set_edit(&self, edit: Option<Edit>) {
        // Quella che sta già suonando non si cambia più.
        if self.frozen.get() || self.position().mix.is_some() {
            return;
        }
        let Some(pair) = self.pair() else { return };
        self.keep_edit(pair, edit);
    }

    /// La transizione voluta fra due brani qualsiasi, anche lontani nella coda; `None` la rende al DJ.
    fn keep_edit(&self, (from, to): (String, String), edit: Option<Edit>) {
        let key = format!("{from}|{to}");
        self.player.set_edit(&from, &to, edit.clone());
        match edit {
            Some(edit) => {
                log("transizione", self.data.put("mix", &key, &edit));
                self.edits.borrow_mut().insert((from, to), edit);
            }
            None => {
                log("transizione", self.data.delete("mix", Some(&key)));
                self.edits.borrow_mut().remove(&(from, to));
            }
        }
    }

    /// Copertina grande e colori del brano in ascolto.
    fn show_cover(&self, app: &App) {
        let state = self.state.borrow();
        let covers = self.covers.borrow();
        let url = state.song.as_ref().and_then(|s| s.thumbnail.as_deref()).unwrap_or_default();
        let large = covers.get(url, LARGE);
        // Finché non arriva quella grande si vede quella delle liste.
        app.global::<Player>().set_cover(large.or_else(|| covers.get(url, SMALL)).map(|c| c.image.clone()).unwrap_or_default());
        if let Some(cover) = large.or_else(|| covers.get(url, SMALL)) {
            recolor(app, cover.tint);
        }
        if let Some(cover) = large {
            crate::dawn::keep_tint(cover.tint);
        }
        // Lo sfondo sfuma da una copertina all'altra.
        if let Some(haze) = large.and_then(|c| c.haze.clone())
            && *self.hazed.borrow() != url
        {
            self.hazed.replace(url.into());
            let player = app.global::<Player>();
            let mist = large.and_then(|c| c.mist.clone()).unwrap_or_default();
            if player.get_haze_side() == 0.0 {
                player.set_mist_even(mist);
                player.set_haze_even(haze);
                player.set_haze_side(1.0);
            } else {
                player.set_mist_odd(mist);
                player.set_haze_odd(haze);
                player.set_haze_side(0.0);
            }
        }
    }

    // Copertine

    fn ask(&self, song: &yt::Song) {
        if let Some(url) = &song.thumbnail {
            self.covers.borrow_mut().ask(url, SMALL, false);
        }
    }

    /// Ognuna fa ridisegnare la pagina: nell'app minimale se ne aspettano altre, e si mettono insieme.
    fn covers_ready(&self) {
        if crate::still() {
            Timer::single_shot(COVERS_WAIT, || with(|e| e.covers_arrived()));
        } else {
            self.covers_arrived();
        }
    }

    /// Mette al loro posto le copertine appena arrivate.
    fn covers_arrived(&self) {
        let (any, more) = self.covers.borrow_mut().collect();
        // Quelle che la rete ha perso si richiedono fra un po'.
        let again = self.covers.borrow_mut().again_in();
        if let Some(wait) = again {
            Timer::single_shot(wait, || with(|e| e.covers.borrow_mut().again()));
        }
        if more {
            Timer::single_shot(if crate::still() { COVERS_WAIT } else { Duration::from_millis(50) }, || with(|e| e.covers_arrived()));
        }
        if !any {
            return;
        }
        self.ui(|app| {
            let (player, catalog, nav) = (app.global::<Player>(), app.global::<Catalog>(), app.global::<Nav>());
            let (lists, stats) = (app.global::<Lists>(), app.global::<Stats>());
            for model in [player.get_songs(), catalog.get_songs(), lists.get_ready(), app.global::<Library>().get_songs(), app.global::<Recap>().get_covers(), app.global::<crate::Start>().get_covers()] {
                repaint(&model, |song| self.paint(song));
            }
            let far = self.home_far.borrow();
            let shelves = catalog.get_shelves();
            let near = shelves.iter().enumerate().filter(|(i, _)| !far.contains(i)).map(|(_, r)| r.items);
            let related = catalog.get_related();
            let rows = near.chain(related.iter().map(|r| r.items)).collect::<Vec<_>>();
            repaint(&lists.get_loading(), |one| self.paint(&mut one.song));
            for model in [stats.get_songs(), stats.get_artists(), stats.get_albums()] {
                repaint(&model, |one| self.paint(&mut one.song));
            }
            let lists = [
                                app.global::<Library>().get_items(),
                catalog.get_genres(),
                catalog.get_results(),
                catalog.get_podcasts(),
            ];
            for model in rows.into_iter().chain(lists) {
                repaint(&model, |item| self.paint(&mut item.song));
            }
            repaint(&catalog.get_shelves(), |row| row.pictured && self.paint(&mut row.thumb));
            self.paint_past(app);
            self.paint_podcasts(app);
            self.paint_matches(app);
            self.paint_singers();
            self.paint_imports(app);
            self.paint_versions(app);
            self.show_channel_photos();
            let mut item = nav.get_item();
            if self.paint(&mut item.song) {
                nav.set_item(item);
            }
            if app.global::<Player>().get_cover().size().width <= SMALL {
                self.show_cover(app);
            }
        });
        self.portrait_arrived();
        self.show_photo();
        self.show_presence();
    }

    /// Vero se è cambiato qualcosa.
    fn paint(&self, song: &mut Song) -> bool {
        let side = self.card_side();
        let (plain, sharp) = (song.cover.size().width == 0, side > SMALL && song.sharp.size().width == 0);
        if song.art.is_empty() || !(plain || sharp) {
            return false;
        }
        let covers = self.covers.borrow();
        // Di quella piccola la memoria può essersi già liberata: va bene anche quella da scheda.
        let small = covers.get(&song.art, SMALL).or_else(|| covers.get(&song.art, side)).filter(|_| plain);
        let large = covers.get(&song.art, side).filter(|_| sharp);
        if let Some(cover) = small {
            (song.cover, song.tint, song.shade) = (cover.image.clone(), cover.tint, cover.shade);
        }
        if let Some(cover) = large {
            song.sharp = cover.image.clone();
        }
        small.is_some() || large.is_some()
    }

    // Da YouTube all'interfaccia

    fn look(&self, id: &str, title: &str, note: String, url: Option<&str>) -> Song {
        let (tint, shade) = colors(id);
        let mut song = Song {
            id: id.into(),
            title: title.into(),
            artist: note.into(),
            art: url.unwrap_or_default().into(),
            tint,
            shade,
            ..Default::default()
        };
        self.paint(&mut song);
        song
    }

    fn song(&self, song: &yt::Song) -> Song {
        self.known.borrow_mut().entry(song.id.clone()).or_insert_with(|| Found::Song(song.clone()));
        let mut shown = self.look(&song.id, &song.title, self.aliases.borrow().names(&song.artists), song.thumbnail.as_deref());
        shown.length = song.duration.map(|d| tone::clock(d.into())).unwrap_or_default().into();
        shown
    }

    fn songs(&self, songs: &[yt::Song]) -> ModelRc<Song> {
        songs.iter().for_each(|s| self.ask(s));
        list(songs.iter().map(|s| self.song(s)).collect())
    }

    fn item(&self, found: &Found) -> Item {
        let key = key(found);
        let art = self.art_of(found);
        if let Some(url) = &art {
            self.covers.borrow_mut().ask(url, self.card_side(), false);
        }
        if let Found::Song(s) = found {
            return Item { kind: Kind::Song, song: self.song(s) };
        }
        let names = |artists: &[yt::ArtistRef]| artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
        let (kind, note) = match found {
            Found::Song(s) | Found::Episode(s) => (Kind::Song, s.artist_names()),
            Found::Album(a) => {
                let parts = [Some(names(&a.artists)), a.kind.clone(), a.year.clone()];
                (Kind::Album, join(parts))
            }
            Found::Artist(a) => (Kind::Artist, a.subtitle.clone().unwrap_or_else(|| tr("Artist").into())),
            Found::Playlist(p) => {
                let author = p.author.as_ref().map(|a| a.name.clone());
                (Kind::Playlist, p.subtitle.clone().unwrap_or_else(|| join([author, p.count.clone(), None])))
            }
            Found::Podcast(p) => (Kind::Playlist, p.author.clone().unwrap_or_else(|| tr("Podcast").into())),
            Found::Link(l) => (Kind::Playlist, l.subtitle.clone().unwrap_or_default()),
        };
        let title = match found {
            Found::Artist(a) => self.aliases.borrow().resolve(Some(&a.id), &a.title),
            _ => found.title().to_owned(),
        };
        let song = self.look(&key, &title, note, art.as_deref());
        self.known.borrow_mut().insert(key, found.clone());
        Item { kind, song }
    }

    fn items(&self, found: &[Found]) -> ModelRc<Item> {
        list(found.iter().map(|i| self.item(i)).collect())
    }

    fn rows(&self, sections: &[yt::Section]) -> Vec<Row> {
        let rows = sections.iter().filter(|s| !s.items.is_empty()).map(|s| Row {
            title: s.title.as_deref().unwrap_or(tr("For you")).into(),
            items: self.items(&s.items),
        });
        rows.collect()
    }

    /// Un brano di Spotify va prima cercato su YouTube Music.
    fn with_song(self: &Rc<Self>, song: &Song, job: impl FnOnce(&Rc<Engine>, yt::Song) + Send + 'static) {
        let item = Item { kind: Kind::Song, song: song.clone() };
        if let place @ (Place::Track(_) | Place::Here(Found::Song(_) | Found::Episode(_))) = self.place(&item) {
            self.gather_place(place, |e, songs| {
                if let Some(song) = songs.into_iter().next() {
                    job(e, song);
                }
            });
        }
    }

    // Home, libreria e ricerca

    /// La home di prima si vede subito; intanto arriva quella nuova. `refresh` cambia l'accesso rapido.
    fn load_home(&self, refresh: bool) {
        self.show_home();
        let home = self.home.clone();
        work(
            move || {
                home.load(refresh)?;
                let rows = if crate::still() { HOME_ROWS_LIGHT } else { HOME_ROWS };
                while home.view().shelves.len() < rows && home.view().more {
                    home.load_more()?;
                }
                Ok(())
            },
            |_, result: Result<(), Error>| {
                log("home", result);
            },
        );
        self.load_china();
        self.load_genres();
    }

    fn show_home(&self) {
        let view = self.home.view();
        // Si passa di qui a ogni riga che arriva: le copertine si chiedono solo per le righe cambiate.
        self.covers.borrow_mut().hold(true);
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            let china = self.china_shelves();
            let only = self.only();
            let hidden = only.as_ref().is_some_and(|o| !o.spotify);
            catalog.set_problem(match &view.error {
                _ if !china.is_empty() || !hidden && !view.spotify.is_empty() => SharedString::new(),
                _ if only.as_ref().is_some_and(|o| !o.china.is_empty()) => self.china_error.borrow().as_deref().unwrap_or_default().into(),
                Some(_) if view.shelves.is_empty() => tr("Can't connect to YouTube Music").into(),
                _ => SharedString::new(),
            });
            catalog.set_more_home(view.more && view.error.is_none());
            let spotify: Vec<_> = view.spotify.iter().filter(|_| !hidden).map(|s| (spotify_title(s), s.cards.clone())).collect();
            let mut rows: Vec<HomeShelf> = self.card_rows(&spotify).into_iter()
                .map(|row| HomeShelf { key: format!("spotify {}", row.title).into(), title: row.title, style: 1, items: row.items, ..Default::default() })
                .collect();
            rows.extend(china);
            for shelf in view.shelves.iter().filter(|s| !s.items.is_empty()) {
                let shown = self.home_shelf(shelf);
                // L'accesso rapido e le righe di qui vengono prima di Spotify.
                if shelf.style == ShelfStyle::SpeedDial { rows.insert(0, shown) } else { rows.push(shown) }
            }
            // Si toccano solo le righe cambiate: le altre restano dove si era arrivati a scorrere.
            let print = |row: &HomeShelf| {
                let ids: Vec<String> = row.items.iter().map(|i| i.song.id.to_string()).collect();
                format!("{}|{}|{}|{}", row.key, row.title, row.action, ids.join(","))
            };
            self.covers.borrow_mut().hold(false);
            let old = std::mem::take(&mut *self.home_prints.borrow_mut());
            for (i, row) in rows.into_iter().enumerate() {
                let new = print(&row);
                if old.get(i) != Some(&new) {
                    if i >= self.home_rows.row_count() {
                        self.home_far.borrow_mut().remove(&i);
                    }
                    // Quelle smontate le chiedono tornando vicine.
                    if !self.home_far.borrow().contains(&i) {
                        self.want(&row);
                    }
                    if i < self.home_rows.row_count() { self.home_rows.set_row_data(i, row) } else { self.home_rows.push(row) }
                }
                self.home_prints.borrow_mut().push(new);
            }
            while self.home_rows.row_count() > self.home_prints.borrow().len() {
                self.home_rows.remove(self.home_rows.row_count() - 1);
            }
        });
        self.covers.borrow_mut().hold(false);
    }

    /// Nell'app minimale una riga smontata lascia anche le sue copertine, e le riprende quando torna vicina.
    fn shelf_near(&self, at: usize, near: bool) {
        let Some(row) = self.home_rows.row_data(at) else { return };
        if near {
            self.home_far.borrow_mut().remove(&at);
            repaint(&row.items, |item| self.paint(&mut item.song));
            self.want(&row);
        } else {
            self.home_far.borrow_mut().insert(at);
            repaint(&row.items, |item| {
                let had = item.song.cover.size().width > 0 && !item.song.art.is_empty();
                if had {
                    (item.song.cover, item.song.sharp) = Default::default();
                }
                had
            });
        }
    }

    /// Le righe lontane stanno per smontarsi: poi si restituisce la memoria.
    fn home_rested(&self) {
        self.covers.borrow_mut().keep(COVERS_AT_REST);
        // La scheda grafica lascia le immagini tolte solo disegnando ancora, dopo un po'.
        for wait in [500, 2000, 3500] {
            Timer::single_shot(Duration::from_millis(wait), || with(|e| e.ui(|app| app.window().request_redraw())));
        }
        Timer::single_shot(Duration::from_secs(1), || minimal::give_back());
    }

    /// Chiede le copertine che mancano a una riga della home.
    fn want(&self, row: &HomeShelf) {
        let side = self.card_side();
        let mut covers = self.covers.borrow_mut();
        let all = row.items.iter().map(|i| i.song).chain(row.pictured.then(|| row.thumb.clone()));
        all.filter(|s| s.cover.size().width == 0 || (side > SMALL && s.sharp.size().width == 0)).for_each(|s| covers.ask(&s.art, side, false));
    }

    /// Il lato delle copertine nelle schede, che dipende da quanto è fitto lo schermo.
    fn card_side(&self) -> u32 {
        crate::covers::card_side(self.dense.get(), crate::still())
    }

    /// Lo schermo è cambiato: le schede già pronte chiedono la copertina alla misura nuova.
    fn rescaled(&self) {
        self.ui(|app| self.dense.set(app.global::<Look>().get_dense()));
        let side = self.card_side();
        if side == SMALL {
            return;
        }
        self.ui(|app| {
            let (catalog, nav) = (app.global::<Catalog>(), app.global::<Nav>());
            let far = self.home_far.borrow();
            let shelves = catalog.get_shelves();
            let near = shelves.iter().enumerate().filter(|(i, _)| !far.contains(i)).map(|(_, r)| r.items);
            let lists = [app.global::<Library>().get_items(), catalog.get_genres(), catalog.get_results(), catalog.get_podcasts()];
            let related = catalog.get_related();
            let all = near.chain(related.iter().map(|r| r.items)).chain(lists);
            let arts: Vec<_> = all.flat_map(|items| items.iter().map(|i| i.song.art).collect::<Vec<_>>()).chain([nav.get_item().song.art]).collect();
            let mut covers = self.covers.borrow_mut();
            arts.iter().for_each(|art| covers.ask(art, side, false));
        });
    }

    fn home_shelf(&self, shelf: &kalulu_home::Shelf) -> HomeShelf {
        let songs_only = shelf.items.iter().all(|i| matches!(i, Found::Song(_) | Found::Episode(_)));
        let style = match shelf.style {
            ShelfStyle::SpeedDial => 0,
            ShelfStyle::SongGrid if songs_only => 2,
            ShelfStyle::Moods => 3,
            ShelfStyle::SongList => 4,
            ShelfStyle::Carousel | ShelfStyle::AlbumCarousel | ShelfStyle::Similar | ShelfStyle::SongGrid => 1,
        };
        if let Some(url) = &shelf.thumbnail {
            self.covers.borrow_mut().ask(url, SMALL, false);
        }
        let artist = shelf.artist_id.as_deref().unwrap_or(&shelf.key);
        HomeShelf {
            key: shelf.key.as_str().into(),
            // Col nome dell'artista accanto basta quello.
            title: shelf.header.as_deref().unwrap_or(&shelf.title).into(),
            label: shelf.label.as_deref().or(shelf.chip.as_deref()).unwrap_or_default().into(),
            thumb: self.look(artist, &shelf.title, String::new(), shelf.thumbnail.as_deref()),
            pictured: shelf.thumbnail.is_some(),
            style,
            rows: shelf.rows.max(4) as i32,
            action: match shelf.action {
                kalulu_home::Action::None => 0,
                kalulu_home::Action::Browse | kalulu_home::Action::Local | kalulu_home::Action::Library => 1,
                kalulu_home::Action::PlayAll => 2,
                kalulu_home::Action::Shuffle => 3,
            },
            items: self.items(&shelf.items),
        }
    }

    /// Il tasto accanto al titolo di una riga della home.
    fn shelf_action(self: &Rc<Self>, key: &str) {
        let view = self.home.view();
        let Some(shelf) = view.shelves.into_iter().find(|s| s.key == key) else { return };
        let local = |e: &Self| {
            let id = format!("{}{key}", places::SHELF);
            e.show(Found::Playlist(yt::Playlist { id, title: shelf.title.clone(), ..Default::default() }));
        };
        match shelf.action {
            kalulu_home::Action::None => {}
            kalulu_home::Action::PlayAll => self.deck.play(songs_of(&shelf.items), 0, None),
            kalulu_home::Action::Shuffle => self.play_shuffled(songs_of(&shelf.items)),
            kalulu_home::Action::Library => self.ui(|app| app.global::<Nav>().invoke_go(Page::Library)),
            kalulu_home::Action::Local => local(self),
            kalulu_home::Action::Browse => match (&shelf.browse_id, &shelf.artist_id) {
                (_, Some(id)) => {
                    let title = shelf.header.clone().unwrap_or_default();
                    self.show(Found::Artist(yt::Artist { id: id.clone(), title, thumbnail: shelf.thumbnail.clone(), ..Default::default() }))
                }
                (Some(id), _) if id.starts_with("VL") => {
                    self.show(Found::Playlist(yt::Playlist { id: id[2..].into(), title: shelf.title.clone(), ..Default::default() }))
                }
                (Some(id), _) => self.show(Found::Link(yt::Link { id: id.clone(), title: shelf.title.clone(), params: shelf.params.clone(), ..Default::default() })),
                _ => local(self),
            },
        }
    }

    fn load_more_home(&self) {
        if self.home.view().loading_more {
            return;
        }
        let home = self.home.clone();
        work(move || home.load_more(), |_, result| {
            log("home", result);
        });
    }

    fn search_podcasts(&self, text: &str) {
        self.ui(|app| app.global::<Catalog>().set_searching_podcasts(!text.is_empty()));
        if text.is_empty() {
            self.podcast_timer.stop();
            self.ui(|app| app.global::<Catalog>().set_podcasts(Default::default()));
            return self.show_found_episodes(Vec::new());
        }
        let text = text.to_owned();
        self.podcast_timer.start(TimerMode::SingleShot, Duration::from_millis(350), move || {
            let text = text.clone();
            with(move |e| {
                let youtube = e.youtube.clone();
                work(
                    move || {
                        let (podcasts, episodes) = std::thread::scope(|threads| {
                            let other = threads.spawn(|| youtube.search_only(&text, yt::Filter::Episodes));
                            (youtube.search_only(&text, yt::Filter::Podcasts), other.join().ok())
                        });
                        let episodes = episodes.and_then(|found| log("episodi", found)).unwrap_or_default().items;
                        (log("podcast", podcasts).unwrap_or_default().items, songs_of(&episodes))
                    },
                    |e, (all, episodes): (Vec<Found>, Vec<yt::Song>)| {
                        e.ui(|app| {
                            let catalog = app.global::<Catalog>();
                            catalog.set_podcasts(e.items(&all));
                            catalog.set_searching_podcasts(false);
                        });
                        e.show_found_episodes(episodes);
                    },
                );
            });
        });
    }

    /// Aspetta che si smetta di scrivere, poi cerca. Un link invece si apre.
    fn search(self: &Rc<Self>, text: &str) {
        if self.open_pasted(text) {
            return;
        }
        let turn = self.searching.get() + 1;
        self.searching.set(turn);
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_searching(!text.is_empty());
            if text.is_empty() {
                catalog.set_results(Default::default());
                // Le ultime ricerche, da riprendere con un tocco.
                let hidden = self.saved.borrow().choices.hide_searches;
                let last = if hidden { Vec::new() } else { self.data.searches("", 8).unwrap_or_default() };
                catalog.set_suggestions(list(last.into_iter().map(Into::into).collect()));
            }
        });
        if text.is_empty() {
            self.search_timer.stop();
            return;
        }
        let kind = self.app.upgrade().map_or(0, |app| app.global::<Catalog>().get_kind());
        let scope = self.scopes.borrow().get(kind.max(0) as usize).copied().unwrap_or(china::Scope::YouTube(None));
        let only = self.only().unwrap_or_default();
        let china = self.china.clone();
        let remember = !self.saved.borrow().choices.pause_searches;
        let (youtube, data, spotify, text) = (self.youtube.clone(), self.data.clone(), self.spotify.clone(), text.to_owned());
        self.search_timer.start(TimerMode::SingleShot, Duration::from_millis(350), move || {
            let (youtube, data, spotify, china, text, only) = (youtube.clone(), data.clone(), spotify.clone(), china.clone(), text.clone(), only.clone());
            let first = only.china.first().copied();
            let (web, there, start) = (youtube.clone(), china.clone(), text.clone());
            work(
                move || match scope {
                    china::Scope::China(service, _) => log("suggerimenti", there.suggestions(service, &start)).unwrap_or_default(),
                    china::Scope::Together(_) if let Some(service) = first => log("suggerimenti", there.suggestions(service, &start)).unwrap_or_default(),
                    _ => log("suggerimenti", web.suggestions(&start)).map(|s| s.queries).unwrap_or_default(),
                },
                move |e, words| {
                    if e.searching.get() == turn {
                        e.ui(|app| app.global::<Catalog>().set_suggestions(list(words.into_iter().take(8).map(Into::into).collect())));
                    }
                },
            );
            work(
                move || {
                    let found = match scope {
                        china::Scope::Spotify => return kalulu_spotify::Results::find(&spotify, &text).map(Hits::Spotify).map_err(|e| e.to_string()),
                        china::Scope::Together(sort) => match only.search(&spotify, &china, &text, sort) {
                            Ok(found) => {
                                if remember {
                                    log("ricerche", data.remember_search(&text));
                                }
                                return Ok(found);
                            }
                            Err(e) => Err(e),
                        },
                        china::Scope::China(service, sort) => {
                            match sort {
                                Some(sort) => china.search(service, &text, sort, 50),
                                None => china.search_all(service, &text),
                            }
                            .map_err(|e| e.to_string())
                        }
                        china::Scope::YouTube(Some(filter)) => youtube.search_only(&text, filter).map(|f| f.items).map_err(|e| problem(&e)),
                        china::Scope::YouTube(None) => youtube.search(&text).map(|all| all.into_iter().flat_map(|g| g.items).collect()).map_err(|e| problem(&e)),
                    };
                    match found {
                        Ok(found) => {
                            if remember {
                                log("ricerche", data.remember_search(&text));
                            }
                            Ok(Hits::Here(found))
                        }
                        // Senza rete restano i brani in libreria.
                        Err(e) => match data.search_library(&text) {
                            Ok(own) if !own.is_empty() => Ok(Hits::Here(own.into_iter().map(|s| Found::Song(s.song)).collect())),
                            _ => Err(e),
                        },
                    }
                },
                move |e, hits| {
                    if e.searching.get() != turn {
                        return;
                    }
                    let (items, error) = match hits {
                        Ok(Hits::Here(found)) => {
                            let filter = e.home.filter();
                            (e.items(&filter.items(found)), String::new())
                        }
                        Ok(Hits::Spotify(r)) => (list(e.spotify_hits(&r)), String::new()),
                        Ok(Hits::Together { spotify, china, sort }) => {
                            let filter = e.home.filter();
                            let mut all: Vec<Vec<Item>> = spotify.iter().map(|r| e.spotify_hits(r)).collect();
                            all.extend(china.into_iter().map(|found| e.items(&filter.items(found)).iter().collect()));
                            (list(china::mixed(all, sort)), String::new())
                        }
                        Err(why) => (ModelRc::default(), why),
                    };
                    e.ui(|app| {
                        let catalog = app.global::<Catalog>();
                        catalog.set_results(items);
                        catalog.set_searching(false);
                        catalog.set_problem(error.into());
                    });
                },
            );
        });
    }

    // Album, playlist, artisti e generi

    fn open(self: &Rc<Self>, item: &Item) {
        let turn = self.opening.get() + 1;
        self.opening.set(turn);
        let item = &self.dressed(item);
        self.ui(|app| app.global::<Nav>().set_item(item.clone()));
        let place = self.place(item);
        self.opened.replace(Opened { place: Some(place.clone()), shown: STEP, ..Default::default() });
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_songs(Default::default());
            catalog.set_related(Default::default());
            catalog.set_biography(Default::default());
            catalog.set_has_more(false);
            catalog.set_loading(true);
            catalog.set_error(Default::default());
        });
        self.show_portrait(None, turn);
        self.covers.borrow_mut().forget_heroes();
        self.covers.borrow_mut().step_back();
        self.show_hero(Some(&item.song.art));
        self.forget_order();
        self.show_saved();
        self.show_kept();
        let podcast = if let Place::Here(Found::Podcast(p)) = &place { Some(p.clone()) } else { None };
        self.ui(|app| app.global::<crate::Podcasts>().set_inside(podcast.is_some()));
        if let Some(podcast) = podcast {
            return self.open_podcast(&podcast, turn);
        }
        let reader = self.reader.clone();
        work(
            move || reader.contents(&place),
            move |e, result| {
                if e.opening.get() == turn {
                    e.show_contents(result);
                    let o = e.opened.borrow();
                    if let (true, Some(Place::Spotify(source, _))) = (o.unfinished, &o.place) {
                        e.read_rest(source, turn);
                    }
                }
            },
        );
    }

    /// Rilegge la pagina aperta, per esempio dopo aver tolto un brano.
    fn reopen(self: &Rc<Self>) {
        if let Some(app) = self.app.upgrade() {
            self.open(&app.global::<Nav>().get_item());
        }
    }

    fn show_contents(&self, result: Result<Contents, String>) {
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_loading(false);
            let contents = match result {
                Ok(contents) => contents,
                Err(why) => return catalog.set_error(why.into()),
            };
            if contents.songs.is_empty()
                && contents.tracks.is_empty()
                && contents.related.iter().all(|s| s.items.is_empty())
                && contents.cards.iter().all(|c| c.1.is_empty())
                && contents.biography.is_none()
            {
                catalog.set_error(tr("Nothing here yet").into());
            }
            {
                let mut o = self.opened.borrow_mut();
                (o.songs, o.more) = (contents.songs, contents.more);
                (o.tracks, o.unfinished) = (contents.tracks, contents.unfinished);
                // La pagina sa più cose della scheda da cui si è arrivati.
                if let Some(full) = contents.item {
                    let item = self.item(&full);
                    o.place = Some(Place::Here(full));
                    app.global::<Nav>().set_item(item);
                }
                if let (Some(card), Some(Place::Spotify(_, old))) = (contents.card, &mut o.place) {
                    app.global::<Nav>().set_item(self.card(&card));
                    *old = card;
                }
            }
            let banner = contents.banner.clone();
            self.show_hero(banner.as_deref().or(Some(app.global::<Nav>().get_item().song.art.as_str())));
            let artist = match &self.opened.borrow().place {
                Some(Place::Here(Found::Artist(a))) => Some(a.title.clone()),
                _ => None,
            };
            if artist.is_some() {
                self.show_portrait(artist.as_deref(), self.opening.get());
            }
            self.show_songs();
            let mut rows = self.card_rows(&contents.cards);
            rows.extend(self.rows(&contents.related));
            catalog.set_related(list(rows));
            catalog.set_biography(contents.biography.unwrap_or_default().into());
            self.show_kept();
        });
    }

    fn opened_as_saved(&self) -> Option<SavedItem> {
        let o = self.opened.borrow();
        if let Some(Place::Here(found)) = &o.place { lists::saved_item(found) } else { None }
    }

    fn show_saved(&self) {
        let item = self.opened_as_saved();
        let saved = item.as_ref().is_some_and(|i| self.data.is_saved(i).unwrap_or(false));
        self.ui(|app| {
            app.global::<Catalog>().set_can_save(item.is_some());
            app.global::<Catalog>().set_saved(saved);
        });
    }

    fn save_opened(self: &Rc<Self>) {
        if let Some(item) = self.opened_as_saved() {
            self.switch_saved(&item);
            let place = self.opened.borrow().place.clone();
            // Chi vuole tutto anche senza rete lo scarica salvando.
            if self.saved.borrow().choices.download_saved
                && self.data.is_saved(&item).unwrap_or(false)
                && let Some(place @ Place::Here(Found::Album(_) | Found::Playlist(_))) = place
                && let Place::Here(found) = &place
                && !self.downloads.is_kept(&key(found))
            {
                let title = self.app.upgrade().map(|app| app.global::<Nav>().get_item().song.title).unwrap_or_default();
                self.keep(&place, &title);
            }
        }
    }

    /// Mette o toglie dalla libreria.
    fn switch_saved(&self, item: &SavedItem) {
        if self.data.is_saved(item).unwrap_or(false) {
            log("libreria", self.data.unsave(item));
            self.toast(tr("Removed from your library"));
        } else {
            log("libreria", self.data.save(item));
            // I brani dell'album aperto si tengono, per ritrovarli senza rete.
            if let SavedItem::Album(a) = item
                && self.opened_as_saved().as_ref() == Some(item)
            {
                log("libreria", self.data.set_album_songs(&a.id, &self.opened.borrow().songs));
            }
            if matches!(item, SavedItem::Artist(_)) {
                self.ui(|app| {
                    let catalog = app.global::<Catalog>();
                    catalog.set_cheers(catalog.get_cheers() + 1);
                });
            }
            self.toast(tr("Saved to your library"));
        }
        self.show_saved();
        self.ui(|app| self.show_follow(app));
        self.load_library();
    }

    /// Ciò che sta dietro a una scheda. Le pagine fisse, come la cronologia, non arrivano da YouTube.
    fn found(&self, item: &Item) -> Found {
        self.known.borrow().get(item.song.id.as_str()).cloned().unwrap_or_else(|| {
            Found::Playlist(yt::Playlist {
                id: item.song.id.to_string(),
                title: item.song.title.to_string(),
                ..Default::default()
            })
        })
    }

    fn start_item(self: &Rc<Self>, item: &Item) {
        if item.kind == Kind::Song {
            return self.with_song(&item.song, |e, song| e.deck.play_radio(song));
        }
        let (reader, place) = (self.reader.clone(), self.place(item));
        let title = item.song.title.to_string();
        let (kind, id) = (item.kind, item.song.id.to_string());
        work(
            move || {
                let c = reader.contents(&place);
                (place, c)
            },
            move |e, (place, result)| match (place, result) {
                // Un altro dispositivo capisce solo i brani di YouTube Music.
                (Place::Spotify(source, _), Ok(c)) if !c.tracks.is_empty() && e.deck.remote().is_some() => {
                    e.list_started(&source);
                    let item = Item { kind, song: Song { id: id.into(), title: title.into(), ..Default::default() } };
                    e.gather(&item, |e, songs| e.deck.play(songs, 0, None))
                }
                (Place::Spotify(source, _), Ok(c)) if !c.tracks.is_empty() => e.play_spotify(&source, &title, c, 0),
                (_, Ok(c)) if !c.songs.is_empty() => e.deck.play(c.songs, 0, c.more),
                (_, Ok(_)) => e.toast(tr("There's nothing to play here")),
                (_, Err(why)) => e.toast(&why),
            },
        );
    }
}

/// Che cosa ha trovato la ricerca.
enum Hits {
    Here(Vec<Found>),
    Spotify(kalulu_spotify::Results),
    /// Da più servizi, ognuno per conto suo.
    Together { spotify: Option<kalulu_spotify::Results>, china: Vec<Vec<Found>>, sort: Option<kalulu_cina::Kind> },
}

/// Il titolo di una riga di Spotify: quelle fatte da Kalulu hanno solo la chiave.
fn spotify_title(shelf: &kalulu_spotify::library::Shelf) -> String {
    use kalulu_spotify::library::Shelf;
    if let Some(title) = &shelf.title {
        return title.clone();
    }
    match shelf.key.as_str() {
        Shelf::NEW_RELEASES => tr("New releases on Spotify").into(),
        Shelf::NEW_FROM_LISTENED => tr("New from artists you play").into(),
        Shelf::MIXES => tr("Mixes made for you").into(),
        Shelf::FINISH_ALBUMS => tr("Albums to finish").into(),
        key if key.starts_with(Shelf::SIMILAR) => match &shelf.subject {
            Some(artist) => trf!("Similar to {artist}", artist = artist),
            None => tr("Similar to what you play").into(),
        },
        _ => tr("More from Spotify").into(),
    }
}

/// Legge brani e righe di una pagina. Gira fuori dal thread della grafica.
fn contents(youtube: &YouTube, data: &Data, found: &Found) -> Result<Contents, Error> {
    let own = |songs: Vec<yt::Song>| Ok(Contents { songs, ..Default::default() });
    let stored = |songs: kalulu_data::Result<Vec<StoredSong>>| {
        songs.unwrap_or_default().into_iter().map(|s| s.song).collect()
    };
    match found {
        Found::Song(s) | Found::Episode(s) => own(vec![s.clone()]),
        Found::Playlist(p) if p.id == LIKED => own(stored(data.liked_songs(Sort::Added))),
        Found::Playlist(p) if p.id == TOP => own(data.top_of_days(TOP_DAYS).unwrap_or_default()),
        Found::Playlist(p) if p.id == DOWNLOADED => own(stored(data.downloaded_songs(Sort::Added))),
        Found::Playlist(p) if p.id == HISTORY => {
            own(data.history("", 500, 0).unwrap_or_default().into_iter().map(|h| h.song).collect())
        }
        Found::Playlist(p) if p.id == covered::UPLOADED => {
            if !youtube.is_authenticated() {
                return Err(Error::SignedOut);
            }
            own(songs_of(&youtube.library(kalulu_youtube::Shelf::Uploads, |_| true)?))
        }
        Found::Playlist(p) if p.id == covered::NEW_EPISODES => own(podcasts::latest(youtube, data)?),
        Found::Playlist(p) if p.id == covered::LATER => own(podcasts::for_later(youtube, data)?),
        Found::Playlist(p) if data.playlist(&p.id).ok().flatten().is_some() => {
            own(data.playlist_songs(&p.id).unwrap_or_default().into_iter().map(|e| e.song).collect())
        }
        Found::Album(a) => match youtube.album(&a.id) {
            Ok(page) => {
                let row = |title: &str, albums: Vec<yt::Album>| yt::Section {
                    title: Some(title.into()),
                    items: albums.into_iter().map(Found::Album).collect(),
                    ..Default::default()
                };
                Ok(Contents {
                    item: Some(Found::Album(page.album)),
                    songs: page.songs,
                    more: page.next.map(Continuation::List),
                    related: vec![
                        row(tr("Other versions"), page.other_versions),
                        row(tr("From the same artist"), page.more_from_artist),
                    ],
                    ..Default::default()
                })
            }
            // Un album salvato si apre anche senza rete.
            Err(e) => match data.album_songs(&a.id) {
                Ok(songs) if !songs.is_empty() => own(songs),
                _ => Err(e),
            },
        },
        Found::Artist(a) => {
            let mut page = youtube.artist(&a.id)?;
            let first = page.sections.iter().position(|s| !songs_of(&s.items).is_empty());
            let songs = first.map(|at| songs_of(&page.sections.remove(at).items)).unwrap_or_default();
            let artist = yt::Artist {
                id: page.id,
                title: page.name,
                thumbnail: page.thumbnail.or_else(|| a.thumbnail.clone()),
                subtitle: page.monthly_listeners.map(|n| trf!("Monthly listeners: {n}", n = n)).or(page.subscribers),
                is_profile: a.is_profile,
            };
            Ok(Contents { item: Some(Found::Artist(artist)), songs, related: page.sections, banner: page.banner, ..Default::default() })
        }
        Found::Podcast(p) => own(youtube.podcast(&p.id)?.episodes),
        Found::Playlist(yt::Playlist { id, .. }) => {
            let page = youtube.playlist(id)?;
            Ok(Contents { songs: page.songs, more: page.next.map(Continuation::List), ..Default::default() })
        }
        Found::Link(l) => {
            let page = youtube.page(&l.id, l.params.as_deref())?;
            Ok(Contents { related: page.sections, ..Default::default() })
        }
    }
}

/// Mostra le regolazioni del DJ, per esempio quelle di uno stile pronto.
fn show_tuning(mix: &Mix, t: &kalulu_dj::Settings) {
    let technique = t.technique.and_then(|s| TECHNIQUES.iter().position(|x| *x == s));
    mix.set_technique(technique.map_or(0, |i| i as i32 + 1));
    mix.set_length(((t.mix_length - 4.0) / 60.0) as f32);
    mix.set_beat_match(t.beat_match);
    mix.set_tempo((t.max_tempo_change / 0.16) as f32);
    mix.set_harmonic(t.harmonic);
    mix.set_effects(t.effects);
    mix.set_intensity(t.intensity as f32);
}

fn read_tuning(mix: &Mix, t: &mut kalulu_dj::Settings) {
    let chosen = usize::try_from(mix.get_technique() - 1).ok();
    t.technique = chosen.and_then(|i| TECHNIQUES.get(i)).copied();
    t.mix_length = 4.0 + 60.0 * f64::from(mix.get_length());
    t.beat_match = mix.get_beat_match();
    t.max_tempo_change = 0.16 * f64::from(mix.get_tempo());
    t.harmonic = mix.get_harmonic();
    t.effects = mix.get_effects();
    t.intensity = f64::from(mix.get_intensity());
}

/// La prossima transizione a parole: titolo e spiegazione.
fn describe(t: &kalulu_dj::Transition, a: &Analysis, b: &Analysis) -> (String, String) {
    let (name, about) = match t.style {
        Style::Fade => (tr("Crossfade"), tr("One song fades while the other grows")),
        Style::Blend => (tr("Beat-matched mix"), tr("The bass swaps halfway, then the outgoing song thins out")),
        Style::Filter => (tr("Filter mix"), tr("The outgoing song thins out while the incoming one opens up")),
        Style::Drop => ("Drop", tr("The outgoing song stops at its peak, the voice stays, and the other climbs to its drop")),
        Style::Swap => (tr("Drop swap"), tr("The outgoing song builds up, but it's the other one's drop that hits")),
        Style::Mashup => ("Mashup", tr("The outgoing song's voice sings over the incoming one's backing")),
        Style::Echo => (tr("Echo out"), tr("The outgoing song fades into an echo on the beat")),
    };
    let mut parts = vec![name.to_owned()];
    if t.style != Style::Fade {
        parts.push(format!("{:.0} → {:.0} BPM", a.bpm, b.bpm));
        if let (Some(from), Some(to)) = (a.camelot(), b.camelot()) {
            parts.push(format!("{from} → {to}"));
        }
    }
    parts.push(if t.beats > 0 { trf!("{} beats", t.beats) } else { trf!("{} seconds", format_args!("{:.0}", t.length)) });
    (parts.join(" · "), about.into())
}

fn songs_of(items: &[Found]) -> Vec<yt::Song> {
    items.iter().filter_map(|i| i.song().cloned()).collect()
}

/// Due generi hanno lo stesso codice e parametri diversi.
fn key(found: &Found) -> String {
    match found {
        Found::Link(l) => format!("{}?{}", l.id, l.params.as_deref().unwrap_or_default()),
        _ => found.id().into(),
    }
}

fn join(parts: [Option<String>; 3]) -> String {
    parts.into_iter().flatten().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ")
}

fn count(songs: usize) -> String {
    if songs == 1 { tr("Playlist · 1 song").into() } else { trf!("Playlist · {songs} songs", songs = songs) }
}

fn note(status: &Status) -> String {
    match status {
        Status::Loading => String::new(),
        Status::Buffering => tr("Waiting for the network…").into(),
        Status::Reconnecting => tr("Reconnecting…").into(),
        Status::Failed(why) => why.clone(),
        Status::Stopped | Status::Playing | Status::Paused => String::new(),
    }
}

fn problem(error: &Error) -> String {
    if matches!(error, Error::SignedOut) {
        return tr("To see this collection, connect your Google account from settings").into();
    }
    if error.is_network() { tr("Can't connect to YouTube Music").into() } else { trf!("YouTube Music isn't answering as expected: {error}", error = error) }
}

/// Colori provvisori finché non arriva la copertina: sempre gli stessi per lo stesso codice.
fn colors(id: &str) -> (Color, Color) {
    let hue = id.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b.into())) % 360;
    (Color::from_hsva(hue as f32, 0.55, 0.65, 1.0), Color::from_hsva(hue as f32, 0.6, 0.2, 1.0))
}

fn list<T: Clone + 'static>(rows: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(rows))
}

fn repaint<T: Clone + 'static>(model: &ModelRc<T>, paint: impl Fn(&mut T) -> bool) {
    for i in 0..model.row_count() {
        if let Some(mut row) = model.row_data(i)
            && paint(&mut row)
        {
            model.set_row_data(i, row);
        }
    }
}

/// Il nome di una mossa del pilota automatico.
fn gesture(trick: kalulu_dj::Gesture) -> &'static str {
    use kalulu_dj::Gesture::*;
    match trick {
        FilterRise => tr("rising filter"),
        FilterOpen => tr("opening filter"),
        RollOne => tr("single roll"),
        RollTwo => tr("two-speed roll"),
        RollThree => tr("three-speed roll"),
        Gate => tr("chopped sound"),
        Cut => tr("a moment of silence"),
        EchoOut => tr("echo"),
        Wash => tr("reverb"),
        Flanger => tr("flanger"),
        Phaser => tr("phaser"),
        BassOut => tr("bass drop-out"),
        DrumsOut => tr("no drums"),
        Acapella => tr("voice alone"),
        Reverse => tr("reverse"),
        Spinback => tr("spinback"),
        Brake => tr("vinyl stop"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_round_trip_and_missing_fields() {
        let dir = std::env::temp_dir().join(format!("kalulu-impostazioni-{}", std::process::id()));
        let file = SettingsFile::<Saved>::new(dir.join("impostazioni.json"));
        let mut saved = file.load();
        assert!(!saved.setup_done && saved.vinyl && saved.player.transition.mode == Mode::Dj);
        saved.setup_done = true;
        saved.player.transition.crossfade = 11.0;
        file.save(&saved).unwrap();
        assert_eq!(file.load().player.transition.crossfade, 11.0);
        std::fs::write(dir.join("impostazioni.json"), "{\"vinyl\":false}").unwrap();
        let old = file.load();
        assert!(!old.vinyl && old.wavy);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn genres_with_the_same_id_stay_apart() {
        let link = |p: &str| Found::Link(yt::Link { id: "FEmusic_x".into(), params: Some(p.into()), ..Default::default() });
        assert_ne!(key(&link("a")), key(&link("b")));
    }
}
