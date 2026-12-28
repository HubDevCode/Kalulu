//! Gli aggiornamenti come in Meld: il controllo, la proposta, l'installazione e le novità di ogni versione.
//! Qui c'è anche la lingua di Kalulu, che si cambia senza riavviare.

use super::prefs::{Page as Sheet, Row, group, page};
use super::*;
use crate::{Dialog, NewsLine, Prefs, Update};
use kalulu_desktop::updates::{UpdateError, Updates};
use kalulu_desktop::{Channel, Release};
use kalulu_lang::{tr, trf};
use slint::StyledText;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

const REPOSITORY: &str = "HubDevCode/Kalulu";
pub(super) const SPONSORS: &str = "https://github.com/sponsors/HubDevCode";
/// Quante righe di novità stanno nella proposta.
const PREVIEW: usize = 7;

/// Se Kalulu si aggiorna da solo. Su Linux solo quando è una AppImage in una cartella dove si può scrivere: altrimenti
/// apre la pagina della versione.
fn installs() -> bool {
    #[cfg(target_os = "linux")]
    return kalulu_desktop::appimage::is_replaceable();
    #[cfg(not(target_os = "linux"))]
    true
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Stage {
    #[default]
    Idle,
    Checking,
    /// Da 0 a 1.
    Downloading(f32),
    /// Su Windows no: lì l'installazione è un altro programma.
    #[cfg_attr(windows, allow(dead_code))]
    Installing,
}

pub(super) struct Updating {
    store: Updates,
    folder: PathBuf,
    stage: Cell<Stage>,
    /// Un controllo è andato bene da quando Kalulu è aperto.
    checked: Cell<bool>,
    problem: RefCell<String>,
    /// Il pacchetto già scaricato, con la versione a cui appartiene.
    package: RefCell<Option<(String, PathBuf)>>,
    /// La versione che ha già preso il posto di questa: manca solo riaprire Kalulu. Solo su Linux.
    swapped: RefCell<String>,
    stop: Arc<AtomicBool>,
    /// Quella già proposta da quando Kalulu è aperto.
    offered: RefCell<String>,
    /// La versione di cui si leggono le novità.
    reading: RefCell<Option<Release>>,
    /// Installare da solo non è riuscito: non si insiste.
    gave_up: Cell<bool>,
}

impl Updating {
    pub fn new(data: Data, cache: &Path) -> Self {
        Self {
            store: Updates::new(REPOSITORY, env!("CARGO_PKG_VERSION"), data),
            folder: cache.join("aggiornamenti"),
            stage: Default::default(),
            checked: Default::default(),
            problem: Default::default(),
            package: Default::default(),
            swapped: Default::default(),
            stop: Default::default(),
            offered: Default::default(),
            reading: Default::default(),
            gave_up: Default::default(),
        }
    }
}

/// Mette la lingua dei testi: quelli scritti in Rust e quelli dell'interfaccia.
pub(super) fn speak(code: &str) {
    kalulu_lang::choose(code);
    let name = if kalulu_lang::is_english() { "" } else { kalulu_lang::chosen() };
    log("language", slint::select_bundled_translation(name));
}

pub(super) fn connect(app: &App) {
    let update = app.global::<Update>();
    update.on_check(|| with(|e| e.check_updates(false)));
    update.on_act(|| with(|e| e.install_update(false)));
    update.on_cancel(|| with(|e| e.updating.stop.store(true, Ordering::Relaxed)));
    update.on_read(|| {
        with(|e| {
            if let Some(new) = e.pending() {
                e.show_news(new);
            }
        })
    });
    update.on_open_page(|| {
        with(|e| {
            let page = e.updating.reading.borrow().as_ref().map(|r| r.page.clone());
            e.open_page(&page.unwrap_or_default());
        })
    });
    update.on_open_link(|address| with(|e| e.open_page(&address)));
    #[cfg(target_os = "android")]
    {
        kalulu_phone::on("updates", |_| on_screen(|e| e.open_prefs("updates")));
        kalulu_phone::on("install", |news| {
            let news = news.to_owned();
            on_screen(move |e| e.install_news(&news));
        });
    }
}

/// Android vuole un permesso per installare da Kalulu, e lo si dà nelle sue impostazioni: si chiede prima di scaricare.
fn needs_permission() -> bool {
    #[cfg(target_os = "android")]
    return kalulu_phone::ask("can-install", "").is_empty();
    #[cfg(not(target_os = "android"))]
    false
}

/// Le novità, da Markdown a righe da mostrare. Titoli ed elenchi li disegniamo noi, il resto lo capisce Slint.
fn lines(notes: &str, most: usize) -> Vec<NewsLine> {
    let mut fenced = false;
    let mut all = Vec::new();
    for line in notes.lines() {
        let line = line.trim();
        if line.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if line.is_empty() || line.starts_with("<!--") || line.starts_with("![") || line.starts_with("<img") || matches!(line, "---" | "***") {
            continue;
        }
        let bare = line.trim_start_matches('#');
        let (kind, text) = if fenced {
            (0, line)
        } else if bare.len() < line.len() && bare.starts_with(' ') {
            (1, bare.trim())
        } else if let Some(text) = ["- ", "* ", "+ "].iter().find_map(|mark| line.strip_prefix(mark)) {
            (2, text.trim())
        } else {
            (0, line)
        };
        let plain = || StyledText::from_plain_text(text);
        let text = if fenced { plain() } else { StyledText::from_markdown(text).unwrap_or_else(|_| plain()) };
        all.push(NewsLine { kind, text });
        if all.len() == most {
            break;
        }
    }
    all
}

/// `25/12/2026 (3 days ago)`, dalla data di GitHub.
fn dated(published: Option<&str>) -> String {
    let Some(at) = published.and_then(|p| chrono::DateTime::parse_from_rfc3339(p).ok()) else { return String::new() };
    let gone = (chrono::Utc::now() - at.to_utc()).num_milliseconds();
    format!("{} ({})", at.with_timezone(&chrono::Local).format("%d/%m/%Y"), past::ago(gone))
}

impl Engine {
    fn pending(&self) -> Option<Release> {
        self.updating.store.known(Channel::Stable)
    }

    /// Cambia la lingua e riscrive ciò che c'è già sullo schermo.
    pub(super) fn change_language(self: &Rc<Self>, at: usize) {
        let code = kalulu_lang::all().nth(at).map_or("", |l| l.0);
        self.saved.borrow_mut().choices.app_language = code.into();
        speak(code);
        self.ui(|app| {
            prefs::show_root(app);
            desktop::show_keys(app);
            stage::name_scenes(app);
            share::name_choices(app);
            self.fill(app);
            self.fill_motion(app);
            self.fill_outside(app);
        });
        self.choose(|_| {});
        self.home.set_titles(kalulu_home::Titles::current());
        self.load_home(true);
        self.load_library();
        self.show_podcasts();
        self.show_accounts();
        self.show_update();
        #[cfg(target_os = "android")]
        pocket::explain(&self.saved.borrow().choices.phone);
        #[cfg(not(target_os = "android"))]
        self.tell_tray();
    }

    pub(super) fn open_page(&self, address: &str) {
        if !(address.starts_with("https://") && share::open_outside(address)) {
            self.toast(tr("I can't open the browser"));
        }
    }

    /// All'avvio: dopo un aggiornamento le novità, altrimenti si guarda se ce n'è uno nuovo.
    pub(super) fn first_look(self: &Rc<Self>) {
        self.show_update();
        // Dando il permesso, Android può chiudere Kalulu: si riprende da qui.
        if !self.updating.store.just_updated() && self.resume_update() {
            return;
        }
        if self.updating.store.just_updated() {
            std::fs::remove_dir_all(&self.updating.folder).ok();
            if !self.tell_news() {
                self.check_updates(true);
            }
        } else if self.updates_due() {
            self.check_updates(true);
        } else {
            self.offer_update();
        }
    }

    fn updates_due(&self) -> bool {
        self.saved.borrow().choices.check_updates && self.updating.stage.get() == Stage::Idle && self.updating.store.is_due()
    }

    /// Ogni tanto, finché Kalulu è aperto.
    pub(super) fn look_for_updates(self: &Rc<Self>) {
        if self.updates_due() {
            self.check_updates(true);
        } else if self.updating.stage.get() == Stage::Idle && self.installs_alone() {
            // Aspettava che la musica si fermasse.
            self.install_update(true);
        }
    }

    /// Mostra che cosa porta la versione appena installata. Falso se non la si conosce ancora.
    fn tell_news(&self) -> bool {
        let Some(own) = self.updating.store.installed() else { return false };
        self.updating.store.told_news();
        self.show_news(own);
        true
    }

    /// `alone` è quando non l'ha chiesto nessuno.
    fn check_updates(self: &Rc<Self>, alone: bool) {
        if self.updating.stage.get() != Stage::Idle {
            return;
        }
        self.updating.stage.set(Stage::Checking);
        self.updating.problem.take();
        self.show_update();
        let store = self.updating.store.clone();
        work(move || store.check(Channel::Stable), move |e, found| {
            e.updating.stage.set(Stage::Idle);
            match found {
                Ok(_) => {
                    e.updating.checked.set(true);
                    if e.updating.store.just_updated() && !e.tell_news() {
                        // Una versione che non è tra quelle pubblicate non ha novità da leggere.
                        e.updating.store.told_news();
                    }
                    if alone {
                        e.offer_update();
                    }
                }
                Err(why) => {
                    eprintln!("updates: {why}");
                    // Da soli non si disturba: riproverà.
                    if !alone {
                        e.updating.problem.replace(why.to_string());
                    }
                }
            }
            e.show_update();
        });
    }

    /// Tornati dalle impostazioni di Android: col permesso l'aggiornamento parte da solo.
    pub(super) fn resume_update(self: &Rc<Self>) -> bool {
        if !std::mem::take(&mut self.saved.borrow_mut().choices.update_waits) {
            return false;
        }
        self.save_settings();
        let ready = !needs_permission();
        if ready {
            self.install_update(false);
        } else {
            self.show_update();
        }
        ready
    }

    /// Sul telefono, se lo si è scelto e non suona niente.
    fn installs_alone(&self) -> bool {
        cfg!(target_os = "android")
            && self.saved.borrow().choices.install_updates
            && !self.updating.gave_up.get()
            && !self.state.borrow().playing
            && self.pending().is_some_and(|r| r.download.is_some())
    }

    /// Dice che c'è una versione nuova, una volta per apertura e non a ogni apertura.
    fn offer_update(self: &Rc<Self>) {
        let Some(new) = self.pending().filter(|new| *self.updating.offered.borrow() != new.key) else { return };
        self.updating.offered.replace(new.key.clone());
        if self.installs_alone() {
            return self.install_update(true);
        }
        if self.saved.borrow().choices.notify_updates && self.updating.store.should_notify(&new.key) {
            notify(&new);
        }
        let Some(app) = self.app.upgrade() else { return };
        let nav = app.global::<Nav>();
        let free = !nav.get_setup() && nav.get_dialog() == Dialog::None && !self.saved.borrow().choices.install_updates;
        if self.updating.store.should_offer(&new.key) && free {
            nav.set_dialog(Dialog::Update);
        }
    }

    fn show_news(&self, release: Release) {
        self.ui(|app| {
            let update = app.global::<Update>();
            update.set_news_title(trf!("What's new in Kalulu {}", release.version).into());
            let own = self.pending().is_some_and(|p| p.key == release.key);
            let size = if own && installs() && release.size > 0 { format!(" · {}", kalulu_lang::decimal(format!("{:.1} MB", release.size as f64 / 1e6))) } else { String::new() };
            update.set_news_date(format!("{}{size}", dated(release.published_at.as_deref())).into());
            let mut news = lines(&release.notes, usize::MAX);
            if news.is_empty() {
                news.push(NewsLine { kind: 0, text: StyledText::from_plain_text(tr("There are no notes for this version.")) });
            }
            update.set_news(list(news));
            update.set_news_download(own && self.updating.stage.get() == Stage::Idle);
            app.global::<Nav>().set_dialog(Dialog::News);
        });
        self.updating.reading.replace(Some(release));
    }

    /// Scrive a che punto sono gli aggiornamenti, nella pagina e nella proposta.
    fn show_update(&self) {
        let (stage, new) = (self.updating.stage.get(), self.pending());
        let problem = self.updating.problem.borrow().clone();
        let ready = new.as_ref().is_some_and(|n| self.updating.package.borrow().as_ref().is_some_and(|p| p.0 == n.key));
        let blocked = stage == Stage::Idle && new.as_ref().is_some_and(|n| n.download.is_some()) && needs_permission();
        let swapped = new.as_ref().is_some_and(|n| *self.updating.swapped.borrow() == n.key);
        let (state, note) = match (&stage, &new) {
            (Stage::Checking, _) => (tr("Checking for updates…").to_owned(), String::new()),
            (Stage::Downloading(part), Some(n)) => (trf!("Downloading Kalulu {}", n.version), format!("{:.0}%", part * 100.0)),
            (Stage::Installing, _) => (tr("Installing the update").into(), if cfg!(target_os = "linux") { String::new() } else { tr("Confirm the system update prompt if shown. Kalulu will close briefly while the update is applied.").into() }),
            (_, Some(n)) if swapped => (trf!("Kalulu {} is installed", n.version), tr("Restart Kalulu to use it, or keep listening: it opens next time.").into()),
            (_, Some(n)) if blocked => (trf!("Kalulu {} is available", n.version), tr("First Android has to let Kalulu install updates, only this once. Tap Allow, turn on the switch and come back: the update starts by itself.").into()),
            (_, Some(n)) if !problem.is_empty() => (trf!("Kalulu {} is available", n.version), problem.clone()),
            (_, Some(n)) => (trf!("Kalulu {} is available", n.version), trf!("You have {}", env!("CARGO_PKG_VERSION"))),
            _ if !problem.is_empty() => (tr("Couldn't check for updates").into(), problem.clone()),
            _ if self.updating.checked.get() => (tr("Kalulu is up to date").into(), String::new()),
            _ => (trf!("Kalulu {}", env!("CARGO_PKG_VERSION")), tr("See if there's a newer version").into()),
        };
        let action = match &new {
            None => "",
            Some(_) if swapped => tr("Restart"),
            Some(_) if blocked => tr("Allow"),
            Some(_) if !problem.is_empty() => tr("Try again"),
            Some(_) if ready => tr("Install"),
            Some(_) if installs() => tr("Update"),
            Some(_) => tr("Download"),
        };
        self.ui(|app| {
            let update = app.global::<Update>();
            update.set_busy(stage != Stage::Idle);
            update.set_failed(stage == Stage::Idle && !problem.is_empty());
            update.set_state(state.into());
            update.set_note(note.into());
            update.set_progress(if let Stage::Downloading(part) = stage { part } else { -1.0 });
            update.set_action(action.into());
            if let Some(new) = &new {
                update.set_title(trf!("Kalulu {} is available", new.version).into());
                let message = if blocked {
                    tr("First Android has to let Kalulu install updates, only this once. Tap Allow, turn on the switch and come back: the update starts by itself.")
                } else if cfg!(target_os = "android") {
                    tr("Tap Update to download the update and continue to Android's installer.")
                } else if cfg!(target_os = "linux") && installs() {
                    tr("Kalulu downloads the update, checks it and puts it in place of this version.")
                } else if installs() {
                    tr("Kalulu downloads the update, checks it and opens the installer.")
                } else {
                    tr("The page with the new version opens in your browser.")
                };
                update.set_message(message.into());
                update.set_preview(list(lines(&new.notes, PREVIEW)));
            }
        });
        if stage == Stage::Idle || app_shows(self, "updates") {
            self.refresh_prefs();
        }
    }

    /// Scarica quella nuova, la verifica e la installa. Su Linux apre la sua pagina.
    fn install_update(self: &Rc<Self>, alone: bool) {
        let Some(new) = self.pending().filter(|_| self.updating.stage.get() == Stage::Idle) else { return };
        #[cfg(target_os = "linux")]
        if *self.updating.swapped.borrow() == new.key {
            kalulu_desktop::appimage::reopen_on_exit();
            slint::quit_event_loop().ok();
            return;
        }
        if !installs() || new.download.is_none() {
            return self.open_page(&new.page);
        }
        self.updating.problem.take();
        if needs_permission() {
            if alone {
                self.updating.gave_up.set(true);
                return;
            }
            self.saved.borrow_mut().choices.update_waits = true;
            self.save_settings();
            self.open_prefs("updates");
            self.show_update();
            #[cfg(target_os = "android")]
            kalulu_phone::ask("may-install", "");
            return;
        }
        let kept = self.updating.package.borrow().clone().filter(|p| p.0 == new.key && p.1.is_file());
        if let Some((_, package)) = kept {
            return self.hand_over(&package, alone);
        }
        self.updating.stage.set(Stage::Downloading(0.0));
        self.updating.stop.store(false, Ordering::Relaxed);
        if !alone {
            self.open_prefs("updates");
        }
        self.show_update();
        let (store, folder, stop) = (self.updating.store.clone(), self.updating.folder.clone(), self.updating.stop.clone());
        let key = new.key.clone();
        let job = move || {
            let last = Cell::new(0.0);
            store.download(&new, &folder, |part| {
                if part - last.get() >= 0.01 {
                    last.set(part);
                    on_screen(move |e| {
                        if matches!(e.updating.stage.get(), Stage::Downloading(_)) {
                            e.updating.stage.set(Stage::Downloading(part));
                            e.show_progress(part);
                        }
                    });
                }
                !stop.load(Ordering::Relaxed)
            })
        };
        work(job, move |e, package| {
            e.updating.stage.set(Stage::Idle);
            match package {
                Ok(package) => {
                    e.updating.package.replace(Some((key, package.clone())));
                    // Nel frattempo può essere ripartita la musica.
                    if !alone || !e.state.borrow().playing {
                        e.hand_over(&package, alone);
                    }
                }
                Err(UpdateError::Canceled) => {}
                Err(why) => e.install_failed(&why.to_string(), alone),
            }
            e.show_update();
        });
    }

    fn show_progress(&self, part: f32) {
        self.ui(|app| {
            let update = app.global::<Update>();
            update.set_progress(part);
            update.set_note(format!("{:.0}%", part * 100.0).into());
        });
    }

    fn install_failed(&self, why: &str, alone: bool) {
        if alone {
            eprintln!("updates: {why}");
            self.updating.gave_up.set(true);
        } else {
            self.updating.problem.replace(why.into());
        }
    }

    /// Dà il pacchetto a chi lo installa.
    #[cfg(target_os = "android")]
    fn hand_over(self: &Rc<Self>, package: &Path, alone: bool) {
        self.updating.stage.set(Stage::Installing);
        self.show_update();
        let order = serde_json::json!({ "file": package, "alone": alone, "ready": tr("Update ready to install"), "tap": tr("Tap to confirm the Android update prompt"), "channel": tr("App updates"), "done": tr("Kalulu is up to date"), "open": tr("Tap to open it again") });
        // Copia tutto il pacchetto: non qui.
        std::thread::spawn(move || kalulu_phone::ask("install", &order.to_string()));
    }

    #[cfg(windows)]
    fn hand_over(self: &Rc<Self>, package: &Path, alone: bool) {
        // L'installatore aspetta che Kalulu si chiuda.
        if kalulu_windows::open(&package.to_string_lossy()) {
            slint::quit_event_loop().ok();
        } else {
            self.install_failed(tr("The installer didn't open."), alone);
        }
    }

    #[cfg(target_os = "linux")]
    fn hand_over(self: &Rc<Self>, package: &Path, alone: bool) {
        let Some((program, key)) = kalulu_desktop::appimage::file().zip(self.updating.package.borrow().as_ref().map(|p| p.0.clone())) else { return };
        self.updating.stage.set(Stage::Installing);
        self.show_update();
        let package = package.to_owned();
        let job = move || {
            let done = kalulu_desktop::appimage::replace(&package, &program);
            std::fs::remove_file(package).ok();
            done
        };
        work(job, move |e, done| {
            e.updating.stage.set(Stage::Idle);
            e.updating.package.take();
            match done {
                Ok(()) => {
                    e.updating.swapped.replace(key);
                }
                Err(why) => {
                    eprintln!("updates: {why}");
                    e.install_failed(tr("Couldn't install the update"), alone);
                }
            }
            e.show_update();
        });
    }

    /// Che cosa ha risposto Android: se è andata bene Kalulu è già stato chiuso.
    #[cfg(target_os = "android")]
    fn install_news(self: &Rc<Self>, news: &str) {
        let (what, alone) = news.split_once(':').unwrap_or((news, ""));
        self.updating.stage.set(Stage::Idle);
        let why = match what {
            "canceled" => "",
            "permission" => tr("Android asks for permission to install apps from Kalulu: allow it and try again."),
            "blocked" => tr("Installation was blocked by the system or device security settings."),
            "conflict" => tr("The downloaded package conflicts with the currently installed app."),
            "incompatible" => tr("This APK is not compatible with your device."),
            "invalid" => tr("The downloaded APK is invalid or corrupted."),
            "storage" => tr("Not enough storage space to install the update."),
            _ => tr("Couldn't install the update"),
        };
        if matches!(what, "invalid" | "conflict") {
            self.updating.package.take();
        }
        if !why.is_empty() || alone == "alone" {
            self.install_failed(why, alone == "alone");
        }
        self.show_update();
    }

    pub(super) fn update_page(&self) -> Sheet {
        let saved = self.saved.borrow();
        let c = &saved.choices;
        let when = self.updating.store.checked_at().and_then(chrono::DateTime::from_timestamp_millis);
        let when = when.map_or(tr("Never").to_owned(), |at| at.with_timezone(&chrono::Local).format("%d/%m/%Y %H:%M").to_string());
        #[allow(unused_mut)]
        let mut general = vec![
            Row::toggle("check-updates", tr("Automatically check for updates"), "", c.check_updates, |s, on| s.choices.check_updates = on),
            Row::switch("notify-updates", tr("Update notifications"), "", c.notify_updates, |e, on| {
                e.choose(|s| s.choices.notify_updates = on);
                #[cfg(target_os = "android")]
                if on {
                    kalulu_phone::ask("permission", "notifications");
                }
            })
            .when(cfg!(not(windows)) && c.check_updates),
        ];
        #[cfg(windows)]
        general.pop();
        #[cfg(target_os = "android")]
        {
            let note = tr("Download and install updates while nothing is playing. Needs Android 12 or newer and permission to install apps.");
            general.push(Row::switch("install-updates", tr("Install updates automatically"), note, c.install_updates, |e, on| {
                e.choose(|s| s.choices.install_updates = on);
                e.updating.gave_up.set(false);
                if on {
                    kalulu_phone::ask("may-install", "");
                }
            }));
            general.push(Row::action("notification-settings", tr("Android notification settings"), "", |_| {
                kalulu_phone::ask("notification-settings", "");
            }));
            general.push(Row::action("share-app", tr("Share app APK"), "", |_| {
                work(|| kalulu_phone::ask("share-app", env!("CARGO_PKG_VERSION")), |e, done| {
                    if done.is_empty() {
                        e.toast(tr("Could not prepare the app APK for sharing."));
                    }
                });
            }));
        }
        let current = env!("CARGO_PKG_VERSION");
        let releases = self.updating.store.all().into_iter().map(|release| {
            let own = release.version == current;
            let row = Row::action(&format!("release:{}", release.version), &format!("Kalulu {}", release.version), &dated(release.published_at.as_deref()), move |e| e.show_news(release.clone()));
            if own { row.shows(tr("Installed")) } else { row }
        });
        #[allow(unused_mut)]
        let mut all = vec![
            group("", vec![Row::widget("w:update", tr("App update"), tr("Check for updates"))]),
            group("", vec![Row::info(tr("Kalulu version"), current), Row::info(tr("Last successful update check"), &when)]),
            group(tr("General"), general),
            group(tr("Changelogs"), releases.collect()),
        ];
        #[cfg(target_os = "linux")]
        if kalulu_desktop::appimage::is_installed() {
            let gone = tr("Kalulu closes and leaves your computer. Your settings, library and downloads stay, for when you come back.");
            all.push(group(tr("On this computer"), vec![Row::action("uninstall-app", tr("Uninstall Kalulu"), tr("Removes the program and its entry in the applications"), |e| {
                match kalulu_desktop::appimage::uninstall() {
                    Ok(()) => log("quit", slint::quit_event_loop()).unwrap_or_default(),
                    Err(why) => {
                        eprintln!("uninstall: {why}");
                        e.toast(tr("Couldn't uninstall Kalulu"));
                    }
                }
            })
            .asks(gone)]));
        } else if kalulu_desktop::appimage::file().is_some() {
            all.push(group(tr("On this computer"), vec![Row::action("install-app", tr("Install Kalulu"), tr("Moves it to the Applications folder, so you can empty your downloads"), |_| {
                work(kalulu_desktop::appimage::install, |e, done| {
                    if let Err(why) = &done {
                        eprintln!("install: {why}");
                    }
                    e.toast(if done.is_ok() { tr("Kalulu is installed") } else { tr("Couldn't install Kalulu") });
                    e.refresh_prefs();
                });
            })]));
        }
        page("updates", tr("App update"), "", all)
    }
}

fn app_shows(e: &Engine, page: &str) -> bool {
    e.app.upgrade().is_some_and(|app| app.global::<Prefs>().get_open() && app.global::<Prefs>().get_page() == page)
}

/// L'avviso del sistema: su Windows non c'è, resta la proposta dentro a Kalulu.
fn notify(new: &Release) {
    let title = trf!("Kalulu {} is ready", new.version);
    #[cfg(target_os = "android")]
    {
        let say = serde_json::json!({ "title": title, "text": tr("Tap to download and install the update"), "channel": tr("App updates") });
        kalulu_phone::ask("tell-update", &say.to_string());
    }
    #[cfg(target_os = "linux")]
    std::thread::spawn(move || log("notice", kalulu_desktop::tray::tell(&title, tr("Open Kalulu to see what's new"))));
    #[cfg(windows)]
    let _ = title;
}

/// Per le schermate, senza motore.
pub(super) fn sample(app: &App) {
    let notes = "## What's new\n- **DJ Mixer** picks the right moment\n- New [visualizer](https://github.com) scenes\n\nThank you for listening.\n### Fixes\n- Faster start";
    let update = app.global::<Update>();
    update.set_title(trf!("Kalulu {} is available", "3.1.0").into());
    update.set_state(update.get_title());
    update.set_note(trf!("You have {}", "3.1.0").into());
    update.set_message(tr("Tap Update to download the update and continue to Android's installer.").into());
    update.set_action(tr("Update").into());
    update.set_preview(list(lines(notes, PREVIEW)));
    update.set_news(list(lines(notes, usize::MAX)));
    update.set_news_title(trf!("What's new in Kalulu {}", "3.1.0").into());
    update.set_news_date("25/12/2026".into());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_become_lines() {
        let notes = "<!-- x -->\n# Title\n\nHello **you** and `code`\n- one\n* two <b\n```\n# not a title\n```\n![x](y)\n#hashtag";
        let all = lines(notes, usize::MAX);
        assert_eq!(all.iter().map(|l| l.kind).collect::<Vec<_>>(), [1, 0, 2, 2, 0, 0]);
        assert_eq!(all[4].text, StyledText::from_plain_text("# not a title"));
        assert_ne!(all[1].text, StyledText::from_plain_text("Hello **you** and `code`"));
        assert_eq!(lines(notes, 2).len(), 2);
        assert!(lines("", 7).is_empty());
    }

    #[test]
    fn dates_say_how_long_ago() {
        let days = chrono::Utc::now() - chrono::Duration::days(3);
        assert!(dated(Some(&days.to_rfc3339())).ends_with("(3 days ago)"));
        assert_eq!(dated(Some("boh")) + &dated(None), "");
    }
}
