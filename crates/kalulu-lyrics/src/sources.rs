//! Le fonti dei testi. Ognuna risponde con `None` se non conosce il brano.

use kalulu_lang::tr;
use crate::{Error, Lyrics, matching, model::*, text, ttml};
use base64::{Engine, prelude::BASE64_STANDARD};
use kalulu_youtube::{Caption, Cue, YouTube};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    BetterLyrics,
    LrcRed,
    Unison,
    LrcLib,
    KuGou,
    Paxsenix,
    Limusic,
    SimpMusic,
    /// I sottotitoli del video.
    Captions,
    YouTube,
    /// Il servizio da cui viene il brano.
    Elsewhere,
}

impl Source {
    /// Quelle che si possono ordinare e spegnere, nell'ordine di partenza.
    pub const CHOICES: [Self; 7] = [
        Self::BetterLyrics,
        Self::LrcRed,
        Self::Unison,
        Self::LrcLib,
        Self::KuGou,
        Self::Paxsenix,
        Self::Limusic,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::BetterLyrics => "BetterLyrics",
            Self::LrcRed => "lrc.red",
            Self::Unison => "Unison",
            Self::LrcLib => "LrcLib",
            Self::KuGou => "KuGou",
            Self::Paxsenix => "Paxsenix",
            Self::Limusic => "Limusic",
            Self::SimpMusic => "SimpMusic",
            Self::Captions => tr("YouTube subtitles"),
            Self::YouTube => "YouTube Music",
            Self::Elsewhere => "NetEase · QQ Music",
        }
    }

    pub fn by_name(name: &str) -> Option<Self> {
        let all = Self::CHOICES
            .into_iter()
            .chain([Self::SimpMusic, Self::Captions, Self::YouTube, Self::Elsewhere]);
        all.into_iter().find(|s| s.name() == name)
    }

    /// Cerca per video, quindi i tempi sono giusti anche per un videoclip.
    pub(crate) fn by_video(self) -> bool {
        matches!(
            self,
            Self::Unison | Self::Limusic | Self::SimpMusic | Self::Captions | Self::YouTube
        )
    }
}

/// Il brano di cui si vuole il testo.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Request {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    /// È un videoclip e non il brano dell'album.
    pub is_video: bool,
}

impl Request {
    pub fn seconds(&self) -> Option<u64> {
        self.duration_ms.filter(|d| *d > 0).map(|d| d / 1000)
    }

    fn album(&self) -> Option<&str> {
        self.album
            .as_deref()
            .map(str::trim)
            .filter(|a| !a.is_empty())
    }
}

const MAX_REPLY: u64 = 1024 * 1024;
const MAX_SCRIPT: u64 = 8 * 1024 * 1024;

pub(crate) struct Sources {
    agent: ureq::Agent,
    youtube: YouTube,
    apple: Mutex<Option<String>>,
    pub(crate) elsewhere: OnceLock<Ask>,
}

/// Il testo com'è scritto dal servizio: righe LRC, tempi di ogni parola e traduzione.
#[derive(Debug, Clone, Default)]
pub struct Raw {
    pub lines: String,
    pub timed: String,
    pub translated: String,
}

/// Chiede il testo al servizio da cui viene il brano.
pub type Ask = Box<dyn Fn(&str) -> Result<Option<Raw>, String> + Send + Sync>;

type Found = Result<Option<Lyrics>, Error>;

fn read(value: &str) -> Result<Value, Error> {
    serde_json::from_str(value).map_err(|_| Error::Unexpected)
}

/// Un testo LRC o semplice con il nome della fonte.
fn from_text(raw: &str, source: Source, id: Option<String>) -> Option<Lyrics> {
    let mut lyrics = text::parse(raw);
    lyrics.lines.retain(|l| !l.text.trim().is_empty());
    lyrics.source = source.name().into();
    lyrics.source_id = id;
    (!lyrics.lines.is_empty()).then_some(lyrics)
}

/// «作词 : X», «编曲：Y»: chi ha fatto il brano, scritto come se fosse testo.
fn is_credit(line: &str) -> bool {
    let name = line.split_once(['：', ':']).map(|(name, _)| name.trim());
    name.is_some_and(|n| !n.is_empty() && n.chars().count() <= 16 && !n.chars().any(char::is_numeric))
}

