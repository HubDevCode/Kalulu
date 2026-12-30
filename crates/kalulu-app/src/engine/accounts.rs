//! Accessi ai servizi, impostazioni e copie di sicurezza.

use kalulu_lang::{tr, trf};
use super::*;
use kalulu_core::VotesOptions;
use kalulu_data::{BackupError, Frequency, Way};
use kalulu_services::lastfm::Keys;
use kalulu_services::scrobble::{Account as Scrobble, Service};
use kalulu_spotify::{Link, Session};
use kalulu_youtube::{Account, AudioQuality, Locale};
#[cfg(unix)]
use std::path::Path;
use std::sync::Mutex;

#[cfg(windows)]
use kalulu_windows::secret::{read as read_secret, write as write_secret};

#[cfg(unix)]
fn read_secret(path: &Path) -> std::io::Result<Vec<u8>> {
    std::fs::read(path)
}

#[cfg(unix)]
fn write_secret(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let new = path.with_extension("nuovo");
    std::fs::remove_file(&new).ok();
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)?;
    file.write_all(data)?;
    file.sync_all()?;
    std::fs::rename(new, path)
}

/// Tutto ciò che permette di entrare in un account. Sta in un file suo, fuori dalle copie di sicurezza.
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Secrets {
    google: Option<Google>,
    google_name: String,
    /// Il nome del canale o l'indirizzo, sotto al nome.
    google_handle: String,
    google_photo: Option<String>,
    spotify: Session,
    spotify_name: String,
    spotify_photo: Option<String>,
    /// I codici delle richieste di Spotify, che cambiano ogni tanto.
    hashes: Option<String>,
    lastfm: Keys,
    scrobble: Vec<Scrobble>,
    discord: Option<presence::DiscordAccount>,
    /// NetEase Cloud Music e QQ Music.
    china: Vec<(kalulu_cina::Service, kalulu_cina::Account)>,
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
        let secrets = read_secret(&path).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        Self(Arc::new((path, Mutex::new(secrets))))
    }

    fn get(&self) -> Secrets {
        self.0.1.lock().unwrap().clone()
    }

    pub fn discord(&self) -> Option<presence::DiscordAccount> {
        self.get().discord.filter(|a| a.app == kalulu_services::discord::APPLICATION)
    }

    pub fn set_discord(&self, account: Option<presence::DiscordAccount>) {
        self.change(|s| s.discord = account);
    }

    /// Cambia e salva subito. Solo l'utente può leggere il file.
    fn change(&self, change: impl FnOnce(&mut Secrets)) {
        let mut secrets = self.0.1.lock().unwrap();
        change(&mut secrets);
        let save = || write_secret(&self.0.0, &serde_json::to_vec(&*secrets)?);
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
        // Chi ha messo le sue le tiene; gli altri usano quelle dell'app.
        Some(self.get().lastfm).filter(|k| !k.key.is_empty()).unwrap_or_else(Keys::built_in)
    }

    pub fn scrobble(&self) -> Vec<Scrobble> {
        self.get().scrobble
    }

    pub fn translator(&self) -> kalulu_lyrics::Engine {
        self.get().translator
    }

    pub fn china(&self) -> Vec<(kalulu_cina::Service, kalulu_cina::Account)> {
        self.get().china
    }

    pub fn set_china(&self, service: kalulu_cina::Service, account: Option<kalulu_cina::Account>) {
        self.change(|s| {
            s.china.retain(|c| c.0 != service);
            s.china.extend(account.map(|a| (service, a)));
        });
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
    /// La lingua dei testi di Kalulu; vuota è l'inglese.
    pub app_language: String,
    pub check_updates: bool,
    pub notify_updates: bool,
    /// Solo sul telefono: si installano da soli quando non suona niente.
    pub install_updates: bool,
    /// Si è andati nelle impostazioni di Android a consentire le installazioni: al ritorno l'aggiornamento parte.
    pub update_waits: bool,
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
    /// Dove portare anche le copie automatiche; sul telefono è un indirizzo di Android. Vuota, da nessuna parte.
    pub backup_folder: String,
    pub backup_folder_name: String,

    // Aspetto
    /// Niente di ciò che pesa: che cosa si spegne lo dice `minimal.rs`.
    pub minimal: bool,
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
    /// L'icona di sistema: c'è sempre finché Kalulu è aperto, a meno che non la si spenga da qui.
    #[serde(default)]
    pub tray_icon: Option<bool>,
    /// Gli è già stato detto dove va a finire.
    pub tray_told: bool,
    pub cast_button: bool,
    pub square_play: bool,
    /// La copertina toccata si ingrandisce; si inclina anche nel player.
    pub cover_zoom: bool,
    pub cover_live: bool,
    pub mono_controls: bool,
    pub swap_controls: bool,
    pub thickness: f32,
    pub backdrop: i32,
    pub visualizer: i32,
    pub show_style: i32,
    pub show_palette: i32,
    pub show_cover: bool,
    pub show_dust: bool,
    pub show_power: f32,
    pub line_on_player: bool,
    pub line_above: bool,
    pub hide_controls: bool,
    pub lyrics_label: bool,
    pub rise_fade: bool,
    /// I pannelli che salgono dal basso arrivano fino ai bordi.
    pub flush: bool,
    pub mini: super::mini::Mini,
    /// Le voci messe o tolte nel menu laterale e le icone in alto sul telefono.
    pub spots: spots::Chosen,
    pub top_icons: Vec<String>,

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
    pub show_cached: bool,
    pub show_uploaded: bool,
    /// Avanti e indietro spostano dentro all'episodio invece di cambiarlo.
    pub podcast_skip: bool,
    pub phone: Phone,
    pub shown: kalulu_home::Visibility,

    // Spazio, in MB
    pub audio_cache: u32,
    pub image_cache: u32,
    /// Vuota per quella di partenza.
    pub folder: String,

    // Servizi
    /// Spento, l'accesso resta ma Kalulu non mostra niente di Spotify e non gli chiede niente.
    pub use_spotify: bool,
    /// Le cose di Spotify in mezzo alle altre della libreria; spento, solo col loro filtro.
    pub spotify_in_library: bool,
    pub spotify_home: bool,
    pub spotify_only: bool,
    /// I servizi cinesi accesi, e quelli che riempiono Home e ricerca al posto di YouTube Music.
    pub china: Vec<kalulu_cina::Service>,
    pub china_alone: Vec<kalulu_cina::Service>,
    pub from_listening: bool,
    pub push_likes: bool,
    pub pull_likes: bool,
    pub likes_to_youtube: bool,
    pub discord: kalulu_services::discord::Options,
    pub rules: kalulu_services::scrobble::Rules,
    pub connect_port: u16,
}

