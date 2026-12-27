//! Riconosce la musica che si sente, con l'impronta e il servizio di Shazam.

use crate::http::{Error, Kind, agent, read};
use base64::Engine;
use kalulu_data::Data;
use kalulu_youtube::pages::{Filter, Item, Song};
use kalulu_youtube::{Locale, YouTube};
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Istanti al secondo dell'audio da riconoscere, a un canale.
pub const RATE: u32 = 16_000;
/// Quanto ascoltare.
pub const LISTEN: Duration = Duration::from_secs(12);

const SIZE: usize = 2048;
const BINS: usize = SIZE / 2 + 1;
const RING: usize = 256;
const MAX_PEAKS: usize = 255;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recognized {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub cover: Option<String>,
    pub genre: Option<String>,
    pub released: Option<String>,
    pub label: Option<String>,
    pub isrc: Option<String>,
    pub shazam_url: Option<String>,
    pub apple_url: Option<String>,
    pub spotify_url: Option<String>,
    /// Il brano da suonare su YouTube.
    pub video_id: Option<String>,
    /// Quanto somiglia a ciò che si è canticchiato, da 0 a 100.
    pub sure: Option<u8>,
}

struct Peak {
    pass: u32,
    magnitude: u16,
    bin: u16,
}

struct Listener {
    fft: Arc<dyn Fft<f64>>,
    window: Vec<f64>,
    samples: Vec<i16>,
    at: usize,
    outputs: Vec<Vec<f64>>,
    spread: Vec<Vec<f64>>,
    pass: usize,
    peaks: [Vec<Peak>; 4],
}

impl Listener {
    fn new() -> Self {
        let window = (0..SIZE)
            .map(|i| 0.5 * (1.0 - (std::f64::consts::TAU * (i + 1) as f64 / 2049.0).cos()));
        Self {
            fft: FftPlanner::new().plan_fft_forward(SIZE),
            window: window.collect(),
            samples: vec![0; SIZE],
            at: 0,
            outputs: vec![vec![0.0; BINS]; RING],
            spread: vec![vec![0.0; BINS]; RING],
            pass: 0,
            peaks: Default::default(),
        }
    }

    fn hear(&mut self, samples: &[i16]) {
        for sample in samples {
            self.samples[self.at] = *sample;
            self.at = (self.at + 1) % SIZE;
        }
        let sample = |i: usize| f64::from(self.samples[(self.at + i) % SIZE]) * self.window[i];
        let mut wave: Vec<Complex<f64>> = (0..SIZE).map(|i| Complex::new(sample(i), 0.0)).collect();
        self.fft.process(&mut wave);
        let now = self.pass % RING;
        for (out, wave) in self.outputs[now].iter_mut().zip(&wave) {
            *out = (wave.norm_sqr() / f64::from(1 << 17)).max(1e-10);
        }
        self.spread_peaks(now);
        self.pass += 1;
        if self.pass >= 47 {
            self.find_peaks();
        }
    }

    /// Ogni picco copre anche le frequenze e i momenti vicini.
    fn spread_peaks(&mut self, now: usize) {
        let row = &self.outputs[now];
        let wide = |i: usize| {
            if i < BINS - 2 {
                row[i].max(row[i + 1]).max(row[i + 2])
            } else {
                row[i]
            }
        };
        self.spread[now] = (0..BINS).map(wide).collect();
        for bin in 0..BINS {
            let mut top = self.spread[now][bin];
            for before in [1, 3, 6] {
                let old = &mut self.spread[(now + RING - before) % RING][bin];
                top = top.max(*old);
                *old = top;
            }
        }
    }