/// `[inizio,durata](inizio,durata,0)parola(…)…`, in millisecondi.
fn read_timed(text: &str) -> Vec<Line> {
    static PART: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\((\d+),(\d+),\d+\)([^(]*(?:\([^\d(][^(]*)*)").unwrap());
    static HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[(\d+),(\d+)\]").unwrap());
    let number = |c: &regex::Captures, i: usize| c[i].parse::<u64>().unwrap_or(0);
    let read = |line: &str| {
        let head = HEAD.captures(line)?;
        let (start, length) = (number(&head, 1), number(&head, 2));
        let words: Vec<Word> = PART
            .captures_iter(&line[head[0].len()..])
            .filter(|c| !c[3].trim().is_empty())
            .map(|c| Word {
                text: c[3].trim().into(),
                start: number(&c, 1),
                end: number(&c, 1) + number(&c, 2),
                space: c[3].ends_with(' '),
                background: false,
            })
            .collect();
        let text = words.iter().map(|w| if w.space { format!("{} ", w.text) } else { w.text.clone() }).collect::<String>();
        (!words.is_empty()).then(|| Line { start, end: Some(start + length), text: text.trim_end().into(), words, ..Default::default() })
    };
    text.lines().filter_map(read).collect()
}

fn read_elsewhere(raw: &Raw) -> Option<Lyrics> {
    // Le prime righe possono essere JSON coi nomi degli autori.
    let clean = |t: &str| t.lines().filter(|l| !l.trim_start().starts_with('{')).collect::<Vec<_>>().join("\n");
    let mut lyrics = from_text(&clean(&raw.lines), Source::Elsewhere, None).unwrap_or_else(|| Lyrics {
        source: Source::Elsewhere.name().into(),
        ..Default::default()
    });
    let timed = read_timed(&clean(&raw.timed));
    if !timed.is_empty() {
        lyrics.lines = timed;
    }
    // «Titolo - Artista» sta sopra ai nomi degli autori.
    if lyrics.lines.len() > 1 && lyrics.lines[0].text.contains(" - ") && is_credit(&lyrics.lines[1].text) {
        lyrics.lines.remove(0);
    }
    let credits = lyrics.lines.iter().take_while(|l| is_credit(&l.text)).count();
    lyrics.lines.drain(..credits);
    let translated = text::parse(&clean(&raw.translated)).lines;
    for line in &mut lyrics.lines {
        let near = translated.iter().filter(|t| t.start.abs_diff(line.start) < 400).min_by_key(|t| t.start.abs_diff(line.start));
        line.translation = near.map(|t| t.text.trim().to_string()).filter(|t| !t.is_empty() && t != "//" && *t != line.text);
    }
    (!lyrics.lines.is_empty()).then_some(lyrics)
}

impl Sources {
    pub fn new(youtube: YouTube) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .timeout_connect(Some(Duration::from_secs(8)))
            .http_status_as_error(false)
            .user_agent("Kalulu")
            .build()
            .into();
        Self {
            agent,
            youtube,
            apple: Mutex::default(),
            elsewhere: OnceLock::new(),
        }
    }

    /// `None` se la pagina non esiste. Un 503 si riprova, ma senza far aspettare troppo.
    fn get(
        &self,
        url: &str,
        query: &[(&str, String)],
        headers: &[(&str, &str)],
        once: bool,
        limit: u64,
    ) -> Result<Option<String>, Error> {
        let mut waited = Duration::ZERO;
        for attempt in 0.. {
            let mut request = self
                .agent
                .get(url)
                .query_pairs(query.iter().map(|(k, v)| (*k, v.as_str())));
            for (name, value) in headers {
                request = request.header(*name, *value);
            }
            let mut response = request.call()?;
            match response.status().as_u16() {
                200..300 if response.status() != 204 => {
                    return Ok(Some(
                        response
                            .body_mut()
                            .with_config()
                            .limit(limit)
                            .read_to_string()?,
                    ));
                }
                204 | 404 => return Ok(None),
                503 if attempt < 2 && !once => {
                    let asked = response
                        .headers()
                        .get("Retry-After")
                        .and_then(|v| v.to_str().ok()?.parse().ok());
                    let wait =
                        asked.map_or(Duration::from_millis(500 << attempt), Duration::from_secs);
                    waited += wait;
                    if waited > Duration::from_secs(5) {
                        return Err(Error::Status(503));
                    }
                    std::thread::sleep(wait);
                }
                status => return Err(Error::Status(status)),
            }
        }
        unreachable!()
    }

    fn json(
        &self,
        url: &str,
        query: &[(&str, String)],
        once: bool,
    ) -> Result<Option<Value>, Error> {
        let text = self.get(
            url,
            query,
            &[("Accept", "application/json")],
            once,
            MAX_REPLY,
        )?;
        text.map(|t| read(&t)).transpose()
    }

    /// `quick`: una prova sola, per la ricerca automatica che ha altre fonti dopo.
    pub fn find(&self, source: Source, request: &Request, language: &str, quick: bool) -> Found {
        let found = match source {
            Source::BetterLyrics => self.better_lyrics(request, language),
            Source::LrcRed => self.lrc_red(request, language, quick),
            Source::Unison => self.unison(request, language),
            Source::LrcLib => self.lrclib(request, quick),
            Source::KuGou => self.kugou(request),
            Source::Paxsenix => self.paxsenix(request, language),
            Source::Limusic => self.limusic(request),
            Source::SimpMusic => self.simp_music(request),
            Source::Captions => self.captions(&request.id, language),
            Source::YouTube => self.youtube(&request.id),
            Source::Elsewhere => self.elsewhere(&request.id),
        };
        Ok(found?.filter(Lyrics::is_usable))
    }

    fn elsewhere(&self, id: &str) -> Found {
        let Some(ask) = self.elsewhere.get().filter(|_| kalulu_youtube::elsewhere::is_chinese(id)) else {
            return Ok(None);
        };
        Ok(ask(id).map_err(|_| Error::Unexpected)?.and_then(|raw| read_elsewhere(&raw)))
    }

    fn better_lyrics(&self, r: &Request, language: &str) -> Found {
        let albums = [r.album(), None];
        for album in &albums[usize::from(r.album().is_none())..] {
            let mut query = vec![("s", r.title.clone()), ("a", r.artist.clone())];
            query.extend(r.seconds().map(|s| ("d", s.to_string())));
            query.extend(album.map(|a| ("al", a.to_string())));
            let reply = self.json("https://lyrics-api.boidu.dev/getLyrics", &query, false)?;
            let text = reply
                .as_ref()
                .and_then(|v| v["ttml"].as_str())
                .filter(|t| !t.trim().is_empty());
            if let Some(text) = text {
                return ttml::parse(text, Source::BetterLyrics.name(), language)
                    .map(Some)
                    .ok_or(Error::Unexpected);
            }
        }
        Ok(None)
    }

    fn lrc_red(&self, r: &Request, language: &str, quick: bool) -> Found {
        let found = self.lrc_red_once(r, language, quick)?;
        if found.is_some() || quick {
            return Ok(found);
        }
        // Il titolo ripulito e senza la durata, che nei video è un'altra.
        let short = Request {
            title: matching::short_title(&r.title),
            duration_ms: None,
            ..r.clone()
        };
        if short.title == r.title && r.duration_ms.is_none() {
            Ok(None)
        } else {
            self.lrc_red_once(&short, language, false)
        }
    }

    fn lrc_red_once(&self, r: &Request, language: &str, quick: bool) -> Found {
        let query = format!("{} {}", r.title, r.artist);
        let Some(reply) = self.json(
            "https://lrc.red/api/v1",
            &[("q", query.trim().into())],
            quick,
        )?
        else {
            return Ok(None);
        };
        let Some((item, url)) = best_red(&reply, r) else {
            return Ok(None);
        };
        let Some(text) = self
            .get(&url, &[], &[], quick, MAX_REPLY)?
            .filter(|t| !t.trim().is_empty())
        else {
            return Ok(None);
        };
        let mut lyrics =
            ttml::parse(&text, Source::LrcRed.name(), language).ok_or(Error::Unexpected)?;
        lyrics.source_id = item["isrc"]
            .as_str()
            .filter(|i| !i.is_empty())
            .map(Into::into);
        Ok(Some(lyrics))
    }

    fn unison(&self, r: &Request, language: &str) -> Found {
        const URL: &str = "https://unison.boidu.dev/lyrics";
        if !r.id.is_empty()
            && let Some(reply) = self.json(URL, &[("v", r.id.clone())], false)?
            && let Some(mut lyrics) = read_unison(&reply, language)?
        {
            lyrics.exact = r.is_video;
            lyrics.source_id.get_or_insert_with(|| r.id.clone());
            return Ok(Some(lyrics));
        }
        if r.title.trim().is_empty() {
            return Ok(None);
        }
        let mut query = vec![("song", r.title.clone())];
        query.extend((!r.artist.is_empty()).then(|| ("artist", r.artist.clone())));
        query.extend(r.album().map(|a| ("album", a.to_string())));
        query.extend(r.seconds().map(|s| ("duration", s.to_string())));
        self.json(URL, &query, false)?
            .map_or(Ok(None), |reply| read_unison(&reply, language))
    }

    fn lrclib(&self, r: &Request, quick: bool) -> Found {
        let search = |r: &Request| -> Found {
            let mut query = vec![("track_name", r.title.clone())];
            query.extend((!r.artist.trim().is_empty()).then(|| ("artist_name", r.artist.clone())));
            query.extend(r.album().map(|a| ("album_name", a.to_string())));
            query.extend(r.seconds().map(|s| ("duration", s.to_string())));
            let reply = self.json("https://lrclib.net/api/search", &query, quick)?;
            Ok(reply.and_then(|reply| best_lrclib(&reply, r)))
        };
        let found = search(r)?;
        let short = Request {
            title: matching::short_title(&r.title),
            album: None,
            ..r.clone()
        };
        if found.is_some() || quick || (r.album().is_none() && short.title == r.title) {
            return Ok(found);
        }
        search(&short)
    }

    fn kugou(&self, r: &Request) -> Found {
        static BRACKETS: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"\(.*\)|（.*）|「.*」|『.*』|<.*>|《.*》|〈.*〉|＜.*＞").unwrap()
        });
        let title = BRACKETS.replace_all(&r.title, "").trim().to_string();
        let artist = r
            .artist
            .replace(", ", "、")
            .replace(" & ", "、")
            .replace('.', "")
            .replace('和', "、");
        let artist = BRACKETS.replace_all(&artist, "").trim().to_string();
        let search = |album: Option<&str>| -> Result<Option<(String, String)>, Error> {
            let mut keyword = title.clone();
            if !artist.is_empty() {
                keyword += &format!(" - {artist}");
            }
            if let Some(album) = album {
                keyword += &format!(" {album}");
            }
            let mut query = vec![
                ("ver", "1".into()),
                ("man", "yes".into()),
                ("client", "pc".into()),
                ("keyword", keyword),
            ];
            query.extend(r.seconds().map(|s| ("duration", (s * 1000).to_string())));
            let reply = self.json("https://lyrics.kugou.com/search", &query, false)?;
            Ok(reply.and_then(|v| best_kugou(&v, r.seconds())))
        };
        let mut found = search(r.album())?;
        if found.is_none() && r.album().is_some() {
            found = search(None)?;
        }
        let Some((id, key)) = found else {
            return Ok(None);
        };
        let query = [
            ("fmt", "lrc".into()),
            ("charset", "utf8".into()),
            ("client", "pc".into()),
            ("ver", "1".into()),
            ("id", id),
            ("accesskey", key),
        ];
        let reply = self.json("https://lyrics.kugou.com/download", &query, false)?;
        Ok(reply
            .as_ref()
            .and_then(|v| v["content"].as_str())
            .and_then(read_kugou))
    }

    fn limusic(&self, r: &Request) -> Found {
        if kalulu_youtube::video_id(&r.id).is_err() {
            return Ok(None);
        }
        let reply = self.json(
            &format!("https://lyrics.limusic.app/v1/lyrics/{}", r.id),
            &[],
            false,
        )?;
        reply.map_or(Ok(None), |v| read_limusic(v, r))
    }

    fn simp_music(&self, r: &Request) -> Found {
        if kalulu_youtube::video_id(&r.id).is_err() {
            return Ok(None);
        }
        let reply = self.json(
            &format!("https://api-lyrics.simpmusic.org/v1/{}", r.id),
            &[],
            false,
        )?;
        Ok(reply.and_then(|v| read_simp_music(&v, r)))
    }

    fn youtube(&self, id: &str) -> Found {
        if kalulu_youtube::video_id(id).is_err() {
            return Ok(None);
        }
        let timed = self.youtube.timed_lyrics(id).unwrap_or_default();
        let mut lyrics = if timed.is_empty() {
            let Some(found) = self
                .youtube
                .lyrics(id)?
                .and_then(|t| from_text(&t, Source::YouTube, None))
            else {
                return Ok(None);
            };
            found
        } else {
            from_cues(timed, Source::YouTube).ok_or(Error::Unexpected)?
        };
        lyrics.exact = true;
        lyrics.writers = self.youtube.songwriters(id).unwrap_or_default();
        Ok(Some(lyrics))
    }

    fn captions(&self, id: &str, language: &str) -> Found {
        if kalulu_youtube::video_id(id).is_err() {
            return Ok(None);
        }
        let captions = self.youtube.captions(id).and_then(|tracks| {
            preferred(&tracks, language).map_or(Ok(Vec::new()), |t| self.youtube.caption_cues(t))
        });
        let cues = match captions {
            Ok(cues) if !cues.is_empty() => cues,
            other => match (self.youtube.transcript(id), other) {
                (Ok(cues), _) => cues,
                // Il video non ha proprio sottotitoli.
                (Err(_), Ok(_)) => return Ok(None),
                (Err(_), Err(e)) => return Err(e.into()),
            },
        };
        let mut lyrics = from_cues(cues, Source::Captions);
        lyrics.iter_mut().for_each(|l| l.exact = true);
        Ok(lyrics)
    }

    /// Tutte le tracce dei sottotitoli, quelle scritte a mano per prime.
    pub fn all_cues(&self, id: &str) -> Vec<Vec<Cue>> {
        let mut tracks = self.youtube.captions(id).unwrap_or_default();
        tracks.sort_by_key(|t| t.automatic);
        let cues = tracks
            .iter()
            .take(8)
            .filter_map(|t| self.youtube.caption_cues(t).ok());
        cues.chain(self.youtube.transcript(id))
            .filter(|c| !c.is_empty())
            .collect()
    }

    // --- Paxsenix: si cerca il brano su Apple Music e si chiede il testo con il suo numero ---

    fn paxsenix(&self, r: &Request, language: &str) -> Found {
        let title = apple_title(&r.title);
        let artist = first_artist(&r.artist);
        let mut queries = vec![format!("{title} {artist}"), title.clone()];
        queries.extend(r.album().map(|a| format!("{title} {artist} {a}")));
        let mut scored: HashMap<String, f64> = HashMap::new();
        for query in queries {
            for (id, score) in self.apple_search(&query, r)? {
                let best = scored.entry(id).or_insert(score);
                *best = best.max(score);
            }
        }
        let mut scored: Vec<(String, f64)> = scored.into_iter().collect();
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        let top = scored.first().map_or(0.0, |s| s.1);
        let mut best: Option<(Lyrics, f64)> = None;
        for (id, score) in scored.into_iter().take(10) {
            if top - score > 15.0 || best.as_ref().is_some_and(|b| score < b.1) {
                break;
            }
            let reply = self.json(
                "https://lyrics.paxsenix.org/apple-music/lyrics",
                &[("id", id)],
                false,
            )?;
            let Some(lyrics) = reply.and_then(|v| read_paxsenix(v, language)) else {
                continue;
            };
            if best.as_ref().is_none_or(|b| lyrics.timing() > b.0.timing()) {
                best = Some((lyrics, score));
            }
            if best.as_ref().is_some_and(|b| b.0.timing() == Timing::Words) {
                break;
            }
        }
        Ok(best.map(|b| b.0))
    }

    /// Il lasciapassare anonimo che Apple mette nella sua pagina web.
    fn apple_token(&self) -> Result<String, Error> {
        static SCRIPT: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"/assets/index~[^/]+?\.js").unwrap());
        static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"eyJ[A-Za-z0-9\-_=]+\.[A-Za-z0-9\-_=]+\.[A-Za-z0-9\-_=]+").unwrap()
        });
        const SITE: &str = "https://beta.music.apple.com";
        let mut saved = self.apple.lock().unwrap();
        if let Some(token) = &*saved {
            return Ok(token.clone());
        }
        let page = self
            .get(SITE, &[], &[], false, MAX_REPLY)?
            .ok_or(Error::Unexpected)?;
        let script = SCRIPT.find(&page).ok_or(Error::Unexpected)?.as_str();
        let script = self
            .get(&format!("{SITE}{script}"), &[], &[], false, MAX_SCRIPT)?
            .ok_or(Error::Unexpected)?;
        let token = TOKEN
            .find(&script)
            .ok_or(Error::Unexpected)?
            .as_str()
            .to_string();
        Ok(saved.insert(token).clone())
    }

    fn apple_search(&self, query: &str, r: &Request) -> Result<Vec<(String, f64)>, Error> {
        let locale = self.youtube.locale();
        let country = locale.country.to_lowercase();
        let language = if locale.language.contains('-') {
            locale.language.clone()
        } else {
            format!("{}-{}", locale.language, locale.country)
        };
        let url = format!("https://amp-api.music.apple.com/v1/catalog/{country}/search");
        let query: Vec<(&str, String)> = [
            ("term", query),
            ("types", "songs"),
            ("limit", "25"),
            ("l", &language),
            ("platform", "web"),
            ("format[resources]", "map"),
            ("include[songs]", "artists"),
            ("extend", "artistUrl"),
        ]
        .map(|(k, v)| (k, v.to_string()))
        .into();
        let ask = || {
            let token = format!("Bearer {}", self.apple_token()?);
            let headers = [
                ("Authorization", token.as_str()),
                ("Origin", "https://music.apple.com"),
                ("Referer", "https://music.apple.com/"),
                ("Accept", "application/json"),
            ];
            self.get(&url, &query, &headers, false, MAX_REPLY)
        };
        let mut reply = ask();
        if matches!(reply, Err(Error::Status(401))) {
            *self.apple.lock().unwrap() = None;
            reply = ask();
        }
        let Some(reply) = reply? else {
            return Ok(Vec::new());
        };
        let reply = read(&reply)?;
        let empty = Vec::new();
        let found = reply["results"]["songs"]["data"]
            .as_array()
            .unwrap_or(&empty);
        let song = |item: &Value| {
            let id = item["id"].as_str()?;
            let song = &reply["resources"]["songs"][id]["attributes"];
            let (name, artist) = (
                song["name"].as_str()?,
                song["artistName"].as_str().unwrap_or_default(),
            );
            let score = matching::apple_score(
                r,
                name,
                artist,
                song["albumName"].as_str(),
                song["durationInMillis"].as_u64(),
            );
            (score >= 40.0).then(|| (id.to_string(), score))
        };
        Ok(found.iter().filter_map(song).collect())
    }
}

