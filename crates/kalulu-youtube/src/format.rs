use crate::sabr::wire::Reader;
use base64::Engine;
use serde::{Deserialize, Deserializer};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Format {
    pub itag: i32,
    pub url: Option<String>,
    #[serde(alias = "cipher")]
    pub signature_cipher: Option<String>,
    pub mime_type: String,
    pub bitrate: u32,
    pub width: Option<u32>,
    pub height: Option<u32>,
    #[serde(deserialize_with = "number")]
    pub content_length: Option<u64>,
    #[serde(deserialize_with = "number")]
    pub last_modified: Option<u64>,
    #[serde(deserialize_with = "number")]
    pub approx_duration_ms: Option<u64>,
    #[serde(deserialize_with = "number")]
    pub audio_sample_rate: Option<u64>,
    pub audio_channels: Option<u32>,
    pub loudness_db: Option<f64>,
    pub is_drc: bool,
    pub audio_track: Option<AudioTrack>,
    pub xtags: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioTrack {
    pub id: Option<String>,
    pub audio_is_default: bool,
}

/// YouTube manda i numeri grandi come testo.
fn number<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Text(String),
        Number(u64),
    }
    Ok(match Option::<Raw>::deserialize(d)? {
        Some(Raw::Text(s)) => s.parse().ok(),
        Some(Raw::Number(n)) => Some(n),
        None => None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum AudioQuality {
    Low,
    #[default]
    Auto,
    High,
    /// Solo AAC in MP4, per i ricevitori che non leggono Opus.
    Mp4,
}

impl Format {
    pub fn is_audio(&self) -> bool {
        self.width.is_none() && starts_ignore_case(&self.mime_type, "audio/")
    }

    fn is(&self, mime: &str) -> bool {
        starts_ignore_case(&self.mime_type, mime)
    }

    pub fn codec(&self) -> Option<&str> {
        self.mime_type.split_once("codecs=\"")?.1.split('"').next()
    }

    /// Punteggio della qualità automatica: prima il contenitore, poi i canali, poi il bitrate.
    fn auto_score(&self) -> u64 {
        let codec = if self.is("audio/webm") {
            100
        } else if self.is("audio/mp4") {
            50
        } else {
            0
        };
        let channels = match self.audio_channels {
            Some(2) => 50_000,
            Some(1) => 0,
            _ => 25_000,
        };
        codec * 1_000_000
            + channels
            + u64::from(self.bitrate)
            + self.audio_sample_rate.unwrap_or(0).min(48_000) / 10
    }

    fn high_score(&self) -> (u32, u8, u64, u8) {
        let channels = match self.audio_channels {
            Some(2) => 2,
            None => 1,
            _ => 0,
        };
        let container = if self.is("audio/webm") {
            2
        } else {
            u8::from(self.is("audio/mp4"))
        };
        (
            self.bitrate,
            channels,
            self.audio_sample_rate.unwrap_or(0).min(48_000),
            container,
        )
    }

    /// Tipo di traccia scritto negli xtags: `original`, `dubbed`, `descriptive`…
    fn audio_content(&self) -> Option<String> {
        let encoded = self.xtags.as_deref().filter(|x| x.len() <= 1024)?;
        let data = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(encoded.trim_end_matches('='))
            .ok()?;
        let mut reader = Reader::new(&data);
        while let Some((field, value)) = reader.next().ok()? {
            if field != 1 {
                continue;
            }
            let (mut key, mut found) = (None, None);
            let mut entry = Reader::new(value.bytes().ok()?);
            while let Some((field, value)) = entry.next().ok()? {
                match field {
                    1 => key = value.text().ok(),
                    2 => found = value.text().ok(),
                    _ => {}
                }
            }
            if key.as_deref() == Some("acont") {
                return found;
            }
        }
        None
    }
}

fn starts_ignore_case(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

/// Il filmato più alto entro `height`, o il più basso se sono tutti più grandi.
/// A parità di altezza AVC e VP9 vengono prima di AV1, poi conta spendere meno rete.
pub fn best_video(formats: &[Format], height: u32) -> Option<&Format> {
    let tall = |f: &Format| f.height.unwrap_or(0);
    let score = |f: &&Format| {
        let mime = f.mime_type.to_lowercase();
        let codec = if mime.contains("av01") {
            1
        } else if ["avc1", "vp09", "vp9", "video/mp4", "video/webm"]
            .iter()
            .any(|c| mime.contains(c))
        {
            2
        } else {
            0
        };
        let bitrate = if f.bitrate > 0 { f.bitrate } else { u32::MAX };
        (tall(f), codec, std::cmp::Reverse(bitrate))
    };
    let usable: Vec<&Format> = formats
        .iter()
        .filter(|f| f.width.is_some() && tall(f) > 0)
        .filter(|f| f.url.is_some() || f.signature_cipher.is_some())
        .collect();
    let lowest = usable.iter().map(|f| tall(f)).min()?;
    let limit = height.max(lowest);
    usable
        .into_iter()
        .filter(|f| tall(f) <= limit)
        .max_by_key(score)
}

/// Il formato audio migliore tra quelli che `usable` accetta. Nei brani doppiati tiene la traccia originale.
pub fn best_audio(
    formats: &[Format],
    quality: AudioQuality,
    usable: impl Fn(&Format) -> bool,
) -> Option<&Format> {
    let all: Vec<&Format> = formats
        .iter()
        .filter(|f| f.is_audio() && usable(f))
        .collect();
    let keep = |test: &dyn Fn(&Format) -> bool| -> Vec<&Format> {
        all.iter().copied().filter(|f| test(f)).collect()
    };
    let mut valid = keep(&|f| f.audio_content().as_deref() == Some("original"));
    if valid.is_empty() {
        valid = keep(&|f| f.audio_track.as_ref().is_some_and(|t| t.audio_is_default));
    }
    if valid.is_empty() {
        valid = all;
    }
    // Come `maxBy` di Kotlin: a parità vince il primo.
    let max_auto = |mime: &str| {
        valid
            .iter()
            .copied()
            .filter(|f| f.is(mime))
            .rev()
            .max_by_key(|f| f.auto_score())
    };
    let min_rate = |mime: &str| {
        valid
            .iter()
            .copied()
            .filter(|f| f.is(mime))
            .min_by_key(|f| f.bitrate)
    };
    match quality {
        AudioQuality::Low => min_rate("audio/mp4").or_else(|| min_rate("")),
        AudioQuality::Auto => max_auto("audio/webm").or_else(|| max_auto("")),
        AudioQuality::High => valid.iter().copied().rev().max_by_key(|f| f.high_score()),
        AudioQuality::Mp4 => max_auto("audio/mp4"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn formats(json: &str) -> Vec<Format> {
        serde_json::from_str(json).unwrap()
    }

    fn itag(f: &[Format], q: AudioQuality) -> Option<i32> {
        best_audio(f, q, |f| f.url.is_some()).map(|f| f.itag)
    }

    #[test]
    fn sceglie_in_base_alla_qualita() {
        let f = formats(
            r#"[
            {"itag":137,"url":"v","mimeType":"video/mp4","bitrate":9000000,"width":1920},
            {"itag":139,"url":"l","mimeType":"audio/mp4; codecs=\"mp4a\"","bitrate":49000},
            {"itag":140,"url":"a","mimeType":"audio/mp4; codecs=\"mp4a.40.2\"","bitrate":130000,"contentLength":"42"},
            {"itag":249,"url":"b","mimeType":"audio/webm; codecs=\"opus\"","bitrate":50000},
            {"itag":251,"url":"c","mimeType":"audio/webm; codecs=\"opus\"","bitrate":128000},
            {"itag":774,"mimeType":"audio/webm; codecs=\"opus\"","bitrate":256000}]"#,
        );
        assert_eq!(f[2].content_length, Some(42));
        assert_eq!(f[2].codec(), Some("mp4a.40.2"));
        assert_eq!(itag(&f, AudioQuality::Low), Some(139));
        assert_eq!(itag(&f, AudioQuality::Auto), Some(251));
        assert_eq!(itag(&f, AudioQuality::High), Some(140));
        assert_eq!(itag(&f, AudioQuality::Mp4), Some(140));
        assert_eq!(itag(&f[3..], AudioQuality::Mp4), None);
    }

    #[test]
    fn nei_doppiaggi_tiene_l_originale() {
        // CggKBWFjb250Egg… = {1: {1:"acont", 2:"original"}}
        let tag = |kind: &str| {
            let mut entry = vec![0x0a, 5];
            entry.extend(b"acont");
            entry.extend([0x12, kind.len() as u8]);
            entry.extend(kind.bytes());
            let mut all = vec![0x0a, entry.len() as u8];
            all.extend(entry);
            base64::engine::general_purpose::URL_SAFE.encode(all)
        };
        let json = format!(
            r#"[{{"itag":1,"url":"a","mimeType":"audio/webm","bitrate":200,"xtags":"{}","audioTrack":{{"audioIsDefault":true}}}},
                {{"itag":2,"url":"b","mimeType":"audio/webm","bitrate":100,"xtags":"{}"}}]"#,
            tag("dubbed"),
            tag("original")
        );
        assert_eq!(itag(&formats(&json), AudioQuality::Auto), Some(2));
        let f = formats(
            r#"[{"itag":1,"url":"a","mimeType":"audio/webm","bitrate":200},
                {"itag":2,"url":"b","mimeType":"audio/webm","bitrate":100,"audioTrack":{"audioIsDefault":true}}]"#,
        );
        assert_eq!(itag(&f, AudioQuality::Auto), Some(2));
    }

    #[test]
    fn sceglie_il_filmato() {
        let video = |itag, codec: &str, bitrate, height| Format {
            itag,
            mime_type: format!("video/mp4; codecs=\"{codec}\""),
            bitrate,
            width: Some(100),
            height: Some(height),
            url: Some("https://x".into()),
            ..Default::default()
        };
        let pick = |f: &[Format], h| best_video(f, h).map(|f| f.itag);
        let formats = [
            video(136, "avc1", 1_000_000, 720),
            video(247, "vp9", 2_000_000, 1080),
            video(137, "avc1", 4_000_000, 1440),
        ];
        assert_eq!(pick(&formats, 2160), Some(137));
        assert_eq!(pick(&formats, 1080), Some(247));
        assert_eq!(pick(&formats, 720), Some(136));
        assert_eq!(pick(&formats, 144), Some(136));
        let same = [
            video(1, "vp9", 7_281_188, 720),
            video(2, "avc1", 2_474_373, 720),
            video(3, "av01", 1_000_000, 720),
            video(4, "avc1", 0, 720),
        ];
        assert_eq!(pick(&same, 720), Some(2));
        let big = [video(313, "vp9", 1, 2160), video(308, "vp9", 2, 4320)];
        assert_eq!(pick(&big, 1080), Some(313));
        let mut lost = video(9, "vp9", 1, 1080);
        lost.url = None;
        assert_eq!(pick(&[lost], 1080), None);
    }
}
