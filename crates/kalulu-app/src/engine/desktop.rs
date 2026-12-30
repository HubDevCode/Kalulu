//! Scorciatoie, link, colori del sistema e resoconti degli errori.

use kalulu_lang::tr;
use super::*;
use kalulu_desktop::shortcuts::{LIST, Modal, Modifiers};
use kalulu_desktop::{Key, Link, Shortcut};
use slint::platform::Key as Special;

/// L'elenco delle scorciatoie.
pub(super) fn show_keys(app: &App) {
    let help = app.global::<Help>();
    let keys = LIST.iter().flat_map(|(group, keys)| {
        keys.iter().enumerate().map(move |(i, (name, text))| Keys {
            group: if i == 0 { tr(group) } else { "" }.into(),
            name: tr(name).into(),
            text: tr(text).into(),
        })
    });
    help.set_keys(list(keys.collect()));
}

pub(super) fn connect(app: &App) {
    app.global::<Nav>().on_key(|text, modifiers, down| {
        let mut ours = false;
        with(|e| ours = e.key(&text, modifiers, down));
        ours
    });
    show_keys(app);
    let help = app.global::<Help>();
    help.on_copy_report(|| {
        with(|e| {
            let report = e.app.upgrade().map(|app| app.global::<Help>().get_report()).unwrap_or_default();
            e.copy(&report, tr("Report copied"));
        })
    });
    help.on_clear_reports(|| {
        with(|e| {
            e.crashes.clear();
            e.show_report();
        })
    });
}

/// Il tasto come lo vuole l'elenco delle scorciatoie.
fn key_of(text: &str) -> Option<Key> {
    let special = |key: Special| text == SharedString::from(key).as_str();
    Some(match () {
        _ if text == " " => Key::Space,
        _ if special(Special::LeftArrow) => Key::Left,
        _ if special(Special::RightArrow) => Key::Right,
        _ if special(Special::UpArrow) => Key::Up,
        _ if special(Special::DownArrow) => Key::Down,
        _ if special(Special::Escape) => Key::Escape,
        _ if special(Special::F5) => Key::F5,
        _ => {
            let mut all = text.chars();
            let (Some(c), None) = (all.next(), all.next()) else { return None };
            // Gli altri tasti speciali non scrivono niente.
            if c.is_control() || ('\u{F700}'..='\u{F8FF}').contains(&c) {
                return None;
            }
            Key::Char(c)
        }
    })
}

/// La lettera con cui comincia una ricerca. Con i modificatori, tranne le maiuscole, è una scorciatoia.
fn starts_search(ready: bool, key: Key, modifiers: i32) -> Option<char> {
    match key {
        Key::Char(c) if ready && modifiers & !4 == 0 && c.is_alphanumeric() => Some(c),
        _ => None,
    }
}

impl Engine {
    fn key(self: &Rc<Self>, text: &str, modifiers: i32, down: bool) -> bool {
        let Some(key) = key_of(text) else { return false };
        let (again, modifiers) = (modifiers & 16 != 0, modifiers & 15);
        if !down {
            return self.shortcuts.borrow_mut().released(key);
        }
        let Some(app) = self.app.upgrade() else { return false };
        let (nav, recap) = (app.global::<Nav>(), app.global::<Recap>());
        let context = kalulu_desktop::shortcuts::Context {
            typing: false,
            modal: match nav.get_dialog() {
                Dialog::None if recap.get_open() || nav.get_setup() || nav.get_menu() => Modal::Other,
                Dialog::None => Modal::None,
                Dialog::Help => Modal::Help,
                _ => Modal::Other,
            },
            background: true,
            media_keys: true,
            pairing: self.deck.connect.state().requests.iter().any(|r| r.needs_answer),
        };
        // Un telefono con la tastiera vera: scrivendo si cerca, da qualunque pagina. Nel player restano le scorciatoie.
        let free = context.modal == Modal::None && !nav.get_expanded() && !app.global::<crate::Prefs>().get_open() && !app.global::<crate::Show>().get_full();
        if let Some(first) = starts_search(app.global::<Look>().get_square() && free, key, modifiers) {
            let catalog = app.global::<Catalog>();
            catalog.set_typing(true);
            catalog.set_typed(first.to_string().into());
            // Uscire e rientrare rifà la pagina, che così prende la tastiera.
            nav.set_page(Page::Home);
            nav.invoke_go(Page::Search);
            catalog.invoke_search(first.to_string().into());
            return true;
        }
        let modifiers = Modifiers { ctrl: modifiers & 1 != 0, alt: modifiers & 2 != 0, shift: modifiers & 4 != 0, logo: modifiers & 8 != 0 };
        let found = self.shortcuts.borrow_mut().pressed(key, modifiers, context, again);
        if let Some(Some(shortcut)) = found {
            self.run(&app, shortcut);
        }
        found.is_some()
    }

