//! Copertine animate degli album e immagini degli artisti da Apple Music, senza account.

use crate::names;
use crate::web::{Reply, Web, is_apple};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use kalulu_data::{Data, now_ms};
use kalulu_youtube::Locale;
use kalulu_youtube::hls::Master;
use regex::Regex;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::sync::{Arc, LazyLock, Mutex};
use url::Url;

const DAY: i64 = 24 * 60 * 60 * 1000;
const FOUND_MS: i64 = 30 * DAY;
const COVER_MISS_MS: i64 = 60_000;
const ARTIST_MISS_MS: i64 = 7 * DAY;
const MAX_CANDIDATES: usize = 8;
const MAX_TEXT: usize = 4096;
const MAX_JSON: u64 = 4 << 20;
const MAX_SCRIPT: u64 = 16 << 20;
const MAX_PLAYLIST: u64 = 1 << 20;
const COVERS: &str = "animated_cover";
const ARTISTS: &str = "artist_art";

/// Quanto può essere grande il lato corto di un filmato.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Size {
    Low,
    #[default]
    Medium,
    High,
    Original,
}

impl Size {
    fn limit(self) -> u32 {
        match self {
            Self::Low => 360,
            Self::Medium => 720,
            Self::High => 1080,
            Self::Original => u32::MAX,
        }
    }
}

/// La copertina che si muove. Gli indirizzi sono HLS o MP4.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Cover {
    pub url: String,
    /// La versione alta 3:4, per il player a tutto schermo.
    pub tall: Option<String>,
    /// Immagini ferme da mostrare mentre il filmato si carica.
    pub preview: Option<String>,
    pub tall_preview: Option<String>,
    /// `url` è in realtà la versione alta: quella quadrata non esiste.
    pub is_tall: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ArtistArt {
    pub image: Option<String>,
    pub video: Option<String>,
    /// Il nome disegnato, su sfondo trasparente.
    pub logo: Option<String>,
}

/// Non si è potuto sapere: conviene riprovare. Diverso da "non c'è".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unavailable;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
struct Track {
    kind: String,
    track_id: i64,
    track_name: String,
    artist_name: String,
    collection_id: Option<i64>,
    collection_name: Option<String>,
    collection_explicitness: Option<String>,
    track_explicitness: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Artist {
    artist_name: String,
    artist_id: i64,
}

#[derive(Deserialize)]
struct Results<T> {
    #[serde(default = "Vec::new")]
    results: Vec<T>,
}

pub struct Apple {
    web: Arc<dyn Web>,
    data: Data,
    token: Mutex<Option<(String, i64)>>,
}

fn field<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v[key].as_str().filter(|s| !s.trim().is_empty())
}

/// Gli attributi di un album o di un artista nella risposta di Apple.
fn attributes<'a>(root: &'a Value, kind: &str, id: i64) -> Option<&'a Value> {
    [
        &root["resources"][kind][id.to_string()]["attributes"],
        &root["data"][0]["attributes"],
    ]
    .into_iter()
    .find(|a| a.is_object())
}

/// Riempie l'indirizzo di un'immagine; `size` è quella massima, senza ingrandire.
fn image(art: &Value, size: Option<(u32, u32)>, format: &str) -> Option<String> {
    let template = field(art, "url")?;
    let get = |key: &str| {
        let v = &art[key];
        v.as_f64()
            .or_else(|| v.as_str()?.parse().ok())
            .filter(|n| *n > 0.0)
    };
    let real = get("width").zip(get("height"));
    let (w, h) = match (size, real) {
        (Some((w, h)), Some((rw, rh))) => {
            let scale = (rw / f64::from(w)).min(rh / f64::from(h)).min(1.0);
            (f64::from(w) * scale, f64::from(h) * scale)
        }
        (Some((w, h)), None) => (f64::from(w), f64::from(h)),
        (None, real) => real?,
    };
    let url = template
        .replace("{w}", &(w.max(1.0) as u32).to_string())
        .replace("{h}", &(h.max(1.0) as u32).to_string())
        .replace("{c}", "bb")
        .replace("{f}", format);
    is_apple(&url).then_some(url)
}

fn logo(art: &Value) -> Option<String> {
    let (w, h) = (
        art["width"].as_u64()?.max(1),
        art["height"].as_u64()?.max(1),
    );
    let width = w.min(1000);
    image(
        art,
        Some((width as u32, (h * width / w).max(1) as u32)),
        "png",
    )
}

