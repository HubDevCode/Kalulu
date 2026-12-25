//! Sottotitoli e testi con i tempi.

use kalulu_lang::tr;
use crate::client::{ANDROID_MUSIC, IOS, WEB, WEB_REMIX};
use crate::pages::json::*;
use crate::{Error, YouTube, video_id};
use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Value, json};

/// Quello che si canta in un certo momento.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cue {
    pub text: String,
    pub start_ms: u64,
    pub duration_ms: u64,
    /// Le parole con il loro inizio, se si conosce.
    pub words: Vec<(String, u64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caption {
    pub language: String,
    /// Scritti dal riconoscimento vocale di YouTube.
    pub automatic: bool,
    pub url: String,
}

const MAX_CUES: usize = 5_000;
const LABEL_FIELDS: &str = "currentVideoEndpoint/watchEndpoint/videoId,playerOverlays/playerOverlayRenderer/subtitleBadges/musicInlineBadgeRenderer/onTap/elementsCommand/showActionSheetCommand/listOption/type/componentType/model/musicInfoPanelDetailsModel/infoPanelDetailsViewModel/bodyText/commandRuns/onTap/innertubeCommand/urlEndpoint/url";

/// YouTube scrive i numeri a volte tra virgolette.
fn number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}

fn clean(text: &str) -> String {
    let text = text.replace('\n', " ");
    text.trim().trim_matches(['♪', '♫']).trim().into()
}

fn caption_cues(response: &Value) -> Vec<Cue> {
    let cue = |event: &Value| {
        let start_ms = number(&event["tStartMs"])?;
        let segments = list(&event["segs"]);
        let part = |s: &Value| s["utf8"].as_str().unwrap_or_default().to_owned();
        let text = clean(&segments.iter().map(part).collect::<String>());
        let offset = |s: &Value| number(&s["tOffsetMs"]).unwrap_or(0);
        let mut words = Vec::new();
        if segments.len() > 1 && segments.iter().any(|s| offset(s) > 0) {
            for segment in segments {
                let text = clean(&part(segment));
                words.extend(
                    text.split_whitespace()
                        .map(|w| (w.to_owned(), start_ms + offset(segment))),
                );
            }
        }
        let duration_ms = number(&event["dDurationMs"]).unwrap_or(0);
        (!text.is_empty()).then_some(Cue {
            text,
            start_ms,
            duration_ms,
            words,
        })
    };
    list(&response["events"])
        .iter()
        .take(MAX_CUES)
        .filter_map(cue)
        .collect()
}

fn walk<'a>(v: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(map) => {
            for (name, value) in map {
                if name == key {
                    out.push(value);
                } else {
                    walk(value, key, out);
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|v| walk(v, key, out)),
        _ => {}
    }
}

fn transcript_cues(response: &Value) -> Vec<Cue> {
    let mut found = Vec::new();
    walk(response, "transcriptCueRenderer", &mut found);
    let old = found.iter().filter_map(|c| {
        Some((
            text(&c["cue"])?,
            number(&c["startOffsetMs"])?,
            number(&c["durationMs"]).unwrap_or(0),
        ))
    });
    let mut segments = Vec::new();
    walk(response, "transcriptSegmentRenderer", &mut segments);
    let new = segments.iter().filter_map(|c| {
        let start = number(&c["startMs"])?;
        Some((
            text(&c["snippet"])?,
            start,
            number(&c["endMs"])?.saturating_sub(start),
        ))
    });
    let cue = |(text, start_ms, duration_ms): (String, u64, u64)| Cue {
        text: clean(&text),
        start_ms,
        duration_ms,
        words: Vec::new(),
    };
    old.chain(new)
        .map(cue)
        .filter(|c| !c.text.is_empty())
        .take(MAX_CUES)
        .collect()
}

fn timed_lines(response: &Value) -> Vec<Cue> {
    let mut found = Vec::new();
    walk(response, "timedLyricsData", &mut found);
    let line = |v: &Value| {
        let (from, to) = (
            number(&v["cueRange"]["startTimeMilliseconds"]),
            number(&v["cueRange"]["endTimeMilliseconds"]),
        );
        let start_ms = from.unwrap_or(0);
        Some(Cue {
            text: v["lyricLine"].as_str()?.into(),
            start_ms,
            duration_ms: to.unwrap_or(0).saturating_sub(start_ms),
            words: Vec::new(),
        })
    };
    let lines: Vec<Cue> = found.into_iter().flat_map(list).filter_map(line).collect();
    if lines.iter().any(|l| l.start_ms > 0 || l.duration_ms > 0) {
        lines
    } else {
        Vec::new()
    }
}