fn apple_title(title: &str) -> String {
    static EXTRA: LazyLock<Regex> = LazyLock::new(|| {
        const WORDS: &str = "official|video|audio|lyrics|lyric|visualizer|hd|hq|4k|remaster|remix|live|acoustic|version|edit|extended|radio|clean|explicit";
        Regex::new(&format!(
            r"(?i)\s*\(.*?(?:{WORDS}).*?\)|\s*\[.*?(?:{WORDS}).*?\]|\s*【.*?】|\s*\|.*$|\s*-\s*(?:official|video|audio|lyrics|lyric|visualizer).*$|\s*\(f(?:ea)?t\..*?\)|\s*\bf(?:ea)?t\..*$|\s*\([^)]*\d{{4}}[^)]*\)"
        ))
        .unwrap()
    });
    EXTRA.replace_all(title.trim(), "").trim().into()
}

fn first_artist(artist: &str) -> String {
    static NEXT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i) & | and |, | x | feat\.? | ft\.? | featuring | with ").unwrap()
    });
    NEXT.split(artist.trim())
        .next()
        .unwrap_or_default()
        .trim()
        .into()
}

fn best_red(reply: &Value, r: &Request) -> Option<(Value, String)> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let first = |v: &Value, names: &[&str]| {
        names
            .iter()
            .map(|n| text(&v[*n]))
            .find(|t| !t.is_empty())
            .unwrap_or_default()
    };
    let mut best: Option<(&Value, f64)> = None;
    for item in reply["results"].as_array()? {
        let album = first(item, &["album_name", "albumName"]);
        let candidate = matching::Candidate {
            title: first(item, &["track_name", "trackName"]),
            artist: first(item, &["artist_name", "artistName"]),
            single: album.to_lowercase().contains("single"),
            album,
            seconds: item["duration"].as_f64().unwrap_or(0.0),
            timing: first(item, &["timing_type", "timingType"]).to_lowercase(),
        };
        if let Some(score) =
            matching::score(r, &candidate).filter(|s| best.is_none_or(|b| *s > b.1))
        {
            best = Some((item, score));
        }
    }
    let (item, _) = best.filter(|b| b.1 > 0.0)?;
    let url = first(item, &["lyricsUrl", "lyrics_url"]);
    let url = if url.starts_with('/') {
        format!("https://lrc.red{url}")
    } else {
        url
    };
    url.starts_with("https://").then(|| (item.clone(), url))
}

