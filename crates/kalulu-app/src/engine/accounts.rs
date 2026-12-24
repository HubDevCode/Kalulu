//! Accessi ai servizi, impostazioni e copie di sicurezza.

use super::*;
use kalulu_core::VotesOptions;
use kalulu_data::Frequency;
use kalulu_services::lastfm::Keys;
use kalulu_services::scrobble::{Account as Scrobble, Service};
use kalulu_spotify::{Link, Session};
use kalulu_youtube::{Account, AudioQuality, Locale};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::Mutex;

/// L'applicazione con cui Discord mostra lo stato: è quella di Meld.
const DISCORD_APP: &str = "1577777194028114022";

/// Tutto ciò che permette di entrare in un account. Sta in un file suo, fuori dalle copie di sicurezza.
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Secrets {
    google: Option<Google>,
    google_name: String,
    google_photo: Option<String>,
    spotify: Session,
    spotify_name: String,
    spotify_photo: Option<String>,
    /// I codici delle richieste di Spotify, che cambiano ogni tanto.
    hashes: Option<String>,
    lastfm: Keys,
    scrobble: Vec<Scrobble>,
    /// Chi traduce i testi, con la sua chiave.
    translator: kalulu_lyrics::Engine,
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct Google {
    cookie: String,
    page: Option<String>,
    user: u32,
}

/// Copiarlo costa poco: le copie sono lo stesso file.
#[derive(Clone)]
pub(super) struct Access(Arc<(PathBuf, Mutex<Secrets>)>);

impl Access {
    pub fn load(path: PathBuf) -> Self {
        let secrets = std::fs::read(&path).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        Self(Arc::new((path, Mutex::new(secrets))))
    }

    fn get(&self) -> Secrets {
        self.0.1.lock().unwrap().clone()
    }

    /// Cambia e salva subito. Solo l'utente può leggere il file.
    fn change(&self, change: impl FnOnce(&mut Secrets)) {
        let mut secrets = self.0.1.lock().unwrap();
        change(&mut secrets);
        let save = || -> std::io::Result<()> {
            let new = self.0.0.with_extension("nuovo");
            std::fs::remove_file(&new).ok();
            let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)?;
            file.write_all(&serde_json::to_vec(&*secrets)?)?;
            file.sync_all()?;
            std::fs::rename(new, &self.0.0)
        };
        log("accessi", save());
    }

    pub fn spotify(&self) -> kalulu_spotify::Spotify {
        let secrets = self.get();
        let (sessions, hashes) = (self.clone(), self.clone());
        kalulu_spotify::Spotify::new(
            secrets.spotify,
            Box::new(move |session| sessions.change(|s| s.spotify = session.cloned().unwrap_or_default())),
            secrets.hashes.as_deref(),
            Box::new(move |new| hashes.change(|s| s.hashes = Some(new.into()))),
        )
    }

    pub fn google(&self) -> Option<Account> {
        let g = self.get().google?;
        Some(Account { cookie: g.cookie, delegated_id: g.page, auth_user: g.user })
    }

    pub fn keys(&self) -> Keys {
        self.get().lastfm
    }

    pub fn scrobble(&self) -> Vec<Scrobble> {
        self.get().scrobble
    }

    pub fn translator(&self) -> kalulu_lyrics::Engine {
        self.get().translator
    }

    pub fn set_translator(&self, engine: kalulu_lyrics::Engine) {
        self.change(|s| s.translator = engine);
    }

    pub fn link(&self) -> Link {
        let name = self.get().spotify_name;
        if name.is_empty() { Link::Disconnected } else { Link::Connected(name) }
    }
}

