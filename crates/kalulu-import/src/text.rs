//! Playlist scritte in un file o incollate: CSV, M3U, JSON e testo libero.

use crate::{Error, MAX_TRACKS, Source, Track};
use regex::Regex;
use serde_json::{Map, Value};
use std::path::PathBuf;
use std::sync::LazyLock;
use url::Url;

const MAX_CHARS: usize = 50 << 20;
/// Righe che Meld e Kalulu aggiungono agli M3U per ritrovare artista e titolo senza indovinare.
pub(crate) const TITLE_ONLY: &str = "#METROLIST:TITLE-ONLY";
pub(crate) const ARTIST_LENGTH: &str = "#METROLIST:ARTIST-LENGTH:";
pub(crate) const SEPARATOR: &str = " - ";

macro_rules! regex {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).unwrap());
    };
}
regex!(NUMBERING, r"^\s*(?:\[\d+\]|\d+[.\-):\s]+)\s*");
// Un separatore tra due cifre fa parte del titolo, come in "4:44".
regex!(NUMERIC_TITLE, r"^\s*\d+[.\-:]\d");
regex!(VIDEO_ID, r"^[A-Za-z0-9_-]{11}$");
regex!(SCHEME, r"^([A-Za-z][A-Za-z0-9+.-]*):");
regex!(EXTENSION, r"\.[A-Za-z0-9]+$");
regex!(BY, r#"(?i)^(?:["'“](.+?)["'”]|(.+?))\s+by\s+(.+)$"#);
regex!(SEP_LINE, r"(?i)^sep=([,;\t])(?:\r\n|\r|\n)");
regex!(
    BARE_WORD,
    r#"([\[{,:]\s*)([^\s"\[\]{},:][^"\[\]{},:]*?)(\s*[\]},:])"#
);

/// Trova il file a cui porta un percorso scritto nella playlist.
pub type Resolve<'a> = &'a dyn Fn(&str) -> Option<PathBuf>;

/// Il testo di un file, in UTF-8 o UTF-16.
pub fn decode(bytes: &[u8]) -> Result<String, Error> {
    if bytes.len() > MAX_CHARS * 4 {
        return Err(Error::Unreadable);
    }
    let utf16 = |bytes: &[u8], read: fn([u8; 2]) -> u16| {
        if !bytes.len().is_multiple_of(2) {
            return None;
        }
        let units: Vec<u16> = bytes.chunks(2).map(|b| read([b[0], b[1]])).collect();
        String::from_utf16(&units).ok()
    };
    let text = match bytes {
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8(rest.into()).ok(),
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [a, 0, ..] if *a != 0 => utf16(bytes, u16::from_le_bytes),
        [0, b, ..] if *b != 0 => utf16(bytes, u16::from_be_bytes),
        _ => String::from_utf8(bytes.into()).ok(),
    };
    text.filter(|t| t.len() <= MAX_CHARS * 3)
        .ok_or(Error::Unreadable)
}

/// Quali colonne di una tabella contengono che cosa.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Columns {
    /// La prima riga sono i nomi delle colonne.
    pub header: bool,
    pub title: Option<usize>,
    pub artist: Option<usize>,
    pub album: Option<usize>,
    pub url: Option<usize>,
}

