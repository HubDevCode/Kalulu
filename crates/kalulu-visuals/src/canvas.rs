//! I filmati brevi di Spotify. Con l'account li dà Spotify; senza, si cerca il codice del brano e si
//! guarda negli elenchi pubblici.

use crate::web::{Web, is_spotify};
use kalulu_spotify::model::Track;
use kalulu_spotify::{Range, Spotify};
use std::collections::HashSet;
use std::sync::Arc;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

const DURATION_MS: u64 = 10_000;
const IGNORED: &[&str] = &["feat", "ft", "featuring", "official", "video", "audio"];

/// Il brano di cui si cerca il filmato.
#[derive(Debug, Clone, Default)]
pub struct Query {
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
}

fn words(text: &str) -> HashSet<String> {
    let text: String = text.nfkd().filter(|c| !is_combining_mark(*c)).collect();
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !IGNORED.contains(w))
        .map(Into::into)
        .collect()
}

fn similarity(a: &str, b: &str) -> f64 {
    let (a, b) = (words(a), words(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    a.intersection(&b).count() as f64 / a.len().max(b.len()) as f64
}

fn matches(wanted: &Query, album: Option<&str>, track: &Track) -> bool {
    let theirs: Vec<&str> = track.artists.iter().map(|a| a.name.as_str()).collect();
    let all = words(&wanted.artists.join(", "));
    let first = |names: &[&str]| words(names.first().copied().unwrap_or_default());
    let primary = words(wanted.artists.first().map_or("", |a| a));
    if all.is_empty()
        || !(all == words(&theirs.join(", ")) || (!primary.is_empty() && primary == first(&theirs)))
    {
        return false;
    }
    let same_length = match (wanted.duration_ms, track.duration_ms) {
        (Some(a), b) if a > 0 && b > 0 => a.abs_diff(b) <= DURATION_MS,
        _ => true,
    };
    let found = track.album.as_ref().map_or("", |a| a.name.as_str());
    let same_album = album.is_none_or(|a| {
        a.trim().is_empty() || found.trim().is_empty() || similarity(a, found) >= 0.5
    });
    similarity(&wanted.title, &track.name) >= 0.75 && same_length && same_album
}

pub struct Canvas {
    web: Arc<dyn Web>,
    /// Per cercare senza account.
    guest: Spotify,
}

impl Canvas {
    pub fn new(web: Arc<dyn Web>) -> Self {
        Self {
            web,
            guest: Spotify::anonymous(),
        }
    }

    /// `Err` se Spotify non risponde: si può riprovare.
    pub fn find(
        &self,
        wanted: &Query,
        account: Option<&Spotify>,
    ) -> Result<Option<String>, kalulu_spotify::model::Error> {
        if wanted.title.trim().is_empty() || wanted.artists.is_empty() {
            return Ok(None);
        }
        // Da spento non lo si chiede nemmeno senza account.
        if account.is_some_and(Spotify::is_off) {
            return Err(kalulu_spotify::model::Error::Off);
        }
        let account = account.filter(|s| s.is_logged_in());
        let text = format!("{} {}", wanted.title, wanted.artists.join(", "));
        let found = account
            .unwrap_or(&self.guest)
            .search(&text, Range::first(10))?;
        let tracks: Vec<_> = found.tracks.items.iter().take(10).collect();
        let mut tried = HashSet::new();
        // Prima dallo stesso album, poi da qualunque.
        for album in [wanted.album.as_deref(), None] {
            for track in tracks.iter().filter(|t| matches(wanted, album, t)) {
                if !tried.insert(&track.id) {
                    continue;
                }
                let own = account.and_then(|s| s.canvas(&track.id).ok().flatten());
                let own = own.filter(|u| is_spotify(u));
                if let Some(url) = own.or_else(|| self.public(&track.id)) {
                    return Ok(Some(url));
                }
            }
        }
        Ok(None)
    }

    /// Gli elenchi pubblici ricevono solo il codice del brano.
    fn public(&self, id: &str) -> Option<String> {
        if id.len() != 22 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        let read = |url: String, max| self.web.get(&url, &[], max)?.ok()?.json();
        let spicy = || {
            let url = format!(
                "https://regional.canvasstore.slnode.spicylyrics.org/provider/canvaslist/{id}"
            );
            Some(
                read(url, 64 << 10)?["data"][id]["url"]
                    .as_str()?
                    .to_string(),
            )
        };
        let aura = || {
            let url = format!("https://canvas.auramusic.site/api/canvas?trackId={id}");
            Some(read(url, 256 << 10)?["canvasUrl"].as_str()?.to_string())
        };
        spicy()
            .filter(|u| is_spotify(u))
            .or_else(|| aura().filter(|u| is_spotify(u)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apple::tests::Fake;
    use kalulu_spotify::model::{Album, Artist};

    #[test]
    fn riconosce_il_brano() {
        let track = |name: &str, artists: &[&str], album: &str| Track {
            name: name.into(),
            artists: artists
                .iter()
                .map(|n| Artist {
                    name: (*n).into(),
                    ..Default::default()
                })
                .collect(),
            album: Some(Album {
                name: album.into(),
                ..Default::default()
            }),
            duration_ms: 200_000,
            ..Default::default()
        };
        let wanted = Query {
            title: "Così è (Official Video)".into(),
            artists: vec!["Róisín".into(), "More".into()],
            album: Some("Uno".into()),
            duration_ms: Some(205_000),
        };
        let ok = |t: &Track| matches(&wanted, wanted.album.as_deref(), t);
        assert!(ok(&track("Cosi e", &["Roisin", "More"], "Uno")));
        assert!(ok(&track("Cosi e", &["Roisin"], "Uno")));
        assert!(!ok(&track("Cosi e", &["More"], "Uno")));
        assert!(!ok(&track("Cosi e", &["Roisin"], "Due")));
        assert!(matches(&wanted, None, &track("Cosi e", &["Roisin"], "Due")));
        assert!(!ok(&track("Diverso", &["Roisin"], "Uno")));
        let long = Track {
            duration_ms: 300_000,
            ..track("Cosi e", &["Roisin"], "Uno")
        };
        assert!(!ok(&long));
    }

    #[test]
    fn elenchi_pubblici_solo_da_spotify() {
        const ID: &str = "4uLU6hMCjMI75M1A2tKUQC";
        let page = |url: &str| format!(r#"{{"data":{{"{ID}":{{"url":"{url}"}}}}}}"#);
        let canvas = |first: String| {
            Canvas::new(Arc::new(Fake {
                pages: vec![
                    ("spicylyrics", 200, first),
                    (
                        "auramusic",
                        200,
                        r#"{"canvasUrl":"https://canvaz.scdn.co/b.mp4"}"#.into(),
                    ),
                ],
                ..Default::default()
            }))
        };
        let good = canvas(page("https://canvaz.scdn.co/a.mp4"));
        assert_eq!(
            good.public(ID).as_deref(),
            Some("https://canvaz.scdn.co/a.mp4")
        );
        let bad = canvas(page("https://scdn.co.example.com/a.mp4"));
        assert_eq!(
            bad.public(ID).as_deref(),
            Some("https://canvaz.scdn.co/b.mp4")
        );
        assert_eq!(good.public("../x"), None);
    }

    #[test]
    #[ignore = "usa la rete"]
    fn canvas_dal_vivo() {
        let canvas = Canvas::new(Arc::new(crate::web::Http::default()));
        let wanted = Query {
            title: "Blinding Lights".into(),
            artists: vec!["The Weeknd".into()],
            ..Default::default()
        };
        let found = canvas
            .guest
            .search("Blinding Lights The Weeknd", Range::first(5));
        println!("{} songs", found.unwrap().tracks.items.len());
        let url = canvas.find(&wanted, None).unwrap();
        println!("{url:?}");
    }
}