/// Le «Varie» di Meld. `stop_on_close` e `like_first` valgono solo sul telefono.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Phone {
    /// L'icona scelta; vuota è quella di serie.
    pub icon: String,
    /// Tolta dalle app recenti, la musica si ferma; altrimenti continua.
    pub stop_on_close: bool,
    /// «Mi piace» al posto di Precedente nella notifica.
    pub like_first: bool,
    pub bluetooth: bool,
    pub pause_on_mute: bool,
    /// Lo schermo resta acceso: 0 mai, 1 col player, 2 coi testi, 3 con tutti e due.
    pub awake: i32,
}

#[cfg(not(target_os = "android"))]
impl Choices {
    pub fn has_tray(&self) -> bool {
        self.tray_icon.unwrap_or(true)
    }
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            app_language: String::new(),
            check_updates: true,
            notify_updates: true,
            install_updates: false,
            update_waits: false,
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
            backup_folder: String::new(),
            backup_folder_name: String::new(),
            minimal: false,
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
            tray_icon: Some(true),
            tray_told: false,
            cast_button: true,
            square_play: false,
            cover_zoom: true,
            cover_live: false,
            mono_controls: false,
            swap_controls: false,
            thickness: 4.0,
            backdrop: 2,
            visualizer: 0,
            show_style: 0,
            show_palette: 0,
            show_cover: true,
            show_dust: true,
            show_power: 1.0,
            line_on_player: true,
            line_above: false,
            hide_controls: false,
            lyrics_label: false,
            rise_fade: false,
            flush: false,
            mini: Default::default(),
            spots: Default::default(),
            top_icons: spots::icons(),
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
            show_top: true,
            show_cached: true,
            show_uploaded: true,
            podcast_skip: false,
            phone: Phone::default(),
            shown: Default::default(),
            audio_cache: 1024,
            image_cache: 256,
            folder: String::new(),
            use_spotify: true,
            spotify_in_library: true,
            spotify_home: true,
            spotify_only: false,
            china: Vec::new(),
            china_alone: Vec::new(),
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
            spotify: self.use_spotify && self.spotify_home,
            spotify_only: self.spotify_only,
            alone: !self.china_only().is_empty(),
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
            discord: self.discord.clone(),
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

/// Toglie ciò che si copia per sbaglio insieme al cookie.
fn clean_cookie(text: &str) -> String {
    let text = text.trim();
    let text = text.strip_prefix("Cookie:").or(text.strip_prefix("cookie:")).unwrap_or(text);
    text.trim().trim_end_matches(';').replace(['\n', '\r'], "").trim().to_owned()
}

/// Il token di Meld: un pezzo per riga, col suo nome tra asterischi.
fn read_token(text: &str) -> (Google, Option<String>) {
    let field = |name: &str| {
        let rest = text.split_once(&format!("***{name}***"))?.1.trim_start().strip_prefix('=')?;
        let value = rest.split("***").next()?.trim();
        Some(value.to_owned()).filter(|v| !v.is_empty())
    };
    let cookie = if text.contains("***") { field("INNERTUBE COOKIE").unwrap_or_default() } else { text.to_owned() };
    // `canale||account`; se dopo le sbarre non c'è niente è l'account principale, che non va mandato.
    let page = field("DATASYNC ID").filter(|v| !v.ends_with("||")).map(|v| v.split("||").next().unwrap_or_default().to_owned());
    let user = field("AUTH USER").and_then(|v| v.parse().ok()).unwrap_or_default();
    (Google { cookie: clean_cookie(&cookie), page, user }, field("VISITOR DATA"))
}

fn write_token(g: &Google, visitor: Option<&str>, name: &str, handle: &str) -> String {
    let mut lines = vec![format!("***INNERTUBE COOKIE*** ={}", g.cookie)];
    lines.extend(visitor.map(|v| format!("***VISITOR DATA*** ={v}")));
    lines.extend(g.page.as_ref().map(|p| format!("***DATASYNC ID*** ={p}")));
    lines.push(format!("***AUTH USER*** ={}", g.user));
    lines.push(format!("***ACCOUNT NAME*** ={name}"));
    lines.push(format!("***ACCOUNT CHANNEL HANDLE*** ={handle}"));
    lines.join("\n")
}

pub(super) fn connect(app: &App) {
    let accounts = app.global::<Accounts>();
    accounts.on_paste(|which, cookie| {
        with(|e| match which {
            Dialog::Spotify => e.login_spotify(cookie.trim().into()),
            Dialog::Google => e.login_google(cookie.trim().into()),
            _ => {
                if let Some(service) = china::service(which) {
                    e.login_china(service, cookie.trim().into());
                }
            }
        })
    });
    accounts.set_window(kalulu_token::can_login());
    accounts.on_open_window(|which| with(|e| e.open_site(which)));
    accounts.on_visit(|url| with(|e| e.visit(&url)));
    accounts.on_show_token(|| with(|e| e.show_token()));
    accounts.on_save_token(|text| with(|e| e.save_token(&text)));
    accounts.on_copy_token(|| with(|e| e.copy(&e.token_text(), tr("Token copied: don't give it to anyone"))));
    accounts.on_show_channels(|| with(|e| e.show_channels()));
    accounts.on_choose_channel(|i| with(|e| e.choose_channel(i.max(0) as usize)));
    accounts.on_login_lastfm(|name, password| {
        with(|e| {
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
        let saved = self.used();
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
        look.set_cover_zoom(c.cover_zoom);
        look.set_cover_live(c.cover_live);
        look.set_mono(c.mono_controls);
        look.set_swapped(c.swap_controls);
        look.set_thickness(c.thickness);
        look.set_line_shown(c.line_on_player);
        look.set_line_above(c.line_above);
        look.set_hide_controls(c.hide_controls);
        look.set_lyrics_label(c.lyrics_label);
        look.set_rise_fade(c.rise_fade);
        look.set_flush(c.flush);
        super::mini::fill(app, &c.mini);
        spots::fill(app, &c.spots, &c.top_icons);
        app.global::<Sound>().set_visualizer(c.visualizer);
        self.fill_show(app);
        let tone = theme::Tone { mode: c.mode, matugen: c.matugen, material_you: c.material_you, dynamic: c.dynamic, seed: c.seed, palette: c.palette };
        if theme::set_tone(tone) {
            refresh(app);
            #[cfg(target_os = "android")]
            kalulu_phone::ask("ground", &c.mode.to_string());
        }
        self.set_density(app, c.density);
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
        // Prima di tutto il resto: da spento non deve partire più niente.
        let switched = self.switch_spotify(c.use_spotify);
        self.online.set_preferences(c.preferences());
        *self.filter.lock().unwrap() = c.filter.clone();
        self.home.set_options(c.home());
        self.china.set_alone(!c.china_only().is_empty());
        self.use_translator();
        self.remote.set_filter(c.filter.clone());
        self.votes.set_options(c.votes());
        #[cfg(target_os = "android")]
        {
            super::pocket::explain(&c.phone);
            super::pocket::leap(c);
        }
        #[cfg(not(target_os = "android"))]
        {
            self.show_icon();
            self.keep_awake();
        }
        self.auto_backup.set_frequency(c.auto_backup());
        self.likes.set_options(c.likes());
        self.listening.set_options(c.listening(self.access.scrobble()));
        self.covers.borrow().set_limit(u64::from(c.image_cache) << 20);
        self.visuals.set_settings(self.used().motion);
        if self.youtube.locale() != c.locale() {
            self.youtube.set_locale(c.locale());
        }
        if switched {
            self.spotify_switched();
        }
    }

    // Accessi

    pub(super) fn show_accounts(&self) {
        let secrets = self.access.get();
        let name = |lastfm: bool| -> SharedString {
            let found = secrets.scrobble.iter().find_map(|a| match &a.service {
                Service::LastFm { name, .. } if lastfm => Some(name),
                Service::ListenBrainz { name, .. } if !lastfm && prefs::service_name(&a.service).0 == "ListenBrainz" => Some(name),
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
            let other = |which: &str| -> SharedString { secrets.scrobble.iter().map(|a| prefs::service_name(&a.service)).find(|s| s.0 == which).map(|s| s.1).unwrap_or_default().into() };
            accounts.set_sonosphere(other("Sonosphere"));
            accounts.set_teal(other("teal.fm"));
            let china = |service| -> SharedString { secrets.china.iter().find(|c| c.0 == service).map(|c| c.1.name.as_str()).unwrap_or_default().into() };
            accounts.set_netease(china(kalulu_cina::Service::NetEase));
            accounts.set_qqmusic(china(kalulu_cina::Service::Qq));
            accounts.set_spotify_off(self.spotify.is_off());
            accounts.set_spotify_note(match (&likes.result, likes.syncing) {
                _ if self.spotify.is_off() => tr("Off").into(),
                (Some(Err(_)), _) => tr("no answer, I'll try again later").into(),
                (_, true) if likes.import_total > 0 => {
                    trf!("syncing likes: {} of {}", likes.import_done, likes.import_total).into()
                }
                (_, true) => tr("syncing likes").into(),
                _ if likes.pending > 0 => trf!("{} likes to send", likes.pending).into(),
                _ => SharedString::new(),
            });
            let scopes = china::scopes(&self.saved.borrow().choices, !secrets.spotify_name.is_empty());
            let catalog = app.global::<Catalog>();
            // Le voci cambiano posto: si torna alla prima.
            let before = self.scopes.borrow().get(catalog.get_kind().max(0) as usize).copied();
            let kind = scopes.iter().position(|s| Some(s.1) == before).unwrap_or(0);
            if before.is_some() && catalog.get_kind() != kind as i32 {
                catalog.set_kind(kind as i32);
            }
            catalog.set_kinds(list(scopes.iter().map(|s| s.0.into()).collect()));
            self.scopes.replace(scopes.into_iter().map(|s| s.1).collect());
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
        self.ui(|app| {
            let accounts = app.global::<Accounts>();
            accounts.set_photo_cut(photo.clone().map(|p| crate::shapes::artist(p, "account")).unwrap_or_default());
            accounts.set_photo(photo.unwrap_or_default());
            accounts.set_handle(secrets.google_handle.as_str().into());
        });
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

    pub(super) fn waiting(&self, busy: bool, error: &str) {
        self.ui(|app| {
            let accounts = app.global::<Accounts>();
            accounts.set_busy(busy);
            accounts.set_error(error.into());
        });
    }

    pub(super) fn logged_in(&self) {
        self.waiting(false, "");
        self.visuals.set_spotify(self.spotify.has_account().then(|| self.spotify.clone()));
        self.tell_account();
        self.ui(|app| app.global::<Nav>().set_dialog(Dialog::None));
        self.show_accounts();
        self.toast(tr("Account connected"));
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
                    e.want_spotify();
                    e.reader.library.reset();
                    e.likes.set_link(e.access.link());
                    e.logged_in();
                    e.load_home(true);
                    e.load_library();
                }
                Err(error) => e.waiting(false, &trf!("Couldn't sign in: {error}", error = error)),
            },
        );
    }

    pub(super) fn login_google(&self, cookie: String) {
        self.enter_google(Google { cookie: clean_cookie(&cookie), ..Default::default() }, None, true);
    }

    /// Prova l'account e solo se funziona lo tiene. `close` chiude la finestra quando è fatto.
    fn enter_google(&self, google: Google, visitor: Option<String>, close: bool) {
        let mut google = google;
        let mut account = Account { cookie: google.cookie.clone(), delegated_id: google.page.clone(), auth_user: google.user };
        if !account.is_valid() {
            return self.waiting(false, tr("This cookie is missing SAPISID: copy the whole line, after signing in"));
        }
        let (youtube, before) = (self.youtube.clone(), self.youtube.account());
        self.waiting(true, "");
        work(
            move || {
                youtube.set_account(Some(account.clone()));
                if visitor.is_some() {
                    youtube.set_visitor(visitor);
                }
                let mut who = youtube.who();
                if who.is_err() && google.page.take().is_some() {
                    // In un token il codice può essere quello dell'account principale e non di un canale.
                    account.delegated_id = None;
                    youtube.set_account(Some(account));
                    who = youtube.who();
                }
                if who.is_err() {
                    youtube.set_account(before);
                }
                who.map(|who| (who, google))
            },
            move |e, who| match who {
                Ok((who, google)) => {
                    e.access.change(|s| {
                        let page = google.page.or(who.page_id);
                        s.google = Some(Google { cookie: google.cookie, page, user: google.user });
                        s.google_name = who.name;
                        s.google_handle = who.handle.or(who.email).unwrap_or_default();
                        s.google_photo = who.thumbnail;
                    });
                    if close {
                        e.logged_in();
                    } else {
                        e.waiting(false, "");
                        e.tell_account();
                        e.show_accounts();
                        e.toast(tr("Account updated"));
                    }
                    e.sync_votes();
                    e.load_home(true);
                }
                Err(error) => e.waiting(false, &trf!("Couldn't sign in: {error}", error = error)),
            },
        );
    }

    fn token_text(&self) -> String {
        let secrets = self.access.get();
        let Some(g) = &secrets.google else { return String::new() };
        write_token(g, self.youtube.visitor().as_deref(), &secrets.google_name, &secrets.google_handle)
    }

    fn show_token(&self) {
        let text = self.token_text();
        self.ui(|app| app.global::<Accounts>().set_token(text.into()));
    }

    fn save_token(&self, text: &str) {
        let (mut google, visitor) = read_token(text);
        // Lo stesso cookie senza canale tiene quello di adesso.
        if let Some(now) = self.access.get().google.filter(|now| now.cookie == google.cookie && !text.contains("***")) {
            (google.page, google.user) = (now.page, now.user);
        }
        self.enter_google(google, visitor, true);
    }

    fn show_channels(&self) {
        if !self.youtube.is_authenticated() {
            return self.waiting(false, tr("Sign in to YouTube Music first"));
        }
        let youtube = self.youtube.clone();
        self.waiting(true, "");
        work(
            move || youtube.profiles(),
            |e, found| match found {
                Ok(found) => {
                    let now = e.access.get().google.and_then(|g| g.page);
                    // Se nessuno ha il codice di adesso, vale quello che dice YouTube.
                    let known = now.is_some() && found.iter().any(|p| p.page_id == now);
                    let photo = |url: &Option<String>| {
                        let url = url.as_deref()?;
                        e.covers.borrow_mut().ask(url, SMALL, true);
                        e.covers.borrow().get(url, SMALL).map(|c| c.image.clone())
                    };
                    let rows = found.iter().map(|p| Channel {
                        name: p.name.as_str().into(),
                        note: p.handle.as_deref().or(p.email.as_deref()).unwrap_or_default().into(),
                        photo: photo(&p.thumbnail).unwrap_or_default(),
                        chosen: if known { p.page_id == now } else { p.selected },
                    });
                    e.ui(|app| app.global::<Accounts>().set_channels(list(rows.collect())));
                    e.channels.replace(found);
                    e.waiting(false, "");
                }
                Err(error) => e.waiting(false, &trf!("Couldn't read the channels: {error}", error = error)),
            },
        );
    }

    /// Le foto dei canali arrivano dopo.
    pub(super) fn show_channel_photos(&self) {
        let (channels, covers) = (self.channels.borrow(), self.covers.borrow());
        self.ui(|app| {
            let rows = app.global::<Accounts>().get_channels();
            for (i, channel) in channels.iter().enumerate() {
                let Some(mut row) = rows.row_data(i).filter(|r| r.photo.size().width == 0) else { continue };
                if let Some(cover) = channel.thumbnail.as_deref().and_then(|url| covers.get(url, SMALL)) {
                    row.photo = cover.image.clone();
                    rows.set_row_data(i, row);
                }
            }
        });
    }

    fn choose_channel(&self, i: usize) {
        let Some(page) = self.channels.borrow().get(i).map(|c| c.page_id.clone()) else { return };
        let Some(now) = self.access.get().google else { return };
        self.enter_google(Google { page, ..now }, None, true);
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
                    let same = |a: &Scrobble| prefs::service_name(&a.service).0 == prefs::service_name(&account.service).0;
                    s.scrobble.retain(|a| !same(a));
                    s.scrobble.push(account);
                });
                e.use_choices();
                e.logged_in();
            }
            Err(error) => e.waiting(false, &trf!("Couldn't sign in: {error}", error = error)),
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
                self.want_spotify();
                self.load_home(true);
                self.load_library();
            }
            Dialog::Google => {
                self.youtube.set_account(None);
                self.tell_account();
                self.access.change(|s| (s.google, s.google_name, s.google_photo, s.google_handle) = Default::default());
                self.load_home(true);
            }
            Dialog::Discord => self.leave_discord(),
            Dialog::Netease => self.logout_china(kalulu_cina::Service::NetEase),
            Dialog::Qqmusic => self.logout_china(kalulu_cina::Service::Qq),
            _ => {
                self.access.change(|s| {
                    s.scrobble.retain(|a| matches!(a.service, Service::LastFm { .. }) != (which == Dialog::Lastfm));
                });
                self.use_choices();
            }
        }
        self.show_accounts();
        self.toast(tr("Account disconnected"));
    }

