//! NetEase Cloud Music e QQ Music dentro a Kalulu: accesso, righe della Home, ricerca e pagine.

use super::*;
use kalulu_cina::{Account, China, Kind as Sort, Row, Service};
use kalulu_lang::{tr, trf};

/// Che cosa si cerca, una voce per filtro.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Scope {
    YouTube(Option<yt::Filter>),
    Spotify,
    China(Service, Option<Sort>),
}

pub(super) fn dialog(service: Service) -> Dialog {
    match service {
        Service::NetEase => Dialog::Netease,
        Service::Qq => Dialog::Qqmusic,
    }
}

pub(super) fn service(dialog: Dialog) -> Option<Service> {
    Service::ALL.into_iter().find(|s| self::dialog(*s) == dialog)
}

/// I filtri della ricerca coi loro nomi.
pub(super) fn scopes(choices: &Choices, spotify: bool) -> Vec<(&'static str, Scope)> {
    if let Some(only) = choices.china_only() {
        return [
            (tr("All"), None),
            (tr("Songs"), Some(Sort::Songs)),
            (tr("Albums"), Some(Sort::Albums)),
            (tr("Artists"), Some(Sort::Artists)),
            (tr("Playlists"), Some(Sort::Playlists)),
        ]
        .map(|(name, sort)| (name, Scope::China(only, sort)))
        .into();
    }
    let web = |name, filter| (name, Scope::YouTube(filter));
    let mut all = vec![
        web(tr("All"), None),
        web(tr("Songs"), Some(yt::Filter::Songs)),
        web(tr("Video"), Some(yt::Filter::Videos)),
        web(tr("Albums"), Some(yt::Filter::Albums)),
        web(tr("Artists"), Some(yt::Filter::Artists)),
        web(tr("Playlists"), Some(yt::Filter::Playlists)),
        web(tr("Podcasts"), Some(yt::Filter::Podcasts)),
    ];
    if spotify {
        all.push(("Spotify", Scope::Spotify));
    }
    all.extend(choices.china.iter().map(|s| (s.name(), Scope::China(*s, None))));
    all
}

/// La pagina di un album, di un artista o di una playlist, se è di uno dei due servizi.
pub(super) fn contents(china: &China, data: &Data, found: &Found) -> Option<Result<Contents, String>> {
    let id = found.id();
    Service::of(id)?;
    let page = match found {
        Found::Album(_) => china.album(id),
        Found::Artist(_) => china.artist(id),
        Found::Playlist(_) => china.playlist(id),
        _ => return None,
    };
    let page = match page {
        Ok(page) => page,
        // Un album salvato si apre anche senza rete.
        Err(e) => {
            let own = if matches!(found, Found::Album(_)) { data.album_songs(id).unwrap_or_default() } else { Vec::new() };
            return Some(if own.is_empty() { Err(e.to_string()) } else { Ok(Contents { songs: own, ..Default::default() }) });
        }
    };
    let albums = yt::Section {
        title: Some(tr("Albums").into()),
        items: page.albums.into_iter().map(Found::Album).collect(),
        ..Default::default()
    };
    Some(Ok(Contents { item: page.item, songs: page.songs, related: vec![albums], ..Default::default() }))
}

fn title(service: Service, row: Row) -> String {
    let name = service.name();
    match row {
        Row::Mine => trf!("Your playlists on {name}", name = name),
        Row::Daily => trf!("Today on {name}", name = name),
        Row::Recommended => trf!("Playlists from {name}", name = name),
        Row::Charts => trf!("{name} charts", name = name),
    }
}

impl Choices {
    /// Vale solo se il servizio è acceso.
    pub fn china_only(&self) -> Option<Service> {
        self.china_only.filter(|s| self.china.contains(s))
    }

    pub fn use_china(&mut self, service: Service, on: bool) {
        self.china.retain(|s| *s != service);
        if on {
            self.china.push(service);
            self.china.sort_by_key(|s| s.key());
        } else if self.china_only == Some(service) {
            self.china_only = None;
        }
    }

