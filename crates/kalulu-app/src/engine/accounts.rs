//! Accessi ai servizi, impostazioni e copie di sicurezza.

use super::*;
use kalulu_core::VotesOptions;
use kalulu_data::Frequency;
use kalulu_player::gain::Loudness;
use kalulu_services::lastfm::Keys;
use kalulu_services::scrobble::{Account as Scrobble, Service};
use kalulu_spotify::{Link, Session};
use kalulu_youtube::{Account, AudioQuality};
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

/// Le scelte che non sono del player.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Choices {
    /// 0 bassa, 1 automatica, 2 alta.
    quality: i32,
    sponsor: bool,
    pub filter: kalulu_home::filter::Options,
    pause_history: bool,
    discord: bool,
    sync_likes: bool,
    report: bool,
    backdrop: i32,
    visualizer: i32,
    colors: i32,
    black: bool,
    /// 0 mai, 1 ogni giorno, 2 ogni settimana, 3 ogni mese.
    auto_backup: i32,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            quality: 1,
            sponsor: false,
            filter: Default::default(),
            pause_history: false,
            discord: false,
            sync_likes: true,
            report: true,
            backdrop: 2,
            visualizer: 0,
            colors: 0,
            black: false,
            auto_backup: 0,
        }
    }
}

impl Choices {
    pub fn preferences(&self) -> Preferences {
        let quality = match self.quality {
            0 => AudioQuality::Low,
            2 => AudioQuality::High,
            _ => AudioQuality::Auto,
        };
        Preferences { quality, cache_limit: Some(AUDIO_CACHE), ..Default::default() }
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
        VotesOptions { sync: self.sync_likes, likes_to_youtube: self.sync_likes }
    }

    pub fn likes(&self) -> kalulu_spotify::likes::Options {
        kalulu_spotify::likes::Options { push: self.sync_likes, pull: self.sync_likes }
    }

    pub fn home(&self) -> kalulu_home::Options {
        kalulu_home::Options { filter: self.filter.clone(), ..Default::default() }
    }

