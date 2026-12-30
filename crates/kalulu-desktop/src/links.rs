//! I link che Kalulu sa aprire, scritti da YouTube, da Meld o da Kalulu, e quelli da condividere.

#[cfg_attr(windows, path = "windows/register.rs")]
#[cfg_attr(not(windows), path = "links/register.rs")]
mod register;

#[cfg(not(any(windows, target_os = "android", target_os = "ios")))]
pub(crate) use register::icon;
#[cfg(target_os = "linux")]
pub(crate) use register::unlist;
pub use register::{register, set_icon};
use std::net::SocketAddrV4;
use url::Url;

const MUSIC: &str = "https://music.youtube.com";
/// Quelli di Meld portano agli stessi posti.
const SCHEMES: [&str; 2] = ["kalulu://", "metrolist://"];
/// Il nostro sito: `/insieme/` è la pagina degli inviti.
const SITE: &str = "kalulu.vercel.app";
/// Un link può contenerne un altro, ma non all'infinito.
const MAX_NESTED: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    Song {
        id: String,
        start_ms: u64,
    },
    Playlist(String),
    Album(String),
    Artist(String),
    Podcast(String),
    /// L'invito a una stanza di Insieme.
    Room(String),
    /// Un'immagine o un video da prendere da un Kalulu nella stessa rete.
    Gift(Gift),
}

/// Ciò che un altro Kalulu tiene pronto da condividere, per pochi minuti.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gift {
    pub at: SocketAddrV4,
    pub key: String,
    pub film: bool,
}

impl Gift {
    /// Quello che sta dopo `share?`, o dopo il cancelletto nella pagina del sito.
    pub fn query(&self) -> String {
        format!("at={}&key={}&film={}", self.at, self.key, u8::from(self.film))
    }

    /// Solo dalla rete di casa e solo con una parola segreta come le nostre: un link può arrivare da qualunque sito.
    fn parse(query: &str) -> Option<Self> {
        let url = Url::parse(&format!("https://interno/?{query}")).ok()?;
        let at: SocketAddrV4 = parameter(&url, "at")?.parse().ok()?;
        let key = parameter(&url, "key")?;
        let secret = key.len() == 32 && key.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        let film = parameter(&url, "film").is_some_and(|f| f == "1");
        (at.ip().is_private() && at.port() >= 1024 && secret).then_some(Self { at, key, film })
    }

    pub fn url(&self) -> String {
        format!("http://{}/{}/{}", self.at, self.key, if self.film { "video.mp4" } else { "immagine.png" })
    }
}

impl Link {
    /// Anche scritto a mano, tra virgolette o senza `https://`. `None` se non porta a niente di nostro.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text.trim_matches(['"', '\'']).trim();
        if text.is_empty() || text.contains(char::is_whitespace) {
            return None;
        }
        if let Some(rest) = text.get(..15).filter(|t| t.eq_ignore_ascii_case("kalulu://share?")).map(|_| &text[15..]) {
            return Gift::parse(rest.split('#').next()?).map(Self::Gift);
        }
        let url = resolve(text, MAX_NESTED)?;
        let plain = matches!(url.scheme(), "http" | "https")
            && url.username().is_empty()
            && url.password().is_none();
        let host = url.host_str()?.trim_end_matches('.');
        if !plain {
            return None;
        }
        if is_metrolist(host) || (host == SITE && url.path().starts_with("/insieme")) {
            return room(&url).map(Self::Room);
        }
        youtube(host, &url)
    }

    /// Il link da condividere.
    pub fn share(&self) -> String {
        match self {
            Self::Song { id, start_ms: 0 } => format!("{MUSIC}/watch?v={id}"),
            Self::Song { id, start_ms } => {
                format!("{MUSIC}/watch?v={id}&t={}s", start_ms / 1000)
            }
            Self::Playlist(id) => {
                let id = id.strip_prefix("VL").unwrap_or(id);
                format!("{MUSIC}/playlist?list={id}")
            }
            Self::Album(id) | Self::Podcast(id) => format!("{MUSIC}/browse/{id}"),
            Self::Artist(id) => format!("{MUSIC}/channel/{id}"),
            Self::Room(code) => format!("https://metrolist.cc/party?r={code}"),
            Self::Gift(gift) => format!("kalulu://share?{}", gift.query()),
        }
    }
}

