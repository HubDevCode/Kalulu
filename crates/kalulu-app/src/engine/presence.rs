//! Discord: l'account, com'è messo il collegamento e l'anteprima di ciò che si vedrà.

use kalulu_lang::{tr, trf};
use super::*;
use crate::Presence;
use kalulu_services::discord::{self, Attempt, Discord, Event, Options, Playing, Problem, Status, Tokens, User};

/// Quello che si tiene dell'account, con le altre chiavi.
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct DiscordAccount {
    /// L'app con cui si è entrati: le chiavi valgono solo per quella.
    pub app: String,
    pub tokens: Tokens,
    pub user: User,
}

pub(super) struct Discords {
    pub link: Discord,
    status: Cell<Option<Status>>,
    problem: Cell<Option<Problem>>,
    /// L'accesso in corso nella pagina interna.
    attempt: RefCell<Option<Attempt>>,
    entering: Cell<bool>,
}

impl Discords {
    pub fn new(link: Discord) -> Self {
        Self { link, status: Cell::new(None), problem: Cell::new(None), attempt: RefCell::new(None), entering: Cell::new(false) }
    }
}

/// Nessun avviso si può perdere: tra loro ci sono le chiavi rinnovate.
pub(super) fn follow(events: std::sync::mpsc::Receiver<Event>) {
    std::thread::spawn(move || {
        for event in events {
            on_screen(move |e| e.discord_says(event));
        }
    });
}

pub(super) fn connect(app: &App) {
    let presence = app.global::<Presence>();
    presence.on_login(|| with(|e| e.enter_discord()));
    presence.on_logout(|| with(|e| e.logout(Dialog::Discord)));
    presence.on_edit(|on| {
        with(|e| {
            // Le righe cambiate valgono solo in modalità avanzata.
            if on && !e.saved.borrow().choices.discord.advanced {
                e.choose(|s| s.choices.discord.advanced = true);
            }
            e.ui(|app| {
                let presence = app.global::<Presence>();
                presence.set_editing(on);
                presence.set_target(SharedString::new());
            });
            e.refresh_prefs();
        })
    });
    presence.on_template(|id| {
        let mut text = SharedString::new();
        with(|e| text = line(&mut e.saved.borrow_mut().choices.discord, &id).map(|t| t.as_str().into()).unwrap_or_default());
        text
    });
    presence.on_save(|id, text| {
        with(|e| {
            e.choose(|s| {
                // Il testo normale di un pulsante dipende da dove porta.
                let mut normal = Options::default();
                if s.choices.discord.buttons[0].url.contains("{kalulu.url}") {
                    normal.buttons = discord::Listen::Both.buttons();
                }
                let plain = line(&mut normal, &id).map(|t| t.clone()).unwrap_or_default();
                if let Some(place) = line(&mut s.choices.discord, &id) {
                    *place = if text.trim().is_empty() { plain } else { text.trim().into() };
                }
            });
            e.refresh_prefs();
        })
    });
}

/// Il testo che si cambia toccando una riga dell'anteprima.
fn line<'a>(options: &'a mut Options, id: &str) -> Option<&'a mut String> {
    let [first, second] = &mut options.buttons;
    Some(match id {
        "name" => &mut options.name,
        "details" => &mut options.details,
        "state" => &mut options.state,
        "album" => &mut options.album,
        "button1" => &mut first.label,
        "button2" => &mut second.label,
        _ => return None,
    })
}

impl Engine {
    /// Discord mostra «Navigazione» solo mentre Kalulu si vede.
    pub(super) fn watch_window(&self) {
        self.ui(|app| self.discords.link.set_watched(app.window().is_visible()));
    }

    fn enter_discord(&self) {
        let attempt = Attempt::default();
        self.discords.problem.set(None);
        let address = attempt.address.clone();
        self.discords.attempt.replace(Some(attempt));
        self.show_site(&address, tr("Sign in to Discord"), Some(Dialog::Discord));
        self.show_presence();
    }

    /// Discord ha rimandato indietro: col codice si prendono le chiavi.
    pub(super) fn back_from_discord(&self, address: String) {
        let Some(attempt) = self.discords.attempt.take() else { return };
        self.discords.entering.set(true);
        self.show_presence();
        work(move || attempt.finish(&address), |e, tokens| {
            e.discords.entering.set(false);
            match tokens {
                Ok(tokens) => {
                    e.discords.link.set_account(Some(tokens.clone()));
                    e.access.set_discord(Some(DiscordAccount { app: discord::APPLICATION.into(), tokens, user: User::default() }));
                    e.choose(|s| s.choices.discord.enabled = true);
                    e.toast(tr("Discord account connected"));
                }
                Err(problem) => e.discord_failed(problem),
            }
            e.refresh_prefs();
        });
    }

