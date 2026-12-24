//! La risposta di `player`: si può riprodurre? con quali formati?

use crate::format::Format;
use crate::sabr::FormatId;
use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct PlayerResponse {
    pub playability_status: Playability,
    pub streaming_data: StreamingData,
    pub video_details: Option<VideoDetails>,
    pub player_config: PlayerConfig,
    pub playback_tracking: Option<Tracking>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Playability {
    pub status: String,
    pub reason: Option<String>,
    pub desktop_legacy_age_gate_reason: Option<i32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct StreamingData {
    pub formats: Vec<Format>,
    pub adaptive_formats: Vec<Format>,
    pub server_abr_streaming_url: Option<String>,
    pub hls_manifest_url: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct VideoDetails {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub channel_id: String,
    pub length_seconds: String,
    pub is_live: bool,
    pub music_video_type: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct PlayerConfig {
    pub audio_config: AudioConfig,
    pub media_common_config: MediaCommon,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct AudioConfig {
    pub loudness_db: Option<f64>,
    pub perceptual_loudness_db: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct MediaCommon {
    pub media_ustreamer_request_config: Ustreamer,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Ustreamer {
    pub video_playback_ustreamer_config: Option<String>,
}

/// Gli indirizzi con cui si dice a YouTube che il brano è stato ascoltato.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(from = "RawTracking")]
pub struct Tracking {
    pub playback: Option<String>,
    pub watchtime: Option<String>,
    /// Dopo quanti secondi di ascolto dirlo, e poi ogni quanto.
    pub schedule: Vec<u32>,
    pub interval: Option<u32>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawTracking {
    videostats_playback_url: Link,
    videostats_watchtime_url: Link,
    videostats_scheduled_flush_walltime_seconds: Vec<u32>,
    videostats_default_flush_interval_seconds: Option<u32>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Link {
    base_url: Option<String>,
}

impl From<RawTracking> for Tracking {
    fn from(raw: RawTracking) -> Self {
        Self {
            playback: raw.videostats_playback_url.base_url,
            watchtime: raw.videostats_watchtime_url.base_url,
            schedule: raw.videostats_scheduled_flush_walltime_seconds,
            interval: raw.videostats_default_flush_interval_seconds,
        }
    }
}

/// Perché un brano non si può ascoltare, detto in modo utile a chi ascolta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// Tolto, privato o non disponibile qui.
    Unavailable,
    AgeRestricted,
    LoginRequired,
    Other,
}

impl Playability {
    pub fn why(&self) -> Reason {
        let status = self.status.to_uppercase();
        let reason = self.reason.as_deref().unwrap_or_default().to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| reason.contains(w));
        let gate = matches!(
            status.as_str(),
            "AGE_CHECK_REQUIRED" | "AGE_VERIFICATION_REQUIRED" | "CONTENT_CHECK_REQUIRED"
        ) || (status == "LOGIN_REQUIRED"
            && self.desktop_legacy_age_gate_reason.unwrap_or(0) > 0);
        if gate
            || has(&[
                "confirm your age",
                "age-restricted",
                "age restricted",
                "age verification",
            ])
        {
            Reason::AgeRestricted
        } else if matches!(
            status.as_str(),
            "ERROR" | "UNPLAYABLE" | "VIDEO_UNAVAILABLE" | "LIVE_STREAM_OFFLINE"
        ) || has(&[
            "video unavailable",
            "not available",
            "private video",
            "has been removed",
        ]) {
            Reason::Unavailable
        } else if status == "LOGIN_REQUIRED" {
            Reason::LoginRequired
        } else {
            Reason::Other
        }
    }
}

impl PlayerResponse {
    pub fn duration_ms(&self) -> Option<u64> {
        let secs: u64 = self.video_details.as_ref()?.length_seconds.parse().ok()?;
        (secs > 0).then_some(secs * 1000)
    }

    /// Diretta in corso. Una registrazione ha una durata e si ascolta come un brano normale.
    pub fn is_live(&self) -> bool {
        self.video_details.as_ref().is_some_and(|d| d.is_live) && self.duration_ms().is_none()
    }

    pub fn loudness(&self, format: &Format) -> Option<f64> {
        format
            .loudness_db
            .or(self.player_config.audio_config.loudness_db)
    }

    /// Un formato che SABR può mandare.
    pub fn sabr_audio(&self, f: &Format) -> bool {
        f.is_audio()
            && f.itag > 0
            && f.last_modified.is_some_and(|m| m > 0)
            && f.approx_duration_ms
                .or(self.duration_ms())
                .is_some_and(|d| d > 0)
    }

    /// Il video più piccolo, che si dichiara già scaricato per ricevere solo l'audio.
    pub fn sabr_video(&self) -> Option<&Format> {
        self.streaming_data
            .adaptive_formats
            .iter()
            .filter(|f| {
                !f.is_audio()
                    && f.height.is_some_and(|h| h > 0)
                    && f.last_modified.is_some_and(|m| m > 0)
            })
            .min_by_key(|f| (f.height, f.bitrate))
    }
}

pub(crate) fn sabr_id(f: &Format) -> FormatId {
    FormatId {
        itag: f.itag,
        last_modified: f.last_modified.unwrap_or(0),
        xtags: f.xtags.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn why(status: &str, reason: &str, gate: i32) -> Reason {
        Playability {
            status: status.into(),
            reason: Some(reason.into()),
            desktop_legacy_age_gate_reason: Some(gate),
        }
        .why()
    }

    #[test]
    fn motivi() {
        assert_eq!(why("ERROR", "Video unavailable", 0), Reason::Unavailable);
        assert_eq!(why("LOGIN_REQUIRED", "Sign in", 0), Reason::LoginRequired);
        assert_eq!(why("LOGIN_REQUIRED", "Sign in", 1), Reason::AgeRestricted);
        assert_eq!(
            why("LOGIN_REQUIRED", "Sign in to confirm your age", 0),
            Reason::AgeRestricted
        );
        assert_eq!(
            why("LOGIN_REQUIRED", "This is a private video", 0),
            Reason::Unavailable
        );
        assert_eq!(why("BOH", "", 0), Reason::Other);
    }

    #[test]
    fn le_registrazioni_non_sono_dirette() {
        let parse = |json: &str| {
            serde_json::from_str::<PlayerResponse>(json)
                .unwrap()
                .is_live()
        };
        assert!(parse(
            r#"{"videoDetails":{"isLive":true,"lengthSeconds":"0"}}"#
        ));
        assert!(!parse(
            r#"{"videoDetails":{"isLive":true,"lengthSeconds":"300"}}"#
        ));
        assert!(!parse(r#"{"videoDetails":{"isLiveContent":true}}"#));
    }
}