fn read_unison(reply: &Value, language: &str) -> Found {
    let data = &reply["data"];
    let Some(raw) = data["lyrics"]
        .as_str()
        .filter(|t| !t.trim().is_empty() && reply["success"] == true)
    else {
        return Ok(None);
    };
    let name = Source::Unison.name();
    let mut lyrics = match data["format"]
        .as_str()
        .unwrap_or_default()
        .to_lowercase()
        .as_str()
    {
        "ttml" => ttml::parse(raw, name, language),
        _ => from_text(raw, Source::Unison, None),
    }
    .ok_or(Error::Unexpected)?;
    let either = |v: fn(&Value) -> &Value| {
        v(data)
            .as_str()
            .or(v(reply).as_str())
            .filter(|t| !t.is_empty())
            .map(String::from)
    };
    lyrics.curator = either(|v| &v["submitter"]["displayName"]);
    lyrics.source_id = either(|v| &v["videoId"]);
    Ok(Some(lyrics))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcLibSong {
    id: u64,
    name: Option<String>,
    track_name: Option<String>,
    artist_name: Option<String>,
    album_name: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    instrumental: bool,
    #[serde(default)]
    has_word_sync: bool,
    lyricsfile: Option<String>,
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}

impl LrcLibSong {
    fn title(&self) -> &str {
        self.track_name
            .as_deref()
            .or(self.name.as_deref())
            .unwrap_or_default()
    }

    fn lyrics(&self) -> Option<Lyrics> {
        let id = Some(self.id.to_string());
        let words = self
            .lyricsfile
            .as_deref()
            .filter(|_| self.has_word_sync)
            .and_then(read_lyricsfile);
        if let Some(lines) = words {
            return Some(Lyrics {
                source: Source::LrcLib.name().into(),
                source_id: id,
                lines,
                ..Default::default()
            });
        }
        let synced = self
            .synced_lyrics
            .as_deref()
            .and_then(|t| from_text(t, Source::LrcLib, id.clone()));
        synced.or_else(|| from_text(self.plain_lyrics.as_deref()?, Source::LrcLib, id))
    }
}

fn best_lrclib(reply: &Value, r: &Request) -> Option<Lyrics> {
    let songs = reply
        .as_array()?
        .iter()
        .filter_map(|v| LrcLibSong::deserialize(v).ok());
    let off = |s: &LrcLibSong| match (r.duration_ms.filter(|d| *d > 0), s.duration) {
        (Some(wanted), Some(found)) => (found * 1000.0 - wanted as f64).abs(),
        _ => 0.0,
    };
    let mut songs: Vec<LrcLibSong> = songs
        .filter(|s| !s.instrumental && off(s) <= 10_000.0)
        .filter(|s| matching::title_matches(&r.title, s.title()))
        .filter(|s| {
            matching::artist_matches(&r.artist, s.artist_name.as_deref().unwrap_or_default())
        })
        .collect();
    let same = |a: &str, b: Option<&str>| {
        !a.is_empty() && matching::plain(a) == matching::plain(b.unwrap_or_default())
    };
    let rank = |s: &LrcLibSong| {
        [
            same(&r.title, Some(s.title())),
            r.artist.is_empty() || same(&r.artist, s.artist_name.as_deref()),
            same(
                r.album.as_deref().unwrap_or_default(),
                s.album_name.as_deref(),
            ),
        ]
    };
    let timed = |s: &LrcLibSong| {
        (
            s.has_word_sync,
            s.synced_lyrics
                .as_deref()
                .is_some_and(|t| !t.trim().is_empty()),
        )
    };
    songs.sort_by(|a, b| {
        rank(b)
            .cmp(&rank(a))
            .then(off(a).total_cmp(&off(b)))
            .then(timed(b).cmp(&timed(a)))
    });
    songs.iter().find_map(LrcLibSong::lyrics)
}

/// Il formato di LrcLib con le parole, scritto in YAML.
fn read_lyricsfile(text: &str) -> Option<Vec<Line>> {
    #[derive(Deserialize)]
    struct File {
        version: serde_norway::Value,
        #[serde(default)]
        metadata: Option<Metadata>,
        #[serde(default)]
        lines: Vec<Row>,
    }
    #[derive(Deserialize)]
    struct Metadata {
        #[serde(default)]
        instrumental: bool,
    }
    #[derive(Deserialize)]
    struct Row {
        #[serde(default)]
        text: String,
        start_ms: Option<u64>,
        end_ms: Option<u64>,
        #[serde(default)]
        words: Vec<Row>,
    }
    let file: File = serde_norway::from_str(text).ok()?;
    let version = match &file.version {
        serde_norway::Value::String(v) => v == "1.0",
        v => v.as_f64() == Some(1.0),
    };
    if !version || file.metadata.is_some_and(|m| m.instrumental) {
        return None;
    }
    let mut lines = Vec::new();
    for row in file.lines {
        let Some(start) = row.start_ms else { continue };
        let timed: Vec<&Row> = row.words.iter().filter(|w| w.start_ms.is_some()).collect();
        let mut words: Vec<Word> = Vec::new();
        for (i, word) in timed.iter().enumerate() {
            let begin = word.start_ms.unwrap_or(0);
            if let Some(last) = words
                .last_mut()
                .filter(|_| word.text.starts_with(char::is_whitespace))
            {
                last.space = true;
            }
            if word.text.trim().is_empty() {
                continue;
            }
            let next = timed.get(i + 1).and_then(|w| w.start_ms);
            let end = word.end_ms.filter(|e| *e >= begin);
            let end = end
                .or(next.filter(|n| *n > begin))
                .or(row.end_ms.filter(|e| *e > begin))
                .unwrap_or(begin + 500);
            let space = word.text.ends_with(char::is_whitespace);
            words.push(Word {
                text: word.text.trim().into(),
                start: begin,
                end,
                space,
                background: false,
            });
        }
        let text = if words.is_empty() {
            row.text.trim().into()
        } else {
            join(&words)
        };
        if !text.is_empty() {
            let start = words.first().map_or(start, |w| start.min(w.start));
            let end = words.iter().map(|w| w.end).max().max(row.end_ms);
            lines.push(Line {
                start,
                end,
                text,
                words,
                ..Default::default()
            });
        }
    }
    lines.sort_by_key(|l| l.start);
    (!lines.is_empty()).then_some(lines)
}

fn best_kugou(reply: &Value, seconds: Option<u64>) -> Option<(String, String)> {
    let candidate = |v: &Value| {
        let id = v["id"]
            .as_str()
            .map(String::from)
            .or_else(|| v["id"].as_i64().map(|i| i.to_string()))?;
        Some((
            id,
            v["accesskey"].as_str()?.to_string(),
            v["duration"].as_u64()?,
        ))
    };
    let mut candidates = reply["candidates"].as_array()?.iter().filter_map(candidate);
    let off = |ms: u64| seconds.map_or(0, |s| (ms / 1000).abs_diff(s));
    let best = match seconds {
        None => candidates.next()?,
        Some(_) => candidates
            .min_by_key(|c| off(c.2))
            .filter(|c| off(c.2) <= 8)?,
    };
    Some((best.0, best.1))
}

fn read_kugou(content: &str) -> Option<Lyrics> {
    static CREDITS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:作词|作曲|词|曲|编曲|制作人|词曲|填词|混音|录音|监制|Lyrics|Composer|Composed by|Written by|Arranger|Producer)\s*[:：]").unwrap()
    });
    let raw = String::from_utf8(BASE64_STANDARD.decode(content).ok()?).ok()?;
    let timed: Vec<&str> = raw
        .trim_start_matches('\u{feff}')
        .lines()
        .filter(|l| l.starts_with("[0") || l.starts_with("[1"))
        .collect();
    let mut lyrics = from_text(&timed.join("\n"), Source::KuGou, None)?;
    lyrics.lines.retain(|l| !CREDITS.is_match(l.text.trim()));
    (!lyrics.lines.is_empty()).then_some(lyrics)
}

