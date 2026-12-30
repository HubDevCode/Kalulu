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
    /// Tutti quelli con «Solo» acceso.
    Together(Option<Sort>),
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

/// I servizi con «Solo» acceso: riempiono insieme Home e ricerca al posto di YouTube Music.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Only {
    pub(super) spotify: bool,
    pub(super) china: Vec<Service>,
}

impl Only {
    /// Cerca dappertutto insieme. Se un servizio non risponde bastano gli altri.
    pub(super) fn search(&self, spotify: &kalulu_spotify::Spotify, china: &China, text: &str, sort: Option<Sort>) -> Result<Hits, String> {
        let (first, others) = std::thread::scope(|s| {
            let jobs: Vec<_> = self.china.iter().map(|&service| s.spawn(move || match sort {
                Some(sort) => china.search(service, text, sort, 50),
                None => china.search_all(service, text),
            })).collect();
            let first = self.spotify.then(|| kalulu_spotify::Results::find(spotify, text).map_err(|e| e.to_string()));
            let others: Vec<_> = jobs.into_iter().map(|j| j.join().unwrap_or(Err(kalulu_cina::Error::Network)).map_err(|e| e.to_string())).collect();
            (first, others)
        });
        let errors: Vec<&String> = first.iter().filter_map(|r| r.as_ref().err()).chain(others.iter().filter_map(|r| r.as_ref().err())).collect();
        if errors.len() == usize::from(self.spotify) + self.china.len()
            && let Some(error) = errors.first()
        {
            return Err(error.to_string());
        }
        Ok(Hits::Together { spotify: first.and_then(Result::ok), china: others.into_iter().flatten().collect(), sort })
    }
}

/// Lo stesso brano su due servizi: titolo e primo artista uguali, e quasi la stessa durata.
fn same(a: &Item, b: &Item) -> bool {
    let name = |i: &Item| {
        let artist = i.song.artist.split([',', '/', '、']).next().unwrap_or_default().to_owned();
        (kalulu_spotify::matching::normalize(&i.song.title), kalulu_spotify::matching::normalize(&artist))
    };
    let seconds = |i: &Item| i.song.length.split(':').try_fold(0i32, |all, part| Some(all * 60 + part.parse::<i32>().ok()?));
    let near = matches!((seconds(a), seconds(b)), (Some(a), Some(b)) if (a - b).abs() <= 2);
    a.kind == Kind::Song && b.kind == Kind::Song && near && name(a) == name(b)
}

/// Un po' da ogni servizio, a turno, tenendo insieme brani, artisti, album e playlist. Un brano uguale si mostra una volta.
pub(super) fn mixed(all: Vec<Vec<Item>>, sort: Option<Sort>) -> Vec<Item> {
    let kinds = match sort {
        None => vec![Kind::Song, Kind::Artist, Kind::Album, Kind::Playlist],
        Some(Sort::Songs) => vec![Kind::Song],
        Some(Sort::Artists) => vec![Kind::Artist],
        Some(Sort::Albums) => vec![Kind::Album],
        Some(Sort::Playlists) => vec![Kind::Playlist],
    };
    let mut mix: Vec<Item> = Vec::new();
    for kind in kinds {
        let rows: Vec<Vec<&Item>> = all.iter().map(|l| l.iter().filter(|i| i.kind == kind).collect()).collect();
        for at in 0..rows.iter().map(Vec::len).max().unwrap_or(0) {
            for item in rows.iter().filter_map(|r| r.get(at)) {
                if !mix.iter().any(|m| same(m, item)) {
                    mix.push((*item).clone());
                }
            }
        }
    }
    mix
}