/// La versione più grande entro il limite, o la più piccola se lo superano tutte.
fn best_variant(master: &Master, size: Size) -> Option<String> {
    let pixels = |v: &kalulu_youtube::hls::Variant| u64::from(v.width) * u64::from(v.height);
    let usable: Vec<_> = master
        .variants
        .iter()
        .filter(|v| pixels(v) > 0 && is_apple(&v.url) && v.url.contains(".m3u8"))
        .collect();
    usable
        .iter()
        .filter(|v| v.width.min(v.height) <= size.limit())
        .max_by_key(|v| (pixels(v), v.bandwidth))
        .or_else(|| usable.iter().min_by_key(|v| pixels(v)))
        .map(|v| v.url.clone())
}

/// I filmati di un album: quadrato e alto, ognuno con la sua immagine ferma.
fn motion(attributes: &Value) -> Option<Cover> {
    let video = attributes["editorialVideo"].as_object()?;
    let entry = |keys: &[&str]| {
        keys.iter()
            .filter_map(|k| video.get(*k))
            .find(|e| field(e, "video").is_some())
    };
    let tall = entry(&["motionTallVideo3x4", "motionDetailTall"]);
    let square = entry(&["motionSquareVideo1x1", "motionDetailSquare"]);
    let any = || video.values().find(|e| field(e, "video").is_some());
    let main = square.or(tall).or_else(any)?;
    let is_tall = square.is_none() && tall.is_some();
    let url = |e: &Value| field(e, "video").map(String::from);
    let still = |e: &Value, h| image(&e["previewFrame"], Some((768, h)), "jpg");
    Some(Cover {
        url: url(main)?,
        tall: tall.and_then(url),
        preview: (!is_tall).then(|| still(main, 768)).flatten(),
        tall_preview: tall.and_then(|e| still(e, 1024)),
        is_tall,
    })
}

/// Il gettone pubblico che il sito usa per sé, con la sua scadenza in secondi.
fn find_token(script: &str, now: i64) -> Option<(String, i64)> {
    static JWT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"eyJ[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+").unwrap()
    });
    let read = |token: &str| {
        let payload = URL_SAFE_NO_PAD.decode(token.split('.').nth(1)?).ok()?;
        let payload: Value = serde_json::from_slice(&payload).ok()?;
        let expiry = payload["exp"].as_i64().filter(|e| *e > now + 300)?;
        (payload["iss"] == "AMPWebPlay").then(|| (token.to_string(), expiry))
    };
    JWT.find_iter(script)
        .filter_map(|m| read(m.as_str()))
        .max_by_key(|t| t.1)
}

/// Un brano cercato, con le forme ripulite.
struct Wanted<'a> {
    title: &'a str,
    clean: String,
    artist: String,
    album: Option<String>,
    explicit: Option<bool>,
}

impl Wanted<'_> {
    fn is_variant(&self) -> bool {
        names::title(self.title) != self.clean
    }

    fn artist_ok(&self, track: &Track) -> bool {
        names::artist(&track.artist_name) == self.artist
    }

    fn explicit_ok(&self, track: &Track, album_known: bool) -> bool {
        let Some(explicit) = self.explicit else {
            return true;
        };
        let (of_track, of_album) = (&track.track_explicitness, &track.collection_explicitness);
        let value = if album_known {
            of_album.as_ref().or(of_track.as_ref())
        } else {
            of_track.as_ref().or(of_album.as_ref())
        };
        match value.map(|v| v.to_lowercase()).as_deref() {
            Some("explicit") => explicit,
            Some("notexplicit" | "cleaned") => !explicit,
            _ => false,
        }
    }

    fn title_ok(&self, track: &Track) -> bool {
        names::track_title(&track.track_name) == names::track_title(self.title)
            || (!self.is_variant() && names::clean_title(&track.track_name) == self.clean)
    }

    /// Gli album giusti: quelli col nome identico se ci sono, se no quelli equivalenti.
    fn albums(&self, found: &[Track]) -> Vec<i64> {
        let Some(album) = &self.album else {
            return Vec::new();
        };
        let named_like_track = names::without_release(album) == self.clean;
        let good = |t: &&Track| {
            self.artist_ok(t)
                && self.explicit_ok(t, true)
                && (!self.is_variant() || self.title_ok(t))
                && t.collection_name.as_ref().is_some_and(|name| {
                    (named_like_track || names::without_release(&names::album(name)) != self.clean)
                        && names::same_album(name, album)
                })
        };
        let good: Vec<_> = found.iter().filter(good).collect();
        let exact = |t: &&&Track| {
            let name = t.collection_name.as_deref().unwrap_or_default();
            names::without_edition(&names::album(name)) == *album
        };
        let exact: Vec<_> = good.iter().filter(exact).copied().collect();
        ids(if exact.is_empty() { good } else { exact })
    }

    /// Senza album si accetta solo un disco che si chiama come il brano.
    fn self_titled(&self, found: &[Track]) -> Vec<i64> {
        let title = if self.is_variant() {
            names::title(self.title)
        } else {
            self.clean.clone()
        };
        let good = |t: &&Track| {
            self.artist_ok(t)
                && self.explicit_ok(t, false)
                && self.title_ok(t)
                && t.collection_name.as_ref().is_some_and(|name| {
                    let name = names::without_edition(&names::album(name));
                    names::track_title(names::without_release(&name)) == names::track_title(&title)
                })
        };
        ids(found.iter().filter(good).collect())
    }
}