/// Una pagina che apre il brano nel servizio di chi riceve il link.
pub fn song_link(id: &str) -> String {
    format!("https://song.link/y/{id}")
}

fn is_metrolist(host: &str) -> bool {
    host == "metrolist.cc" || host.ends_with(".metrolist.cc")
}

fn is_id(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn parameter(url: &Url, name: &str) -> Option<String> {
    let found = url.query_pairs().find(|(n, _)| n == name);
    found.map(|(_, value)| value.into_owned())
}

fn after_scheme(text: &str) -> Option<&str> {
    SCHEMES.iter().find_map(|scheme| {
        let start = text.get(..scheme.len())?;
        start
            .eq_ignore_ascii_case(scheme)
            .then(|| text[scheme.len()..].trim_start_matches('/'))
    })
}

fn web(text: &str) -> Option<Url> {
    if text.contains("://") {
        Url::parse(text).ok()
    } else {
        Url::parse(&format!("https://{text}")).ok()
    }
}

fn starts_with(text: &str, start: &str) -> bool {
    text.get(..start.len())
        .is_some_and(|t| t.eq_ignore_ascii_case(start))
}

/// Porta i nostri schemi e metrolist.cc agli indirizzi di YouTube. Gli inviti restano su metrolist.cc.
fn resolve(text: &str, depth: usize) -> Option<Url> {
    let nested = |target: &str| resolve(target, depth.checked_sub(1)?);
    if let Some(rest) = after_scheme(text) {
        if starts_with(rest, "open?") {
            let query = Url::parse(&format!("https://interno/?{}", &rest[5..])).ok()?;
            return nested(&parameter(&query, "url")?);
        }
        let hosts = [
            "http://",
            "https://",
            "music.youtube.com",
            "www.youtube.com",
            "youtube.com",
            "youtu.be",
        ];
        if hosts.iter().any(|h| starts_with(rest, h)) {
            return nested(rest);
        }
        return resolve(&format!("https://metrolist.cc/{rest}"), depth);
    }
    let url = web(text)?;
    if !is_metrolist(url.host_str()?.trim_end_matches('.')) {
        return Some(url);
    }
    let path = url.path();
    let after = |start: &str| path.strip_prefix(start)?.split('/').next();
    let with_query = |url: &Url| {
        let mut to = Url::parse(MUSIC).ok()?.join(url.path()).ok()?;
        to.set_query(url.query());
        to.set_fragment(url.fragment());
        Some(to)
    };
    if path == "/open" {
        return nested(&parameter(&url, "url")?);
    }
    if let Some(artist) = after("/artist/") {
        return Url::parse(&format!("{MUSIC}/channel/{artist}")).ok();
    }
    if let Some(album) = after("/album/") {
        return Url::parse(&format!("{MUSIC}/browse/{album}")).ok();
    }
    let same = matches!(path, "/watch" | "/playlist")
        || path.starts_with("/channel/")
        || path.starts_with("/browse/");
    if same { with_query(&url) } else { Some(url) }
}

/// Il codice di una stanza: di otto lettere nei link vecchi, libero in quelli nuovi.
fn room(url: &Url) -> Option<String> {
    let path = url.path().trim_matches('/');
    let (kind, rest) = path.split_once('/').unwrap_or((path, ""));
    let in_path = || rest.split('/').next().map(String::from);
    let code = parameter(url, "r")
        .or_else(|| parameter(url, "code"))
        .or_else(in_path)?;
    let valid = match kind {
        "party" => is_id(&code) && code.len() <= 64,
        "listen" | "listen-together" | "insieme" => {
            code.len() == 8 && code.bytes().all(|b| b.is_ascii_alphanumeric())
        }
        _ => false,
    };
    valid.then(|| code.to_uppercase())
}

fn youtube(host: &str, url: &Url) -> Option<Link> {
    let path = url.path();
    let any = host == "youtube.com" || host.ends_with(".youtube.com");
    if !any && host != "youtu.be" {
        return None;
    }
    let after = |start: &str| path.strip_prefix(start).filter(|id| is_id(id));
    let first = |start: &str| {
        path.strip_prefix(start)?
            .split('/')
            .next()
            .map(String::from)
    };
    let video = if host == "youtu.be" {
        first("/")
    } else if path == "/watch" {
        parameter(url, "v")
    } else {
        ["/shorts/", "/live/", "/embed/"]
            .iter()
            .find_map(|s| first(s))
    };
    if let Some(id) = video {
        return is_id(&id).then(|| Link::Song {
            id,
            start_ms: start_ms(url),
        });
    }
    let music = matches!(host, "music.youtube.com" | "www.music.youtube.com");
    if path == "/playlist" {
        let id = parameter(url, "list").filter(|id| is_id(id))?;
        let album = music && (id.starts_with("OLAK5uy_") || id.starts_with("MPRE"));
        return Some(if album {
            Link::Album(id)
        } else {
            Link::Playlist(id)
        });
    }
    let browse = path.trim_end_matches('/').strip_prefix("/browse/");
    if let Some(id) = browse.filter(|id| is_id(id)) {
        if id.starts_with("MPSP") && id.len() > 4 {
            return Some(Link::Podcast(id.into()));
        }
        return (music && id.starts_with("MPRE")).then(|| Link::Album(id.into()));
    }
    let channel = after("/channel/").filter(|_| music)?;
    Some(Link::Artist(channel.into()))
}

/// Da dove cominciare: `t=143`, `start=143`, `t=1h2m3s` o `#t=2m`. Zero se non si capisce.
fn start_ms(url: &Url) -> u64 {
    let text = parameter(url, "t")
        .or_else(|| parameter(url, "start"))
        .or_else(|| Some(url.fragment()?.strip_prefix("t=")?.to_string()));
    let seconds = text.and_then(|t| seconds(&t));
    seconds.and_then(|s| s.checked_mul(1000)).unwrap_or(0)
}

fn seconds(text: &str) -> Option<u64> {
    let number = |t: &str| -> Option<u64> {
        let digits = !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
        t.parse().ok().filter(|_| digits)
    };
    if let Some(all) = number(text) {
        return Some(all);
    }
    let (mut rest, mut total) = (text, 0u64);
    for (unit, factor) in [('h', 3600), ('m', 60), ('s', 1)] {
        if let Some((amount, after)) = rest.split_once(unit) {
            total = total.checked_add(number(amount)?.checked_mul(factor)?)?;
            rest = after;
        }
    }
    (rest.is_empty() && !text.is_empty()).then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO: &str = "R93xV3v718s";

    fn song(link: &str) -> Option<(String, u64)> {
        match Link::parse(link)? {
            Link::Song { id, start_ms } => Some((id, start_ms)),
            _ => None,
        }
    }

    fn start(link: &str) -> u64 {
        song(link).expect(link).1
    }

    #[test]
    fn brani() {
        for link in [
            "https://www.youtube.com/watch?v=R93xV3v718s&t=0",
            "https://music.youtube.com/watch?v=R93xV3v718s",
            "https://music.youtube.com/watch?v=R93xV3v718s&list=RDAMVMR93xV3v718s",
            "youtu.be/R93xV3v718s?si=x",
            "https://youtube.com/shorts/R93xV3v718s",
            "https://www.youtube.com/live/R93xV3v718s/altro",
            "https://metrolist.cc/watch?v=R93xV3v718s",
            "metrolist://watch?v=R93xV3v718s",
            "kalulu://watch?v=R93xV3v718s",
            "\"KALULU://https://youtu.be/R93xV3v718s\"",
            "kalulu://music.youtube.com/watch?v=R93xV3v718s",
        ] {
            assert_eq!(song(link), Some((VIDEO.into(), 0)), "{link}");
        }
        assert_eq!(
            song("metrolist://watch?v=123456789").unwrap().0,
            "123456789"
        );
    }

    #[test]
    fn un_regalo_solo_dalla_rete_di_casa() {
        let key = "0123456789abcdef0123456789abcdef";
        let link = |at: &str, key: &str| Link::parse(&format!("kalulu://share?at={at}&key={key}&film=1"));
        let gift = Gift { at: "192.168.1.20:41234".parse().unwrap(), key: key.into(), film: true };
        assert_eq!(link("192.168.1.20:41234", key), Some(Link::Gift(gift.clone())));
        assert_eq!(Link::parse(&Link::Gift(gift.clone()).share()), Some(Link::Gift(gift.clone())));
        assert_eq!(gift.url(), format!("http://192.168.1.20:41234/{key}/video.mp4"));
        for bad in ["8.8.8.8:41234", "127.0.0.1:41234", "169.254.1.1:41234", "172.32.0.1:41234", "192.168.1.20:80", "192.168.1.20", "esempio.it:41234", "[::1]:41234", "192.168.1.20:41234@8.8.8.8:80"] {
            assert_eq!(link(bad, key), None, "{bad}");
        }
        for bad in ["", "corta", "../../../../../../../../etc/passw", "0123456789ABCDEF0123456789ABCDEF"] {
            assert_eq!(link("10.0.0.2:41234", bad), None, "{bad}");
        }
        assert_eq!(Link::parse(&format!("https://metrolist.cc/share?at=10.0.0.2:41234&key={key}")), None);
    }

    #[test]
    fn da_dove_cominciare() {
        let url = "https://youtu.be/R93xV3v718s";
        for (end, ms) in [
            ("?t=143s", 143_000),
            ("?start=143", 143_000),
            ("?t=1h2m3s", 3_723_000),
            ("#t=2m", 120_000),
        ] {
            assert_eq!(start(&format!("{url}{end}")), ms, "{end}");
        }
        for bad in [
            "-1",
            "bad",
            "1m2h",
            "",
            "9223372036854775807h",
            "18446744073709551615",
        ] {
            assert_eq!(start(&format!("{url}?t={bad}")), 0, "{bad}");
        }
        assert_eq!(
            start("https://metrolist.cc/watch?v=R93xV3v718s#t=2m"),
            120_000
        );
    }

    #[test]
    fn link_dentro_ai_link() {
        let target = "https%3A%2F%2Fyoutu.be%2FR93xV3v718s%3Ft%3D143s";
        for link in [
            format!("https://metrolist.cc/open?url={target}"),
            format!("https://metrolist.cc/open?url={target}&t=999"),
            format!("metrolist://open?url={target}"),
            format!("METROLIST://OPEN?url={target}&source=share"),
            format!("kalulu://open?source=share&url={target}"),
        ] {
            assert_eq!(start(&link), 143_000, "{link}");
        }
        let fragment =
            "https://metrolist.cc/open?url=https%3A%2F%2Fyoutu.be%2FR93xV3v718s%23t%3D2m";
        assert_eq!(start(fragment), 120_000);
        let elsewhere =
            "https://metrolist.cc/open?url=https%3A%2F%2Fexample.org%2Fwatch%3Fv%3DR93xV3v718s";
        assert_eq!(Link::parse(elsewhere), None);
        let endless = "kalulu://".repeat(20) + "https://youtu.be/R93xV3v718s";
        assert_eq!(Link::parse(&endless), None);
    }

    #[test]
    fn liste_album_artisti_e_podcast() {
        let music = |end: &str| Link::parse(&format!("https://music.youtube.com/{end}"));
        let playlist = Link::Playlist("PL1234567890abcdef".into());
        assert_eq!(music("playlist?list=PL1234567890abcdef"), Some(playlist));
        let album = Link::Album("OLAK5uy_x".into());
        assert_eq!(music("playlist?list=OLAK5uy_x"), Some(album));
        let album = Some(Link::Album("MPREb_1234567890".into()));
        assert_eq!(music("browse/MPREb_1234567890"), album);
        assert_eq!(Link::parse("kalulu://album/MPREb_1234567890"), album);
        let artist = Some(Link::Artist("UC1234567890abcdef".into()));
        assert_eq!(music("channel/UC1234567890abcdef"), artist);
        assert_eq!(Link::parse("metrolist://artist/UC1234567890abcdef"), artist);
        for link in [
            "https://music.youtube.com/browse/MPSP_show?si=shared",
            "metrolist://browse/MPSP_show",
            "https://metrolist.cc/browse/MPSP_show",
        ] {
            assert_eq!(Link::parse(link), Some(Link::Podcast("MPSP_show".into())));
        }
        assert_eq!(music("browse/MPSP_show/extra"), None);
        assert_eq!(music("browse/MPSP"), None);
    }

    #[test]
    fn altri_siti_restano_fuori() {
        for host in [
            "youtube.com.example",
            "example.com",
            "localhost:8080",
            "127.0.0.1:8080",
            "other.metrolist.workers.dev",
        ] {
            for path in [
                "watch?v=R93xV3v718s",
                "playlist?list=PL1234567890abcdef",
                "browse/MPSP_show",
                "channel/UC1234567890abcdef",
                "party?r=ROOM1234",
                "listen?code=ROOM1234",
            ] {
                let url = format!("https://{host}/{path}");
                assert_eq!(Link::parse(&url), None, "{url}");
            }
        }
        for text in [
            "",
            "ciao",
            "non un link",
            "ftp://youtu.be/R93xV3v718s",
            "https://io:segreto@youtu.be/R93xV3v718s",
        ] {
            assert_eq!(Link::parse(text), None, "{text}");
        }
    }

    #[test]
    fn inviti() {
        for (link, code) in [
            ("metrolist://party?r=listentogetherid", "LISTENTOGETHERID"),
            (
                "https://metrolist.cc/party?r=listentogetherid",
                "LISTENTOGETHERID",
            ),
            ("https://metrolist.cc/party/abc", "ABC"),
            ("metrolist://listen?code=ROOM1234", "ROOM1234"),
            ("https://metrolist.cc/listen?code=room1234", "ROOM1234"),
            ("metrolist://listen-together/ROOM1234", "ROOM1234"),
            ("https://kalulu.vercel.app/insieme/?code=room1234", "ROOM1234"),
            ("https://kalulu.vercel.app/insieme?code=ROOM1234", "ROOM1234"),
            ("kalulu://listen?code=ROOM1234", "ROOM1234"),
        ] {
            assert_eq!(Link::parse(link), Some(Link::Room(code.into())), "{link}");
        }
        assert_eq!(Link::parse("https://metrolist.cc/listen?code=corto"), None);
        assert_eq!(Link::parse("https://metrolist.cc/party"), None);
        assert_eq!(Link::parse("https://kalulu.vercel.app/"), None);
        assert_eq!(Link::parse("https://kalulu.vercel.app/party?r=ROOM1234"), None);
    }

    #[test]
    fn condividere_e_riaprire() {
        let id = |t: &str| t.to_string();
        for link in [
            Link::Song {
                id: id(VIDEO),
                start_ms: 0,
            },
            Link::Song {
                id: id(VIDEO),
                start_ms: 61_000,
            },
            Link::Playlist(id("PL12")),
            Link::Album(id("MPREb_1")),
            Link::Artist(id("UC1")),
            Link::Podcast(id("MPSP1")),
            Link::Room(id("ROOM1234")),
        ] {
            assert_eq!(Link::parse(&link.share()), Some(link));
        }
        let list = Link::Playlist(id("VLPL12")).share();
        assert_eq!(list, "https://music.youtube.com/playlist?list=PL12");
    }
}