    fn run(self: &Rc<Self>, app: &App, shortcut: Shortcut) {
        let (player, nav) = (app.global::<Player>(), app.global::<Nav>());
        let dialog = |wanted: Dialog| nav.set_dialog(if nav.get_dialog() == wanted { Dialog::None } else { wanted });
        let volume = |v: f32| {
            player.set_volume(v.clamp(0.0, 1.0));
            player.invoke_set_volume(v.clamp(0.0, 1.0));
        };
        match shortcut {
            Shortcut::Search => self.seek_here(app),
            Shortcut::Home => nav.invoke_go(Page::Home),
            Shortcut::Library => nav.invoke_go(Page::Library),
            Shortcut::Like => {
                let song = self.state.borrow().song.clone();
                if let Some(song) = song {
                    self.like(&song);
                }
            }
            Shortcut::Help => dialog(Dialog::Help),
            Shortcut::Settings => if app.global::<crate::Prefs>().get_open() { self.close_prefs() } else { self.open_prefs("") },
            Shortcut::Reports => {
                self.show_report();
                dialog(Dialog::Report);
            }
            Shortcut::Back => {
                self.close_top();
            }
            Shortcut::Refresh => app.global::<crate::Fresh>().invoke_start(),
            Shortcut::PlayPause => self.deck.toggle(),
            Shortcut::Next => self.skip(1),
            Shortcut::Previous => self.skip(-1),
            Shortcut::Forward => player.invoke_jump(self.saved.borrow().choices.seek_seconds),
            Shortcut::Rewind => player.invoke_jump(-self.saved.borrow().choices.seek_seconds),
            Shortcut::SeekTenth(n) => player.invoke_seek(f32::from(n) / 10.0),
            Shortcut::VolumeUp => volume(player.get_volume() + 0.1),
            Shortcut::VolumeDown => volume(player.get_volume() - 0.1),
            Shortcut::Mute => {
                let now = player.get_volume();
                if now > 0.0 {
                    self.loud.set(now);
                    volume(0.0);
                } else {
                    volume(self.loud.get().max(0.1));
                }
            }
            Shortcut::Shuffle => self.deck.toggle_shuffle(),
            Shortcut::Repeat => self.deck.cycle_repeat(),
            Shortcut::Video => {
                self.set_video(!app.global::<Player>().get_video_on());
            }
            Shortcut::Expand | Shortcut::Fullscreen => {
                nav.set_expanded(!nav.get_expanded());
                if shortcut == Shortcut::Fullscreen {
                    self.set_full(nav.get_expanded());
                }
            }
            Shortcut::Lyrics | Shortcut::Subtitles => {
                let shown = nav.get_expanded() && !nav.get_queue();
                nav.set_queue(false);
                nav.set_expanded(!shown);
            }
            Shortcut::Queue => nav.invoke_go(Page::Queue),
            Shortcut::Devices => dialog(Dialog::Devices),
        }
        if !nav.get_expanded() && !app.global::<crate::Show>().get_full() && app.window().is_fullscreen() {
            self.set_full(false);
        }
    }

    /// Apre la ricerca col cursore già nel campo, qualunque cosa ci sia sopra.
    fn seek_here(self: &Rc<Self>, app: &App) {
        let (nav, catalog, found) = (app.global::<Nav>(), app.global::<Catalog>(), app.global::<crate::Match>());
        if app.global::<crate::Show>().get_full() {
            self.set_show(false);
        }
        if app.global::<crate::Prefs>().get_open() {
            self.close_prefs();
        }
        if self.hearing.borrow().is_some() {
            self.recognize();
        }
        if found.get_state() > 0 {
            self.close_match();
        }
        found.set_past(false);
        catalog.set_genres_open(false);
        catalog.set_seek(true);
        nav.invoke_go(Page::Search);
    }