fn ids(tracks: Vec<&Track>) -> Vec<i64> {
    let mut seen = HashSet::new();
    let ids = tracks.into_iter().filter_map(|t| t.collection_id);
    ids.filter(|id| seen.insert(*id))
        .take(MAX_CANDIDATES)
        .collect()
}

impl Apple {
    pub fn new(web: Arc<dyn Web>, data: Data) -> Self {
        Self {
            web,
            data,
            token: Mutex::default(),
        }
    }

    fn cached<T: DeserializeOwned>(&self, space: &str, key: &str, miss: i64) -> Option<Option<T>> {
        let (value, age) = self
            .data
            .get_with_age::<Option<T>>(space, key)
            .ok()
            .flatten()?;
        let limit = if value.is_some() { FOUND_MS } else { miss };
        (age <= limit).then_some(value)
    }

    fn itunes<T: DeserializeOwned>(&self, path: &str, fields: &[(&str, &str)]) -> Option<Vec<T>> {
        let mut url = Url::parse("https://itunes.apple.com/")
            .ok()?
            .join(path)
            .ok()?;
        url.query_pairs_mut().extend_pairs(fields);
        let reply = self.web.get(url.as_str(), &[], MAX_JSON)?.ok()?;
        let results: Results<T> = serde_json::from_slice(&reply.body).ok()?;
        Some(results.results)
    }

    /// Un artista con quel nome, solo se ce n'è uno solo.
    fn artist_id(
        &self,
        name: &str,
        country: &str,
        normalize: fn(&str) -> String,
    ) -> Result<Option<i64>, Unavailable> {
        let fields = [
            ("term", name),
            ("entity", "musicArtist"),
            ("attribute", "artistTerm"),
            ("limit", "200"),
            ("country", country),
        ];
        let found: Vec<Artist> = self.itunes("search", &fields).ok_or(Unavailable)?;
        let wanted = normalize(name);
        let same: HashSet<i64> = found
            .iter()
            .filter(|a| a.artist_id > 0 && normalize(&a.artist_name) == wanted)
            .map(|a| a.artist_id)
            .collect();
        Ok((same.len() == 1).then(|| same.into_iter().next()).flatten())
    }

