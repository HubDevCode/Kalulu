//! Pezzi da saltare segnalati su SponsorBlock e voti di Return YouTube Dislike.

use crate::http::{agent, read};
use kalulu_youtube::pages::{Song, VideoKind};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Votes {
    pub likes: u64,
    pub dislikes: u64,
    pub view_count: u64,
    deleted: bool,
}

pub struct Sponsor {
    agent: ureq::Agent,
    segments: Mutex<HashMap<String, (Instant, Vec<Segment>)>>,
    votes: Mutex<HashMap<String, Votes>>,
}

fn parse(body: &Value, id: &str, categories: &[&str]) -> Vec<Segment> {
    let video = body
        .as_array()
        .and_then(|all| all.iter().find(|v| v["videoID"] == id));
    let found = video
        .and_then(|v| v["segments"].as_array())
        .filter(|s| s.len() <= 1000);
    let good = |s: &Value| {
        let known = s["category"]
            .as_str()
            .is_some_and(|c| categories.contains(&c))
            && s["actionType"] == "skip";
        let [start, end] = s["segment"].as_array()?.as_slice() else {
            return None;
        };
        let (start, end) = (start.as_f64()? * 1000.0, end.as_f64()? * 1000.0);
        (known && start >= 0.0 && end > start).then_some(Segment {
            start_ms: start as u64,
            end_ms: end as u64,
        })
    };
    let mut valid: Vec<Segment> = found.into_iter().flatten().filter_map(good).collect();
    valid.sort_by_key(|s| s.start_ms);
    let mut merged: Vec<Segment> = Vec::new();
    for segment in valid {
        match merged.last_mut() {
            Some(last) if segment.start_ms <= last.end_ms => {
                last.end_ms = last.end_ms.max(segment.end_ms)
            }
            _ => merged.push(segment),
        }
    }
    merged
}

/// Dove saltare da questo punto, se ci si trova in un pezzo segnalato.
pub fn skip_target(
    segments: &[Segment],
    position_ms: u64,
    duration_ms: Option<u64>,
) -> Option<u64> {
    let inside = |s: &&Segment| {
        (s.start_ms..s.end_ms).contains(&position_ms) && duration_ms.is_none_or(|d| s.end_ms <= d)
    };
    segments.iter().find(inside).map(|s| s.end_ms)
}

impl Default for Sponsor {
    fn default() -> Self {
        Self {
            agent: agent(),
            segments: Mutex::default(),
            votes: Mutex::default(),
        }
    }
}

impl Sponsor {
    /// I pezzi da saltare. `music` li cerca anche nei brani, comprese le parti senza musica.
    pub fn segments(&self, song: &Song, music: bool) -> Vec<Segment> {
        let podcast = song.kind == Some(VideoKind::Podcast);
        if (!podcast && !music) || song.upload_id.is_some() || song.id.len() != 11 {
            return Vec::new();
        }
        if let Some((at, found)) = self.segments.lock().unwrap().get(&song.id) {
            let life = if found.is_empty() { 5 * 60 } else { 3600 };
            if at.elapsed() < Duration::from_secs(life) {
                return found.clone();
            }
        }
        let categories = &["sponsor", "selfpromo", "interaction", "music_offtopic"]
            [..if podcast { 3 } else { 4 }];
        // Al sito arriva solo l'inizio dell'impronta, non quale brano si ascolta.
        let hash = Sha256::digest(&song.id);
        let url = format!(
            "https://sponsor.ajay.app/api/skipSegments/{:02x}{:02x}",
            hash[0], hash[1]
        );
        let query = categories
            .iter()
            .map(|c| ("category", *c))
            .chain([("actionType", "skip")]);
        let response = self.agent.get(&url).query_pairs(query).call();
        let Ok(reply) = response.map(read) else {
            return Vec::new();
        };
        let found = reply
            .body
            .filter(|_| reply.status == 200)
            .map_or_else(Vec::new, |b| parse(&b, &song.id, categories));
        let mut known = self.segments.lock().unwrap();
        if known.len() >= 64 {
            known.clear();
        }
        known.insert(song.id.clone(), (Instant::now(), found.clone()));
        found
    }

    /// Mi piace e non mi piace di un video.
    pub fn votes(&self, id: &str) -> Option<Votes> {
        if let Some(votes) = self.votes.lock().unwrap().get(id) {
            return Some(*votes);
        }
        let response = self
            .agent
            .get("https://returnyoutubedislikeapi.com/Votes")
            .query("videoId", id)
            .call()
            .ok()?;
        let votes: Votes = serde_json::from_value(read(response).success().ok()?).ok()?;
        if votes.deleted || votes.view_count == 0 {
            return None;
        }
        let mut known = self.votes.lock().unwrap();
        if known.len() >= 64 {
            known.clear();
        }
        known.insert(id.into(), votes);
        Some(votes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unisce_e_salta() {
        let part = |category: &str, action: &str, a: f64, b: f64| json!({ "category": category, "actionType": action, "segment": [a, b] });
        let body = json!([{ "videoID": "altro", "segments": [] }, { "videoID": "a", "segments": [
            part("sponsor", "skip", 10.0, 20.0), part("selfpromo", "skip", 15.5, 30.25), part("intro", "skip", 0.0, 5.0),
            part("sponsor", "mute", 40.0, 50.0), part("sponsor", "skip", 9.0, 9.0), part("sponsor", "skip", 60.0, 70.0),
        ] }]);
        let found = parse(&body, "a", &["sponsor", "selfpromo"]);
        assert_eq!(
            found,
            [
                Segment {
                    start_ms: 10_000,
                    end_ms: 30_250
                },
                Segment {
                    start_ms: 60_000,
                    end_ms: 70_000
                }
            ]
        );
        assert_eq!(skip_target(&found, 12_000, None), Some(30_250));
        assert_eq!(
            (
                skip_target(&found, 30_250, None),
                skip_target(&found, 65_000, Some(65_500))
            ),
            (None, None)
        );
    }

    #[test]
    #[ignore = "usa la rete"]
    fn dal_vivo() {
        let sponsor = Sponsor::default();
        println!("{:?}", sponsor.votes("dQw4w9WgXcQ"));
        let song = Song {
            id: "dQw4w9WgXcQ".into(),
            ..Default::default()
        };
        println!("{:?}", sponsor.segments(&song, true));
    }
}
