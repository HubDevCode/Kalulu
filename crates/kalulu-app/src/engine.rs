//! Collega l'interfaccia al motore: player, YouTube e libreria.
//! Le richieste lente girano in altri thread e tornano qui, nel thread della grafica.

use crate::covers::{Covers, LARGE, SMALL};
use crate::*;
use chrono::Timelike;
use kalulu_data::Data;
use kalulu_data::{SavedItem, SettingsFile, Sort, StoredSong};
use crate::mixing::{self, View};
use kalulu_dj::{Analysis, Edit, Mode, Preset, Style};
use kalulu_player::cache::{AudioCache, Meta};
use kalulu_player::{self as sound, Continuation, Event, Mpris, Online, Output, PipeWire, Preferences, Repeat, Silent, Status};
use kalulu_youtube::pages::{self as yt, Item as Found};
use kalulu_youtube::{Error, Locale, YouTube};
use serde::{Deserialize, Serialize};
use slint::{Color, ModelRc, SharedString, Timer, TimerMode, VecModel, Weak};
use kalulu_stems as stems;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// Brani mostrati alla volta in una pagina lunga.
const STEP: usize = 100;
/// Copertine chieste in anticipo per la coda.
const AHEAD: usize = 50;
/// Un ascolto più breve non finisce in cronologia, come in Meld.
const LISTENED_MS: u64 = 30_000;
const DAY_MS: i64 = 86_400_000;
/// Righe della home caricate da YouTube.
const HOME_ROWS: usize = 12;
const AUDIO_CACHE: u64 = 1 << 30;
const PRESETS: [Preset; 6] =
    [Preset::Smooth, Preset::BeatMatch, Preset::LongMix, Preset::QuickMix, Preset::Club, Preset::Manual];

/// Nell'ordine dei pulsanti; il primo, "Automatica", è `None`.
const TECHNIQUES: [Style; 6] =
    [Style::Blend, Style::Drop, Style::Mashup, Style::Filter, Style::Echo, Style::Fade];

const LIKED: &str = "liked";
const DOWNLOADED: &str = "downloaded";
const HISTORY: &str = "history";

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    player: sound::Settings,
    volume: f32,
    vinyl: bool,
    wavy: bool,
    setup_done: bool,
    /// Voce e base separate nei mix.
    parts: bool,
}

impl Default for Saved {
    fn default() -> Self {
        let mut player = sound::Settings::default();
        player.transition.mode = Mode::Dj;
        Self { player, volume: 1.0, vinyl: true, wavy: true, setup_done: false, parts: false }
    }
}

/// La pagina aperta.
#[derive(Default)]
struct Opened {
    item: Option<Found>,
    songs: Vec<yt::Song>,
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
}

pub struct Engine {
    app: Weak<App>,
    player: sound::Player,
    youtube: YouTube,
    data: Data,
    settings_file: SettingsFile<Saved>,
    session_file: SettingsFile<sound::Session>,
    saved: RefCell<Saved>,
    covers: RefCell<Covers>,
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
    models: PathBuf,
    fetching: RefCell<Option<Arc<AtomicBool>>>,
    /// Quanti cambi ci sono stati: una risposta vecchia non sostituisce quella nuova.
    opening: Cell<u64>,
    searching: Cell<u64>,
    search_timer: Timer,
    settings_timer: Timer,
    timers: RefCell<Vec<Timer>>,
    _mpris: Option<Mpris>,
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
        let result = job();
        on_screen(move |e| done(e, result));
    });
}

fn log<T, E: std::fmt::Display>(what: &str, result: Result<T, E>) -> Option<T> {
    result.map_err(|e| eprintln!("{what}: {e}")).ok()
}

fn dir(variable: &str, fallback: &str) -> PathBuf {
    let base = std::env::var_os(variable).map(PathBuf::from).filter(|p| p.is_absolute());
    base.unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join(fallback)).join("kalulu")
}