    fn find_peaks(&mut self) {
        // Le distanze sono dal prossimo posto libero.
        let near = |back: isize| (self.pass as isize + back).rem_euclid(RING as isize) as usize;
        let (row, around) = (&self.outputs[near(-46)], &self.spread[near(-49)]);
        let level = |v: f64| v.max(1.0 / 64.0).ln() * 1477.3 + 6144.0;
        for bin in 10..BINS - 8 {
            let value = row[bin];
            if value < 1.0 / 64.0 || value < around[bin] {
                continue;
            }
            let beside = [-10, -7, -4, -3, 1, 2, 5, 8]
                .iter()
                .any(|o| value <= around[bin.wrapping_add_signed(*o)]);
            let others = [
                -53, -45, 165, 172, 179, 186, 193, 200, 214, 221, 228, 235, 242, 249,
            ];
            if beside
                || others
                    .iter()
                    .any(|o| value <= self.spread[near(*o)][bin - 1])
            {
                continue;
            }
            let (before, here, after) = (level(row[bin - 1]), level(value), level(row[bin + 1]));
            let exact = bin as f64 * 64.0 + (after - before) * 32.0 / (here * 2.0 - before - after);
            let band = match exact * (f64::from(RATE) / 2.0 / 1024.0 / 64.0) {
                f if f < 250.0 => continue,
                f if f < 520.0 => 0,
                f if f < 1450.0 => 1,
                f if f < 3500.0 => 2,
                f if f <= 5500.0 => 3,
                _ => continue,
            };
            self.peaks[band].push(Peak {
                pass: self.pass as u32 - 46,
                magnitude: here as u16,
                bin: exact as u16,
            });
        }
    }
}

fn checksum(bytes: &[u8]) -> u32 {
    let byte = |crc: u32, b: &u8| {
        (0..8).fold(crc ^ u32::from(*b), |c, _| {
            (c >> 1) ^ (0xedb8_8320 & (c & 1).wrapping_neg())
        })
    };
    !bytes.iter().fold(!0, byte)
}