    fn albums(&self, wanted: &Wanted, artist: &str, country: &str) -> Vec<i64> {
        let mut found: Vec<Track> = Vec::new();
        let add = |found: &mut Vec<Track>, more: Option<Vec<Track>>| {
            for track in more.unwrap_or_default() {
                if track.kind == "song" && !found.iter().any(|t| t.track_id == track.track_id) {
                    found.push(track);
                }
            }
        };
        let search = |term: String| {
            let fields = [
                ("term", term.as_str()),
                ("entity", "song"),
                ("limit", "50"),
                ("country", country),
            ];
            self.itunes("search", &fields)
        };
        if let Some(album) = &wanted.album {
            add(&mut found, search(format!("{artist} {album}")));
            let albums = wanted.albums(&found);
            if !albums.is_empty() {
                return albums;
            }
        }
        add(&mut found, search(format!("{artist} {}", wanted.clean)));
        let known = wanted.album.is_some();
        let good = found.iter().any(|t| {
            let album = wanted.album.as_ref().is_none_or(|a| {
                let name = t.collection_name.as_ref();
                name.is_some_and(|n| names::same_album(n, a))
            });
            wanted.artist_ok(t) && wanted.title_ok(t) && album && wanted.explicit_ok(t, known)
        });
        if (!good || found.len() < 5)
            && let Ok(Some(id)) = self.artist_id(&wanted.artist, country, names::artist)
        {
            let fields = [
                ("id", &*id.to_string()),
                ("entity", "song"),
                ("limit", "200"),
                ("country", country),
            ];
            let mut more: Vec<Track> = self.itunes("lookup", &fields).unwrap_or_default();
            more.retain(|t| wanted.artist_ok(t));
            add(&mut found, Some(more));
        }
        if known {
            wanted.albums(&found)
        } else {
            wanted.self_titled(&found)
        }
    }

    fn token(&self, country: &str) -> Option<String> {
        let now = now_ms() / 1000;
        let mut saved = self.token.lock().unwrap();
        if let Some((token, expiry)) = &*saved
            && expiry - now > 300
        {
            return Some(token.clone());
        }
        static SCRIPT: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#"/assets/index[^"'\s]*\.js"#).unwrap());
        let page = format!("https://music.apple.com/{country}/browse");
        let page = self
            .web
            .get(&page, &[("Accept", "text/html")], MAX_JSON)?
            .ok()?;
        let script = format!(
            "https://music.apple.com{}",
            SCRIPT.find(&page.text())?.as_str()
        );
        let script = self.web.get(&script, &[], MAX_SCRIPT)?.ok()?;
        *saved = find_token(&script.text(), now);
        saved.as_ref().map(|t| t.0.clone())
    }

    /// Una pagina del catalogo. Un gettone rifiutato si butta.
    fn catalog(&self, path: &str, country: &str, fields: &[(&str, &str)]) -> Option<Reply> {
        let token = self.token(country)?;
        let mut url = Url::parse("https://amp-api.music.apple.com/v1/catalog/").ok()?;
        url = url.join(&format!("{country}/{path}")).ok()?;
        url.query_pairs_mut()
            .extend_pairs(fields.iter().filter(|f| !f.1.is_empty()))
            .append_pair("format[resources]", "map")
            .append_pair("platform", "web");
        let headers = [
            ("Authorization", &*format!("Bearer {token}")),
            ("Origin", "https://music.apple.com"),
            ("Accept", "application/json"),
        ];
        let reply = self.web.get(url.as_str(), &headers, MAX_JSON)?;
        if reply.status == 401 {
            *self.token.lock().unwrap() = None;
        }
        Some(reply)
    }

    /// Dall'elenco delle versioni a quella della misura giusta.
    fn variant(&self, url: &str, size: Size) -> Result<Option<String>, Unavailable> {
        let path = Url::parse(url).map(|u| u.path().to_string());
        let path = path.unwrap_or_default();
        if !is_apple(url) {
            return Ok(None);
        }
        if path.ends_with(".mp4") {
            return Ok(Some(url.into()));
        }
        if !path.ends_with(".m3u8") {
            return Ok(None);
        }
        let reply = self.web.get(url, &[], MAX_PLAYLIST).and_then(Reply::ok);
        let text = reply.ok_or(Unavailable)?.text();
        Ok(Master::parse(&text, url).and_then(|m| best_variant(&m, size)))
    }

