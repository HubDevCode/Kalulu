use serde::{Deserialize, Deserializer};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Format {
    pub itag: i32,
    pub url: Option<String>,
    pub mime_type: String,
    pub bitrate: u32,
    pub width: Option<u32>,
    #[serde(deserialize_with = "number")]
    pub content_length: Option<u64>,
    pub loudness_db: Option<f64>,
    pub is_drc: bool,
    pub audio_track: Option<AudioTrack>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioTrack {
    pub audio_is_default: bool,
}

/// YouTube manda i numeri grandi come testo.
fn number<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    Ok(Option::<String>::deserialize(d)?.and_then(|s| s.parse().ok()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AudioQuality {
    Low,
    #[default]
    High,
}

/// Il formato audio migliore con un indirizzo diretto. Nei video doppiati tiene la traccia
/// predefinita, e a parità preferisce quella senza dinamica compressa e poi Opus.
pub fn best_audio(formats: &[Format], quality: AudioQuality) -> Option<&Format> {
    let audio = || formats.iter().filter(|f| f.width.is_none() && f.mime_type.starts_with("audio/") && f.url.is_some());
    let dubbed = audio().any(|f| f.audio_track.as_ref().is_some_and(|t| t.audio_is_default));
    let candidates = audio().filter(|f| !dubbed || f.audio_track.as_ref().is_some_and(|t| t.audio_is_default));
    match quality {
        AudioQuality::Low => candidates.min_by_key(|f| (f.is_drc, f.bitrate)),
        AudioQuality::High => candidates.max_by_key(|f| (!f.is_drc, f.mime_type.contains("opus"), f.bitrate)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sceglie_opus_originale() {
        let json = r#"[
            {"itag":137,"url":"v","mimeType":"video/mp4","bitrate":9000000,"width":1920},
            {"itag":140,"url":"a","mimeType":"audio/mp4; codecs=\"mp4a\"","bitrate":130000,"contentLength":"42"},
            {"itag":249,"url":"b","mimeType":"audio/webm; codecs=\"opus\"","bitrate":50000},
            {"itag":251,"url":"c","mimeType":"audio/webm; codecs=\"opus\"","bitrate":140000},
            {"itag":251,"url":"d","mimeType":"audio/webm; codecs=\"opus\"","bitrate":150000,"isDrc":true},
            {"itag":774,"mimeType":"audio/webm; codecs=\"opus\"","bitrate":256000}]"#;
        let f: Vec<Format> = serde_json::from_str(json).unwrap();
        assert_eq!(f[1].content_length, Some(42));
        assert_eq!(best_audio(&f, AudioQuality::High).unwrap().url.as_deref(), Some("c"));
        assert_eq!(best_audio(&f, AudioQuality::Low).unwrap().url.as_deref(), Some("b"));
    }
}
