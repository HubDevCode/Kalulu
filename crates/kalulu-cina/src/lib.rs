//! NetEase Cloud Music e QQ Music. Ricerca, album, artisti, playlist, classifiche e testi vengono da loro;
//! l'audio anche, quando l'account di chi ascolta lo permette. Altrimenti si cerca lo stesso brano su YouTube Music.
//!
//! Le richieste seguono quelle di `netease-qq-music-api` (MIT, AstronW) e `QQMusicApi` (GPL-3.0, L-1124).
//! Le chiamate aspettano la rete: vanno fatte da un thread di lavoro.

mod audio;
mod netease;
mod qq;
mod twin;

use kalulu_data::Data;
use kalulu_lang::tr;
use kalulu_youtube::YouTube;
use kalulu_youtube::elsewhere;
use kalulu_youtube::pages::{Album, Artist, Item, Playlist, Section, Song};
use md5::Digest;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Service {
    NetEase,
    Qq,
}

impl Service {
    pub const ALL: [Self; 2] = [Self::NetEase, Self::Qq];

    pub fn name(self) -> &'static str {
        match self {
            Self::NetEase => "NetEase Cloud Music",
            Self::Qq => "QQ Music",
        }
    }

    /// Il nome breve, per codici e impostazioni.
    pub fn key(self) -> &'static str {
        match self {
            Self::NetEase => "netease",
            Self::Qq => "qqmusic",
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Self::NetEase => elsewhere::NETEASE,
            Self::Qq => elsewhere::QQ,
        }
    }

    /// Di chi è un codice, e com'è scritto da loro.
    pub fn of(id: &str) -> Option<(Self, &str)> {
        Self::ALL.into_iter().find_map(|s| Some((s, id.strip_prefix(s.prefix())?)))
    }

    pub(crate) fn id(self, own: &str) -> String {
        format!("{}{own}", self.prefix())
    }
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("{}", tr("no connection"))]
    Network,
    #[error("{}", tr("the sign-in isn't valid or has expired"))]
    SignedOut,
    #[error("{}", tr("the service is limiting requests, try again later"))]
    Busy,
    #[error("{0}")]
    Refused(String),
}

pub(crate) type Result<T, E = Error> = std::result::Result<T, E>;

impl From<ureq::Error> for Error {
    fn from(error: ureq::Error) -> Self {
        match error {
            ureq::Error::StatusCode(code) => Self::Refused(format!("HTTP {code}")),
            ureq::Error::Json(_) => Self::Refused(tr("unreadable answer").into()),
            _ => Self::Network,
        }
    }
}

/// Chi è entrato. Il cookie resta su questo computer.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Account {
    pub cookie: String,
    pub id: String,
    pub name: String,
    pub photo: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Songs,
    Albums,
    Artists,
    Playlists,
}

/// Una pagina aperta: un album, un artista o una playlist.
#[derive(Debug, Clone, Default)]
pub struct Page {
    pub item: Option<Item>,
    pub songs: Vec<Song>,
    pub albums: Vec<Album>,
}

/// Un testo com'è scritto da loro.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Words {
    pub lines: String,
    /// Coi tempi di ogni parola, nel formato di NetEase.
    pub timed: String,
    pub translated: String,
}

/// Le righe della Home. I titoli li sceglie chi le mostra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Mine,
    Daily,
    Recommended,
    Charts,
}

/// Copiarlo costa poco: le copie condividono account e connessioni.
#[derive(Clone)]
pub struct China(Arc<Inner>);

struct Inner {
    agent: ureq::Agent,
    /// Per l'audio: un brano intero può metterci più di una richiesta normale.
    media: ureq::Agent,
    guid: String,
    /// Chi siamo per NetEase: sempre lo stesso, come un programma installato.
    device: String,
    accounts: Mutex<[Option<Account>; 2]>,
    /// Con «solo» acceso i consigli non escono dal servizio.
    /// Home e ricerca vengono dai servizi scelti e non da YouTube Music.
    alone: AtomicBool,
    youtube: YouTube,
    data: Data,
}

fn at(service: Service) -> usize {
    service as usize
}

impl China {
    pub fn new(youtube: YouTube, data: Data) -> Self {
        data.drop_older(COPIES, COPY_MS).ok();
        let agent = |limit| {
            ureq::Agent::config_builder()
                .timeout_connect(Some(Duration::from_secs(8)))
                .timeout_recv_response(Some(Duration::from_secs(15)))
                .timeout_global(limit)
                .build()
                .into()
        };
        Self(Arc::new(Inner {
            agent: agent(Some(Duration::from_secs(20))),
            media: agent(None),
            guid: identity(&data, "qq", 32),
            device: identity(&data, "netease", 52),
            accounts: Mutex::default(),
            alone: AtomicBool::default(),
            youtube,
            data,
        }))
    }

    pub fn account(&self, service: Service) -> Option<Account> {
        self.0.accounts.lock().unwrap()[at(service)].clone()
    }