/// Apre l'app vera.
pub fn start(app: &App) -> Result<(), Box<dyn std::error::Error>> {
    let (config, data, cache) =
        (dir("XDG_CONFIG_HOME", ".config"), dir("XDG_DATA_HOME", ".local/share"), dir("XDG_CACHE_HOME", ".cache"));
    std::fs::create_dir_all(&data)?;
    let settings_file = SettingsFile::<Saved>::new(config.join("impostazioni.json"));
    let session_file = SettingsFile::<sound::Session>::new(data.join("coda.json"));
    let saved = settings_file.load();
    let data = Data::open(&data.join("kalulu.db"))?;

    let youtube = YouTube::new(Locale::system(), Some(cache.join("youtube")));
    youtube.warm();
    let files = data.clone();
    let library = Online::new(
        youtube.clone(),
        AudioCache::new(cache.join("audio")),
        Box::new(move |song| {
            let audio = files.local_audio(&song.id).ok()??;
            let len = std::fs::metadata(&audio.path).ok()?.len();
            let meta = Meta {
                title: song.title.clone(),
                author: song.artist_names(),
                duration_ms: audio.duration_ms,
                loudness_db: audio.loudness_db,
                mime_type: audio.mime_type,
                bitrate: audio.bitrate,
                len,
                ..Meta::default()
            };
            Some((meta, audio.path))
        }),
        Box::new(|songs| songs),
    );
    library.set_preferences(Preferences { cache_limit: Some(AUDIO_CACHE), ..Default::default() });
    // Senza audio l'app si apre lo stesso, per sfogliare.
    let output: Box<dyn Output> = match PipeWire::open(None) {
        Ok(output) => Box::new(output),
        Err(e) => {
            eprintln!("audio: {e}");
            Box::new(Silent::new(1.0, false))
        }
    };
    let player = sound::Player::new(library, output, saved.player.clone());
    player.set_volume(saved.volume);
    let events = player.subscribe();
    let raise = app.as_weak();
    let mpris = Mpris::start(
        player.clone(),
        move || {
            raise.upgrade_in_event_loop(|app| app.window().set_minimized(false)).ok();
        },
        || {
            slint::invoke_from_event_loop(|| slint::quit_event_loop().unwrap_or(())).ok();
        },
    );

    let engine = Rc::new(Engine {
        app: app.as_weak(),
        player,
        youtube,
        data,
        settings_file,
        session_file,
        saved: RefCell::new(saved),
        covers: RefCell::new(Covers::new(cache.join("copertine"), || on_screen(|e| e.covers_arrived()))),
        known: Default::default(),
        opened: Default::default(),
        state: Default::default(),
        playing: Default::default(),
        view: Default::default(),
        edits: Default::default(),
        shown_next: Default::default(),
        frozen: Default::default(),
        mix_ended: Default::default(),
        models: cache.join("modelli"),
        fetching: Default::default(),
        opening: Default::default(),
        searching: Default::default(),
        search_timer: Default::default(),
        settings_timer: Default::default(),
        timers: Default::default(),
        _mpris: log("controlli del desktop", mpris),
    });
    ENGINE.set(Some(engine.clone()));
    engine.fill(app);
    connect(app);
    std::thread::spawn(move || {
        for event in events {
            on_screen(move |e| e.heard(event));
        }
    });
    engine.load_edits();
    engine.switch_parts();
    engine.player.restore_session(engine.session_file.load());
    engine.load_home();
    engine.load_library();
    Ok(())
}

/// Da chiamare quando la finestra si chiude.
pub fn stop() {
    with(|e| {
        e.save_session();
        e.save_settings();
        e.player.stop();
    });
    ENGINE.set(None);
}

