//! Come scaricare un filmato di Apple: un file solo, o i suoi pezzi in fila.

use crate::web::{Web, is_apple};
use kalulu_youtube::hls::attributes;
use std::collections::HashMap;
use url::Url;

pub const MAX_BYTES: u64 = 25 * 1024 * 1024;
const MAX_SEGMENTS: usize = 64;
const MAX_PLAYLIST: u64 = 1024 * 1024;

/// Quanti byte e da dove.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bytes {
    pub len: u64,
    pub start: u64,
}

impl Bytes {
    fn new(len: u64, start: u64) -> Option<Self> {
        (len > 0 && len <= MAX_BYTES && start.checked_add(len).is_some())
            .then_some(Self { len, start })
    }

    /// `lunghezza@inizio`; l'inizio può mancare.
    fn parse(text: &str, default: Option<u64>) -> Option<Self> {
        let (len, start) = match text.split_once('@') {
            Some((len, start)) => (len, Some(start.parse().ok()?)),
            None => (text, default),
        };
        Self::new(len.parse().ok()?, start?)
    }

    pub fn end(&self) -> u64 {
        self.start + self.len
    }

    pub fn header(&self) -> String {
        format!("bytes={}-{}", self.start, self.end() - 1)
    }

    /// La risposta contiene proprio i byte chiesti.
    fn matches(&self, status: u16, content_range: Option<&str>, whole_ok: bool) -> bool {
        if status != 206 {
            return whole_ok && self.start == 0 && status == 200;
        }
        let prefix = format!("bytes {}-{}/", self.start, self.end() - 1);
        let total = content_range.and_then(|r| r.trim().strip_prefix(prefix.as_str()));
        total.is_some_and(|t| t == "*" || t.parse().is_ok_and(|t: u64| t >= self.end()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub url: String,
    pub bytes: Option<Bytes>,
}

fn is_mp4(url: &str) -> bool {
    let path = Url::parse(url).map(|u| u.path().to_lowercase());
    path.is_ok_and(|p| [".mp4", ".m4s", ".m4v"].iter().any(|e| p.ends_with(e)))
}

/// I pezzi da mettere in fila. `None` se è cifrato, troppo grande o punta altrove.
pub fn parse(playlist: &str, base: &str) -> Option<Vec<Part>> {
    let base = Url::parse(base).ok().filter(|u| is_apple(u.as_str()))?;
    let resolve = |url: &str| {
        let url = String::from(base.join(url).ok()?);
        (is_apple(&url) && is_mp4(&url)).then_some(url)
    };
    let mut init: Option<Part> = None;
    let mut parts = Vec::new();
    let mut pending: Option<&str> = None;
    let mut next: HashMap<String, u64> = HashMap::new();
    for line in playlist.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if line.starts_with("#EXT-X-KEY:") {
            let fields = attributes(line);
            let method = fields.iter().find(|f| f.0 == "METHOD")?;
            if !method.1.eq_ignore_ascii_case("NONE") {
                return None;
            }
        } else if line.starts_with("#EXT-X-MAP:") {
            if init.is_some() {
                return None;
            }
            let fields = attributes(line);
            let field = |k: &str| fields.iter().find(|f| f.0 == k).map(|f| f.1.as_str());
            let url = resolve(field("URI")?)?;
            let bytes = match field("BYTERANGE") {
                Some(range) => Some(Bytes::parse(range, Some(0))?),
                None => None,
            };
            if let Some(bytes) = bytes {
                next.insert(url.clone(), bytes.end());
            }
            init = Some(Part { url, bytes });
        } else if let Some(range) = line.strip_prefix("#EXT-X-BYTERANGE:") {
            pending = Some(range);
        } else if !line.starts_with('#') {
            if parts.len() >= MAX_SEGMENTS {
                return None;
            }
            let url = resolve(line)?;
            let bytes = match pending.take() {
                Some(range) => Some(Bytes::parse(range, next.get(&url).copied())?),
                None => None,
            };
            if let Some(bytes) = bytes {
                next.insert(url.clone(), bytes.end());
            }
            parts.push(Part { url, bytes });
        }
    }
    if parts.is_empty() {
        return None;
    }
    parts.splice(0..0, init);
    let total: u64 = parts.iter().filter_map(|p| p.bytes).map(|b| b.len).sum();
    if total > MAX_BYTES {
        return None;
    }
    // Di solito i pezzi sono uno dietro l'altro nello stesso file: si scarica quello.
    let first = parts[0].url.clone();
    let mut expected = 0;
    let whole = parts.iter().all(|p| {
        let follows = p.url == first && p.bytes.is_some_and(|b| b.start == expected);
        expected += p.bytes.map_or(0, |b| b.len);
        follows
    });
    if whole {
        parts = vec![Part {
            url: first,
            bytes: Bytes::new(expected, 0),
        }];
    }
    Some(parts)
}

/// Il filmato intero, da un elenco di pezzi o da un file.
pub fn fetch(web: &dyn Web, url: &str, allowed: fn(&str) -> bool) -> Option<Vec<u8>> {
    if !allowed(url) {
        return None;
    }
    if !Url::parse(url).ok()?.path().ends_with(".m3u8") {
        let body = web.get(url, &[], MAX_BYTES)?.ok()?.body;
        return (!body.is_empty()).then_some(body);
    }
    let parts = parse(&web.get(url, &[], MAX_PLAYLIST)?.ok()?.text(), url)?;
    let single = parts.len() == 1;
    let mut file = Vec::new();
    for part in parts {
        let left = MAX_BYTES - file.len() as u64;
        let reply = match part.bytes {
            Some(bytes) => {
                let range = bytes.header();
                let reply = web.get(&part.url, &[("Range", &range)], left)?;
                let right = bytes.matches(reply.status, reply.content_range.as_deref(), single);
                (right && reply.body.len() as u64 >= bytes.len).then_some(reply)?
            }
            None => web.get(&part.url, &[], left)?.ok()?,
        };
        file.extend(reply.body);
    }
    Some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://mvod.itunes.apple.com/itunes-assets/HLSVideo221/v4/79/P1388724165_Anull_video_gr240_sdr_664x886.m3u8";

    #[test]
    fn un_file_solo_con_i_pezzi_in_fila() {
        let list = r#"#EXTM3U
            #EXT-X-TARGETDURATION:3
            #EXT-X-MAP:URI="P1-.mp4",BYTERANGE="879@0"
            #EXTINF:3.36667,
            #EXT-X-BYTERANGE:766650@879
            P1-.mp4
            #EXTINF:3.36667,
            #EXT-X-BYTERANGE:928694@767529
            P1-.mp4
            #EXTINF:3.40000,
            #EXT-X-BYTERANGE:911158@1696223
            P1-.mp4
            #EXTINF:3.40000,
            #EXT-X-BYTERANGE:980228@2607381
            P1-.mp4
            #EXTINF:3.40000,
            #EXT-X-BYTERANGE:1011316@3587609
            P1-.mp4
            #EXT-X-ENDLIST"#;
        let parts = parse(list, BASE).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(
            parts[0].url,
            "https://mvod.itunes.apple.com/itunes-assets/HLSVideo221/v4/79/P1-.mp4"
        );
        assert_eq!(parts[0].bytes, Bytes::new(4_598_925, 0));
    }

    #[test]
    fn pezzi_separati_e_inizio_sottinteso() {
        let list = "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:2.0,\nseg1.m4s\n#EXTINF:2.0,\n\
            #EXT-X-BYTERANGE:100@0\nseg2.m4s\n#EXTINF:2.0,\n#EXT-X-BYTERANGE:150\nseg2.m4s\n#EXT-X-ENDLIST";
        let parts = parse(list, BASE).unwrap();
        let names: Vec<_> = parts.iter().map(|p| p.url.rsplit('/').next()).collect();
        assert_eq!(
            names,
            [
                Some("init.mp4"),
                Some("seg1.m4s"),
                Some("seg2.m4s"),
                Some("seg2.m4s")
            ]
        );
        assert_eq!(parts[2].bytes.unwrap().header(), "bytes=0-99");
        assert_eq!(parts[3].bytes.unwrap().header(), "bytes=100-249");
    }

    #[test]
    fn rifiuta_cifrati_estranei_e_mpeg_ts() {
        let key = "#EXT-X-KEY:METHOD=AES-128,URI=\"https://mvod.itunes.apple.com/key\"\nseg1.mp4";
        assert_eq!(parse(key, BASE), None);
        assert_eq!(parse("https://evil.example.com/seg1.mp4", BASE), None);
        assert_eq!(parse("seg1.ts", BASE), None);
        assert_eq!(parse("seg1.mp4", "https://evil.example.com/a.m3u8"), None);
    }

    #[test]
    fn controlla_i_byte_arrivati() {
        let bytes = Bytes::new(100, 200).unwrap();
        assert!(bytes.matches(206, Some("bytes 200-299/500"), false));
        assert!(bytes.matches(206, Some("bytes 200-299/*"), false));
        assert!(!bytes.matches(200, None, true));
        assert!(!bytes.matches(206, Some("bytes 0-499/500"), false));
        assert!(!bytes.matches(206, None, false));
        let start = Bytes::new(500, 0).unwrap();
        assert!(start.matches(200, None, true));
        assert!(!start.matches(200, None, false));
    }
}