    pub fn set_account(&self, service: Service, account: Option<Account>) {
        self.0.accounts.lock().unwrap()[at(service)] = account;
    }

    pub fn set_alone(&self, alone: bool) {
        self.0.alone.store(alone, Ordering::Relaxed);
    }

    /// Prova un cookie e dice di chi è. Non lo tiene: lo decide chi chiama.
    pub fn who(&self, service: Service, cookie: &str) -> Result<Account> {
        match service {
            Service::NetEase => self.netease_who(cookie),
            Service::Qq => self.qq_who(cookie),
        }
    }

    pub fn search(&self, service: Service, text: &str, kind: Kind, limit: usize) -> Result<Vec<Item>> {
        match service {
            Service::NetEase => self.netease_search(text, kind, limit),
            Service::Qq => self.qq_search(text, kind, limit),
        }
    }

    /// Un po' di tutto: prima i brani, poi il resto. Basta che risponda una delle ricerche.
    pub fn search_all(&self, service: Service, text: &str) -> Result<Vec<Item>> {
        let kinds = [(Kind::Songs, 30), (Kind::Artists, 6), (Kind::Albums, 10), (Kind::Playlists, 10)];
        let found: Vec<_> = std::thread::scope(|s| {
            let jobs = kinds.map(|(kind, limit)| s.spawn(move || self.search(service, text, kind, limit)));
            jobs.into_iter().map(|j| j.join().unwrap_or(Err(Error::Network))).collect()
        });
        if let Some(Err(error)) = found.iter().find(|f| f.is_err()).filter(|_| found.iter().all(|f| f.is_err())) {
            return Err(error.clone());
        }
        Ok(found.into_iter().flatten().flatten().collect())
    }

    pub fn suggestions(&self, service: Service, text: &str) -> Result<Vec<String>> {
        match service {
            Service::NetEase => self.netease_suggestions(text),
            Service::Qq => self.qq_suggestions(text),
        }
    }

    pub fn album(&self, id: &str) -> Result<Page> {
        match Service::of(id) {
            Some((Service::NetEase, id)) => self.netease_album(id),
            Some((Service::Qq, id)) => self.qq_album(id),
            None => Err(missing()),
        }
    }

    pub fn artist(&self, id: &str) -> Result<Page> {
        match Service::of(id) {
            Some((Service::NetEase, id)) => self.netease_artist(id),
            Some((Service::Qq, id)) => self.qq_artist(id),
            None => Err(missing()),
        }
    }

    /// Tutti i brani, anche delle playlist lunghe.
    pub fn playlist(&self, id: &str) -> Result<Page> {
        match Service::of(id) {
            Some((Service::NetEase, id)) => self.netease_playlist(id),
            Some((Service::Qq, id)) => self.qq_playlist(id),
            None => Err(missing()),
        }
    }

    pub fn words(&self, id: &str) -> Result<Option<Words>> {
        let words = match Service::of(id) {
            Some((Service::NetEase, id)) => self.netease_words(id)?,
            Some((Service::Qq, id)) => self.qq_words(id)?,
            None => return Ok(None),
        };
        Ok(Some(words).filter(|w| !w.lines.trim().is_empty() || !w.timed.trim().is_empty()))
    }

    /// Le righe della Home. Quelle che non arrivano mancano; sbaglia solo se non arriva niente.
    pub fn home(&self, service: Service) -> Result<Vec<(Row, Section)>> {
        type Read = fn(&China) -> Result<Vec<Item>>;
        let mut rows: Vec<(Row, Read)> = Vec::new();
        let signed = self.account(service).is_some();
        match service {
            Service::NetEase => {
                if signed {
                    rows.extend([(Row::Mine, Self::netease_mine as Read), (Row::Daily, Self::netease_daily)]);
                }
                rows.extend([(Row::Recommended, Self::netease_recommended as Read), (Row::Charts, Self::netease_charts)]);
            }
            Service::Qq => {
                if signed {
                    rows.push((Row::Mine, Self::qq_mine));
                }
                rows.extend([(Row::Recommended, Self::qq_recommended as Read), (Row::Charts, Self::qq_charts)]);
            }
        }
        let found: Vec<_> = std::thread::scope(|s| {
            let jobs: Vec<_> = rows.iter().map(|(row, read)| (*row, s.spawn(move || read(self)))).collect();
            jobs.into_iter().map(|(row, j)| (row, j.join().unwrap_or(Err(Error::Network)))).collect()
        });
        if let Some((_, Err(error))) = found.first().filter(|_| found.iter().all(|f| f.1.is_err())) {
            return Err(error.clone());
        }
        let full = found.into_iter().filter_map(|(row, items)| Some((row, items.ok().filter(|i| !i.is_empty())?)));
        Ok(full.map(|(row, items)| (row, Section { items, ..Default::default() })).collect())
    }
}