/// L'impronta di un pezzo di musica a [`RATE`], in un canale.
pub fn signature(audio: &[i16]) -> String {
    let mut listener = Listener::new();
    let mut heard = 0;
    for part in audio.as_chunks::<128>().0 {
        let enough = heard as f64 / f64::from(RATE) >= 12.0;
        if enough && listener.peaks.iter().map(Vec::len).sum::<usize>() >= MAX_PEAKS {
            break;
        }
        heard += 128;
        listener.hear(part);
    }
    let mut contents: Vec<u8> = Vec::new();
    for (band, peaks) in listener
        .peaks
        .iter()
        .enumerate()
        .filter(|b| !b.1.is_empty())
    {
        let (mut bytes, mut last) = (Vec::new(), 0);
        for peak in peaks {
            if peak.pass - last >= 255 {
                bytes.push(0xff);
                bytes.extend(peak.pass.to_le_bytes());
                last = peak.pass;
            }
            bytes.push((peak.pass - last) as u8);
            bytes.extend(peak.magnitude.to_le_bytes());
            bytes.extend(peak.bin.to_le_bytes());
            last = peak.pass;
        }
        contents.extend((0x6003_0040 + band as u32).to_le_bytes());
        contents.extend((bytes.len() as u32).to_le_bytes());
        contents.append(&mut bytes);
        contents.resize(contents.len().next_multiple_of(4), 0);
    }
    let size = contents.len() as u32 + 8;
    let samples = (f64::from(heard) + f64::from(RATE) * 0.24) as u32;
    let header = [
        0xcafe_2580,
        0,
        size,
        0x9411_9c00,
        0,
        0,
        0,
        3 << 27,
        0,
        0,
        samples,
        (15 << 19) + 0x40000,
        0x4000_0000,
        size,
    ];
    let mut bytes: Vec<u8> = header.iter().flat_map(|v: &u32| v.to_le_bytes()).collect();
    bytes.append(&mut contents);
    let crc = checksum(&bytes[8..]);
    bytes[4..8].copy_from_slice(&crc.to_le_bytes());
    format!(
        "data:audio/vnd.shazam.sig;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

fn parse(body: &Value) -> Option<Recognized> {
    let track = &body["track"];
    let text = |v: &Value| {
        v.as_str()
            .filter(|t| !t.trim().is_empty())
            .map(String::from)
    };
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let details: Vec<Value> = list(&track["sections"])
        .iter()
        .filter(|s| s["type"] == "SONG")
        .flat_map(|s| list(&s["metadata"]))
        .collect();
    let detail = |name: &str| {
        details
            .iter()
            .find(|d| d["title"] == name)
            .and_then(|d| text(&d["text"]))
    };
    let link = |items: &str, key: &str, name: &str| {
        let items = list(&track["hub"][items]);
        let found = items.iter().find(|i| {
            i[key]
                .as_str()
                .is_some_and(|t| t.to_lowercase().contains(name))
        })?;
        text(&found["actions"][0]["uri"])
    };
    let video = link("options", "type", "video").and_then(|url| {
        let id = url
            .split_once("v=")
            .or(url.split_once("youtu.be/"))?
            .1
            .get(..11)?
            .to_string();
        kalulu_youtube::video_id(&id).ok().map(Into::into)
    });
    Some(Recognized {
        sure: None,
        track_id: text(&track["key"])
            .or_else(|| text(&body["tagid"]))
            .unwrap_or_default(),
        title: text(&track["title"])?,
        artist: text(&track["subtitle"]).unwrap_or_default(),
        album: detail("Album"),
        cover: text(&track["images"]["coverarthq"]).or_else(|| text(&track["images"]["coverart"])),
        genre: text(&track["genres"]["primary"]),
        released: detail("Released"),
        label: detail("Label"),
        isrc: text(&track["isrc"]),
        shazam_url: text(&track["url"]),
        apple_url: link("options", "providername", "apple"),
        spotify_url: link("providers", "caption", "spotify"),
        video_id: video,
    })
}

/// Solo lettere e numeri, minuscoli.
fn bare(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Il titolo senza ciò che cambia da un servizio all'altro: ospiti, versioni, parentesi.
fn core(title: &str) -> String {
    let mut depth = 0;
    let plain: String = title
        .chars()
        .filter(|c| {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' => {
                    depth -= 1;
                    return false;
                }
                _ => {}
            }
            depth <= 0
        })
        .collect();
    let mut plain = plain.to_lowercase();
    for cut in [" - ", " feat", " ft.", " ft "] {
        if let Some(at) = plain.find(cut).filter(|at| *at > 0) {
            plain.truncate(at);
        }
    }
    let short = bare(&plain);
    if short.is_empty() { bare(title) } else { short }
}

/// I nomi di chi canta, uno per uno.
fn names(artist: &str) -> Vec<String> {
    let mut all = artist.to_lowercase();
    for mark in [" feat. ", " feat ", " ft. ", " ft ", " & ", " x ", " and ", " e ", " with ", " vs. ", " vs ", ";", "/"] {
        all = all.replace(mark, ",");
    }
    all.split(',').map(bare).filter(|n| !n.is_empty()).collect()
}

/// Quanto un brano di YouTube è quello riconosciuto: 0 per niente, 5 uguale.
fn likeness(song: &Song, found: &Recognized) -> u8 {
    let (title, full) = (core(&found.title), bare(&found.title));
    if title.is_empty() {
        return 0;
    }
    let (theirs, whole) = (core(&song.title), bare(&song.title));
    let singers: Vec<String> = song.artists.iter().flat_map(|a| names(&a.name)).collect();
    let near = |a: &str, b: &str| a == b || (a.len().min(b.len()) >= 4 && (a.contains(b) || b.contains(a)));
    let artist = names(&found.artist).iter().any(|n| {
        // Nei video il nome è spesso nel titolo.
        singers.iter().any(|s| near(s, n)) || (n.len() >= 3 && whole.contains(n.as_str()))
    });
    match () {
        _ if whole == full && artist => 5,
        _ if theirs == title && artist => 4,
        _ if whole.contains(&title) && artist => 3,
        // Un nome scritto in un altro alfabeto: basta il titolo, se non è corto.
        _ if whole == full && title.chars().count() >= 6 => 1,
        _ => 0,
    }
}

/// Lo stesso titolo, senza badare a ospiti, versioni e parentesi.
pub fn same_title(one: &str, other: &str) -> bool {
    core(one) == core(other)
}

/// Lo stesso brano, anche se in un'altra versione.
pub fn same_song(title: &str, artist: &str, found: &Recognized) -> bool {
    let artists = vec![kalulu_youtube::pages::ArtistRef { id: None, name: artist.into() }];
    likeness(&Song { title: title.into(), artists, ..Default::default() }, found) > 0
}

pub struct Recognizer {
    agent: ureq::Agent,
    youtube: YouTube,
    data: Data,
    last: Mutex<Option<Instant>>,
}

impl Recognizer {
    pub fn new(youtube: YouTube, data: Data) -> Self {
        Self {
            agent: agent(),
            youtube,
            data,
            last: Mutex::new(None),
        }
    }

    /// Cerca il brano, lo collega a YouTube e lo aggiunge alla cronologia dei riconoscimenti.
    /// `None` se Shazam non lo conosce.
    pub fn recognize(&self, audio: &[i16]) -> Result<Option<Recognized>, Error> {
        let found = self.identify(audio)?;
        Ok(found.map(|found| self.locate(found)))
    }

    /// Chiede solo che brano è, senza cercarlo su YouTube.
    pub fn identify(&self, audio: &[i16]) -> Result<Option<Recognized>, Error> {
        let signature = signature(audio);
        let mut attempt = 0;
        loop {
            match self.ask(&signature, audio.len()) {
                Err(e) if e.kind == Kind::Retry && attempt < 2 => attempt += 1,
                other => return other,
            }
            std::thread::sleep(Duration::from_secs(attempt));
        }
    }

    /// Trova il brano su YouTube e lo ricorda.
    pub fn locate(&self, mut found: Recognized) -> Recognized {
        // Il video che indica Shazam è spesso il videoclip: si preferisce il brano di YouTube Music.
        if let Some(id) = self.on_youtube(&found) {
            found.video_id = Some(id);
        }
        self.data.remember_recognition(&found).ok();
        found
    }

    fn ask(&self, signature: &str, samples: usize) -> Result<Option<Recognized>, Error> {
        {
            let mut last = self.last.lock().unwrap();
            let wait = last.map_or(Duration::ZERO, |l| {
                Duration::from_millis(1200).saturating_sub(l.elapsed())
            });
            std::thread::sleep(wait);
            *last = Some(Instant::now());
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let id = |salt: u128| {
            let mixed =
                (now.as_nanos() ^ salt).wrapping_mul(0x9e37_79b9_7f4a_7c15_f39c_c060_5ced_c835);
            let hex = format!("{mixed:032x}");
            format!(
                "{}-{}-4{}-a{}-{}",
                &hex[..8],
                &hex[8..12],
                &hex[13..16],
                &hex[17..20],
                &hex[20..]
            )
        };
        let Locale {
            language: hl,
            country: gl,
        } = self.youtube.locale();
        let hl = hl.split('-').next().unwrap_or("en").to_string();
        let url = format!(
            "https://amp.shazam.com/discovery/v5/{hl}/{gl}/android/-/tag/{}/{}",
            id(1).to_uppercase(),
            id(2)
        );
        let query = [
            ("sync", "true"),
            ("webv3", "true"),
            ("sampling", "true"),
            ("connected", ""),
            ("shazamapiversion", "v3"),
            ("sharehub", "true"),
            ("video", "v3"),
        ];
        // La posizione non si manda: non serve a riconoscere il brano.
        let body = json!({
            "geolocation": { "altitude": 0, "latitude": 0, "longitude": 0 },
            "signature": { "samplems": samples as u64 * 1000 / u64::from(RATE), "timestamp": now.as_secs(), "uri": signature },
            "timestamp": now.as_secs(),
            "timezone": "Europe/London",
        });
        let reply = read(
            self.agent
                .post(url)
                .query_pairs(query)
                .header("Content-Language", format!("{hl}_{gl}"))
                .send_json(body)?,
        );
        if reply.status == 404 {
            return Ok(None);
        }
        Ok(parse(&reply.success()?))
    }

    fn on_youtube(&self, found: &Recognized) -> Option<String> {
        let full = format!("{} {}", found.title, found.artist);
        let title = found.title.split(['(', '[']).next().unwrap_or_default().trim();
        let short = format!("{} {}", title, found.artist.split([',', '&']).next().unwrap_or_default().trim());
        let mut searches = Vec::new();
        if let Some(isrc) = &found.isrc {
            searches.push((isrc.as_str(), Some(Filter::Songs)));
        }
        searches.push((full.trim(), Some(Filter::Songs)));
        searches.push((full.trim(), Some(Filter::Videos)));
        if short.trim() != full.trim() {
            searches.push((short.trim(), Some(Filter::Songs)));
        }
        searches.push((full.trim(), None));
        let mut best: Option<(u8, String)> = None;
        for (query, filter) in searches {
            // Una ricerca andata male non ferma le altre.
            let items: Vec<Item> = match filter {
                Some(filter) => self.youtube.search_only(query, filter).map(|r| r.items),
                None => self.youtube.search(query).map(|all| all.into_iter().flat_map(|g| g.items).collect()),
            }
            .unwrap_or_default();
            for item in items {
                if let Item::Song(song) = item {
                    let score = likeness(&song, found);
                    if score > best.as_ref().map_or(0, |b| b.0) {
                        best = Some((score, song.id));
                    }
                }
            }
            if best.as_ref().is_some_and(|b| b.0 >= 3) {
                break;
            }
        }
        best.map(|b| b.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trova_il_brano_anche_se_e_scritto_diverso() {
        let song = |title: &str, artists: &[&str]| Song {
            title: title.into(),
            artists: artists.iter().map(|a| kalulu_youtube::pages::ArtistRef { id: None, name: (*a).into() }).collect(),
            ..Default::default()
        };
        let found = |title: &str, artist: &str| Recognized { title: title.into(), artist: artist.into(), ..Default::default() };
        let score = |a: &Song, b: Recognized| likeness(a, &b);
        assert_eq!(score(&song("Hello", &["Adele"]), found("Hello", "Adele")), 5);
        assert_eq!(score(&song("Stay", &["The Kid LAROI", "Justin Bieber"]), found("Stay (feat. Justin Bieber)", "The Kid LAROI & Justin Bieber")), 4);
        assert_eq!(score(&song("Creep (Remastered)", &["Radiohead"]), found("Creep - Radio Edit", "Radiohead")), 4);
        assert_eq!(score(&song("Adele - Hello (Official Video)", &["AdeleVEVO"]), found("Hello", "Adele")), 3);
        assert_eq!(score(&song("Hello", &["Lionel Richie"]), found("Hello", "Adele")), 0);
        assert_eq!(score(&song("Someone Like You", &["Adele"]), found("Hello", "Adele")), 0);
    }

    /// La stessa prova di Meld: rumore fisso, impronta nota.
    #[test]
    fn impronta_uguale_a_quella_di_meld() {
        let mut noise = 12345i32;
        let audio: Vec<i16> = (0..RATE * 12)
            .map(|_| {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (noise >> 16) as i16
            })
            .collect();
        let signature = signature(&audio);
        let hash = signature
            .bytes()
            .fold(0i32, |h, b| h.wrapping_mul(31).wrapping_add(b.into()));
        assert_eq!((signature.len(), hash), (13_241, -771_824_122));
    }

    #[test]
    fn legge_la_risposta() {
        let body = json!({ "track": { "key": "1", "title": "Hello", "subtitle": "Adele", "images": { "coverart": "c" },
            "sections": [{ "type": "SONG", "metadata": [{ "title": "Album", "text": "25" }] }],
            "hub": { "options": [{ "providername": "applemusic", "actions": [{ "uri": "apple" }] }],
                "providers": [{ "caption": "Open in Spotify", "actions": [{ "uri": "spotify:x" }] }] } } });
        let found = parse(&body).unwrap();
        assert_eq!(
            (found.album.as_deref(), found.cover.as_deref()),
            (Some("25"), Some("c"))
        );
        assert_eq!(
            (found.apple_url.as_deref(), found.spotify_url.as_deref()),
            (Some("apple"), Some("spotify:x"))
        );
        assert!(parse(&json!({ "matches": [] })).is_none());
    }

    /// `KALULU_AUDIO=brano.s16 cargo test -p kalulu-services dal_vivo_riconosce -- --ignored --nocapture`
    #[test]
    #[ignore = "usa la rete e un file"]
    fn dal_vivo_riconosce() {
        let bytes = std::fs::read(std::env::var("KALULU_AUDIO").unwrap()).unwrap();
        let audio: Vec<i16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes(*b))
            .collect();
        let recognizer = Recognizer::new(
            YouTube::new(Locale::system(), None),
            Data::in_memory().unwrap(),
        );
        println!("{:?}", recognizer.recognize(&audio));
    }

    /// Titoli scritti come li scrive Shazam, da ritrovare su YouTube Music.
    #[test]
    #[ignore = "usa la rete"]
    fn dal_vivo_trova_su_youtube() {
        let recognizer = Recognizer::new(YouTube::new(Locale::system(), None), Data::in_memory().unwrap());
        for (title, artist) in [
            ("Stay (feat. Justin Bieber)", "The Kid LAROI & Justin Bieber"),
            ("Old Town Road (feat. Billy Ray Cyrus) [Remix]", "Lil Nas X"),
            ("Blinding Lights", "The Weeknd"),
            ("Zitti e buoni", "Måneskin"),
            ("One More Time (Radio Edit)", "Daft Punk"),
            ("LUNA (feat. ANNA)", "Shiva, Geolier"),
        ] {
            let found = recognizer.locate(Recognized { title: title.into(), artist: artist.into(), ..Default::default() });
            println!("{title} -> {:?}", found.video_id);
            assert!(found.video_id.is_some(), "{title}");
        }
    }
}
