//! Il sito vero dentro Kalulu: la pagina gira in un processo a parte, qui se ne mostra l'immagine
//! e le si mandano dita, mouse e tasti.

use kalulu_lang::{tr, trf};
use super::*;
use kalulu_token::{Browser, Seen};
use slint::platform::Key;
use slint::{Image, Rgb8Pixel, SharedPixelBuffer};

#[derive(Default)]
pub(super) struct Sites {
    page: RefCell<Option<Browser>>,
    /// Cambia a ogni apertura e chiusura: ciò che arriva tardi non conta più.
    turn: Cell<u32>,
    /// Per chi si sta entrando; `None` se la pagina è solo da guardare.
    who: Cell<Option<Dialog>>,
    address: RefCell<String>,
    /// Larghezza, altezza e punti veri per ogni punto di Kalulu.
    room: Cell<(f32, f32, f32)>,
}

type Picture = (u32, u32, Vec<u8>);

pub(super) fn connect(app: &App) {
    let site = app.global::<Site>();
    site.on_room(|w, h| with(|e| e.site_room(w, h)));
    site.on_pointer(|what, x, y| {
        with(|e| {
            let k = e.sites.room.get().2;
            e.on_page(|page| match what {
                1 => page.pressed(x * k, y * k),
                2 => page.released(x * k, y * k),
                _ => page.moved(x * k, y * k, what == 3),
            })
        })
    });
    site.on_wheel(|x, y, right, down| {
        with(|e| {
            let (_, h, k) = e.sites.room.get();
            // WebKit conta gli scatti, e ne fa di più lunghi se la pagina è alta.
            let step = (h * k).max(1.0).powf(2.0 / 3.0);
            e.on_page(|page| page.wheel(x * k, y * k, right * k / step, down * k / step));
        })
    });
    site.on_key(|text, held, down| {
        let state = u32::from(held & 1 != 0) * 4 + u32::from(held & 2 != 0) * 8 + u32::from(held & 4 != 0);
        if let Some(value) = x_key(&text) {
            with(|e| e.on_page(|page| page.key(value, state, down)));
        }
    });
    site.on_paste(|text| with(|e| e.on_page(|page| page.paste(&text))));
    site.on_back(|| with(|e| e.on_page(Browser::back)));
    site.on_reload(|| with(|e| e.on_page(Browser::reload)));
    site.on_leave(|| {
        with(|e| {
            e.close_site();
            e.waiting(false, "");
        })
    });
    site.on_browser(|| {
        with(|e| {
            let address = e.sites.address.borrow().clone();
            e.open_browser(&address);
        })
    });
}

/// Il codice di X11 di un tasto di Slint. `None` per quelli che da soli non fanno niente.
fn x_key(text: &str) -> Option<u32> {
    let c = text.chars().next()?;
    let special = [
        (Key::Backspace, 0xff08),
        (Key::Tab, 0xff09),
        (Key::Backtab, 0xfe20),
        (Key::Return, 0xff0d),
        (Key::Delete, 0xffff),
        (Key::Home, 0xff50),
        (Key::LeftArrow, 0xff51),
        (Key::UpArrow, 0xff52),
        (Key::RightArrow, 0xff53),
        (Key::DownArrow, 0xff54),
        (Key::PageUp, 0xff55),
        (Key::PageDown, 0xff56),
        (Key::End, 0xff57),
    ];
    if let Some((_, code)) = special.into_iter().find(|(key, _)| char::from(*key) == c) {
        return Some(code);
    }
    match c as u32 {
        0..0x20 | 0x7f..0xa0 | 0xe000..=0xf8ff => None,
        code @ ..0x100 => Some(code),
        code => Some(0x0100_0000 + code),
    }
}

/// Il nome del sito, senza il resto dell'indirizzo.
fn host(address: &str) -> &str {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let rest = rest.split(['/', '?', '#']).next().unwrap_or_default();
    rest.rsplit('@').next().unwrap_or_default()
}

impl Engine {
    fn on_page(&self, order: impl FnOnce(&Browser)) {
        if let Some(page) = self.sites.page.borrow().as_ref() {
            order(page);
        }
    }

    fn site_room(&self, w: f32, h: f32) {
        let Some(app) = self.app.upgrade() else { return };
        let scale = app.window().scale_factor();
        self.sites.room.set((w, h, scale));
        if w > 0.0 && h > 0.0 {
            self.on_page(|page| page.resize(w * scale, h * scale, scale));
        }
    }

    /// Il sito per entrare: quando si è entrati si legge il cookie e si va avanti da soli.
    pub(super) fn open_site(&self, which: Dialog) {
        let china = china::service(which);
        let (site, title) = match which {
            _ if let Some(service) = china => (service.key(), trf!("Sign in to {name}", name = service.name())),
            Dialog::Spotify => ("spotify", tr("Sign in to Spotify").into()),
            _ => ("google", tr("Sign in to YouTube Music").into()),
        };
        self.waiting(false, "");
        self.show_site(site, &title, Some(which));
    }