/// Le scelte che non sono del player. I nomi e i valori di partenza sono quelli di Meld.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Choices {
    /// 0 bassa, 1 automatica, 2 alta.
    pub quality: i32,
    /// SponsorBlock nei podcast, e con `sponsor_music` anche nei brani.
    pub sponsor: bool,
    pub sponsor_music: bool,
    pub filter: kalulu_home::filter::Options,
    pub pause_history: bool,
    /// Secondi d'ascolto prima di finire in cronologia.
    pub history_seconds: u32,
    pub pause_searches: bool,
    pub hide_searches: bool,
    pub report: bool,
    /// 0 mai, 1 ogni giorno, 2 ogni settimana, 3 ogni mese.
    pub auto_backup: i32,

    // Aspetto
    /// 0 come il sistema, 1 chiaro, 2 scuro, 3 nero puro.
    pub mode: i32,
    pub matugen: bool,
    pub material_you: bool,
    pub dynamic: bool,
    /// Il colore scelto a mano, tra quelli di `theme::SEEDS`.
    pub seed: i32,
    pub palette: i32,
    pub rounder: bool,
    /// Vuoto per quello del sistema.
    pub font: String,
    pub long_titles: bool,
    /// 0 decide la larghezza.
    pub columns: i32,
    pub density: f32,
    pub first_page: i32,
    pub bottom_bar: bool,
    /// Chiusa la finestra, Kalulu resta accanto all'orologio.
    pub tray: bool,
    pub cast_button: bool,
    pub square_play: bool,
    pub mono_controls: bool,
    pub swap_controls: bool,
    pub thickness: f32,
    pub backdrop: i32,
    pub visualizer: i32,
    pub line_on_player: bool,
    pub line_above: bool,
    pub hide_controls: bool,

    // Coda
    pub seek_seconds: i32,
    pub restore_queue: bool,
    /// Se la musica suonava alla chiusura: 0 niente, 1 riprende, 2 chiede.
    pub resume: i32,
    pub was_playing: bool,
    pub classic_radio: bool,
    pub download_saved: bool,

    // Contenuti
    /// Vuoti per quelli del sistema.
    pub language: String,
    pub country: String,
    pub song_link: bool,
    pub show_liked: bool,
    pub show_downloaded: bool,
    pub show_top: bool,
    pub shown: kalulu_home::Visibility,

    // Spazio, in MB
    pub audio_cache: u32,
    pub image_cache: u32,
    /// Vuota per quella di partenza.
    pub folder: String,

    // Servizi
    pub spotify_home: bool,
    pub spotify_only: bool,
    pub from_listening: bool,
    pub push_likes: bool,
    pub pull_likes: bool,
    pub likes_to_youtube: bool,
    pub discord: kalulu_services::discord::Options,
    pub rules: kalulu_services::scrobble::Rules,
    pub connect_port: u16,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            quality: 1,
            sponsor: false,
            sponsor_music: false,
            filter: Default::default(),
            pause_history: false,
            history_seconds: kalulu_core::Options::default().min_seconds,
            pause_searches: false,
            hide_searches: false,
            report: true,
            auto_backup: 0,
            mode: 2,
            matugen: false,
            material_you: true,
            dynamic: true,
            seed: 0,
            palette: 0,
            rounder: false,
            font: String::new(),
            long_titles: false,
            columns: 0,
            density: 1.0,
            first_page: 0,
            bottom_bar: false,
            tray: false,
            cast_button: true,
            square_play: false,
            mono_controls: false,
            swap_controls: false,
            thickness: 4.0,
            backdrop: 2,
            visualizer: 0,
            line_on_player: true,
            line_above: false,
            hide_controls: false,
            seek_seconds: 5,
            restore_queue: true,
            resume: 0,
            was_playing: false,
            classic_radio: false,
            download_saved: false,
            language: String::new(),
            country: String::new(),
            song_link: false,
            show_liked: true,
            show_downloaded: true,
            show_top: false,
            shown: Default::default(),
            audio_cache: 1024,
            image_cache: 256,
            folder: String::new(),
            spotify_home: true,
            spotify_only: false,
            from_listening: true,
            push_likes: true,
            pull_likes: true,
            likes_to_youtube: true,
            discord: Default::default(),
            rules: Default::default(),
            connect_port: 0,
        }
    }
}

/// Byte occupati sul disco.
#[derive(Default, Clone, Copy)]
pub(super) struct Space {
    pub downloads: u64,
    pub songs: u64,
    pub images: u64,
    pub films: u64,
}

impl Choices {
    pub fn preferences(&self) -> Preferences {
        let quality = match self.quality {
            0 => AudioQuality::Low,
            2 => AudioQuality::High,
            _ => AudioQuality::Auto,
        };
        Preferences { quality, cache_limit: Some(u64::from(self.audio_cache) << 20), classic_radio: self.classic_radio }
    }

