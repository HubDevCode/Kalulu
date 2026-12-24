//! Playlist HLS: servono per le dirette e per le copertine animate.

use url::Url;

/// Una versione dello stesso filmato.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Variant {
    pub url: String,
    pub bandwidth: u64,
    pub codecs: String,
    pub width: u32,
    pub height: u32,
    /// Gruppo dell'audio separato.
    pub audio: Option<String>,
}

/// L'elenco delle versioni.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Master {
    pub variants: Vec<Variant>,
    /// Gruppo e indirizzo dell'audio separato.
    pub audio: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub sequence: u64,
    pub url: String,
    pub seconds: f64,
    /// Parte del file, da quale byte e quanti.
    pub range: Option<(u64, u64)>,
    /// Pezzo iniziale da leggere prima, per i filmati MP4.
    pub init: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Media {
    pub segments: Vec<Segment>,
    pub target_seconds: f64,
    /// Non arriverà altro.
    pub ended: bool,
}

/// I campi di un'etichetta: `BANDWIDTH=1,CODECS="a,b"`.
pub fn attributes(line: &str) -> Vec<(String, String)> {
    let mut rest = line.split_once(':').map_or("", |l| l.1);
    let mut found = Vec::new();
    while let Some((key, after)) = rest.split_once('=') {
        let (value, next) = match after.strip_prefix('"') {
            Some(quoted) => {
                let (value, next) = quoted.split_once('"').unwrap_or((quoted, ""));
                (value, next.strip_prefix(',').unwrap_or(next))
            }
            None => after.split_once(',').unwrap_or((after, "")),
        };
        found.push((key.trim().to_uppercase(), value.trim().to_string()));
        rest = next;
    }
    found
}

fn get<'a>(fields: &'a [(String, String)], key: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn join(base: &str, url: &str) -> Option<String> {
    Url::parse(base).ok()?.join(url).ok().map(Into::into)
}

impl Master {
    /// `None` se è già l'elenco dei pezzi.
    pub fn parse(text: &str, base: &str) -> Option<Self> {
        let mut master = Self::default();
        let mut pending: Option<Variant> = None;
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if line.starts_with("#EXT-X-STREAM-INF") {
                let fields = attributes(line);
                let size = get(&fields, "RESOLUTION").and_then(|r| r.split_once(['x', 'X']));
                pending = Some(Variant {
                    bandwidth: get(&fields, "BANDWIDTH")
                        .and_then(|b| b.parse().ok())
                        .unwrap_or(0),
                    codecs: get(&fields, "CODECS").unwrap_or_default().into(),
                    width: size.and_then(|s| s.0.parse().ok()).unwrap_or(0),
                    height: size.and_then(|s| s.1.parse().ok()).unwrap_or(0),
                    audio: get(&fields, "AUDIO").map(Into::into),
                    ..Default::default()
                });
            } else if line.starts_with("#EXT-X-MEDIA:") {
                let fields = attributes(line);
                if get(&fields, "TYPE") == Some("AUDIO")
                    && let Some(url) = get(&fields, "URI").and_then(|u| join(base, u))
                {
                    let group = get(&fields, "GROUP-ID").unwrap_or_default();
                    master.audio.push((group.into(), url));
                }
            } else if !line.starts_with('#')
                && let (Some(variant), Some(url)) = (pending.take(), join(base, line))
            {
                master.variants.push(Variant { url, ..variant });
            }
        }
        (!master.variants.is_empty()).then_some(master)
    }

    /// Dove si sente la musica spendendo meno rete: l'audio da solo, o la versione più leggera che ce l'ha.
    pub fn audio_url(&self) -> Option<&str> {
        let has_audio = |v: &&Variant| {
            v.codecs.is_empty()
                || ["mp4a", "opus", "ac-3"]
                    .iter()
                    .any(|c| v.codecs.contains(c))
        };
        let best = self.variants.iter().max_by_key(|v| v.bandwidth)?;
        // Tra gli audio separati l'ultimo del gruppo migliore è quello con più qualità.
        let separate = self
            .audio
            .iter()
            .rfind(|(g, _)| Some(g) == best.audio.as_ref());
        separate
            .or(self.audio.last())
            .map(|(_, url)| url)
            .or_else(|| {
                let light = self.variants.iter().filter(has_audio);
                light.min_by_key(|v| v.bandwidth).map(|v| &v.url)
            })
            .or(Some(&best.url))
            .map(String::as_str)
    }
}