    pub(super) fn open_link(self: &Rc<Self>, link: Link) {
        let titled = |id: &str| (id.to_owned(), tr("Opening the link…").to_owned());
        match link {
            Link::Song { id, start_ms } => {
                let youtube = self.youtube.clone();
                work(
                    move || log("link", youtube.songs(&[id.as_str()])).and_then(|s| s.into_iter().next()),
                    move |e, song| match song {
                        Some(song) => {
                            e.deck.play_radio(song);
                            if start_ms > 0 {
                                e.deck.seek(start_ms);
                            }
                        }
                        None => e.toast(tr("This link doesn't lead to a song")),
                    },
                );
            }
            Link::Playlist(id) => {
                let (id, title) = titled(&id);
                self.show(Found::Playlist(yt::Playlist { id, title, ..Default::default() }));
            }
            Link::Album(id) => {
                let (id, title) = titled(&id);
                self.show(Found::Album(yt::Album { id, title, ..Default::default() }));
            }
            Link::Artist(id) => {
                let (id, title) = titled(&id);
                self.show(Found::Artist(yt::Artist { id, title, ..Default::default() }));
            }
            Link::Podcast(id) => {
                let (id, title) = titled(&id);
                self.show(Found::Podcast(yt::Podcast { id, title, ..Default::default() }));
            }
            Link::Gift(gift) => self.offer_gift(gift),
            Link::Room(code) => self.ui(|app| {
                app.global::<Nav>().invoke_go(Page::Together);
                // Se manca il nome il codice resta scritto: lo si sceglie e si entra.
                let together = app.global::<Together>();
                together.set_joining(true);
                together.set_invite(code.as_str().into());
                together.invoke_join(code.into());
            }),
        }
    }

    pub(super) fn show_report(&self) {
        let last = self.crashes.all().into_iter().next();
        self.ui(|app| app.global::<Help>().set_report(last.map(|r| r.text).unwrap_or_default().into()));
    }

    /// Se l'ultima volta è andata male si può vedere perché.
    pub(super) fn tell_crash(&self) {
        self.show_report();
        if self.crashes.pending().is_some() {
            self.crashes.dismiss();
            self.toast_with(tr("Kalulu closed unexpectedly last time"), tr("Why"), |e| {
                e.ui(|app| app.global::<Nav>().set_dialog(Dialog::Report));
            });
        }
    }

    /// Segue i colori scritti da Matugen, se c'è il suo file.
    #[cfg(all(unix, not(target_os = "ios")))]
    pub(super) fn watch_colors(&self) {
        let file = dir("XDG_CONFIG_HOME", ".config").join("matugen.properties");
        let watch = kalulu_desktop::matugen::watch(&file, |palette| {
            on_screen(move |e| {
                e.ui(|app| app.global::<Look>().set_has_system(palette.is_some()));
                theme::set_system(palette);
                e.ui(refresh);
            })
        });
        self.colors.replace(log("system colors", watch));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_starts_a_search() {
        assert_eq!(starts_search(true, Key::Char('k'), 0), Some('k'));
        assert_eq!(starts_search(true, Key::Char('È'), 4), Some('È'));
        assert_eq!(starts_search(true, Key::Char('k'), 1), None);
        assert_eq!(starts_search(true, Key::Char('?'), 4), None);
        assert_eq!(starts_search(true, Key::Space, 0), None);
        assert_eq!(starts_search(false, Key::Char('k'), 0), None);
    }

    #[test]
    fn keys_from_the_window() {
        assert_eq!(key_of("k"), Some(Key::Char('k')));
        assert_eq!(key_of(" "), Some(Key::Space));
        assert_eq!(key_of(&SharedString::from(Special::LeftArrow)), Some(Key::Left));
        assert_eq!(key_of(&SharedString::from(Special::F5)), Some(Key::F5));
        assert_eq!(key_of(&SharedString::from(Special::Control)), None);
        assert_eq!(key_of(&SharedString::from(Special::F1)), None);
        assert_eq!(key_of(""), None);
    }
}