/// I nomi accanto a "Autori" o "Scritto da" nella pagina dei crediti.
fn writers(response: &Value) -> Vec<String> {
    const LABELS: &[&str] = &[
        "written by",
        "songwriter",
        "autori",
        "scritto da",
        "testo di",
        "composer",
        "compositor",
        "lyricist",
        "escrit",
        "écrit",
        "geschrieben",
        "songtexter",
    ];
    let mut sections = Vec::new();
    walk(
        response,
        "dismissableDialogContentSectionRenderer",
        &mut sections,
    );
    let section = sections.into_iter().find(|s| {
        let title = text(&s["title"]).unwrap_or_default().to_lowercase();
        LABELS.iter().any(|l| title.contains(l))
    });
    let names = section
        .and_then(|s| text(&s["subtitle"]))
        .unwrap_or_default();
    let mut result: Vec<String> = Vec::new();
    for name in names
        .split(['\n', ',', '&'])
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        if !result.iter().any(|r| r == name) {
            result.push(name.into());
        }
    }
    result
}

fn ai_label(response: &Value, id: &str) -> Option<bool> {
    if response["currentVideoEndpoint"]["watchEndpoint"]["videoId"] != id {
        return None;
    }
    let overlay = &response["playerOverlays"]["playerOverlayRenderer"];
    if !overlay.is_object() {
        return None;
    }
    let mut links = Vec::new();
    walk(&overlay["subtitleBadges"], "urlEndpoint", &mut links);
    let page = |v: &&Value| {
        let url = v["url"].as_str().unwrap_or_default();
        url.split('?')
            .next()
            .unwrap_or_default()
            .trim_start_matches("https:")
            == "//support.google.com/youtube/answer/15447836"
    };
    Some(links.iter().any(page))
}

impl YouTube {
    /// Il testo di YouTube Music con il tempo di ogni riga; vuoto se non c'è.
    pub fn timed_lyrics(&self, id: &str) -> Result<Vec<Cue>, Error> {
        let Some(page) = self.song_tabs(video_id(id)?)?.lyrics else {
            return Ok(Vec::new());
        };
        let response =
            self.session
                .post(&ANDROID_MUSIC, "browse", json!({ "browseId": page }), false)?;
        Ok(timed_lines(&response))
    }

    pub fn songwriters(&self, id: &str) -> Result<Vec<String>, Error> {
        let body = json!({ "browseId": format!("MPTC{}", video_id(id)?) });
        Ok(writers(
            &self.session.post(&WEB_REMIX, "browse", body, true)?,
        ))
    }

    pub fn captions(&self, id: &str) -> Result<Vec<Caption>, Error> {
        let body = json!({ "videoId": video_id(id)?, "contentCheckOk": true, "racyCheckOk": true });
        let mut captions = Vec::new();
        // Senza account WEB non le elenca, IOS sì.
        for client in [&WEB, &IOS] {
            let response = self.session.post(client, "player", body.clone(), true)?;
            let tracks = &response["captions"]["playerCaptionsTracklistRenderer"]["captionTracks"];
            let caption = |t: &Value| {
                Some(Caption {
                    language: str_of(t, "languageCode").unwrap_or_default().into(),
                    automatic: str_of(t, "kind") == Some("asr")
                        || str_of(t, "vssId").is_some_and(|v| v.starts_with("a.")),
                    url: str_of(t, "baseUrl")?.into(),
                })
            };
            captions = list(tracks).iter().filter_map(caption).collect();
            if !captions.is_empty() {
                break;
            }
        }
        Ok(captions)
    }

    pub fn caption_cues(&self, caption: &Caption) -> Result<Vec<Cue>, Error> {
        let (page, query) = caption.url.split_once('?').unwrap_or((&caption.url, ""));
        if !page.starts_with("https://www.youtube.com/") {
            return Err(Error::Unexpected(
                tr("invalid subtitles address").into(),
            ));
        }
        let query: Vec<&str> = query
            .split('&')
            .filter(|p| !p.starts_with("fmt="))
            .collect();
        let url = format!("{page}?{}&fmt=json3", query.join("&"));
        let text = self
            .session
            .agent
            .get(url)
            .call()?
            .body_mut()
            .read_to_string()?;
        let response = serde_json::from_str(&text)
            .map_err(|_| Error::Unexpected(tr("unreadable subtitles").into()))?;
        Ok(caption_cues(&response))
    }

    /// La trascrizione, quando i sottotitoli non si riescono a scaricare.
    pub fn transcript(&self, id: &str) -> Result<Vec<Cue>, Error> {
        let params = BASE64_STANDARD.encode(format!("\n\u{b}{}", video_id(id)?));
        let response =
            self.session
                .post(&WEB, "get_transcript", json!({ "params": params }), false)?;
        Ok(transcript_cues(&response))
    }