fn read_limusic(reply: Value, r: &Request) -> Found {
    #[derive(Deserialize)]
    struct Reply {
        video_id: String,
        #[serde(default)]
        authors: Vec<String>,
        #[serde(default)]
        singers: HashMap<String, String>,
        #[serde(default)]
        instrumental: bool,
        lines: Vec<Row>,
    }
    #[derive(Deserialize)]
    struct Row {
        text: String,
        time_ms: Option<u64>,
        end_time_ms: Option<u64>,
        words: Option<Vec<Part>>,
        agent: Option<String>,
        romanized: Option<String>,
        romanized_words: Option<Vec<Part>>,
    }
    #[derive(Deserialize)]
    struct Part {
        text: String,
        start_ms: u64,
        end_ms: u64,
        #[serde(default)]
        bg: bool,
    }
    // Lo spazio sta già dentro al testo della parola.
    let words = |parts: Option<Vec<Part>>| -> Result<Vec<Word>, Error> {
        let word = |p: Part| {
            let text = p.text.strip_suffix(' ').map(String::from);
            let space = text.is_some();
            let word = Word {
                text: text.unwrap_or(p.text),
                start: p.start_ms,
                end: p.end_ms,
                space,
                background: p.bg,
            };
            if p.end_ms < p.start_ms {
                Err(Error::Unexpected)
            } else {
                Ok(word)
            }
        };
        parts.unwrap_or_default().into_iter().map(word).collect()
    };
    let reply: Reply = serde_json::from_value(reply).map_err(|_| Error::Unexpected)?;
    if reply.video_id != r.id || reply.instrumental {
        return Ok(None);
    }
    let mut lines = Vec::new();
    for row in reply.lines {
        let mut all = words(row.words)?;
        let start = row.time_ms.or(all.iter().map(|w| w.start).min());
        let end = row.end_time_ms.or(all.iter().map(|w| w.end).max());
        if start.is_none() && row.text.trim().is_empty() {
            continue;
        }
        if end.is_some_and(|e| e < start.unwrap_or(0)) {
            return Err(Error::Unexpected);
        }
        let background = !all.is_empty() && all.iter().all(|w| w.background);
        all.iter_mut()
            .filter(|_| background)
            .for_each(|w| w.background = false);
        let (coro, lead): (Vec<Word>, Vec<Word>) = all.iter().cloned().partition(|w| w.background);
        let romanized_words = words(row.romanized_words)?;
        let romanized = row
            .romanized
            .filter(|t| !t.trim().is_empty())
            .or_else(|| Some(join(&romanized_words)));
        lines.push(Line {
            start: start.unwrap_or(0),
            end,
            text: if lead.is_empty() {
                row.text.trim().into()
            } else {
                join(&lead)
            },
            words: all,
            singer: row.agent,
            background,
            background_text: (!coro.is_empty()).then(|| join(&coro)),
            romanized: romanized.filter(|t| !t.is_empty()),
            romanized_words,
            ..Default::default()
        });
    }
    let singer = |(id, name): (String, String)| {
        let kind = if id == "v1000" {
            SingerKind::Group
        } else {
            SingerKind::Person
        };
        (
            id,
            Singer {
                kind,
                name: Some(name).filter(|n| !n.is_empty()),
            },
        )
    };
    let authors: Vec<String> = reply
        .authors
        .into_iter()
        .filter(|a| !a.trim().is_empty())
        .collect();
    Ok((!lines.is_empty()).then(|| Lyrics {
        source: Source::Limusic.name().into(),
        source_id: Some(r.id.clone()),
        curator: (!authors.is_empty()).then(|| authors.join(", ")),
        exact: r.is_video,
        writers: Vec::new(),
        singers: reply.singers.into_iter().map(singer).collect(),
        lines,
    }))
}