    /// Una pagina dei servizi collegati. Se qui non si può, nel browser del computer.
    pub(super) fn visit(&self, address: &str) {
        if self.app.upgrade().is_some_and(|app| app.global::<Accounts>().get_window()) && address.starts_with("https://") {
            self.show_site(address, tr("Web page"), None);
        } else {
            self.open_browser(address);
        }
    }

    fn open_browser(&self, address: &str) {
        if !share::open_outside(address) {
            self.copy(address, tr("Couldn't open the browser: address copied"));
        }
    }

    pub(super) fn show_site(&self, address: &str, title: &str, who: Option<Dialog>) {
        self.close_site();
        let turn = self.sites.turn.get();
        self.sites.who.set(who);
        self.sites.address.replace(address.into());
        // Se le immagini arrivano più in fretta di quanto si mostrano, conta l'ultima.
        let latest: Arc<Mutex<Option<Picture>>> = Arc::default();
        let page = Browser::open(address, move |seen| match seen {
            Seen::Frame { width, height, pixels } => {
                if latest.lock().unwrap().replace((width, height, pixels)).is_none() {
                    let latest = latest.clone();
                    on_screen(move |e| {
                        let picture = latest.lock().unwrap().take();
                        if let Some(picture) = picture.filter(|_| e.sites.turn.get() == turn) {
                            e.show_picture(picture);
                        }
                    });
                }
            }
            seen => on_screen(move |e| {
                if e.sites.turn.get() == turn {
                    e.site_says(seen);
                }
            }),
        });
        let Some(page) = page else { return self.no_site() };
        page.focus();
        self.sites.page.replace(Some(page));
        self.ui(|app| {
            let site = app.global::<Site>();
            site.set_title(title.into());
            site.set_place(if who.is_some() { "" } else { host(address) }.into());
            site.set_outside(who.is_none());
            site.set_wide(who.and_then(china::service).is_some());
            site.set_open(true);
        });
        let (w, h, _) = self.sites.room.get();
        self.site_room(w, h);
    }

    fn show_picture(&self, (width, height, pixels): Picture) {
        let picture = Image::from_rgb8(SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(&pixels, width, height));
        self.ui(|app| {
            let site = app.global::<Site>();
            site.set_picture(picture);
            site.set_ready(true);
        });
    }

    fn site_says(&self, seen: Seen) {
        match seen {
            Seen::Place(address) => {
                self.ui(|app| app.global::<Site>().set_place(host(&address).into()));
                if self.sites.who.get().is_none() {
                    self.sites.address.replace(address);
                }
            }
            Seen::Returned(address) => {
                self.close_site();
                self.back_from_discord(address);
            }
            Seen::Copied(text) => self.copy(&text, tr("Copied")),
            Seen::Cookie(cookie) => {
                let who = self.sites.who.get();
                self.close_site();
                match who {
                    Some(Dialog::Spotify) => self.login_spotify(cookie),
                    Some(Dialog::Google) => self.login_google(cookie),
                    who => {
                        if let Some(service) = who.and_then(china::service) {
                            self.login_china(service, cookie);
                        }
                    }
                }
            }
            Seen::Left => {
                self.close_site();
                self.waiting(false, "");
            }
            Seen::Closed => {
                self.close_site();
                self.waiting(false, tr("The page closed by itself: try again"));
                if self.sites.who.get() == Some(Dialog::Discord) {
                    self.toast(tr("The page closed by itself: try again"));
                }
            }
            Seen::Unavailable => {
                let (who, address) = (self.sites.who.get(), self.sites.address.borrow().clone());
                self.no_site();
                if who.is_none() {
                    self.open_browser(&address);
                }
            }
            Seen::Frame { .. } => {}
        }
    }

    fn no_site(&self) {
        self.close_site();
        self.ui(|app| app.global::<Accounts>().set_window(false));
        if self.sites.who.get() == Some(Dialog::Discord) {
            self.toast(&trf!("The page can't open here: it needs {}", tr(kalulu_token::NEEDED)));
        }
        self.waiting(false, &trf!("The page can't open here: it needs {}. You can paste the cookie meanwhile", tr(kalulu_token::NEEDED)));
    }

    fn close_site(&self) {
        self.sites.turn.set(self.sites.turn.get().wrapping_add(1));
        self.sites.page.take();
        self.ui(|app| {
            let site = app.global::<Site>();
            site.set_open(false);
            site.set_ready(false);
            site.set_picture(Image::default());
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_become_those_of_x11() {
        assert_eq!(x_key("a"), Some(0x61));
        assert_eq!(x_key("è"), Some(0xe8));
        assert_eq!(x_key("€"), Some(0x0100_20ac));
        assert_eq!(x_key(&SharedString::from(Key::Return)), Some(0xff0d));
        assert_eq!(x_key(&SharedString::from(Key::LeftArrow)), Some(0xff51));
        assert_eq!(x_key(&SharedString::from(Key::Shift)), None);
        assert_eq!(x_key(""), None);
    }

    #[test]
    fn only_the_name_of_the_site_is_shown() {
        assert_eq!(host("https://accounts.google.com/v3/signin?x=1"), "accounts.google.com");
        // Non ci si fa imbrogliare da un nome messo davanti.
        assert_eq!(host("https://accounts.google.com@altro.it/a"), "altro.it");
    }
}