    pub fn auto_backup(&self) -> Option<Frequency> {
        match self.auto_backup {
            1 => Some(Frequency::Daily),
            2 => Some(Frequency::Weekly),
            3 => Some(Frequency::Monthly),
            _ => None,
        }
    }

    pub fn votes(&self) -> VotesOptions {
        VotesOptions { sync: self.likes_to_youtube, likes_to_youtube: self.likes_to_youtube }
    }

    pub fn likes(&self) -> kalulu_spotify::likes::Options {
        kalulu_spotify::likes::Options { push: self.push_likes, pull: self.pull_likes }
    }

    pub fn home(&self) -> kalulu_home::Options {
        kalulu_home::Options {
            filter: self.filter.clone(),
            classic_picks: self.classic_radio,
            spotify: self.spotify_home,
            spotify_only: self.spotify_only,
            from_listening: self.from_listening,
            shown: self.shown.clone(),
            ..Default::default()
        }
    }

    pub fn listening(&self, accounts: Vec<Scrobble>) -> kalulu_core::Options {
        kalulu_core::Options {
            pause_history: self.pause_history,
            report_to_youtube: self.report,
            min_seconds: self.history_seconds,
            sponsor: self.sponsor,
            sponsor_music: self.sponsor && self.sponsor_music,
            accounts,
            rules: self.rules,
            discord: kalulu_services::discord::Options {
                application_id: DISCORD_APP.into(),
                name: if self.discord.advanced && !self.discord.name.is_empty() { self.discord.name.clone() } else { "Kalulu".into() },
                ..self.discord.clone()
            },
        }
    }

    pub fn locale(&self) -> Locale {
        let system = Locale::system();
        Locale {
            language: if self.language.is_empty() { system.language } else { self.language.clone() },
            country: if self.country.is_empty() { system.country } else { self.country.clone() },
        }
    }
}

pub(super) fn connect(app: &App) {
    let accounts = app.global::<Accounts>();
    accounts.on_paste(|which, cookie| {
        with(|e| match which {
            Dialog::Spotify => e.login_spotify(cookie.trim().into()),
            Dialog::Google => e.login_google(cookie.trim().into()),
            _ => {}
        })
    });
    accounts.on_login_lastfm(|key, secret, name, password| {
        with(|e| {
            let keys = Keys { key: key.trim().into(), secret: secret.trim().into() };
            e.scrobbler.set_keys(keys.clone());
            e.access.change(|s| s.lastfm = keys);
            let scrobbler = e.scrobbler.clone();
            e.login_scrobble(move || scrobbler.login_lastfm(name.trim(), &password));
        })
    });
    accounts.on_login_listenbrainz(|server, token| {
        with(|e| {
            let scrobbler = e.scrobbler.clone();
            e.login_scrobble(move || scrobbler.login_listenbrainz(server.trim(), &token));
        })
    });
    accounts.on_login_teal(|name, password| {
        with(|e| {
            let scrobbler = e.scrobbler.clone();
            e.login_scrobble(move || scrobbler.login_teal(name.trim(), &password));
        })
    });
    accounts.on_logout(|which| with(|e| e.logout(which)));
}

impl Engine {
    pub(super) fn fill_options(&self, app: &App) {
        let saved = self.saved.borrow();
        let c = &saved.choices;
        let look = app.global::<Look>();
        look.set_backdrop(c.backdrop);
        look.set_wavy(saved.wavy);
        look.set_rounder(c.rounder);
        look.set_font(c.font.as_str().into());
        look.set_long_titles(c.long_titles);
        look.set_columns(c.columns);
        look.set_bottom_bar(c.bottom_bar);
        look.set_cast_button(c.cast_button);
        look.set_square_play(c.square_play);
        look.set_mono(c.mono_controls);
        look.set_swapped(c.swap_controls);
        look.set_thickness(c.thickness);
        look.set_line_shown(c.line_on_player);
        look.set_line_above(c.line_above);
        look.set_hide_controls(c.hide_controls);
        app.global::<Sound>().set_visualizer(c.visualizer);
        let tone = theme::Tone { mode: c.mode, matugen: c.matugen, material_you: c.material_you, dynamic: c.dynamic, seed: c.seed, palette: c.palette };
        if theme::set_tone(tone) {
            recolor(app, app.global::<Player>().get_song().tint);
        }
        self.set_density(app, c.density);
        drop(saved);
        self.show_accounts();
    }