    /// Uno solo alla volta, Spotify compreso.
    pub fn set_china_only(&mut self, service: Service, on: bool) {
        if on {
            self.use_china(service, true);
            self.spotify_only = false;
        }
        self.china_only = on.then_some(service);
    }
}

impl Engine {
    /// Legge le righe dei servizi accesi. Quelle di prima restano finché non arrivano le nuove.
    pub(super) fn load_china(&self) {
        let on = self.saved.borrow().choices.china.clone();
        self.china_rows.borrow_mut().retain(|r| on.contains(&r.0));
        for service in on {
            let china = self.china.clone();
            work(move || china.home(service), move |e, rows| {
                // Intanto può essere stato spento.
                if !e.saved.borrow().choices.china.contains(&service) {
                    return;
                }
                match rows {
                    Ok(rows) => {
                        let mut all = e.china_rows.borrow_mut();
                        all.retain(|r| r.0 != service);
                        all.extend(rows.into_iter().map(|(row, section)| (service, row, section)));
                        all.sort_by_key(|r| r.0.key());
                        drop(all);
                        e.china_error.take();
                    }
                    Err(error) => drop(e.china_error.replace(Some(trf!("{name}: {error}", name = service.name(), error = error)))),
                }
                e.show_home();
            });
        }
    }

    pub(super) fn china_shelves(&self) -> Vec<HomeShelf> {
        let only = self.saved.borrow().choices.china_only();
        let rows = self.china_rows.borrow();
        let wanted = rows.iter().filter(|r| only.is_none_or(|o| o == r.0));
        wanted
            .map(|(service, row, section)| HomeShelf {
                key: format!("{}:{row:?}", service.key()).into(),
                title: title(*service, *row).into(),
                style: if *row == Row::Daily { 2 } else { 1 },
                rows: 4,
                items: self.items(&section.items),
                ..Default::default()
            })
            .collect()
    }

    /// I servizi accesi sono cambiati: Home e ricerca li seguono.
    pub(super) fn china_changed(&self) {
        self.show_accounts();
        self.load_china();
        self.show_home();
    }

    pub(super) fn login_china(&self, service: Service, cookie: String) {
        let china = self.china.clone();
        self.waiting(true, "");
        work(
            move || china.who(service, &cookie),
            move |e, who| match who {
                Ok(who) => {
                    e.china.set_account(service, Some(who.clone()));
                    e.access.set_china(service, Some(who));
                    e.saved.borrow_mut().choices.use_china(service, true);
                    e.save_settings();
                    e.logged_in();
                    e.load_china();
                }
                Err(error) => e.waiting(false, &trf!("Couldn't sign in: {error}", error = error)),
            },
        );
    }

    pub(super) fn logout_china(&self, service: Service) {
        self.china.set_account(service, None);
        self.access.set_china(service, None);
        self.china_rows.borrow_mut().retain(|r| r.0 != service);
        self.show_home();
        self.load_china();
    }

    pub(super) fn china_account(&self, service: Service) -> Option<Account> {
        self.china.account(service)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_service_fills_everything() {
        let mut c = Choices { spotify_only: true, ..Default::default() };
        assert_eq!(scopes(&c, false).len(), 7);
        c.use_china(Service::Qq, true);
        c.use_china(Service::NetEase, true);
        let names: Vec<_> = scopes(&c, true).into_iter().map(|s| s.0).collect();
        assert_eq!(names[7..], ["Spotify", "NetEase Cloud Music", "QQ Music"]);
        c.set_china_only(Service::Qq, true);
        assert!(!c.spotify_only);
        assert!(scopes(&c, true).iter().all(|s| matches!(s.1, Scope::China(Service::Qq, _))));
        c.set_china_only(Service::NetEase, true);
        assert_eq!(c.china_only(), Some(Service::NetEase));
        // Spento il servizio non resta una Home vuota.
        c.use_china(Service::NetEase, false);
        assert_eq!((c.china_only(), scopes(&c, false).len()), (None, 8));
    }

    #[test]
    fn every_service_has_its_window() {
        for s in Service::ALL {
            assert_eq!(service(dialog(s)), Some(s));
        }
        assert_eq!(service(Dialog::Spotify), None);
    }
}