const DEVICES: &str = "cina-dispositivo";
const COPIES: &str = "cina-copie";
/// Le copie servono solo quando il servizio non risponde.
const COPY_MS: i64 = 14 * 24 * 3_600_000;
/// Risposte più lunghe non si tengono.
const COPY_LEN: usize = 2 << 20;

/// Un codice a caso, scelto la prima volta e poi tenuto.
fn identity(data: &Data, name: &str, len: usize) -> String {
    let known: Option<String> = data.get(DEVICES, name).ok().flatten();
    known.unwrap_or_else(|| {
        let mut new = qq::guid() + &qq::guid();
        new.truncate(len);
        data.put(DEVICES, name, &new).ok();
        new
    })
}

impl China {
    /// Fa una lettura e riprova se il servizio inciampa. Se non risponde più vale l'ultima copia buona.
    fn steady(&self, what: &str, ask: impl Fn() -> Result<Value>) -> Result<Value> {
        // Gli indirizzi dell'audio scadono, le ricerche sono troppe: non si copiano.
        let copied = !["player/url", "UrlGetVkey", "search", "Search", "SmartBox"].iter().any(|w| what.contains(w));
        let key = format!("{:x}", md5::Md5::digest(what));
        let mut wait = 400;
        let error = loop {
            match ask() {
                Ok(reply) => {
                    if copied && reply.to_string().len() < COPY_LEN {
                        self.0.data.put(COPIES, &key, &reply).ok();
                    }
                    return Ok(reply);
                }
                Err(Error::Network | Error::Busy) if wait < 1500 => {
                    std::thread::sleep(Duration::from_millis(wait));
                    wait *= 3;
                }
                Err(error) => break error,
            }
        };
        if !copied || error == Error::SignedOut {
            return Err(error);
        }
        let copy: Option<(Value, i64)> = self.0.data.get_with_age(COPIES, &key).ok().flatten();
        copy.filter(|c| c.1 < COPY_MS).map(|c| c.0).ok_or(error)
    }
}

fn missing() -> Error {
    Error::Refused(tr("this page isn't there any more").into())
}

/// La pagina di un album, un artista o una playlist sul sito da cui viene.
pub fn address(item: &Item) -> Option<String> {
    let (service, id) = Service::of(item.id())?;
    let chart = id.strip_prefix("top");
    Some(match (service, item) {
        (_, Item::Song(_)) => return elsewhere::song_page(item.id()),
        (Service::NetEase, Item::Album(_)) => format!("https://music.163.com/album?id={id}"),
        (Service::NetEase, Item::Artist(_)) => format!("https://music.163.com/artist?id={id}"),
        (Service::NetEase, Item::Playlist(_)) => format!("https://music.163.com/playlist?id={id}"),
        (Service::Qq, Item::Album(_)) => format!("https://y.qq.com/n/ryqq/albumDetail/{id}"),
        (Service::Qq, Item::Artist(_)) => format!("https://y.qq.com/n/ryqq/singer/{id}"),
        (Service::Qq, Item::Playlist(_)) => chart.map_or_else(|| format!("https://y.qq.com/n/ryqq/playlist/{id}"), |c| format!("https://y.qq.com/n/ryqq/toplist/{c}")),
        _ => return None,
    })
}

/// Un numero o un testo, com'è scritto; vuoto se manca o è zero.
fn text(value: &Value) -> String {
    match value {
        Value::String(s) => s.trim().into(),
        Value::Number(n) if n.as_i64() != Some(0) => n.to_string(),
        _ => String::new(),
    }
}

fn full(text: String) -> Option<String> {
    Some(text).filter(|t| !t.is_empty())
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn https(url: String) -> String {
    match url.strip_prefix("http://") {
        Some(rest) => format!("https://{rest}"),
        None => url,
    }
}

/// Il valore di un cookie dentro alla riga copiata.
fn cookie_value<'a>(cookie: &'a str, name: &str) -> Option<&'a str> {
    cookie.split(';').find_map(|c| c.trim().strip_prefix(name)?.strip_prefix('=')).map(str::trim).filter(|v| !v.is_empty())
}

fn playlist(service: Service, id: String, title: String, image: String, count: Option<u64>, author: String) -> Option<Item> {
    if id.is_empty() || title.is_empty() {
        return None;
    }
    Some(Item::Playlist(Playlist {
        id: service.id(&id),
        title,
        thumbnail: full(https(image)),
        subtitle: full(author).or(Some(service.name().into())),
        count: count.filter(|c| *c > 0).map(|c| c.to_string()),
        ..Default::default()
    }))
}

fn artist_item(service: Service, id: String, title: String, image: String) -> Option<Item> {
    (!id.is_empty() && !title.is_empty()).then(|| {
        Item::Artist(Artist { id: service.id(&id), title, thumbnail: full(https(image)), ..Default::default() })
    })
}

#[cfg(test)]
mod tests;