fn connect(app: &App) {
    let (player, catalog, nav) = (app.global::<Player>(), app.global::<Catalog>(), app.global::<Nav>());
    player.on_toggle(|| with(|e| e.player.toggle()));
    player.on_seek(|at| {
        with(|e| {
            let length = e.player.position().duration_ms;
            e.player.seek((f64::from(at) * length as f64) as u64);
        })
    });
    player.on_play(|at| with(|e| e.player.play_index(at.max(0) as usize)));
    player.on_skip(|by| with(|e| if by > 0 { e.player.next() } else { e.player.previous() }));
    player.on_like(|| {
        with(|e| {
            let Some(song) = e.state.borrow().song.clone() else { return };
            let liked = !e.data.is_liked(&song.id).unwrap_or(false);
            log("mi piace", e.data.set_liked(&song, liked));
            e.ui(|app| app.global::<Player>().set_liked(liked));
            e.load_library();
        })
    });
    player.on_toggle_shuffle(|| with(|e| e.player.toggle_shuffle()));
    player.on_cycle_repeat(|| with(|e| e.player.cycle_repeat()));
    player.on_set_volume(|v| {
        with(|e| {
            e.saved.borrow_mut().volume = v;
            e.player.set_volume(v);
        })
    });
    player.on_start(|item| with(|e| e.start_item(&item)));
    player.on_radio(|song| with(|e| e.with_song(&song, |s| e.player.play_radio(s))));
    player.on_play_next(|song| with(|e| e.with_song(&song, |s| e.player.play_next(vec![s]))));
    player.on_enqueue(|song| with(|e| e.with_song(&song, |s| e.player.add_to_queue(vec![s]))));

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
                let style = if i as usize == kalulu_dj::Look::ALL.len() + 1 { Style::Drop } else { Style::Mashup };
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
                e.player.seek((v.before() * 1000.0) as u64);
                e.player.resume();
            }
        })
    });

    catalog.on_search(|text| with(|e| e.search(text.trim())));
    catalog.on_retry(|| with(|e| e.load_home()));
    catalog.on_open(|item| with(|e| e.open(&item)));
    catalog.on_play(|at| {
        with(|e| {
            let o = e.opened.borrow();
            if !o.songs.is_empty() {
                e.player.play(o.songs.clone(), at.max(0) as usize, o.more.clone());
            }
        })
    });
    catalog.on_more(|| {
        with(|e| {
            e.opened.borrow_mut().shown += STEP;
            e.show_songs();
        })
    });
    catalog.on_save(|| with(|e| e.save_opened()));

    nav.on_settings_changed(|| with(|e| e.settings_changed()));
    nav.on_setup_done(|| {
        with(|e| {
            e.saved.borrow_mut().setup_done = true;
            e.save_settings();
        })
    });
    nav.on_show_artist(|song| {
        with(|e| {
            e.with_song(&song, |s| {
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

    /// Mette nell'interfaccia le impostazioni salvate e fa partire gli orologi.
    fn fill(&self, app: &App) {
        let saved = self.saved.borrow().clone();
        let (look, mix, nav) = (app.global::<Look>(), app.global::<Mix>(), app.global::<Nav>());
        let transition = &saved.player.transition;
        look.set_cover(if saved.vinyl { CoverStyle::Vinyl } else { CoverStyle::Rounded });
        look.set_wavy(saved.wavy);
        mix.set_mode(match transition.mode {
            Mode::Off => Transition::None,
            Mode::Crossfade => Transition::Crossfade,
            Mode::Dj => Transition::Dj,
        });
        mix.set_preset(PRESETS.iter().position(|p| *p == transition.preset).unwrap_or(2) as i32);
        mix.set_crossfade(((transition.crossfade - 1.0) / 14.0) as f32);
        mix.set_skip_silence(transition.skip_silence);
        mix.set_loudness(transition.loudness_match);
        mix.set_outros(transition.mix_outros);
        mix.set_gapless(saved.player.gapless_albums);
        mix.set_parts(saved.parts);
        show_tuning(&mix, transition);
        app.global::<Player>().set_volume(saved.volume);
        nav.set_setup(!saved.setup_done);
        nav.set_greeting(
            match chrono::Local::now().hour() {
                5..=12 => "Buongiorno",
                13..=17 => "Buon pomeriggio",
                _ => "Buonasera",
            }
            .into(),
        );
        let every = |ms, job: fn(&Rc<Engine>)| {
            let timer = Timer::default();
            timer.start(TimerMode::Repeated, Duration::from_millis(ms), move || with(job));
            self.timers.borrow_mut().push(timer);
        };
        every(200, |e| e.show_position());
        every(15_000, |e| {
            if e.state.borrow().playing {
                e.save_session();
            }
        });
    }

    fn settings_changed(&self) {
        self.ui(|app| {
            let (look, mix) = (app.global::<Look>(), app.global::<Mix>());
            let mut saved = self.saved.borrow_mut();
            saved.vinyl = look.get_cover() == CoverStyle::Vinyl;
            saved.wavy = look.get_wavy();
            let transition = &mut saved.player.transition;
            transition.mode = match mix.get_mode() {
                Transition::None => Mode::Off,
                Transition::Crossfade => Mode::Crossfade,
                Transition::Dj => Mode::Dj,
            };
            transition.skip_silence = mix.get_skip_silence();
            transition.loudness_match = mix.get_loudness();
            transition.mix_outros = mix.get_outros();
            let preset = PRESETS[(mix.get_preset().max(0) as usize).min(PRESETS.len() - 1)];
            if preset != transition.preset {
                transition.apply_preset(preset);
            }
            if preset == Preset::Manual {
                read_tuning(&mix, transition);
            } else {
                show_tuning(&mix, transition);
            }
            transition.crossfade = 1.0 + 14.0 * f64::from(mix.get_crossfade());
            saved.player.gapless_albums = mix.get_gapless();
        });
        // Trascinando un cursore ne arrivano tante: si applica l'ultima.
        self.settings_timer.start(TimerMode::SingleShot, Duration::from_millis(250), || {
            with(|e| {
                e.player.set_settings(e.saved.borrow().player.clone());
                e.save_settings();
            })
        });
    }

    /// Accende o spegne la separazione di voce e base; se manca il modello lo scarica.
    fn switch_parts(&self) {
        let Some(app) = self.app.upgrade() else { return };
        let mix = app.global::<Mix>();
        let on = mix.get_parts();
        self.saved.borrow_mut().parts = on;
        self.save_settings();
        if let Some(stop) = self.fetching.take() {
            stop.store(true, Relaxed);
        }
        let ready = |e: &Engine, model: stems::Model| {
            e.player.set_splitter(Some(Arc::new(model)));
            e.note_parts("Pronto. Lavora sul computer, senza mandare niente in rete");
        };
        if !on {
            self.player.set_splitter(None);
            self.note_parts("Mashup veri e mai due voci insieme. Scarica una volta un modello da 166 MB");
            return;
        }
        if let Some(model) = stems::Model::find(&self.models) {
            return ready(self, model);
        }
        self.note_parts("Scarico il modello…");
        let stop = Arc::new(AtomicBool::new(false));
        self.fetching.replace(Some(stop.clone()));
        let dir = self.models.clone();
        std::thread::spawn(move || {
            let mut shown = 0;
            let result = stems::Model::download(&dir, |part| {
                let percent = (part * 100.0) as i32;
                if percent > shown && !stop.load(Relaxed) {
                    shown = percent;
                    on_screen(move |e| e.note_parts(&format!("Scarico il modello: {percent} %")));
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
                        eprintln!("modello: {error}");
                        e.saved.borrow_mut().parts = false;
                        e.save_settings();
                        e.ui(|app| app.global::<Mix>().set_parts(false));
                        e.note_parts("Non sono riuscito a scaricare il modello. Riprova più tardi");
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
        log("coda", self.session_file.save(&self.player.session()));
    }

    // Player

    fn heard(self: &Rc<Self>, event: Event) {
        match event {
            Event::State(state) => self.show_state(state),
            Event::Started { song, .. } => {
                self.save_session();
                self.learn(song);
            }
            Event::Listened { song, started, heard_ms, .. } if heard_ms >= LISTENED_MS => {
                let at = started.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
                log("cronologia", self.data.record_play(&song, at, heard_ms, None));
                self.load_picks();
            }
            Event::Listened { .. } => {}
            Event::Dj => self.show_decks(),
        }
    }

    /// Chiede testi e brani simili: da questi ultimi nascono le scelte rapide.
    fn learn(&self, song: yt::Song) {
        let (youtube, data) = (self.youtube.clone(), self.data.clone());
        let id = song.id.clone();
        work(
            move || {
                if !data.has_related(&song.id).unwrap_or(true)
                    && let Ok(tabs) = youtube.song_tabs(&song.id)
                    && let Some(related) = tabs.related
                    && let Ok(page) = youtube.page(&related, None)
                {
                    let songs = page.sections.into_iter().find_map(|s| Some(songs_of(&s.items)).filter(|s| !s.is_empty()));
                    log("brani simili", data.save_songs(std::slice::from_ref(&song)));
                    log("brani simili", data.set_related(&song.id, &songs.unwrap_or_default()));
                }
                youtube.lyrics(&song.id).ok().flatten()
            },
            move |e, lyrics| {
                if *e.playing.borrow() == id {
                    let lines: Vec<SharedString> = lyrics.iter().flat_map(|l| l.lines()).map(Into::into).collect();
                    e.ui(|app| app.global::<Player>().set_lyrics(list(lines)));
                }
            },
        );
    }

    fn show_state(&self, state: Arc<sound::State>) {
        let old = self.state.replace(state.clone());
        let current = state.queue.current_index().unwrap_or(0);
        self.ui(|app| {
            let ui = app.global::<Player>();
            if !Arc::ptr_eq(&old.queue, &state.queue) {
                let entries = state.queue.entries();
                for e in entries.iter().skip(current).take(AHEAD) {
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
            ui.set_seconds((state.duration_ms / 1000) as i32);
            // Cambiato da fuori, per esempio dai controlli del desktop.
            let mut saved = self.saved.borrow_mut();
            if saved.volume != state.volume {
                saved.volume = state.volume;
                ui.set_volume(state.volume);
            }
            let song = state.song.as_ref();
            let id = song.map_or("", |s| &s.id);
            if *self.playing.borrow() != id {
                self.playing.replace(id.into());
                ui.set_lyrics(Default::default());
                ui.set_liked(self.data.is_liked(id).unwrap_or(false));
                if let Some(url) = song.and_then(|s| s.thumbnail.as_deref()) {
                    self.covers.borrow_mut().ask(url, LARGE, true);
                }
                self.show_cover(app);
            }
        });
        self.show_position();
        self.show_decks();
    }

    fn show_position(&self) {
        let at = self.player.position();
        self.ui(|app| {
            let ui = app.global::<Player>();
            if !ui.get_dragging() {
                let seconds = at.ms as f64 / 1000.0;
                let mixing = app.global::<Mixing>();
                let playhead = |v: &View| at.mix.map_or_else(|| if mixing.get_live() { v.mixing(1.0) } else { v.playhead(seconds) }, |p| v.mixing(f64::from(p)));
                mixing.set_playhead(self.view.borrow().as_ref().map_or(-1.0, playhead));
                ui.set_progress(if at.duration_ms == 0 { 0.0 } else { at.ms as f32 / at.duration_ms as f32 });
            }
        });
        // Finita la transizione si passa alla prossima coppia.
        if self.frozen.get() && at.mix.is_none() {
            self.show_decks();
        }
    }

    /// Se continuare a mostrare la stessa coppia: finché i brani si mescolano e ancora un secondo.
    /// `is_next` dice se quello in ascolto è già il secondo della coppia.
    fn keep_pair(&self, is_next: bool) -> bool {
        const REST: Duration = Duration::from_secs(1);
        let mixing = self.player.position().mix.is_some();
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
        self.shown_next.replace(state.queue.upcoming().first().map(|e| e.song.id.clone()));
        let analysis = |id: Option<&str>| id.and_then(|id| self.player.analysis(id));
        let now = analysis(state.song.as_ref().map(|s| s.id.as_str()));
        let next = analysis(state.queue.upcoming().first().map(|e| e.song.id.as_str()));
        let mix = self.player.next_transition();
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
                    "Per il mashup servono tempi vicini e un attimo per separare voce e base: intanto ecco questo"
                } else {
                    "Per il mashup accendi \"Voce e base separate\" qui sotto: intanto ecco questo"
                }
                .into();
            }
            ui.set_mix_title(title.into());
            ui.set_mix_note(about.into());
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
        if self.frozen.get() || self.player.position().mix.is_some() {
            return;
        }
        let Some((from, to)) = self.pair() else { return };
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
        app.global::<Player>().set_cover(large.map(|c| c.image.clone()).unwrap_or_default());
        if let Some(cover) = large.or_else(|| covers.get(url, SMALL)) {
            recolor(app, cover.tint);
        }
    }

    // Copertine

    fn ask(&self, song: &yt::Song) {
        if let Some(url) = &song.thumbnail {
            self.covers.borrow_mut().ask(url, SMALL, false);
        }
    }

    /// Mette al loro posto le copertine appena arrivate.
    fn covers_arrived(&self) {
        if !self.covers.borrow_mut().collect() {
            return;
        }
        self.ui(|app| {
            let (player, catalog, nav) = (app.global::<Player>(), app.global::<Catalog>(), app.global::<Nav>());
            for model in [player.get_songs(), catalog.get_quick(), catalog.get_picks(), catalog.get_songs()] {
                repaint(&model, |song| self.paint(song));
            }
            let rows = catalog.get_sections().iter().chain(catalog.get_related().iter()).map(|r| r.items).collect::<Vec<_>>();
            let lists = [catalog.get_recent(), catalog.get_library(), catalog.get_genres(), catalog.get_results()];
            for model in rows.into_iter().chain(lists) {
                repaint(&model, |item| self.paint(&mut item.song));
            }
            let mut item = nav.get_item();
            if self.paint(&mut item.song) {
                nav.set_item(item);
            }
            if app.global::<Player>().get_cover().size().width == 0 {
                self.show_cover(app);
            }
        });
    }

    /// Vero se è cambiato qualcosa.
    fn paint(&self, song: &mut Song) -> bool {
        if song.cover.size().width > 0 {
            return false;
        }
        let covers = self.covers.borrow();
        let Some(cover) = covers.get(&song.art, SMALL) else { return false };
        (song.cover, song.tint, song.shade) = (cover.image.clone(), cover.tint, cover.shade);
        true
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
            cover: Default::default(),
        };
        self.paint(&mut song);
        song
    }

    fn song(&self, song: &yt::Song) -> Song {
        self.known.borrow_mut().entry(song.id.clone()).or_insert_with(|| Found::Song(song.clone()));
        self.look(&song.id, &song.title, song.artist_names(), song.thumbnail.as_deref())
    }

    fn songs(&self, songs: &[yt::Song]) -> ModelRc<Song> {
        songs.iter().for_each(|s| self.ask(s));
        list(songs.iter().map(|s| self.song(s)).collect())
    }

    fn item(&self, found: &Found) -> Item {
        let key = key(found);
        if let Some(url) = found.thumbnail() {
            self.covers.borrow_mut().ask(url, SMALL, false);
        }
        let names = |artists: &[yt::ArtistRef]| artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
        let (kind, note) = match found {
            Found::Song(s) | Found::Episode(s) => (Kind::Song, s.artist_names()),
            Found::Album(a) => {
                let parts = [Some(names(&a.artists)), a.kind.clone(), a.year.clone()];
                (Kind::Album, join(parts))
            }
            Found::Artist(a) => (Kind::Artist, a.subtitle.clone().unwrap_or_else(|| "Artista".into())),
            Found::Playlist(p) => {
                let author = p.author.as_ref().map(|a| a.name.clone());
                (Kind::Playlist, p.subtitle.clone().unwrap_or_else(|| join([author, p.count.clone(), None])))
            }
            Found::Podcast(p) => (Kind::Playlist, p.author.clone().unwrap_or_else(|| "Podcast".into())),
            Found::Link(l) => (Kind::Playlist, l.subtitle.clone().unwrap_or_default()),
        };
        let song = self.look(&key, found.title(), note, found.thumbnail());
        self.known.borrow_mut().insert(key, found.clone());
        Item { kind, song }
    }

    fn items(&self, found: &[Found]) -> ModelRc<Item> {
        list(found.iter().map(|i| self.item(i)).collect())
    }

    fn rows(&self, sections: &[yt::Section]) -> ModelRc<Row> {
        let rows = sections.iter().filter(|s| !s.items.is_empty()).map(|s| Row {
            title: s.title.as_deref().unwrap_or("Per te").into(),
            items: self.items(&s.items),
        });
        list(rows.collect())
    }

    fn with_song(&self, song: &Song, job: impl FnOnce(yt::Song)) {
        let found = self.known.borrow().get(song.id.as_str()).and_then(|f| f.song().cloned());
        if let Some(song) = found {
            job(song);
        }
    }

    // Home, libreria e ricerca

    fn load_home(self: &Rc<Self>) {
        self.load_picks();
        let data = self.data.clone();
        work(
            move || data.get::<Vec<yt::Section>>("home", "sections").ok().flatten(),
            |e, sections| {
                // Intanto si mostra quella dell'altra volta.
                if let Some(sections) = sections {
                    e.show_home(sections);
                }
                let (youtube, data) = (e.youtube.clone(), e.data.clone());
                work(
                    move || {
                        let mut page = youtube.home(None)?;
                        let mut sections = std::mem::take(&mut page.sections);
                        while sections.len() < HOME_ROWS && page.next.is_some() {
                            let Ok(mut more) = youtube.more_sections(&page) else { break };
                            if more.sections.is_empty() {
                                break;
                            }
                            sections.append(&mut more.sections);
                            page = more;
                        }
                        log("home", data.put("home", "sections", &sections));
                        Ok(sections)
                    },
                    |e, home: Result<_, Error>| {
                        e.ui(|app| app.global::<Catalog>().set_problem(home.as_ref().err().map(problem).unwrap_or_default().into()));
                        if let Ok(sections) = home {
                            e.show_home(sections);
                        }
                    },
                );
            },
        );
        let youtube = self.youtube.clone();
        work(
            move || youtube.page("FEmusic_moods_and_genres", None),
            |e, page| {
                if let Some(page) = log("generi", page) {
                    let all: Vec<Found> = page.sections.into_iter().flat_map(|s| s.items).collect();
                    e.ui(|app| app.global::<Catalog>().set_genres(e.items(&all)));
                }
            },
        );
    }

    /// Le righe che vengono dagli ascolti.
    fn load_picks(&self) {
        let data = self.data.clone();
        work(
            move || {
                let now = kalulu_data::now_ms();
                let stats = data.most_played(now - 14 * DAY_MS, now, 21, true).unwrap_or_default();
                (stats.into_iter().map(|s| s.song).collect::<Vec<_>>(), data.quick_picks().unwrap_or_default())
            },
            |e, (played, mut picks)| {
                picks.truncate(12);
                let (quick, recent) = played.split_at(played.len().min(6));
                let recent: Vec<Found> = recent.iter().cloned().map(Found::Song).collect();
                e.ui(|app| {
                    let catalog = app.global::<Catalog>();
                    catalog.set_quick(e.songs(quick));
                    catalog.set_recent(e.items(&recent));
                    if !picks.is_empty() {
                        catalog.set_picks(e.songs(&picks));
                    }
                });
            },
        );
    }

    fn show_home(&self, mut sections: Vec<yt::Section>) {
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            // Finché non si è ascoltato niente le scelte rapide sono quelle di YouTube.
            if catalog.get_picks().row_count() == 0
                && let Some(at) = sections.iter().position(|s| songs_of(&s.items).len() >= 4)
            {
                let mut songs = songs_of(&sections.remove(at).items);
                songs.truncate(12);
                catalog.set_picks(self.songs(&songs));
            }
            catalog.set_sections(self.rows(&sections));
        });
    }

    fn load_library(&self) {
        let data = self.data.clone();
        work(
            move || {
                let special = |id: &str, title: &str, songs: Vec<StoredSong>| {
                    Found::Playlist(yt::Playlist {
                        id: id.into(),
                        title: title.into(),
                        thumbnail: songs.iter().find_map(|s| s.song.thumbnail.clone()),
                        subtitle: Some(count(songs.len())),
                        ..Default::default()
                    })
                };
                let mut all = vec![special(LIKED, "Brani che ti piacciono", data.liked_songs(Sort::Added).unwrap_or_default())];
                let downloaded = data.downloaded_songs(Sort::Added).unwrap_or_default();
                if !downloaded.is_empty() {
                    all.push(special(DOWNLOADED, "Scaricati", downloaded));
                }
                for p in data.playlists(false).unwrap_or_default() {
                    all.push(Found::Playlist(yt::Playlist {
                        id: p.id,
                        title: p.name,
                        thumbnail: p.cover.or_else(|| p.previews.into_iter().next()),
                        subtitle: Some(count(p.song_count as usize)),
                        ..Default::default()
                    }));
                }
                let mut kept = data.saved_albums(false).unwrap_or_default();
                kept.extend(data.saved_artists(false).unwrap_or_default());
                kept.extend(data.saved_podcasts(false).unwrap_or_default());
                kept.sort_by_key(|s| std::cmp::Reverse(s.at));
                all.extend(kept.into_iter().map(|s| match s.item {
                    SavedItem::Album(a) => Found::Album(a),
                    SavedItem::Artist(a) => Found::Artist(a),
                    SavedItem::Podcast(p) => Found::Podcast(p),
                }));
                all
            },
            |e, all| e.ui(|app| app.global::<Catalog>().set_library(e.items(&all))),
        );
    }

    /// Aspetta che si smetta di scrivere, poi cerca.
    fn search(self: &Rc<Self>, text: &str) {
        let turn = self.searching.get() + 1;
        self.searching.set(turn);
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_searching(!text.is_empty());
            if text.is_empty() {
                catalog.set_results(Default::default());
            }
        });
        if text.is_empty() {
            self.search_timer.stop();
            return;
        }
        let (youtube, data, text) = (self.youtube.clone(), self.data.clone(), text.to_owned());
        self.search_timer.start(TimerMode::SingleShot, Duration::from_millis(350), move || {
            let (youtube, data, text) = (youtube.clone(), data.clone(), text.clone());
            work(
                move || {
                    let online = youtube.search(&text);
                    // Senza rete restano i brani in libreria.
                    let own = if online.is_err() { data.search_library(&text).unwrap_or_default() } else { Vec::new() };
                    (online, own)
                },
                move |e, (online, own)| {
                    if e.searching.get() != turn {
                        return;
                    }
                    let error = online.as_ref().err().map(problem).unwrap_or_default();
                    let mut all: Vec<Found> = online.into_iter().flatten().flat_map(|g| g.items).collect();
                    all.extend(own.into_iter().map(|s| Found::Song(s.song)));
                    e.ui(|app| {
                        let catalog = app.global::<Catalog>();
                        catalog.set_results(e.items(&all));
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
        let found = self.found(item);
        self.opened.replace(Opened { item: Some(found.clone()), shown: STEP, ..Default::default() });
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_songs(Default::default());
            catalog.set_related(Default::default());
            catalog.set_has_more(false);
            catalog.set_loading(true);
            catalog.set_error(Default::default());
        });
        self.show_saved();
        let (youtube, data) = (self.youtube.clone(), self.data.clone());
        work(
            move || contents(&youtube, &data, &found),
            move |e, result| {
                if e.opening.get() == turn {
                    e.show_contents(result);
                }
            },
        );
    }

    fn show_contents(&self, result: Result<Contents, Error>) {
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_loading(false);
            let contents = match result {
                Ok(contents) => contents,
                Err(e) => return catalog.set_error(problem(&e).into()),
            };
            if contents.songs.is_empty() && contents.related.iter().all(|s| s.items.is_empty()) {
                catalog.set_error("Qui non c'è ancora niente".into());
            }
            {
                let mut o = self.opened.borrow_mut();
                (o.songs, o.more) = (contents.songs, contents.more);
                // La pagina sa più cose della scheda da cui si è arrivati.
                if let Some(full) = contents.item {
                    let item = self.item(&full);
                    o.item = Some(full);
                    app.global::<Nav>().set_item(item);
                }
            }
            self.show_songs();
            catalog.set_related(self.rows(&contents.related));
        });
    }

    fn show_songs(&self) {
        let o = self.opened.borrow();
        let shown = o.shown.min(o.songs.len());
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_songs(self.songs(&o.songs[..shown]));
            catalog.set_has_more(shown < o.songs.len());
        });
    }

    fn opened_as_saved(&self) -> Option<SavedItem> {
        match self.opened.borrow().item.clone()? {
            Found::Album(a) => Some(SavedItem::Album(a)),
            Found::Artist(a) => Some(SavedItem::Artist(a)),
            Found::Podcast(p) => Some(SavedItem::Podcast(p)),
            _ => None,
        }
    }

    fn show_saved(&self) {
        let item = self.opened_as_saved();
        let saved = item.as_ref().is_some_and(|i| self.data.is_saved(i).unwrap_or(false));
        self.ui(|app| {
            app.global::<Catalog>().set_can_save(item.is_some());
            app.global::<Catalog>().set_saved(saved);
        });
    }

    fn save_opened(&self) {
        let Some(item) = self.opened_as_saved() else { return };
        if self.data.is_saved(&item).unwrap_or(false) {
            log("libreria", self.data.unsave(&item));
        } else {
            log("libreria", self.data.save(&item));
            if let SavedItem::Album(a) = &item {
                log("libreria", self.data.set_album_songs(&a.id, &self.opened.borrow().songs));
            }
        }
        self.show_saved();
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

    fn start_item(&self, item: &Item) {
        let found = self.found(item);
        if let Some(song) = found.song() {
            return self.player.play_radio(song.clone());
        }
        let (youtube, data) = (self.youtube.clone(), self.data.clone());
        work(
            move || contents(&youtube, &data, &found),
            |e, result| match result {
                Ok(c) if !c.songs.is_empty() => e.player.play(c.songs, 0, c.more),
                Ok(_) => e.ui(|app| app.global::<Player>().set_note("Qui non c'è niente da ascoltare".into())),
                Err(error) => e.ui(|app| app.global::<Player>().set_note(problem(&error).into())),
            },
        );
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
        Found::Playlist(p) if p.id == DOWNLOADED => own(stored(data.downloaded_songs(Sort::Added))),
        Found::Playlist(p) if p.id == HISTORY => {
            own(data.history("", 500, 0).unwrap_or_default().into_iter().map(|h| h.song).collect())
        }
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
                        row("Altre versioni", page.other_versions),
                        row("Dello stesso artista", page.more_from_artist),
                    ],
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
                subtitle: page.monthly_listeners.map(|n| format!("Ascoltatori al mese: {n}")).or(page.subscribers),
                is_profile: a.is_profile,
            };
            Ok(Contents { item: Some(Found::Artist(artist)), songs, more: None, related: page.sections })
        }
        Found::Playlist(yt::Playlist { id, .. }) | Found::Podcast(yt::Podcast { id, .. }) => {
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
        Style::Fade => ("Dissolvenza", "Un brano sfuma mentre l'altro cresce"),
        Style::Blend => ("Mix a tempo", "I bassi si scambiano a metà, poi il brano che esce si assottiglia"),
        Style::Filter => ("Mix con filtro", "Il brano che esce si assottiglia mentre quello che entra si apre"),
        Style::Drop => ("Drop", "Il brano che esce si ferma sul momento forte, resta la voce, e l'altro sale verso il suo drop"),
        Style::Mashup => ("Mashup", "La voce del brano che esce canta sulla base di quello che entra"),
        Style::Echo => ("Uscita in eco", "Il brano che esce si spegne in un'eco a tempo"),
    };
    let mut parts = vec![name.to_owned()];
    if t.style != Style::Fade {
        parts.push(format!("{:.0} → {:.0} BPM", a.bpm, b.bpm));
        if let (Some(from), Some(to)) = (a.camelot(), b.camelot()) {
            parts.push(format!("{from} → {to}"));
        }
    }
    parts.push(if t.beats > 0 { format!("{} battiti", t.beats) } else { format!("{:.0} secondi", t.length) });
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
    if songs == 1 { "Playlist · 1 brano".into() } else { format!("Playlist · {songs} brani") }
}

fn note(status: &Status) -> String {
    match status {
        Status::Loading => "Carico…".into(),
        Status::Buffering => "Aspetto la rete…".into(),
        Status::Reconnecting => "Mi ricollego…".into(),
        Status::Failed(why) => why.clone(),
        Status::Stopped | Status::Playing | Status::Paused => String::new(),
    }
}

fn problem(error: &Error) -> String {
    if error.is_network() { "Non riesco a collegarmi a YouTube Music".into() } else { format!("YouTube Music non risponde come previsto: {error}") }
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