    /// Se YouTube dice che il brano è fatto con l'AI; `None` se non lo dice.
    pub fn is_ai_song(&self, id: &str) -> Result<Option<bool>, Error> {
        let client = crate::client::Client {
            version: "9.49.51",
            ..ANDROID_MUSIC
        };
        let endpoint = format!("next?fields={LABEL_FIELDS}");
        let response = self.session.post(
            &client,
            &endpoint,
            json!({ "videoId": video_id(id)? }),
            false,
        )?;
        Ok(ai_label(&response, id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legge_sottotitoli_e_tempi() {
        let cues = caption_cues(&json!({ "events": [
            { "tStartMs": 0 },
            { "tStartMs": 1000, "dDurationMs": 2000, "segs": [{ "utf8": "♪ ciao" }, { "utf8": " a\ntutti ♪", "tOffsetMs": 500 }] },
            { "tStartMs": 4000, "dDurationMs": 100, "segs": [{ "utf8": "♪" }] },
        ]}));
        assert_eq!(cues.len(), 1);
        assert_eq!(
            (cues[0].text.as_str(), cues[0].duration_ms),
            ("ciao a tutti", 2000)
        );
        let words = [("ciao", 1000), ("a", 1500), ("tutti", 1500)].map(|(w, t)| (w.to_string(), t));
        assert_eq!(cues[0].words, words);
        let lines = timed_lines(&json!({ "x": [{ "timedLyricsData": [
            { "lyricLine": "uno", "cueRange": { "startTimeMilliseconds": "10", "endTimeMilliseconds": "30" } },
        ]}]}));
        assert_eq!((lines[0].start_ms, lines[0].duration_ms), (10, 20));
        let old = transcript_cues(
            &json!({ "a": { "transcriptCueRenderer": { "cue": { "simpleText": "x" }, "startOffsetMs": "5", "durationMs": "7" } } }),
        );
        assert_eq!(
            (old[0].text.as_str(), old[0].start_ms, old[0].duration_ms),
            ("x", 5, 7)
        );
    }

    #[test]
    fn etichetta_ai_e_autori() {
        let reply = |url: &str| {
            json!({
                "currentVideoEndpoint": { "watchEndpoint": { "videoId": "a" } },
                "playerOverlays": { "playerOverlayRenderer": { "subtitleBadges": [{ "x": { "urlEndpoint": { "url": url } } }] } },
            })
        };
        assert_eq!(
            ai_label(
                &reply("https://support.google.com/youtube/answer/15447836?hl=it"),
                "a"
            ),
            Some(true)
        );
        assert_eq!(
            ai_label(&reply("https://support.google.com/altro"), "a"),
            Some(false)
        );
        assert_eq!(ai_label(&reply(""), "b"), None);
        let page = json!([{ "dismissableDialogContentSectionRenderer": {
            "title": { "runs": [{ "text": "Scritto da" }] }, "subtitle": { "runs": [{ "text": "Anna, Bea & Anna" }] } } }]);
        assert_eq!(writers(&page), ["Anna", "Bea"]);
    }

    /// `cargo test -p kalulu-youtube dal_vivo_testi -- --ignored --nocapture`
    #[test]
    #[ignore = "usa la rete"]
    fn dal_vivo_testi() {
        let youtube = YouTube::new(crate::Locale::system(), None);
        let found = youtube
            .search_only("bohemian rhapsody queen", crate::pages::Filter::Songs)
            .unwrap();
        let song = found.items.iter().find_map(|i| match i {
            crate::pages::Item::Song(s) => Some(s.id.clone()),
            _ => None,
        });
        let song = song.unwrap();
        println!(
            "brano {song}: {:?}",
            youtube
                .timed_lyrics(&song)
                .map(|l| (l.len(), l.first().cloned()))
        );
        println!("autori: {:?}", youtube.songwriters(&song));
        let id = "fJ9rUzIMcZQ";
        println!(
            "righe con tempi: {:?}",
            youtube
                .timed_lyrics(id)
                .map(|l| (l.len(), l.first().cloned()))
        );
        println!("autori: {:?}", youtube.songwriters(id));
        let captions = youtube.captions(id);
        println!(
            "sottotitoli: {:?}",
            captions.as_ref().map(|c| c
                .iter()
                .map(|c| (&c.language, c.automatic))
                .collect::<Vec<_>>())
        );
        if let Some(c) = captions.ok().and_then(|c| c.into_iter().next()) {
            println!(
                "  {:?}",
                youtube
                    .caption_cues(&c)
                    .map(|l| (l.len(), l.first().cloned()))
            );
        }
        println!(
            "trascrizione: {:?}",
            youtube.transcript(id).map(|t| t.len())
        );
        println!("ai: {:?}", youtube.is_ai_song(id));
    }
}