impl Media {
    pub fn parse(text: &str, base: &str) -> Option<Self> {
        if !text.trim_start().starts_with("#EXTM3U") {
            return None;
        }
        let mut media = Self::default();
        let (mut sequence, mut seconds, mut init) = (0, 0.0, None);
        let (mut range, mut end): (Option<(u64, u64)>, u64) = (None, 0);
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let value = line.split_once(':').map_or("", |l| l.1);
            if let Some(length) = line.strip_prefix("#EXTINF:") {
                seconds = length
                    .split(',')
                    .next()
                    .and_then(|s| s.trim().parse().ok())
                    .unwrap_or(0.0);
            } else if line.starts_with("#EXT-X-MEDIA-SEQUENCE") {
                sequence = value.trim().parse().unwrap_or(0);
            } else if line.starts_with("#EXT-X-TARGETDURATION") {
                media.target_seconds = value.trim().parse().unwrap_or(0.0);
            } else if line.starts_with("#EXT-X-BYTERANGE") {
                let (length, at) = value.split_once('@').unwrap_or((value, ""));
                if let Ok(length) = length.trim().parse::<u64>() {
                    range = Some((at.trim().parse().unwrap_or(end), length));
                }
            } else if line.starts_with("#EXT-X-MAP") {
                init = get(&attributes(line), "URI").and_then(|u| join(base, u));
            } else if line.starts_with("#EXT-X-ENDLIST") {
                media.ended = true;
            } else if !line.starts_with('#') {
                if let Some((from, length)) = range {
                    end = from + length;
                }
                media.segments.push(Segment {
                    sequence,
                    url: join(base, line)?,
                    seconds,
                    range: range.take(),
                    init: init.clone(),
                });
                sequence += 1;
            }
        }
        Some(media)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sceglie_l_audio() {
        let text = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000,CODECS=\"avc1.4d,mp4a.40.2\",RESOLUTION=640x360\nalto.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=200000,CODECS=\"mp4a.40.5,avc1.42\",RESOLUTION=256x144\n/basso.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=100,CODECS=\"avc1.42\"\nmuto.m3u8\n";
        let master = Master::parse(text, "https://a.it/x/m.m3u8").unwrap();
        assert_eq!(master.audio_url(), Some("https://a.it/basso.m3u8"));
        assert_eq!(
            (master.variants[0].width, master.variants[0].url.as_str()),
            (640, "https://a.it/x/alto.m3u8")
        );
        let split = format!(
            "#EXTM3U\n#EXT-X-MEDIA:URI=\"a1.m3u8\",TYPE=AUDIO,GROUP-ID=\"233\"\n#EXT-X-MEDIA:URI=\"a2.m3u8\",TYPE=AUDIO,GROUP-ID=\"234\"\n{}",
            text.replace("BANDWIDTH=900000", "AUDIO=\"233\",BANDWIDTH=900000")
        );
        let master = Master::parse(&split, "https://a.it/m.m3u8").unwrap();
        assert_eq!(master.audio_url(), Some("https://a.it/a1.m3u8"));
        assert!(Master::parse("#EXTM3U\n#EXTINF:5,\na.ts", "https://a.it").is_none());
    }

    #[test]
    fn legge_i_pezzi() {
        let text = "#EXTM3U\n#EXT-X-TARGETDURATION:5\n#EXT-X-MEDIA-SEQUENCE:41\n#EXT-X-MAP:URI=\"i.mp4\"\n#EXTINF:4.5,titolo\n#EXT-X-BYTERANGE:100@50\na.mp4\n#EXTINF:5,\n#EXT-X-BYTERANGE:20\na.mp4\n#EXT-X-ENDLIST\n";
        let media = Media::parse(text, "https://a.it/x/p.m3u8").unwrap();
        assert!(media.ended && media.target_seconds == 5.0);
        assert_eq!(
            media.segments[1],
            Segment {
                sequence: 42,
                url: "https://a.it/x/a.mp4".into(),
                seconds: 5.0,
                range: Some((150, 20)),
                init: Some("https://a.it/x/i.mp4".into()),
            }
        );
        assert_eq!(media.segments[0].range, Some((50, 100)));
        assert!(Media::parse("<html>", "https://a.it").is_none());
    }
}