    /// Ingrandisce o rimpicciolisce tutto, partendo dalla scala dello schermo.
    fn set_density(&self, app: &App, density: f32) {
        use slint::platform::WindowEvent;
        let before = self.density.replace(density);
        if (before - density).abs() < 0.001 {
            return;
        }
        let window = app.window();
        let scale_factor = window.scale_factor() / before * density;
        let size = window.size().to_logical(scale_factor);
        window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor });
        window.dispatch_event(WindowEvent::Resized { size });
    }

    /// Dice a tutti i pezzi del motore le scelte di adesso.
    pub(super) fn use_choices(&self) {
        let saved = self.saved.borrow().clone();
        let c = &saved.choices;
        self.online.set_preferences(c.preferences());
        *self.filter.lock().unwrap() = c.filter.clone();
        self.home.set_options(c.home());
        self.use_translator();
        self.remote.set_filter(c.filter.clone());
        self.votes.set_options(c.votes());
        self.auto_backup.set_frequency(c.auto_backup());
        self.likes.set_options(c.likes());
        self.listening.set_options(c.listening(self.access.scrobble()));
        self.covers.borrow().set_limit(u64::from(c.image_cache) << 20);
        self.visuals.set_settings(saved.motion.clone());
        if self.youtube.locale() != c.locale() {
            self.youtube.set_locale(c.locale());
        }
    }

    // Accessi

    pub(super) fn show_accounts(&self) {
        let secrets = self.access.get();
        let name = |lastfm: bool| -> SharedString {
            let found = secrets.scrobble.iter().find_map(|a| match &a.service {
                Service::LastFm { name, .. } if lastfm => Some(name),
                Service::ListenBrainz { name, .. } if !lastfm => Some(name),
                _ => None,
            });
            found.map(String::as_str).unwrap_or_default().into()
        };
        let likes = self.likes.status();
        self.ui(|app| {
            let accounts = app.global::<Accounts>();
            accounts.set_spotify(secrets.spotify_name.as_str().into());
            accounts.set_google(secrets.google_name.as_str().into());
            app.global::<Stats>().set_can_lastfm(!name(true).is_empty());
            accounts.set_lastfm(name(true));
            accounts.set_listenbrainz(name(false));
            accounts.set_spotify_note(match (&likes.result, likes.syncing) {
                (Some(Err(_)), _) => "non risponde, riprovo più tardi".into(),
                (_, true) if likes.import_total > 0 => {
                    format!("sistemo i mi piace: {} di {}", likes.import_done, likes.import_total).into()
                }
                (_, true) => "sistemo i mi piace".into(),
                _ if likes.pending > 0 => format!("{} mi piace da mandare", likes.pending).into(),
                _ => SharedString::new(),
            });
            let mut kinds = ["Tutto", "Brani", "Video", "Album", "Artisti", "Playlist", "Podcast"].to_vec();
            if !secrets.spotify_name.is_empty() {
                kinds.push("Spotify");
            }
            app.global::<Catalog>().set_kinds(list(kinds.into_iter().map(Into::into).collect()));
        });
        self.show_photo();
        self.refresh_prefs();
    }

    /// La foto di chi è collegato: prima quella di Google, come il nome.
    pub(super) fn show_photo(&self) {
        let secrets = self.access.get();
        let url = if secrets.google_name.is_empty() { secrets.spotify_photo } else { secrets.google_photo };
        if let Some(url) = &url {
            self.covers.borrow_mut().ask(url, SMALL, true);
        }
        let photo = url.and_then(|url| self.covers.borrow().get(&url, SMALL).map(|c| c.image.clone()));
        self.ui(|app| app.global::<Accounts>().set_photo(photo.unwrap_or_default()));
    }

    /// Chi era già collegato quando le foto non si tenevano.
    pub(super) fn find_photo(&self) {
        let secrets = self.access.get();
        if !secrets.google_name.is_empty() && secrets.google_photo.is_none() {
            let youtube = self.youtube.clone();
            work(move || youtube.who(), |e, who| {
                if let Some(photo) = log("foto", who).and_then(|w| w.thumbnail) {
                    e.access.change(|s| s.google_photo = Some(photo));
                    e.show_photo();
                }
            });
        } else if secrets.google_name.is_empty() && !secrets.spotify_name.is_empty() && secrets.spotify_photo.is_none() {
            let spotify = self.spotify.clone();
            work(move || spotify.profile(), |e, user| {
                if let Some(photo) = log("foto", user).and_then(|u| u.image) {
                    e.access.change(|s| s.spotify_photo = Some(photo));
                    e.show_photo();
                }
            });
        }
    }

    fn waiting(&self, busy: bool, error: &str) {
        self.ui(|app| {
            let accounts = app.global::<Accounts>();
            accounts.set_busy(busy);
            accounts.set_error(error.into());
        });
    }

    fn logged_in(&self) {
        self.waiting(false, "");
        self.visuals.set_spotify(self.spotify.is_logged_in().then(|| self.spotify.clone()));
        self.tell_account();
        self.ui(|app| app.global::<Nav>().set_dialog(Dialog::None));
        self.show_accounts();
        self.toast("Account collegato");
    }

    pub(super) fn login_spotify(&self, cookie: String) {
        // Va bene il valore da solo o tutta la riga dei cookie.
        let value = cookie.split(';').find_map(|c| c.trim().strip_prefix("sp_dc=").map(str::to_owned));
        let (spotify, cookie) = (self.spotify.clone(), value.unwrap_or(cookie));
        self.waiting(true, "");
        work(
            move || spotify.login(&cookie),
            |e, user| match user {
                Ok(user) => {
                    let name = user.name.unwrap_or(user.username);
                    e.access.change(|s| {
                        s.spotify_name = if name.is_empty() { user.id } else { name };
                        s.spotify_photo = user.image;
                    });
                    e.reader.library.reset();
                    e.likes.set_link(e.access.link());
                    e.logged_in();
                    e.load_home(true);
                    e.load_library();
                }
                Err(error) => e.waiting(false, &format!("Non riesco a entrare: {error}")),
            },
        );
    }

    pub(super) fn login_google(&self, cookie: String) {
        let cookie = cookie.strip_prefix("Cookie:").or(cookie.strip_prefix("cookie:")).unwrap_or(&cookie).trim().to_owned();
        let account = Account { cookie: cookie.clone(), ..Default::default() };
        if !account.is_valid() {
            return self.waiting(false, "In questo cookie manca SAPISID: copia tutta la riga, dopo aver fatto l'accesso");
        }
        let (youtube, before) = (self.youtube.clone(), self.youtube.account());
        self.waiting(true, "");
        work(
            move || {
                youtube.set_account(Some(account));
                let who = youtube.who();
                if who.is_err() {
                    youtube.set_account(before);
                }
                who
            },
            move |e, who| match who {
                Ok(who) => {
                    e.access.change(|s| {
                        s.google = Some(Google { cookie, page: who.page_id, user: 0 });
                        s.google_name = who.name;
                        s.google_photo = who.thumbnail;
                    });
                    e.logged_in();
                    e.sync_votes();
                    e.load_home(true);
                }
                Err(error) => e.waiting(false, &format!("Non riesco a entrare: {error}")),
            },
        );
    }

    pub(super) fn open_login(&self, which: Dialog) {
        self.waiting(false, "");
        self.ui(|app| app.global::<Nav>().set_dialog(which));
    }

    pub(super) fn change_scrobble(&self, id: &str, change: impl FnOnce(&mut Scrobble)) {
        self.access.change(|s| {
            if let Some(account) = s.scrobble.iter_mut().find(|a| a.id() == id) {
                change(account);
            }
        });
        self.use_choices();
    }

    pub(super) fn leave_scrobble(&self, id: &str) {
        self.access.change(|s| s.scrobble.retain(|a| a.id() != id));
        self.use_choices();
        self.show_accounts();
    }

    fn login_scrobble(&self, login: impl FnOnce() -> Result<Scrobble, kalulu_services::Error> + Send + 'static) {
        self.waiting(true, "");
        work(login, |e, account| match account {
            Ok(account) => {
                e.access.change(|s| {
                    let same = |a: &Scrobble| std::mem::discriminant(&a.service) == std::mem::discriminant(&account.service);
                    s.scrobble.retain(|a| !same(a));
                    s.scrobble.push(account);
                });
                e.use_choices();
                e.logged_in();
            }
            Err(error) => e.waiting(false, &format!("Non riesco a entrare: {error}")),
        });
    }

    pub(super) fn logout(&self, which: Dialog) {
        match which {
            Dialog::Spotify => {
                self.spotify.logout();
                self.visuals.set_spotify(None);
                self.access.change(|s| (s.spotify_name, s.spotify_photo) = Default::default());
                self.reader.library.reset();
                self.likes.set_link(Link::Disconnected);
                self.load_home(true);
                self.load_library();
            }
            Dialog::Google => {
                self.youtube.set_account(None);
                self.tell_account();
                self.access.change(|s| (s.google, s.google_name, s.google_photo) = Default::default());
                self.load_home(true);
            }
            _ => {
                self.access.change(|s| {
                    s.scrobble.retain(|a| matches!(a.service, Service::LastFm { .. }) != (which == Dialog::Lastfm));
                });
                self.use_choices();
            }
        }
        self.show_accounts();
        self.toast("Account scollegato");
    }

    /// Porta qui i mi piace di YouTube Music, e là quelli messi qui.
    pub(super) fn sync_votes(&self) {
        if self.youtube.is_authenticated() {
            let votes = self.votes.clone();
            work(move || votes.sync(), |e, result| {
                log("mi piace", result);
                e.load_library();
            });
        }
    }

    // Spazio e copie

    /// Conta quanto occupa ogni cosa, e poi lo mostra.
    pub(super) fn show_cache(&self) {
        let (online, downloads, visuals, covers) = (self.online.clone(), self.downloads.clone(), self.visuals.clone(), self.covers.borrow().folder());
        work(
            move || Space {
                downloads: downloads.size(),
                songs: online.cache.size(),
                images: crate::covers::size(&covers),
                films: visuals.disk_used(),
            },
            |e, space| {
                e.space.set(space);
                e.refresh_prefs();
            },
        );
    }

    pub(super) fn backup(&self) {
        let settings = serde_json::to_string(&*self.saved.borrow()).unwrap_or_default();
        let data = self.data.clone();
        let name = format!("kalulu-{}.zip", chrono::Local::now().format("%Y-%m-%d"));
        work(
            move || {
                let path = rfd::FileDialog::new().set_title("Salva una copia").set_file_name(name).save_file()?;
                Some(data.backup(&path, &settings).map_err(|e| e.to_string()))
            },
            |e, result| match result {
                Some(Ok(())) => e.toast("Copia salvata. Gli accessi agli account non ci sono"),
                Some(Err(why)) => e.toast(&format!("Non riesco a salvare la copia: {why}")),
                None => {}
            },
        );
    }

    pub(super) fn restore(&self) {
        let data = self.data.clone();
        work(
            move || {
                let files = rfd::FileDialog::new().set_title("Riprendi una copia");
                let path = files.add_filter("Copie di Kalulu e di Meld", &["zip", "backup"]).add_filter("Tutti i file", &["*"]).pick_file()?;
                Some(data.restore(&path).map_err(|e| e.to_string()))
            },
            |e, result| {
                let restored = match result {
                    Some(Ok(restored)) => restored,
                    Some(Err(why)) => return e.toast(&format!("Non riesco a leggere la copia: {why}")),
                    None => return,
                };
                if let Some(saved) = restored.settings.as_deref().and_then(|s| serde_json::from_str::<Saved>(s).ok()) {
                    e.saved.replace(Saved { setup_done: true, ..saved });
                    e.ui(|app| e.fill(app));
                    e.use_choices();
                    e.apply_soon(0);
                    e.refresh_prefs();
                }
                e.load_edits();
                e.load_home(false);
                e.load_library();
                e.show_downloads();
                e.toast(&format!("Ripresi {} brani e {} playlist", restored.songs, restored.playlists));
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn secrets_are_only_for_the_user_and_survive() {
        let path = std::env::temp_dir().join(format!("kalulu-accessi-{}.json", std::process::id()));
        let access = Access::load(path.clone());
        access.change(|s| s.spotify_name = "prova".into());
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(Access::load(path.clone()).link(), Link::Connected("prova".into()));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn backups_carry_no_secrets() {
        let text = serde_json::to_string(&Saved::default()).unwrap();
        for word in ["cookie", "token", "session\"", "secret"] {
            assert!(!text.contains(word), "{word}");
        }
    }
}