    pub(super) fn discord_failed(&self, problem: Problem) {
        self.discords.problem.set(Some(problem));
        if problem != Problem::Network {
            self.toast(&problem.to_string());
        }
        self.show_presence();
    }

    fn discord_says(&self, event: Event) {
        match event {
            Event::Status(status) => {
                self.discords.status.set(Some(status));
                if status == Status::Connected {
                    self.discords.problem.set(None);
                }
            }
            Event::Tokens(tokens) => {
                if let Some(mut account) = self.access.discord() {
                    account.tokens = tokens;
                    self.access.set_discord(Some(account));
                }
            }
            Event::User(user) => {
                if let Some(mut account) = self.access.discord().filter(|a| a.user != user) {
                    account.user = user;
                    self.access.set_discord(Some(account));
                }
            }
            Event::Failed(problem) => return self.discord_failed(problem),
        }
        self.refresh_prefs();
    }

    pub(super) fn leave_discord(&self) {
        self.discords.link.set_account(None);
        self.discords.problem.set(None);
        self.access.set_discord(None);
    }

    /// Lo stato in due parole, per l'elenco dei servizi.
    pub(super) fn discord_note(&self) -> String {
        self.access.discord().map(|a| a.user.name).unwrap_or_default()
    }

    /// Riempie la pagina di Discord: account e anteprima.
    pub(super) fn show_presence(&self) {
        let account = self.access.discord();
        let options = self.saved.borrow().choices.discord.clone();
        let photo = account.as_ref().and_then(|a| a.user.photo.clone());
        if let Some(url) = &photo {
            self.covers.borrow_mut().ask(url, SMALL, true);
        }
        let photo = photo.and_then(|url| self.covers.borrow().get(&url, SMALL).map(|c| c.image.clone())).unwrap_or_default();
        let entering = self.discords.entering.get();
        let note = match (&account, self.discords.status.get()) {
            _ if entering => tr("Authorizing…").into(),
            (None, _) => tr("Show the music you're playing on your Discord profile, even with the program closed").into(),
            (Some(_), _) if !options.enabled => tr("Rich Presence off").into(),
            (Some(a), Some(Status::Connected)) if a.user.username.is_empty() => tr("Connected").into(),
            (Some(a), Some(Status::Connected)) => trf!("@{} · Connected", a.user.username),
            _ => tr("Waiting for Discord").into(),
        };
        let song = self.state.borrow().song.clone();
        let playing = Playing {
            song: song.clone().unwrap_or_else(example),
            artist_icon: None,
            position_ms: 0,
            duration_ms: None,
            speed: 1.0,
            playing: true,
            loading: false,
        };
        let shown = discord::preview(&options, &playing);
        self.ui(|app| {
            let presence = app.global::<Presence>();
            let text = |value: &serde_json::Value| SharedString::from(value.as_str().unwrap_or_default());
            presence.set_signed(account.is_some());
            let name = account.map(|a| a.user.name).filter(|n| !n.is_empty()).unwrap_or_else(|| tr("Signed in").into());
            presence.set_name(name.into());
            presence.set_note(note.into());
            presence.set_photo(photo);
            presence.set_busy(entering);
            presence.set_error(self.discords.problem.get().map(|p| p.to_string()).unwrap_or_default().into());
            let verb = match shown["type"].as_u64() {
                Some(0) => tr("PLAYING"),
                Some(3) => tr("WATCHING"),
                Some(5) => tr("COMPETING IN"),
                _ => tr("LISTENING TO"),
            };
            presence.set_verb(verb.into());
            presence.set_title(text(&shown["name"]));
            presence.set_details(text(&shown["details"]));
            presence.set_state(text(&shown["state"]));
            // Senza copertina Discord non riceve l'album, ma qui si vuole vedere lo stesso.
            presence.set_album(text(&shown["assets"]["large_text"]));
            presence.set_buttons(list(shown["buttons"].as_array().into_iter().flatten().map(|b| text(&b["label"])).collect()));
            presence.set_song(song.is_some());
        });
    }
}

/// Quando non suona niente l'anteprima mostra questo.
fn example() -> yt::Song {
    let name = |name: &str| name.to_string();
    yt::Song {
        id: "esempio".into(),
        title: tr("Song title").into(),
        artists: vec![yt::ArtistRef { id: None, name: name(tr("Artist")) }],
        album: Some(yt::AlbumRef { id: None, name: name(tr("Album")) }),
        thumbnail: Some("https://esempio.it/copertina.jpg".into()),
        ..Default::default()
    }
}