impl Columns {
    pub fn is_valid(&self, count: usize) -> bool {
        let mut chosen: Vec<usize> = [self.title, self.artist, self.album, self.url]
            .into_iter()
            .flatten()
            .collect();
        let total = chosen.len();
        chosen.sort_unstable();
        chosen.dedup();
        (self.title.is_some() || self.url.is_some())
            && chosen.len() == total
            && chosen.iter().all(|c| *c < count)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Csv {
    pub rows: Vec<Vec<String>>,
}

impl Csv {
    pub fn parse(text: &str) -> Result<Self, Error> {
        Self::parse_with(text, false)
    }

    fn parse_with(text: &str, prefer_tabs: bool) -> Result<Self, Error> {
        let text = text.trim_start_matches('\u{feff}');
        let (delimiter, body) = match SEP_LINE.captures(text) {
            Some(c) => (c[1].chars().next().unwrap_or(','), &text[c[0].len()..]),
            None => (delimiter_of(text, prefer_tabs), text),
        };
        let (mut rows, mut row, mut cell) = (Vec::new(), Vec::<String>::new(), String::new());
        // `closed` dopo le virgolette finali: lì può venire solo un separatore.
        let (mut quoted, mut closed) = (false, false);
        let end_row = |row: &mut Vec<String>, rows: &mut Vec<Vec<String>>| {
            let row = std::mem::take(row);
            if !rows.is_empty() || row.iter().any(|c| !c.trim().is_empty()) {
                rows.push(row);
            }
        };
        let mut chars = body.chars().peekable();
        while let Some(c) = chars.next() {
            if quoted {
                match c {
                    '"' if chars.next_if_eq(&'"').is_some() => cell.push('"'),
                    '"' => (quoted, closed) = (false, true),
                    c => cell.push(c),
                }
            } else if c == delimiter {
                row.push(std::mem::take(&mut cell));
                closed = false;
            } else if c == '\r' || c == '\n' {
                row.push(std::mem::take(&mut cell));
                closed = false;
                end_row(&mut row, &mut rows);
                if c == '\r' {
                    chars.next_if_eq(&'\n');
                }
            } else if c == '"' && cell.is_empty() && !closed {
                quoted = true;
            } else if c == '"' || closed {
                return Err(Error::Unreadable);
            } else {
                cell.push(c);
            }
        }
        if quoted {
            return Err(Error::Unreadable);
        }
        if !cell.is_empty() || !row.is_empty() || closed {
            row.push(cell);
            end_row(&mut row, &mut rows);
        }
        Ok(Self { rows })
    }

    pub fn column_count(&self) -> usize {
        self.rows.iter().map(Vec::len).max().unwrap_or(0)
    }

    /// Le colonne riconosciute dai nomi; senza nomi, titolo e poi artista.
    pub fn guess(&self) -> Columns {
        let headers: Vec<String> = self
            .rows
            .first()
            .into_iter()
            .flatten()
            .map(|h| {
                let words = h.to_lowercase().replace('_', " ");
                words.split_whitespace().collect::<Vec<_>>().join(" ")
            })
            .collect();
        let find = |names: &[&str]| headers.iter().position(|h| names.contains(&h.as_str()));
        let columns = Columns {
            header: true,
            title: find(&[
                "title",
                "track",
                "track name",
                "track title",
                "song",
                "song title",
                "name",
            ]),
            artist: find(&[
                "artist",
                "artists",
                "artist name",
                "artist names",
                "artist name(s)",
                "creator",
                "author",
            ]),
            album: find(&["album", "album name", "album title"]),
            url: find(&[
                "video id",
                "videoid",
                "youtube id",
                "youtube video id",
                "youtube url",
                "url",
                "uri",
                "link",
                "track uri",
                "track url",
            ]),
        };
        let found = [columns.title, columns.artist, columns.album, columns.url];
        if found.iter().any(Option::is_some) {
            return columns;
        }
        let count = self.column_count();
        Columns {
            title: (count > 0).then_some(0),
            artist: (count > 1).then_some(1),
            ..Default::default()
        }
    }

    pub fn tracks(&self, columns: &Columns, resolve: Resolve) -> Result<Vec<Track>, Error> {
        if !columns.is_valid(self.column_count()) {
            return Err(Error::NothingRecognized);
        }
        let tracks = self
            .rows
            .iter()
            .skip(columns.header.into())
            .filter_map(|row| {
                let cell = |i: Option<usize>| {
                    let cell = i.and_then(|i| row.get(i));
                    cell.map_or("", |c| c.trim()).to_string()
                };
                let (title, url) = (cell(columns.title), cell(columns.url));
                let video_id = video_id(&url);
                let file = (video_id.is_none() && !url.is_empty())
                    .then(|| resolve(&url))
                    .flatten();
                let reference = (video_id.is_none() && looks_like_reference(&url)).then_some(url);
                if title.is_empty() && reference.is_none() && file.is_none() && video_id.is_none() {
                    return None;
                }
                Some(Track {
                    artist: cell(columns.artist),
                    album: cell(columns.album),
                    custom_title: some(&title),
                    title,
                    video_id,
                    reference,
                    file,
                    duration: None,
                })
            });
        limited(tracks)
    }
}

fn some(text: &str) -> Option<String> {
    (!text.trim().is_empty()).then(|| text.into())
}

fn limited(tracks: impl Iterator<Item = Track>) -> Result<Vec<Track>, Error> {
    let tracks: Vec<Track> = tracks.take(MAX_TRACKS + 1).collect();
    if tracks.len() > MAX_TRACKS {
        return Err(Error::TooMany);
    }
    Ok(tracks)
}

/// Il separatore che compare lo stesso numero di volte in più righe.
fn delimiter_of(text: &str, prefer_tabs: bool) -> char {
    const ALL: [char; 3] = [',', ';', '\t'];
    let (mut counts, mut row, mut quoted) = (Vec::new(), [0usize; 3], false);
    for c in text.chars() {
        if counts.len() == 20 {
            break;
        }
        // Due virgolette di fila si annullano da sole.
        if c == '"' {
            quoted = !quoted;
        } else if quoted {
            continue;
        } else if c == '\r' || c == '\n' {
            if row.iter().any(|n| *n > 0) {
                counts.push(row);
            }
            row = [0; 3];
        } else if let Some(i) = ALL.iter().position(|d| *d == c) {
            row[i] += 1;
        }
    }
    if row.iter().any(|n| *n > 0) {
        counts.push(row);
    }
    let score = |i: usize| {
        let same = |n: usize| counts.iter().filter(|r| r[i] == n).count();
        let steady = counts
            .iter()
            .map(|r| r[i])
            .filter(|n| *n > 0)
            .map(same)
            .max();
        let tab = prefer_tabs && ALL[i] == '\t' && counts.iter().any(|r| r[2] > 0);
        (steady.unwrap_or(0), tab, counts.first().map_or(0, |r| r[i]))
    };
    // A parità vince il primo.
    ALL[(0..3).rev().max_by_key(|i| score(*i)).unwrap_or(0)]
}

fn is_m3u(text: &str) -> bool {
    let upper = |n: usize| text.chars().take(n).collect::<String>().to_uppercase();
    upper(7) == "#EXTM3U" || text.to_uppercase().contains("#EXTINF:")
}

/// Riconosce da sola il formato di un testo.
pub fn parse(text: &str, resolve: Resolve) -> Result<Vec<Track>, Error> {
    if text.len() > MAX_CHARS * 3 {
        return Err(Error::Unreadable);
    }
    let raw = text.trim_start_matches('\u{feff}');
    let text = raw.trim();
    if text.starts_with(['[', '{'])
        && let Some(tracks) = parse_json(text, resolve)
    {
        return limited(tracks.into_iter());
    }
    if is_m3u(text) {
        let tracks = parse_m3u(text, resolve)?;
        if !tracks.is_empty() {
            return Ok(tracks);
        }
    }
    if text.contains(['\t', ',', ';']) {
        let csv = Csv::parse(raw)?;
        if !csv.rows.is_empty() {
            let tracks = csv.tracks(&csv.guess(), resolve)?;
            if !tracks.is_empty() {
                return Ok(tracks);
            }
        }
    }
    parse_lines(text, resolve)
}

/// Un file di playlist. Le tabelle tornano in `csv`, per far scegliere le colonne.
pub fn prepare_file(text: &str, file_name: &str, resolve: Resolve) -> Result<Source, Error> {
    if text.len() > MAX_CHARS * 3 {
        return Err(Error::Unreadable);
    }
    let (stem, extension) = file_name.rsplit_once('.').unwrap_or((file_name, ""));
    let extension = extension.to_lowercase();
    let mut source = Source {
        title: stem.into(),
        ..Default::default()
    };
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    if extension == "m3u" || extension == "m3u8" {
        source.tracks = parse_m3u(trimmed, resolve)?;
        return Ok(source);
    }
    let table = extension == "csv" || extension == "tsv";
    let structured = trimmed.starts_with(['{', '[']) || is_m3u(trimmed);
    if table || !structured && text.contains([',', ';', '\t']) {
        let csv = Csv::parse_with(text, extension == "tsv")?;
        if table || csv.column_count() > 1 {
            if csv.rows.iter().flatten().all(|c| c.trim().is_empty()) {
                return Err(Error::NothingRecognized);
            }
            source.csv = Some(csv);
            return Ok(source);
        }
    }
    source.tracks = parse(text, resolve)?;
    Ok(source)
}

fn parse_json(text: &str, resolve: Resolve) -> Option<Vec<Track>> {
    // Meld accetta anche parole senza virgolette.
    let root: Value = serde_json::from_str(text).ok().or_else(|| {
        let quote = |text: &str| {
            BARE_WORD
                .replace_all(text, |c: &regex::Captures| {
                    if matches!(&c[2], "null" | "true" | "false") || c[2].parse::<f64>().is_ok() {
                        c[0].to_string()
                    } else {
                        format!("{}{}{}", &c[1], Value::from(&c[2]), &c[3])
                    }
                })
                .into_owned()
        };
        // Due giri: una parola può finire dove comincia la prossima.
        serde_json::from_str(&quote(&quote(text))).ok()
    })?;
    let items = match &root {
        Value::Array(items) => items,
        Value::Object(o) => ["tracks", "songs", "items", "data"]
            .iter()
            .find_map(|k| o.get(*k))?
            .as_array()?,
        _ => return None,
    };
    let tracks: Vec<Track> = items
        .iter()
        .filter_map(|i| json_track(i.as_object()?, resolve))
        .take(MAX_TRACKS + 1)
        .collect();
    // "[Intro]" è un titolo tra parentesi, non un elenco.
    let odd = items.iter().any(|i| !i.is_object() && !i.is_null());
    (!tracks.is_empty() || !odd).then_some(tracks)
}

fn json_track(object: &Map<String, Value>, resolve: Resolve) -> Option<Track> {
    let text = |v: &Value| match v {
        Value::String(s) => some(s.trim()),
        Value::Number(_) | Value::Bool(_) => Some(v.to_string()),
        _ => None,
    };
    let first = |keys: &[&str]| keys.iter().find_map(|k| text(object.get(*k)?));
    let title = first(&[
        "title",
        "name",
        "trackName",
        "track_name",
        "song",
        "songTitle",
    ]);
    let artist = [
        "artist",
        "artistName",
        "artist_name",
        "artists",
        "creator",
        "author",
    ]
    .iter()
    .find_map(|k| match object.get(*k)? {
        Value::Array(all) => {
            let names: Vec<String> = all
                .iter()
                .filter_map(|a| text(a.get("name").unwrap_or(a)))
                .collect();
            some(&names.join(", "))
        }
        one => text(one),
    });
    let url = first(&[
        "videoId",
        "video_id",
        "youtubeId",
        "youtube_id",
        "url",
        "uri",
        "link",
    ]);
    let id = url.as_deref().and_then(video_id);
    let reference = url.filter(|u| id.is_none() && looks_like_reference(u));
    if title.is_none() && id.is_none() && reference.is_none() {
        return None;
    }
    Some(Track {
        title: title.clone().unwrap_or_default(),
        artist: artist.unwrap_or_default(),
        file: reference.as_deref().and_then(|r| local(r, resolve)),
        video_id: id,
        reference,
        custom_title: title,
        ..Default::default()
    })
}

fn parse_m3u(text: &str, resolve: Resolve) -> Result<Vec<Track>, Error> {
    let (mut info, mut literal, mut length) = (None::<(String, String)>, false, None);
    let mut tracks = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        // La lunghezza vale solo per la riga subito dopo.
        let artist_length: Option<usize> = length.take();
        if line
            .get(..8)
            .is_some_and(|l| l.eq_ignore_ascii_case("#EXTINF:"))
        {
            let label = line
                .split_once(',')
                .map(|l| l.1.trim())
                .filter(|l| !l.is_empty());
            info = label.map(|label| {
                if literal {
                    (String::new(), label.into())
                } else {
                    split_label(label, artist_length)
                }
            });
            literal = false;
        } else if let Some(n) = line.strip_prefix(ARTIST_LENGTH) {
            length = n.parse().ok();
        } else if line == TITLE_ONLY {
            literal = true;
        } else if !line.starts_with('#') {
            let supplied = info.take();
            literal = false;
            let id = video_id(line);
            let custom_title = supplied.as_ref().and_then(|i| some(&i.1));
            let (artist, title) =
                supplied.unwrap_or_else(|| (String::new(), reference_title(line)));
            tracks.push(Track {
                title,
                artist,
                file: if id.is_none() {
                    local(line, resolve)
                } else {
                    None
                },
                reference: id.is_none().then(|| line.into()),
                video_id: id,
                custom_title,
                ..Default::default()
            });
            if tracks.len() > MAX_TRACKS {
                return Err(Error::TooMany);
            }
        }
    }
    Ok(tracks)
}

fn parse_lines(text: &str, resolve: Resolve) -> Result<Vec<Track>, Error> {
    let comment = |l: &&str| l.is_empty() || l.starts_with('#') || l.starts_with("//");
    let tracks = text
        .lines()
        .map(str::trim)
        .filter(|l| !comment(l))
        .filter_map(|line| {
            let line = if NUMERIC_TITLE.is_match(line) {
                line.into()
            } else {
                NUMBERING.replace(line, "")
            };
            let line = line.trim();
            if line.is_empty() {
                return None;
            }
            let id = video_id(line);
            let (artist, title) = split_artist(line);
            let file = if id.is_none() {
                local(line, resolve)
            } else {
                None
            };
            // "AC/DC - Thunderstruck" ha una barra ma non è un percorso.
            let label =
                file.is_none() && !artist.is_empty() && !title.is_empty() && is_slash_label(line);
            if id.is_none() && looks_like_reference(line) && !label {
                return Some(Track {
                    title: reference_title(line),
                    reference: Some(line.into()),
                    file,
                    ..Default::default()
                });
            }
            Some(Track {
                custom_title: if id.is_none() { some(&title) } else { None },
                title: some(&title).unwrap_or_else(|| line.into()),
                artist,
                video_id: id,
                ..Default::default()
            })
        });
    limited(tracks)
}

fn scheme(value: &str) -> Option<&str> {
    Some(SCHEME.captures(value)?.get(1)?.as_str())
}

fn is_slash_label(value: &str) -> bool {
    let last = value.rsplit('/').next().unwrap_or(value);
    value.contains('/')
        && !value.contains('\\')
        && !value.starts_with(['/', '.'])
        && scheme(value).is_none()
        && !EXTENSION.is_match(last)
}

fn local(reference: &str, resolve: Resolve) -> Option<PathBuf> {
    let web = scheme(reference)
        .is_some_and(|s| s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https"));
    if web || !looks_like_reference(reference) && !EXTENSION.is_match(reference) {
        return None;
    }
    resolve(reference)
}

fn looks_like_reference(value: &str) -> bool {
    !value.trim().is_empty()
        && (scheme(value).is_some() || value.starts_with('.') || value.contains(['/', '\\']))
}

/// Un percorso del computer, non un link.
pub(crate) fn is_local_reference(value: &str) -> bool {
    let value = value.trim();
    let drive = value.get(1..3).is_some_and(|d| d == ":\\" || d == ":/")
        && value.starts_with(|c: char| c.is_ascii_alphabetic());
    drive || scheme(value).is_none_or(|s| s.eq_ignore_ascii_case("file"))
}

fn reference_title(value: &str) -> String {
    let path = value.split(['?', '#']).next().unwrap_or(value);
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let name = name.rsplit_once('.').map_or(name, |n| n.0);
    some(name).unwrap_or_else(|| value.into())
}

fn split_label(label: &str, artist_length: Option<usize>) -> (String, String) {
    // La lunghezza è in unità UTF-16, come le conta Meld.
    if let Some(length) = artist_length.filter(|l| *l > 0) {
        let units: Vec<u16> = label.encode_utf16().collect();
        if let Some((artist, rest)) = units.split_at_checked(length) {
            let (artist, rest) = (
                String::from_utf16_lossy(artist),
                String::from_utf16_lossy(rest),
            );
            if let Some(title) = rest.strip_prefix(SEPARATOR).filter(|t| !t.is_empty()) {
                return (artist.trim().into(), title.trim().into());
            }
        }
    }
    split_on(label, SEPARATOR).unwrap_or_else(|| split_artist(label))
}

const QUOTES: [char; 4] = ['"', '\'', '“', '”'];

/// Artista e titolo di una riga; senza artista è tutto titolo.
pub(crate) fn split_artist(line: &str) -> (String, String) {
    let line = line.trim();
    if let Some(c) = BY.captures(line) {
        let title = c.get(1).or(c.get(2)).map_or("", |t| t.as_str().trim());
        let artist = c[3].trim();
        if !title.is_empty() && !artist.is_empty() {
            return (artist.into(), title.into());
        }
    }
    [" - ", " – ", " — ", " : ", " | "]
        .iter()
        .find_map(|s| split_on(line, s))
        .unwrap_or_else(|| (String::new(), line.trim_matches(QUOTES).into()))
}

fn split_on(line: &str, separator: &str) -> Option<(String, String)> {
    let (artist, title) = line.split_once(separator)?;
    let clean = |t: &str| t.trim().trim_matches(QUOTES).to_string();
    (!artist.is_empty() && !title.is_empty()).then(|| (clean(artist), clean(title)))
}

/// Il codice in un link di YouTube, o il codice da solo.
pub(crate) fn video_id(text: &str) -> Option<String> {
    let text = text.trim();
    let id = |id: &str| VIDEO_ID.is_match(id).then(|| id.to_string());
    if let Some(id) = id(text) {
        return Some(id);
    }
    if !text.contains("://") {
        return None;
    }
    let url = Url::parse(text).ok()?;
    let plain = matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(url.port(), None | Some(80 | 443));
    if !plain {
        return None;
    }
    match url.host_str()? {
        "youtu.be" => id(url.path().trim_matches('/').split('/').next()?),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com"
            if url.path() == "/watch" =>
        {
            id(&url.query_pairs().find(|q| q.0 == "v")?.1)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<Track> {
        parse(text, &|_| None).unwrap()
    }

    fn pairs(text: &str) -> Vec<(String, String)> {
        read(text)
            .into_iter()
            .map(|t| (t.artist, t.title))
            .collect()
    }

    fn pair(artist: &str, title: &str) -> (String, String) {
        (artist.into(), title.into())
    }

    #[test]
    fn json() {
        let tracks = read(
            r#"[{"title": "Bohemian Rhapsody", "artist": "Queen"},
                {"name": "Hotel California", "artist": "Eagles", "videoId": "abcdefghijk"},
                {"trackName": "Stairway to Heaven", "artists": [{"name": "Led Zeppelin"}]}]"#,
        );
        assert_eq!(tracks[1].video_id.as_deref(), Some("abcdefghijk"));
        assert_eq!(
            (tracks[2].title.as_str(), tracks[2].artist.as_str()),
            ("Stairway to Heaven", "Led Zeppelin")
        );
        for text in ["[null]", "[{}]", r#"{"tracks":[{"title":null}]}"#] {
            assert!(read(text).is_empty(), "{text}");
        }
        assert_eq!(read("[Intro]")[0].title, "[Intro]");
        assert_eq!(
            pairs("[{title:Song,artist:Artist}]"),
            [pair("Artist", "Song")]
        );
        assert_eq!(
            pairs("[1] Artist - Song\n[2] Other - Title"),
            [pair("Artist", "Song"), pair("Other", "Title")]
        );
        let track =
            &read(r#"[{"title":null,"videoId":null,"url":"https://youtu.be/abcdefghijk"}]"#)[0];
        assert_eq!(
            (track.title.as_str(), track.custom_title.as_deref()),
            ("", None)
        );
        assert_eq!(track.video_id.as_deref(), Some("abcdefghijk"));
        let artists =
            r#"[{"title":"Song","artists":[null,{"name":null},{"name":"Artist"},"Guest"]}]"#;
        assert_eq!(pairs(artists), [pair("Artist, Guest", "Song")]);
        assert_eq!(
            pairs(r#"[{"title":"null","artist":"null"}]"#),
            [pair("null", "null")]
        );
    }

    #[test]
    fn m3u() {
        let tracks = read(
            "#EXTM3U\n#EXTINF:354,Queen - Bohemian Rhapsody\nhttps://music.youtube.com/watch?v=fJ9rUzIMcZQ\n\
             #EXTINF:390,Eagles - Hotel California\n/storage/emulated/0/Music/hotel_california.mp3",
        );
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].video_id.as_deref(), Some("fJ9rUzIMcZQ"));
        assert_eq!(
            (tracks[1].artist.as_str(), tracks[1].title.as_str()),
            ("Eagles", "Hotel California")
        );
        let text = "#EXTM3U\r\n#EXT-X-VERSION:3\r\n#EXTINF:-1,Custom title\r\n../Music/abcdefghijk.mp3\r\n\
                    #EXTINF:-1,Artist - YouTube song\r\nhttps://www.youtube.com/watch?list=PL1234567890&v=dQw4w9WgXcQ\r\n";
        let mut utf16 = vec![0xff, 0xfe];
        utf16.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        let tracks = read(&decode(&utf16).unwrap());
        assert_eq!(
            (tracks[0].title.as_str(), tracks[0].video_id.as_deref()),
            ("Custom title", None)
        );
        assert_eq!(tracks[1].video_id.as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(read("#EXTM3U\nrelative/my+song.mp3")[0].title, "my+song");
        assert_eq!(
            read("#EXTM3U\nfile:///music/filename.mp3")[0].custom_title,
            None
        );
    }

    #[test]
    fn i_file_del_computer_non_sono_codici_di_youtube() {
        let resolve = |r: &str| Some(PathBuf::from("/x").join(r.rsplit('/').next()?));
        let text = "#EXTM3U\n#EXTINF:-1,Local song\n../music/abcdefghijk.mp3\nfile:///music/dQw4w9WgXcQ.flac";
        let tracks = parse(text, &resolve).unwrap();
        assert_eq!(
            tracks[0].file.as_deref(),
            Some("/x/abcdefghijk.mp3".as_ref())
        );
        assert!(
            tracks
                .iter()
                .all(|t| t.video_id.is_none() && t.file.is_some())
        );
        for link in [
            "https://example.invalid/watch?v=dQw4w9WgXcQ",
            "file://youtube.com/watch?v=dQw4w9WgXcQ",
            "http:/watch?v=dQw4w9WgXcQ",
        ] {
            assert_eq!(video_id(link), None, "{link}");
        }
        assert!(is_local_reference("C:\\Musica\\a.mp3") && is_local_reference("../a.mp3"));
        assert!(!is_local_reference("spotify:track:abc"));
    }

    #[test]
    fn bytes() {
        let utf16: Vec<u8> = "#EXTM3U\nA - B"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(decode(&utf16).unwrap(), "#EXTM3U\nA - B");
        assert_eq!(decode(&[0xc3, 0x28]), Err(Error::Unreadable));
    }

    #[test]
    fn testo_libero() {
        let text = "1. Queen - Bohemian Rhapsody\n2. \"Hotel California\" by Eagles\n3. Pink Floyd - Comfortably Numb\n\
                    4. https://music.youtube.com/watch?v=dQw4w9WgXcQ\n5. AC/DC - Thunderstruck\n6. Performer - Love/Hate";
        let tracks = read(text);
        assert_eq!(tracks[3].video_id.as_deref(), Some("dQw4w9WgXcQ"));
        let mut all = pairs(text);
        all.remove(3);
        let expected = [
            pair("Queen", "Bohemian Rhapsody"),
            pair("Eagles", "Hotel California"),
            pair("Pink Floyd", "Comfortably Numb"),
            pair("AC/DC", "Thunderstruck"),
            pair("Performer", "Love/Hate"),
        ];
        assert_eq!(all, expected);
        assert_eq!(read("4:44")[0].title, "4:44");
    }

    #[test]
    fn tabelle() {
        let tracks = read(
            "title,artist,uri\nSpotify song,Spotify artist,spotify:track:abc123\n\
             Deezer song,Deezer artist,https://www.deezer.com/track/456",
        );
        assert_eq!(tracks[0].reference.as_deref(), Some("spotify:track:abc123"));
        assert_eq!(tracks[1].artist, "Deezer artist");
        assert_eq!(
            pairs("Track\tArtist\nSong A\tArtist A"),
            [pair("Artist A", "Song A")]
        );
        assert_eq!(
            pairs("Song X;Artist X\nSong Y;Artist Y")[1],
            pair("Artist Y", "Song Y")
        );
        assert_eq!(
            pairs("sep=;\nTitle;Artist\n\"A, \"\"B\"\"\";C"),
            [pair("C", "A, \"B\"")]
        );
        assert_eq!(Csv::parse("a,\"b"), Err(Error::Unreadable));
        let source = prepare_file("Track Name,Artist Name(s)\nX,Y", "Estate 2024.csv", &|_| {
            None
        })
        .unwrap();
        let csv = source.csv.unwrap();
        assert_eq!(
            (source.title.as_str(), csv.guess().artist),
            ("Estate 2024", Some(1))
        );
        let wrong = Columns {
            artist: Some(0),
            ..csv.guess()
        };
        assert!(!wrong.is_valid(csv.column_count()));
    }

    #[test]
    fn liste_lunghe() {
        let text: String = (1..=15_000)
            .map(|i| format!("Artist {i} - Song {i}\n"))
            .collect();
        let tracks = read(&text);
        assert_eq!(
            (tracks.len(), tracks[9_999].title.as_str()),
            (15_000, "Song 10000")
        );
    }
}