    /// La copertina animata dell'album di un brano.
    pub fn cover(
        &self,
        title: &str,
        artist: &str,
        album: Option<&str>,
        explicit: Option<bool>,
        size: Size,
        locale: &Locale,
    ) -> Option<Cover> {
        let long = |t: &str| t.chars().count() > MAX_TEXT;
        if long(title) || long(artist) || album.is_some_and(long) || artist.trim().is_empty() {
            return None;
        }
        let country = locale.country.to_lowercase();
        let explicit = names::explicitness(album, explicit);
        let album = album.map(|a| names::without_edition(&names::album(a)));
        let wanted = Wanted {
            title,
            clean: names::clean_title(title),
            artist: names::artist(artist),
            explicit,
            album: album.filter(|a| !names::without_release(a).is_empty()),
        };
        // Un album ha una copertina sola: la variante conta solo se il titolo ne dice una.
        let name = match &wanted.album {
            Some(album) if !wanted.is_variant() => ("A", album.clone(), String::new()),
            Some(album) => ("A", album.clone(), names::title(title)),
            None => ("T", names::title(title), String::new()),
        };
        let artist_key = artist.trim().to_lowercase();
        let key = serde_json::to_string(&(artist_key, name, wanted.explicit, size, &country));
        let key = key.ok()?;
        if let Some(found) = self.cached::<Cover>(COVERS, &key, COVER_MISS_MS) {
            return found;
        }
        let found = self.find_cover(&wanted, artist, size, &country, &locale.language);
        // Se manca solo la versione alta per colpa della rete, non si ricorda.
        let (cover, complete) = match found {
            Some((cover, complete)) => (Some(cover), complete),
            None => (None, true),
        };
        if complete {
            let _ = self.data.put(COVERS, &key, &cover);
        }
        cover
    }

    fn find_cover(
        &self,
        wanted: &Wanted,
        artist: &str,
        size: Size,
        country: &str,
        language: &str,
    ) -> Option<(Cover, bool)> {
        for id in self.albums(wanted, artist, country) {
            let fields = [
                ("extend", "editorialArtwork,editorialVideo"),
                ("l", language),
            ];
            let reply = self.catalog(&format!("albums/{id}"), country, &fields);
            let root = reply.and_then(Reply::ok).and_then(|r| r.json());
            let Some(cover) = root.and_then(|r| attributes(&r, "albums", id).and_then(motion))
            else {
                continue;
            };
            let Ok(Some(url)) = self.variant(&cover.url, size) else {
                continue;
            };
            let tall = match &cover.tall {
                None => Ok(None),
                Some(tall) if *tall == cover.url => Ok(Some(url.clone())),
                Some(tall) => self.variant(tall, size),
            };
            let complete = tall.is_ok();
            let tall = tall.ok().flatten();
            return Some((Cover { url, tall, ..cover }, complete));
        }
        None
    }

    /// Immagine, filmato e logo di un artista. `Ok(None)` se non c'è, o se il nome è di più artisti.
    pub fn artist(
        &self,
        name: &str,
        (images, videos): (bool, bool),
        size: Size,
        locale: &Locale,
    ) -> Result<Option<ArtistArt>, Unavailable> {
        let country = locale.country.to_lowercase();
        if (!images && !videos) || name.trim().is_empty() || country.is_empty() {
            return Ok(None);
        }
        let key = (
            names::title(name),
            images,
            videos,
            size,
            &country,
            &locale.language,
        );
        let key = serde_json::to_string(&key).map_err(|_| Unavailable)?;
        if let Some(found) = self.cached::<ArtistArt>(ARTISTS, &key, ARTIST_MISS_MS) {
            return Ok(found);
        }
        let Some(id) = self.artist_id(name, &country, names::title)? else {
            let _ = self.data.put(ARTISTS, &key, &None::<ArtistArt>);
            return Ok(None);
        };
        let extend = if videos {
            "editorialArtwork,editorialVideo"
        } else {
            "editorialArtwork"
        };
        let language = format!("{}-{country}", locale.language);
        let fields = [("art[url]", "c,f"), ("extend", extend), ("l", &language)];
        let reply = self.catalog(&format!("artists/{id}"), &country, &fields);
        let root = reply.and_then(Reply::ok).and_then(|r| r.json());
        let root = root.ok_or(Unavailable)?;
        let mut art = ArtistArt::default();
        let mut complete = true;
        if let Some(all) = attributes(&root, "artists", id) {
            art.image = images
                .then(|| image(&all["artwork"], None, "webp"))
                .flatten();
            let editorial = &all["editorialArtwork"];
            art.logo = [
                &editorial["musicContentColorLogoTrimmed"],
                &editorial["musicContentColorLogo"],
                &editorial["artistLogo"],
                &all["artistLogo"],
            ]
            .into_iter()
            .find_map(logo);
            let motion = [
                "motionArtistWide16x9",
                "motionArtistFullscreen16x9",
                "motionArtistSquare1x1",
            ];
            let master = motion
                .iter()
                .filter(|_| videos)
                .find_map(|k| field(&all["editorialVideo"][*k], "video"));
            if let Some(master) = master {
                let found = self.variant(master, size);
                complete = found.is_ok();
                art.video = found.ok().flatten();
            }
        }
        let art = (art != ArtistArt::default()).then_some(art);
        if complete {
            let _ = self.data.put(ARTISTS, &key, &art);
        }
        Ok(art)
    }