fn read_simp_music(reply: &Value, r: &Request) -> Option<Lyrics> {
    let songs = reply["data"].as_array()?;
    let off = |v: &Value| match (v["durationSeconds"].as_f64(), r.seconds()) {
        (Some(found), Some(wanted)) => (found - wanted as f64).abs(),
        _ => 0.0,
    };
    let song = songs
        .iter()
        .filter(|v| off(v) <= 10.0)
        .min_by(|a, b| off(a).total_cmp(&off(b)))?;
    let read = |key: &str| {
        song[key]
            .as_str()
            .and_then(|t| from_text(t, Source::SimpMusic, None))
    };
    read("richSyncLyrics")
        .or_else(|| read("syncedLyrics"))
        .or_else(|| read("plainLyrics").or_else(|| read("plainLyric")))
}

fn read_paxsenix(reply: Value, language: &str) -> Option<Lyrics> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Row {
        #[serde(default)]
        timestamp: u64,
        #[serde(default)]
        endtime: u64,
        #[serde(default)]
        duration: u64,
        #[serde(default)]
        text: Vec<Part>,
        #[serde(default)]
        background: bool,
        #[serde(default)]
        background_text: Vec<Part>,
        #[serde(default)]
        opposite_turn: bool,
    }
    #[derive(Deserialize)]
    struct Part {
        text: String,
        timestamp: u64,
        endtime: u64,
    }
    let text = |key: &str| reply[key].as_str().filter(|t| !t.trim().is_empty());
    let source = Source::Paxsenix;
    if !reply["type"]
        .as_str()
        .is_some_and(|t| t.eq_ignore_ascii_case("none"))
    {
        let found = text("ttmlContent").and_then(|t| ttml::parse(t, source.name(), language));
        let found = found.or_else(|| from_text(text("elrcMultiPerson")?, source, None));
        if let Some(found) = found.or_else(|| from_text(text("elrc")?, source, None)) {
            return Some(found);
        }
    }
    if let Some(found) = text("plain").and_then(|t| from_text(t, source, None)) {
        return Some(found);
    }
    let words = |parts: Vec<Part>, background| -> Vec<Word> {
        let word = |p: Part| Word {
            space: p.text.ends_with(' '),
            text: p.text.trim_end().into(),
            start: p.timestamp,
            end: p.endtime.max(p.timestamp),
            background,
        };
        parts
            .into_iter()
            .filter(|p| !p.text.trim().is_empty())
            .map(word)
            .collect()
    };
    let rows: Vec<Row> = serde_json::from_value(reply["content"].clone()).ok()?;
    let mut lines: Vec<Line> = Vec::new();
    let mut last_turn = false;
    for row in rows {
        let end = Some(row.endtime)
            .filter(|e| *e > row.timestamp)
            .unwrap_or(row.timestamp + row.duration);
        // Una riga che comincia prima della fine dell'altra e la supera è il coro di quella.
        let inline = lines.last().is_some_and(|l| {
            let overlaps = row.background_text.is_empty()
                && row.opposite_turn == last_turn
                && l.end.is_some_and(|e| row.timestamp < e && end > e);
            l.background_text.is_none()
                && !l.background
                && !l.words.is_empty()
                && !row.text.is_empty()
                && (row.background || overlaps)
        });
        let mut own = words(row.text, inline);
        let coro = words(row.background_text, true);
        let mark = |line: &mut Line, coro: Vec<Word>| {
            if !coro.is_empty() {
                line.background_text = Some(join(&coro));
                line.end = line.end.max(coro.iter().map(|w| w.end).max());
                line.words.extend(coro);
            }
        };
        if let Some(line) = lines.last_mut().filter(|_| inline) {
            mark(line, own);
            continue;
        }
        let text = join(&own);
        if text.is_empty() {
            continue;
        }
        if own.iter().all(|w| w.end == w.start) {
            own.clear();
        }
        let singer = Some(if row.opposite_turn { "v2" } else { "v1" }.to_string());
        last_turn = row.opposite_turn;
        let end = Some(end).filter(|e| *e > row.timestamp);
        let mut line = Line {
            start: row.timestamp,
            end,
            text,
            words: own,
            singer,
            background: row.background,
            ..Default::default()
        };
        mark(&mut line, coro);
        lines.push(line);
    }
    (!lines.is_empty()).then(|| Lyrics {
        source: source.name().into(),
        lines,
        ..Default::default()
    })
}