    /// Porta qui i mi piace di YouTube Music, e là quelli messi qui.
    pub(super) fn sync_votes(&self) {
        if self.youtube.is_authenticated() {
            let votes = self.votes.clone();
            work(move || votes.sync(), |e, result| {
                log("likes", result);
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
                let path = crate::FileDialog::new().set_title(tr("Save a backup")).set_file_name(name).save_file()?;
                Some(data.backup(&path, &settings).map_err(|e| e.to_string()).and_then(|()| crate::deliver(&path)))
            },
            |e, result| match result {
                Some(Ok(())) => e.toast(tr("Backup saved. Account sign-ins aren't in it")),
                Some(Err(why)) => e.toast(&trf!("Couldn't save the backup: {why}", why = why)),
                None => {}
            },
        );
    }

    pub(super) fn restore_from(&self, path: PathBuf, way: Way) {
        let settings = serde_json::to_string(&*self.saved.borrow()).unwrap_or_default();
        let (data, copies) = (self.data.clone(), self.auto_backup.folder().to_path_buf());
        self.toast(tr("Restoring the backup…"));
        work(
            move || {
                data.restore_safely(&path, way, &copies, &settings).map_err(|why| match why {
                    BackupError::Safety(why) => trf!("Nothing was changed: your current data couldn't be saved first. {why}", why = why),
                    why => trf!("Couldn't read the backup: {why}", why = why),
                })
            },
            move |e, result| {
                let restored = match result {
                    Ok(restored) => restored,
                    Err(why) => return e.toast(&why),
                };
                // Unendo non ci sono: restano quelle di adesso.
                if let Some(mut saved) = restored.settings.as_deref().and_then(|s| serde_json::from_str::<Saved>(s).ok()) {
                    {
                        // La cartella delle copie è di questo dispositivo, non di quello da cui viene la copia.
                        let now = &e.saved.borrow().choices;
                        (saved.choices.backup_folder, saved.choices.backup_folder_name) = (now.backup_folder.clone(), now.backup_folder_name.clone());
                        // Una copia di quando erano spente non spegne quelle automatiche.
                        if saved.choices.auto_backup == 0 {
                            saved.choices.auto_backup = now.auto_backup;
                        }
                    }
                    // Una copia vecchia non sa del giro: vale ciò che si è già visto qui.
                    let tour_seen = saved.tour_seen || e.saved.borrow().tour_seen;
                    e.saved.replace(Saved { setup_done: true, tour_seen, ..saved });
                    e.ui(|app| e.fill(app));
                    e.use_choices();
                    e.apply_soon(0);
                    e.refresh_prefs();
                }
                if let Some(aliases) = log("artist names", e.data.aliases()) {
                    e.aliases.replace(aliases);
                }
                e.load_edits();
                e.home.contents_changed();
                e.load_home(false);
                e.load_library();
                e.show_downloads();
                e.ui(|app| match app.global::<Nav>().get_page() {
                    Page::History => app.global::<crate::Past>().invoke_load(),
                    Page::Stats => app.global::<crate::Stats>().invoke_load(),
                    _ => {}
                });
                // Una copia di Meld non ha le scelte di Kalulu: la configurazione va avanti dalla pagina dopo.
                e.ui(|app| {
                    let nav = app.global::<Nav>();
                    if restored.from_meld && nav.get_setup() {
                        nav.set_setup_step(nav.get_setup_step() + 1);
                    }
                });
                let (songs, playlists, likes) = (restored.songs, restored.playlists, restored.likes);
                if !likes.is_empty() {
                    // Sono già qui: restano da dire ai servizi collegati, sennò al prossimo confronto sparirebbero.
                    let votes = e.votes.clone();
                    std::thread::spawn(move || drop(log("likes", votes.announce(&likes))));
                }
                if way == Way::Replace {
                    e.toast(&trf!("Restored {} songs and {} playlists", songs, playlists));
                } else if songs + playlists == 0 {
                    e.toast(tr("Backup merged: there were no new songs or playlists"));
                } else {
                    e.toast(&trf!("Backup merged: {} new songs and {} new playlists", songs, playlists));
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tray_icon_is_there_unless_turned_off() {
        let read = |text: &str| -> (bool, bool) {
            let c: Choices = serde_json::from_str(text).unwrap();
            (c.has_tray(), c.tray)
        };
        // Chi viene da prima trova l'icona, e chiudendo la finestra succede quello che succedeva.
        assert_eq!(read(r#"{"tray":false}"#), (true, false));
        assert_eq!(read(r#"{"tray":true}"#), (true, true));
        assert_eq!(read(r#"{"tray":false,"tray_icon":false}"#), (false, false));
        // Chi comincia adesso ha l'icona, e chiudendo la finestra chiude tutto.
        let new = Choices::default();
        assert!(new.has_tray() && !new.tray);
        let text = serde_json::to_string(&new).unwrap();
        assert_eq!(read(&text), (true, false));
    }

    #[test]
    fn a_token_goes_out_and_comes_back() {
        let g = Google { cookie: "SAPISID=a/b; HSID=c".into(), page: Some("1234".into()), user: 2 };
        let text = write_token(&g, Some("Cgt%3D%3D"), "Name", "@nome");
        let (back, visitor) = read_token(&text);
        assert_eq!((back.cookie, back.page, back.user, visitor.as_deref()), (g.cookie, g.page, 2, Some("Cgt%3D%3D")));
        let (main, _) = read_token("***INNERTUBE COOKIE*** =SAPISID=x\n***DATASYNC ID*** =99||\n***AUTH USER*** =0");
        assert_eq!((main.cookie.as_str(), main.page), ("SAPISID=x", None));
        assert_eq!(read_token("***DATASYNC ID*** =77||99").0.page.as_deref(), Some("77"));
        assert_eq!(read_token("Cookie: SAPISID=x; A=b;\n").0.cookie, "SAPISID=x; A=b");
    }

    #[test]
    fn everyone_has_the_keys_of_lastfm() {
        let access = Access::load(std::env::temp_dir().join("kalulu-che-non-esiste.json"));
        assert_eq!(access.keys(), Keys::built_in());
        let own = Keys { key: "mia".into(), secret: "x".into() };
        access.0.1.lock().unwrap().lastfm = own.clone();
        assert_eq!(access.keys(), own);
    }

    #[test]
    fn secrets_are_only_for_the_user_and_survive() {
        let path = std::env::temp_dir().join(format!("kalulu-accessi-{}.json", std::process::id()));
        let access = Access::load(path.clone());
        access.change(|s| s.spotify_name = "prova".into());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        #[cfg(windows)]
        assert!(!String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains("prova"));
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