    pub fn clear(&self) {
        let _ = self.data.delete(COVERS, None);
        let _ = self.data.delete(ARTISTS, None);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    /// Risposte scelte da un pezzo dell'indirizzo; tiene il conto delle richieste.
    #[derive(Default)]
    pub struct Fake {
        pub pages: Vec<(&'static str, u16, String)>,
        pub seen: Mutex<Vec<String>>,
    }

    impl Web for Fake {
        fn get(&self, url: &str, _: &[(&str, &str)], _: u64) -> Option<Reply> {
            self.seen.lock().unwrap().push(url.into());
            let page = self.pages.iter().find(|p| url.contains(p.0))?;
            Some(Reply {
                status: page.1,
                content_range: None,
                body: page.2.clone().into_bytes(),
            })
        }
    }

    pub fn token(expiry: i64, issuer: &str) -> String {
        let payload = json!({ "iss": issuer, "exp": expiry }).to_string();
        format!(
            "eyJhbGciOiJFUzI1NiIsInR5cCI6IkpXVCJ9.{}.firma",
            URL_SAFE_NO_PAD.encode(payload)
        )
    }

    fn song(id: i64, title: &str, album: &str, explicit: &str) -> Value {
        json!({ "kind": "song", "trackId": id, "trackName": title, "artistName": "Adele",
            "collectionId": id * 10, "collectionName": album, "collectionExplicitness": explicit })
    }

    const MASTER: &str = "#EXTM3U\n\
        #EXT-X-STREAM-INF:BANDWIDTH=100,RESOLUTION=360x360\na360.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=300,RESOLUTION=720x720\na720.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=200,RESOLUTION=720x720\nb720.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=900,RESOLUTION=1080x1080\na1080.m3u8\n";

    pub fn pages(songs: Value) -> Vec<(&'static str, u16, String)> {
        let now = now_ms() / 1000;
        let script = format!(
            "a=\"{}\";b=\"{}\"",
            token(now + 9_000, "altro"),
            token(now + 5_000, "AMPWebPlay")
        );
        let album = json!({ "resources": { "albums": { "20": { "attributes": { "editorialVideo": {
            "motionDetailSquare": { "video": "https://mvod.itunes.apple.com/v/square.m3u8",
                "previewFrame": { "url": "https://is1-ssl.mzstatic.com/{w}x{h}{c}.{f}", "width": 3840, "height": 3840 } },
            "motionDetailTall": { "video": "https://mvod.itunes.apple.com/v/tall.m3u8" },
        } } } } } });
        vec![
            ("/search", 200, json!({ "results": songs }).to_string()),
            (
                "/browse",
                200,
                "<script src=\"/assets/index~1a.js\">".into(),
            ),
            ("/assets/index~1a.js", 200, script),
            ("/albums/20", 200, album.to_string()),
            ("/v/square.m3u8", 200, MASTER.into()),
            ("/v/tall.m3u8", 200, MASTER.into()),
        ]
    }

    fn locale() -> Locale {
        Locale {
            language: "it".into(),
            country: "IT".into(),
        }
    }

    #[test]
    fn copertina_dell_album_giusto_e_poi_dalla_memoria() {
        let songs = json!([
            song(1, "Hello", "Hello - Single", "notExplicit"),
            song(2, "Hello", "25", "notExplicit"),
            song(3, "Hello", "25 (Deluxe)", "notExplicit"),
        ]);
        let web = Arc::new(Fake {
            pages: pages(songs),
            ..Default::default()
        });
        let apple = Apple::new(web.clone(), Data::in_memory().unwrap());
        let find = || apple.cover("Hello", "Adele", Some("25"), None, Size::Medium, &locale());
        let cover = find().unwrap();
        assert_eq!(cover.url, "https://mvod.itunes.apple.com/v/a720.m3u8");
        assert_eq!(cover.tall, Some(cover.url.clone()));
        assert_eq!(
            cover.preview.as_deref(),
            Some("https://is1-ssl.mzstatic.com/768x768bb.jpg")
        );
        let asked = web.seen.lock().unwrap().len();
        assert_eq!(find(), Some(cover));
        assert_eq!(web.seen.lock().unwrap().len(), asked);
    }

    #[test]
    fn senza_album_vale_solo_il_singolo() {
        let songs: Vec<Track> = [
            song(1, "Hello", "25", "notExplicit"),
            song(2, "Hello", "Hello - Single", "notExplicit"),
            song(4, "Hello (Live)", "Hello (Live)", "notExplicit"),
        ]
        .into_iter()
        .map(|s| serde_json::from_value(s).unwrap())
        .collect();
        let mut wanted = Wanted {
            title: "Hello",
            clean: "hello".into(),
            artist: "adele".into(),
            album: None,
            explicit: Some(false),
        };
        assert_eq!(wanted.self_titled(&songs), [20]);
        wanted.title = "Hello (Live)";
        assert_eq!(wanted.self_titled(&songs), [40]);
        wanted.explicit = Some(true);
        assert!(wanted.self_titled(&songs).is_empty());
    }

    #[test]
    fn misura_del_filmato() {
        let mut master = Master::parse(MASTER, "https://mvod.itunes.apple.com/v/m.m3u8").unwrap();
        let pick =
            |m: &Master, s| best_variant(m, s).map(|u| u.rsplit('/').next().unwrap().to_string());
        assert_eq!(pick(&master, Size::Low).unwrap(), "a360.m3u8");
        assert_eq!(pick(&master, Size::Medium).unwrap(), "a720.m3u8");
        assert_eq!(pick(&master, Size::Original).unwrap(), "a1080.m3u8");
        master.variants.remove(0);
        assert_eq!(pick(&master, Size::Low).unwrap(), "a720.m3u8");
    }

    #[test]
    fn immagini_dell_artista() {
        let art = |w| json!({ "url": "https://is1-ssl.mzstatic.com/{w}x{h}{c}.{f}", "width": w, "height": 500 });
        let attributes = json!({ "artwork": art(1000), "editorialArtwork": { "musicContentColorLogo": art(2000) },
            "editorialVideo": { "motionArtistWide16x9": { "video": "https://mvod.itunes.apple.com/v/square.m3u8" } } });
        let artist = json!({ "artistName": "Adele", "artistId": 7 });
        let mut list = pages(json!([artist, { "artistName": "Adele B", "artistId": 8 }]));
        list.push((
            "/artists/7",
            200,
            json!({ "data": [{ "attributes": attributes }] }).to_string(),
        ));
        let web = Arc::new(Fake {
            pages: list,
            ..Default::default()
        });
        let apple = Apple::new(web, Data::in_memory().unwrap());
        let find = |name| apple.artist(name, (true, true), Size::Low, &locale());
        let art = find("ADELE").unwrap().unwrap();
        assert_eq!(
            art.image.as_deref(),
            Some("https://is1-ssl.mzstatic.com/1000x500bb.webp")
        );
        assert_eq!(
            art.logo.as_deref(),
            Some("https://is1-ssl.mzstatic.com/1000x250bb.png")
        );
        assert_eq!(
            art.video.as_deref(),
            Some("https://mvod.itunes.apple.com/v/a360.m3u8")
        );
        assert_eq!(find("Nessuno"), Ok(None));
        let silent = Apple::new(Arc::new(Fake::default()), Data::in_memory().unwrap());
        let failed = silent.artist("Adele", (true, true), Size::Low, &locale());
        assert_eq!(failed, Err(Unavailable));
    }

    #[test]
    #[ignore = "usa la rete"]
    fn copertina_dal_vivo() {
        let web: Arc<dyn Web> = Arc::new(crate::web::Http::default());
        let apple = Apple::new(web.clone(), Data::in_memory().unwrap());
        let us = Locale {
            language: "en".into(),
            country: "US".into(),
        };
        let cover = apple.cover(
            "Bad Habit",
            "Steve Lacy",
            Some("Gemini Rights"),
            None,
            Size::Medium,
            &us,
        );
        let art = apple.artist("Billie Eilish", (true, true), Size::Low, &us);
        println!("{cover:#?}\n{art:#?}");
        let file = crate::plan::fetch(web.as_ref(), &cover.unwrap().url, is_apple).unwrap();
        println!("{} byte", file.len());
        assert_eq!(&file[4..8], b"ftyp");
        assert!(art.unwrap().unwrap().image.is_some());
    }
}