/// Quelli scritti a mano nella lingua giusta, poi quelli scritti a mano in un'altra, poi quelli automatici.
fn preferred<'a>(tracks: &'a [Caption], language: &str) -> Option<&'a Caption> {
    let base = |l: &str| l.split('-').next().unwrap_or_default().to_lowercase();
    tracks.iter().min_by_key(|t| {
        let exact = t.language.eq_ignore_ascii_case(language);
        let same = base(&t.language) == base(language);
        (t.automatic, !exact, !same)
    })
}

fn from_cues(cues: Vec<Cue>, source: Source) -> Option<Lyrics> {
    let line = |cue: Cue| {
        let end = cue.start_ms + cue.duration_ms.max(1);
        let known: Vec<(String, u64)> = cue
            .words
            .into_iter()
            .map(|(w, at)| (w, at.clamp(cue.start_ms, (end - 1).max(cue.start_ms))))
            .collect();
        let mut words = Vec::with_capacity(known.len());
        // Parole con lo stesso inizio si dividono il tempo fino alle prossime.
        for group in known.chunk_by(|a, b| a.1 == b.1) {
            let start = group[0].1;
            let next = known
                .iter()
                .map(|w| w.1)
                .find(|t| *t > start)
                .unwrap_or(end);
            let (count, span) = (
                group.len() as u64,
                (next.max(start + 1) - start).max(group.len() as u64),
            );
            for (i, (text, _)) in group.iter().enumerate() {
                let at = |i: u64| start + span * i / count;
                words.push(Word {
                    text: text.clone(),
                    start: at(i as u64),
                    end: at(i as u64 + 1),
                    space: true,
                    background: false,
                });
            }
        }
        Line {
            start: cue.start_ms,
            end: (cue.duration_ms > 0).then_some(end),
            text: cue.text,
            words,
            ..Default::default()
        }
    };
    let lines: Vec<Line> = cues.into_iter().map(line).collect();
    (!lines.is_empty()).then(|| Lyrics {
        source: source.name().into(),
        lines,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn request() -> Request {
        Request {
            id: "aaaaaaaaaaa".into(),
            title: "Hello".into(),
            artist: "Adele".into(),
            album: Some("25".into()),
            duration_ms: Some(200_000),
            is_video: false,
        }
    }

    #[test]
    fn lrclib_sceglie_il_brano_giusto() {
        let song = |id, name: &str, duration, synced: &str| {
            json!({
                "id": id, "trackName": name, "artistName": "Adele", "albumName": "25", "duration": duration,
                "instrumental": false, "syncedLyrics": synced, "plainLyrics": "x",
            })
        };
        let reply = json!([
            song(1, "Hello (Live)", 200, "[00:01.00]no"),
            song(2, "Hello", 230, "[00:01.00]no"),
            song(3, "Hello", 204, "[00:01.00]lontano"),
            song(4, "Hello", 201, "[00:01.00]giusto")
        ]);
        let found = best_lrclib(&reply, &request()).unwrap();
        assert_eq!(
            (found.source_id.as_deref(), found.lines[0].text.as_str()),
            (Some("4"), "giusto")
        );
        assert_eq!(found.page().unwrap(), "https://lrclib.net/tracks/4");
        let lines = read_lyricsfile("version: '1.0'\nlines:\n  - text: ciao a\n    start_ms: 1000\n    end_ms: 3000\n    words:\n      - text: ciao\n        start_ms: 1000\n      - text: ' a'\n        start_ms: 1500\n").unwrap();
        assert_eq!(
            (
                lines[0].text.as_str(),
                lines[0].words[0].end,
                lines[0].words[1].end
            ),
            ("ciao a", 1500, 3000)
        );
        assert!(read_lyricsfile("version: '2.0'\nlines: []").is_none());
    }

    #[test]
    fn lrc_red_e_kugou() {
        let reply = json!({ "results": [
            { "track_name": "Hello", "artist_name": "Queen", "duration": 200, "timing_type": "word", "lyricsUrl": "https://a/1" },
            { "track_name": "Hello", "artist_name": "Adele", "duration": 201, "timing_type": "line", "lyricsUrl": "https://a/2" },
            { "track_name": "Hello", "artist_name": "Adele", "duration": 200, "timing_type": "word", "lyricsUrl": "/l/3" },
        ]});
        assert_eq!(
            best_red(&reply, &request()).unwrap().1,
            "https://lrc.red/l/3"
        );
        let reply = json!({ "candidates": [
            { "id": "1", "accesskey": "a", "duration": 215_000 }, { "id": 2, "accesskey": "b", "duration": 203_000 }] });
        assert_eq!(best_kugou(&reply, Some(200)).unwrap().0, "2");
        assert!(best_kugou(&reply, Some(100)).is_none());
        let lrc =
            BASE64_STANDARD.encode("\u{feff}[ti:x]\r\n[00:00.10]作词：Uno\r\n[00:05.00]ciao\r\n");
        let lines = read_kugou(&lrc).unwrap().lines;
        assert_eq!((lines.len(), lines[0].text.as_str()), (1, "ciao"));
    }

    #[test]
    fn limusic_unison_e_paxsenix() {
        let reply = json!({ "video_id": "aaaaaaaaaaa", "authors": ["Bea"], "singers": { "v1": "Adele" }, "lines": [
            { "text": "ciao oh", "time_ms": 1000, "end_time_ms": 2000, "agent": "v1", "romanized": "tschau",
              "words": [{ "text": "ciao ", "start_ms": 1000, "end_ms": 1500 }, { "text": "oh", "start_ms": 1500, "end_ms": 2000, "bg": true }] },
            { "text": "" },
        ]});
        let found = read_limusic(reply.clone(), &request()).unwrap().unwrap();
        assert_eq!(
            (
                found.lines.len(),
                found.lines[0].text.as_str(),
                found.lines[0].background_text.as_deref()
            ),
            (1, "ciao", Some("oh"))
        );
        assert!(
            read_limusic(
                reply,
                &Request {
                    id: "b".into(),
                    ..request()
                }
            )
            .unwrap()
            .is_none()
        );

        let reply = json!({ "success": true, "data": { "lyrics": "[00:01.00]a\n[00:02.00]b", "format": "lrc", "videoId": "v", "submitter": { "displayName": "Carla" } } });
        let found = read_unison(&reply, "it").unwrap().unwrap();
        assert_eq!(
            (
                found.lines.len(),
                found.curator.as_deref(),
                found.source_id.as_deref()
            ),
            (2, Some("Carla"), Some("v"))
        );

        let part = |t: &str, a: u64, b: u64| json!({ "text": t, "timestamp": a, "endtime": b });
        let reply = json!({ "type": "Syllable", "content": [
            { "timestamp": 1000, "endtime": 2000, "text": [part("Hel", 1000, 1200), part("lo ", 1200, 1500), part("you", 1500, 2000)] },
            { "timestamp": 1800, "endtime": 2500, "text": [part("(oh)", 1800, 2500)], "background": true },
            { "timestamp": 3000, "duration": 500, "text": [part("Bye", 3000, 3500)], "oppositeTurn": true },
        ]});
        let found = read_paxsenix(reply, "it").unwrap();
        let first = &found.lines[0];
        assert_eq!(
            (
                found.lines.len(),
                first.text.as_str(),
                first.background_text.as_deref(),
                first.end
            ),
            (2, "Hello you", Some("(oh)"), Some(2500))
        );
        assert_eq!(found.lines[1].singer.as_deref(), Some("v2"));
        assert_eq!(apple_title("Hello (Official Video) feat. Bob"), "Hello");
        assert_eq!(first_artist("Muse & Bob"), "Muse");
    }

    #[test]
    fn sottotitoli() {
        let cue = Cue {
            text: "uno due tre".into(),
            start_ms: 1000,
            duration_ms: 1000,
            words: vec![
                ("uno".into(), 1000),
                ("due".into(), 1500),
                ("tre".into(), 1500),
            ],
        };
        let found = from_cues(vec![cue], Source::Captions).unwrap();
        let times: Vec<(u64, u64)> = found.lines[0]
            .words
            .iter()
            .map(|w| (w.start, w.end))
            .collect();
        assert_eq!(times, [(1000, 1500), (1500, 1750), (1750, 2000)]);
        let track = |language: &str, automatic| Caption {
            language: language.into(),
            automatic,
            url: String::new(),
        };
        let tracks = [track("it", true), track("en", false), track("it-CH", false)];
        assert_eq!(preferred(&tracks, "it").unwrap().language, "it-CH");
        assert_eq!(preferred(&tracks[..2], "it").unwrap().language, "en");
    }
}

#[cfg(test)]
mod elsewhere_tests {
    use super::*;

    #[test]
    fn words_of_the_service_lose_the_credits() {
        let raw = Raw {
            lines: "[00:00.00]晴天 - 周杰伦 (Jay Chou)\n[00:02.25]词：周杰伦\n[00:04.50]曲：周杰伦\n[00:29.25]故事的小黄花\n[00:32.70]从出生那年就飘着".into(),
            translated: "[00:29.25]The little yellow flower\n[00:32.70]//".into(),
            ..Default::default()
        };
        let lyrics = read_elsewhere(&raw).unwrap();
        assert_eq!(lyrics.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["故事的小黄花", "从出生那年就飘着"]);
        assert_eq!(lyrics.lines[0].translation.as_deref(), Some("The little yellow flower"));
        assert_eq!(lyrics.lines[1].translation, None);
    }

    #[test]
    fn every_word_has_its_time() {
        let raw = Raw { timed: "{\"t\":0}\n[0,1000](0,1000,0) 作词 : 周杰伦\n[24080,500](24080,280,0)半(24360,210,0)夜\n[30000,900](30000,400,0)Hello (30400,500,0)you (all)".into(), ..Default::default() };
        let lyrics = read_elsewhere(&raw).unwrap();
        assert_eq!((lyrics.lines.len(), lyrics.lines[0].start, lyrics.lines[0].end), (2, 24080, Some(24580)));
        assert_eq!((lyrics.lines[0].text.as_str(), lyrics.lines[0].words[1].end), ("半夜", 24570));
        assert_eq!(lyrics.lines[1].text, "Hello you (all)");
    }
}