    pub fn listening(&self, accounts: Vec<Scrobble>) -> kalulu_core::Options {
        kalulu_core::Options {
            pause_history: self.pause_history,
            report_to_youtube: self.report,
            sponsor: self.sponsor,
            sponsor_music: self.sponsor,
            accounts,
            discord: kalulu_services::discord::Options {
                enabled: self.discord,
                application_id: DISCORD_APP.into(),
                name: "Kalulu".into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub(super) fn connect(app: &App) {
    let (accounts, options) = (app.global::<Accounts>(), app.global::<Options>());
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
    accounts.on_logout(|which| with(|e| e.logout(which)));
    accounts.on_changed_options(|| with(|e| e.options_changed()));

    options.on_changed_options(|| with(|e| e.options_changed()));
    options.on_clear_cache(|| {
        with(|e| {
            let cache = e.online.clone();
            work(move || cache.cache.clear(), |e, ()| {
                e.show_cache();
                e.toast("Spazio liberato");
            });
        })
    });
    options.on_clear_history(|| {
        with(|e| {
            log("cronologia", e.data.clear_history());
            e.toast("Cronologia cancellata");
        })
    });
    options.on_clear_searches(|| {
        with(|e| {
            log("ricerche", e.data.forget_search(None));
            e.toast("Ricerche cancellate");
        })
    });
    options.on_unblock(|| with(|e| e.unblock()));
    options.on_backup(|| with(|e| e.backup()));
    options.on_restore(|| with(|e| e.restore()));
}

impl Engine {
    pub(super) fn fill_options(&self, app: &App) {
        let saved = self.saved.borrow();
        let (o, c, player) = (app.global::<Options>(), &saved.choices, &saved.player);
        o.set_quality(c.quality);
        o.set_loudness(match player.loudness {
            None => 0,
            Some(Loudness::Quiet) => 1,
            Some(Loudness::Balanced) => 2,
            Some(Loudness::Loud) => 3,
            Some(Loudness::Aggressive) => 4,
        });
        o.set_autoplay(player.autoplay);
        o.set_skip_errors(player.skip_on_error);
        o.set_skip_silence(player.skip_silence);
        o.set_skip_silence_instant(player.skip_silence_instant);
        o.set_auto_backup(c.auto_backup);
        o.set_no_duplicates(player.no_duplicates);
        o.set_keep_paused(player.keep_paused);
        o.set_keep_shuffle(player.keep_shuffle);
        o.set_sponsor(c.sponsor);
        o.set_hide_explicit(c.filter.hide_explicit);
        o.set_hide_videos(c.filter.hide_videos);
        o.set_hide_ai(c.filter.hide_ai_music);
        o.set_pause_history(c.pause_history);
        o.set_download_likes(saved.download_likes);
        o.set_prefer_words(saved.lyrics.prefer_words);
        o.set_language(saved.lyrics.language.as_str().into());
        let look = app.global::<Look>();
        look.set_backdrop(c.backdrop);
        look.set_colors(c.colors);
        look.set_black(c.black);
        recolor(app, app.global::<Player>().get_song().tint);
        app.global::<Sound>().set_visualizer(c.visualizer);
        let accounts = app.global::<Accounts>();
        accounts.set_discord(c.discord);
        accounts.set_sync_likes(c.sync_likes);
        accounts.set_report(c.report);
        drop(saved);
        self.show_accounts();
        self.show_cache();
        self.count_blocks();
    }

    /// Le scelte che si vedono, chiamata insieme a quelle dell'aspetto.
    pub(super) fn read_look(&self, app: &App) {
        let choices = &mut self.saved.borrow_mut().choices;
        let look = app.global::<Look>();
        choices.backdrop = look.get_backdrop();
        if (choices.colors, choices.black) != (look.get_colors(), look.get_black()) {
            (choices.colors, choices.black) = (look.get_colors(), look.get_black());
            recolor(app, app.global::<Player>().get_song().tint);
        }
        choices.visualizer = app.global::<Sound>().get_visualizer();
    }

    fn options_changed(&self) {
        self.ui(|app| {
            let (o, accounts) = (app.global::<Options>(), app.global::<Accounts>());
            let mut saved = self.saved.borrow_mut();
            let player = &mut saved.player;
            player.loudness = match o.get_loudness() {
                0 => None,
                1 => Some(Loudness::Quiet),
                3 => Some(Loudness::Loud),
                4 => Some(Loudness::Aggressive),
                _ => Some(Loudness::Balanced),
            };
            player.autoplay = o.get_autoplay();
            player.skip_on_error = o.get_skip_errors();
            player.skip_silence = o.get_skip_silence();
            player.skip_silence_instant = o.get_skip_silence_instant();
            player.no_duplicates = o.get_no_duplicates();
            player.keep_paused = o.get_keep_paused();
            player.keep_shuffle = o.get_keep_shuffle();
            saved.download_likes = o.get_download_likes();
            saved.lyrics.prefer_words = o.get_prefer_words();
            let language = o.get_language().trim().to_lowercase();
            if (2..=5).contains(&language.len()) {
                saved.lyrics.language = language;
            }
            let c = &mut saved.choices;
            c.quality = o.get_quality();
            c.sponsor = o.get_sponsor();
            c.filter.hide_explicit = o.get_hide_explicit();
            c.filter.hide_videos = o.get_hide_videos();
            c.filter.hide_ai_music = o.get_hide_ai();
            c.pause_history = o.get_pause_history();
            c.auto_backup = o.get_auto_backup();
            c.discord = accounts.get_discord();
            c.sync_likes = accounts.get_sync_likes();
            c.report = accounts.get_report();
        });
        self.use_choices();
        self.apply_soon(250);
    }

    /// Dice a tutti i pezzi del motore le scelte di adesso.
    fn use_choices(&self) {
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

    fn logout(&self, which: Dialog) {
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

    pub(super) fn show_cache(&self) {
        let online = self.online.clone();
        work(
            move || online.cache.size(),
            |e, bytes| {
                let text = format!("{} MB su {}, si liberano da soli", bytes >> 20, AUDIO_CACHE >> 20);
                e.ui(|app| app.global::<Options>().set_cache(text.into()));
            },
        );
    }

    pub(super) fn count_blocks(&self) {
        use kalulu_home::filter::{blocked_artists, blocked_songs, hidden_items};
        let count = blocked_songs(&self.data).map_or(0, |b| b.len())
            + blocked_artists(&self.data).map_or(0, |b| b.len())
            + hidden_items(&self.data).map_or(0, |b| b.len());
        self.ui(|app| app.global::<Options>().set_blocked(count as i32));
    }

    fn unblock(&self) {
        use kalulu_home::filter::{blocked_artists, blocked_songs, hidden_items, show_in_home, unblock_artist, unblock_song};
        for song in blocked_songs(&self.data).unwrap_or_default() {
            log("blocchi", unblock_song(&self.data, &song.id));
        }
        for artist in blocked_artists(&self.data).unwrap_or_default() {
            log("blocchi", unblock_artist(&self.data, &artist.id));
        }
        for item in hidden_items(&self.data).unwrap_or_default() {
            log("blocchi", show_in_home(&self.data, &item.id));
        }
        self.blocks_changed();
        self.toast("Tutto di nuovo visibile");
    }

    fn backup(&self) {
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

    fn restore(&self) {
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