/// I filtri della ricerca coi loro nomi.
pub(super) fn scopes(choices: &Choices, spotify: bool) -> Vec<(&'static str, Scope)> {
    if let Some(only) = choices.only(spotify) {
        // Uno solo basta a sé; se sono di più c'è anche una voce per ognuno.
        let one = if let (false, [service]) = (only.spotify, only.china.as_slice()) { Some(*service) } else { None };
        let mut all: Vec<_> = [
            (tr("All"), None),
            (tr("Songs"), Some(Sort::Songs)),
            (tr("Albums"), Some(Sort::Albums)),
            (tr("Artists"), Some(Sort::Artists)),
            (tr("Playlists"), Some(Sort::Playlists)),
        ]
        .map(|(name, sort)| (name, one.map_or(Scope::Together(sort), |s| Scope::China(s, sort))))
        .into();
        if usize::from(only.spotify) + only.china.len() > 1 {
            all.extend(only.spotify.then_some(("Spotify", Scope::Spotify)));
            all.extend(only.china.iter().map(|s| (s.name(), Scope::China(*s, None))));
        }
        return all;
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
    if spotify && choices.use_spotify {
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
    /// Valgono solo se il servizio è acceso.
    pub fn china_only(&self) -> Vec<Service> {
        self.china.iter().copied().filter(|s| self.china_alone.contains(s)).collect()
    }

    /// I servizi che prendono il posto di YouTube Music, se ce n'è almeno uno. Spotify conta solo con l'accesso fatto.
    pub(super) fn only(&self, spotify: bool) -> Option<Only> {
        let only = Only { spotify: spotify && self.use_spotify && self.spotify_home && self.spotify_only, china: self.china_only() };
        (only != Only::default()).then_some(only)
    }

    pub fn use_china(&mut self, service: Service, on: bool) {
        self.china.retain(|s| *s != service);
        if on {
            self.china.push(service);
            self.china.sort_by_key(|s| s.key());
        } else {
            self.china_alone.retain(|s| *s != service);
        }
    }

    /// Se ne possono accendere quanti se ne vuole: compaiono tutti insieme.
    pub fn set_china_only(&mut self, service: Service, on: bool) {
        self.china_alone.retain(|s| *s != service);
        if on {
            self.use_china(service, true);
            self.china_alone.push(service);
        }
    }
}

impl Engine {
    pub(super) fn only(&self) -> Option<Only> {
        let signed_in = self.app.upgrade().is_some_and(|app| !app.global::<Accounts>().get_spotify().is_empty());
        let mut only = self.saved.borrow().choices.only(signed_in)?;
        // Di un brano uguale resta quello del servizio dove si è entrati.
        only.china.sort_by_key(|s| self.china.account(*s).is_none());
        Some(only)
    }

    pub(super) fn spotify_hits(&self, r: &kalulu_spotify::Results) -> Vec<Item> {
        let tracks = r.tracks.iter().map(|t| Item { kind: Kind::Song, song: self.track(t) });
        let cards = r.artists.iter().chain(&r.albums).chain(&r.playlists).map(|c| self.card(c));
        tracks.chain(cards).collect()
    }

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
        let only = self.only();
        let rows = self.china_rows.borrow();
        let mut wanted: Vec<_> = rows.iter().filter(|r| only.as_ref().is_none_or(|o| o.china.contains(&r.0))).collect();
        // Insieme si leggono per argomento: prima le proprie playlist di tutti, in fondo le classifiche.
        wanted.sort_by_key(|r| if only.is_some() { r.1 as u8 } else { 0 });
        wanted
            .into_iter()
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
    fn the_chosen_services_fill_everything_together() {
        let mut c = Choices { spotify_only: true, ..Default::default() };
        // Senza l'accesso a Spotify il suo «Solo» non svuota niente.
        assert_eq!((c.only(false), scopes(&c, false).len()), (None, 7));
        assert_eq!(scopes(&c, true).len(), 5);
        c.spotify_only = false;
        c.use_china(Service::Qq, true);
        c.use_china(Service::NetEase, true);
        let names: Vec<_> = scopes(&c, true).into_iter().map(|s| s.0).collect();
        assert_eq!(names[7..], ["Spotify", "NetEase Cloud Music", "QQ Music"]);
        c.set_china_only(Service::Qq, true);
        assert!(scopes(&c, true).iter().all(|s| matches!(s.1, Scope::China(Service::Qq, _))));
        c.set_china_only(Service::NetEase, true);
        c.spotify_only = true;
        assert_eq!(c.only(true), Some(Only { spotify: true, china: vec![Service::NetEase, Service::Qq] }));
        let all = scopes(&c, true);
        assert!(all[..5].iter().all(|s| matches!(s.1, Scope::Together(_))));
        assert_eq!(all[5..].iter().map(|s| s.0).collect::<Vec<_>>(), ["Spotify", "NetEase Cloud Music", "QQ Music"]);
        // Spotify spento nelle impostazioni, l'account c'è ancora.
        c.use_spotify = false;
        assert_eq!(c.only(true).map(|o| o.spotify), Some(false));
        c.use_spotify = true;
        // Spento un servizio restano gli altri, e spenti tutti torna YouTube Music.
        c.use_china(Service::NetEase, false);
        assert_eq!(c.china_only(), [Service::Qq]);
        c.use_china(Service::Qq, false);
        c.spotify_only = false;
        assert_eq!((c.only(true), scopes(&c, false).len()), (None, 7));
    }

    #[test]
    fn results_take_turns_and_never_repeat() {
        let item = |kind, id: &str, title: &str, artist: &str, length: &str| Item {
            kind,
            song: Song { id: id.into(), title: title.into(), artist: artist.into(), length: length.into(), ..Default::default() },
        };
        let song = |id, title, artist, length| item(Kind::Song, id, title, artist, length);
        let one = vec![song("a1", "晴天", "周杰伦", "4:29"), song("a2", "稻香", "周杰伦", "3:43"), item(Kind::Album, "a3", "叶惠美", "周杰伦", "")];
        let two = vec![song("b1", "晴天", "周杰伦, 某人", "4:30"), song("b2", "晴天", "周杰伦", "5:10"), item(Kind::Artist, "b3", "周杰伦", "", "")];
        let ids = |sort| mixed(vec![one.clone(), two.clone()], sort).into_iter().map(|i| i.song.id.to_string()).collect::<Vec<_>>();
        assert_eq!(ids(None), ["a1", "a2", "b2", "b3", "a3"]);
        assert_eq!(ids(Some(Sort::Albums)), ["a3"]);
    }

    #[test]
    fn every_service_has_its_window() {
        for s in Service::ALL {
            assert_eq!(service(dialog(s)), Some(s));
        }
        assert_eq!(service(Dialog::Spotify), None);
    }
}
