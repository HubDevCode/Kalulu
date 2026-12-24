//! Quale brano di YouTube Music è quello scritto nella playlist.

use crate::text::is_local_reference;
use crate::{Provider, Track};
use kalulu_youtube::pages::Song;
use regex::Regex;
use std::cmp::Reverse;
use std::sync::LazyLock;

// YouTube Music mette gli ospiti nel titolo, gli altri servizi tra gli artisti.
static FEATURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s*[(\[](?:feat\.?|ft\.?|featuring|with)\s[^)\]]*[)\]]|\s+(?:feat\.?|ft\.?|featuring)\s.*$").unwrap()
});
static ARTISTS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s*(?:,|&|\+|/|;|\b(?:featuring|feat|ft|with|vs|and|x)\b\.?)\s*").unwrap()
});

fn plain(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn plain_title(text: &str) -> String {
    plain(&FEATURE.replace_all(text, ""))
}

fn plain_artists(text: &str) -> String {
    ARTISTS.split(text).map(plain).collect::<Vec<_>>().join(",")
}

pub(crate) fn best<'a>(track: &Track, candidates: &'a [Song]) -> Option<&'a Song> {
    let title = plain_title(&track.title);
    if title.is_empty() {
        return None;
    }
    let artist = plain(&track.artist);
    let sources = format!(",{},", plain_artists(&track.artist));
    let album = plain(&track.album);
    let gap = |s: &Song| Some(track.duration?.abs_diff(s.duration?));
    let same_artist = |s: &Song| {
        artist.is_empty()
            || plain(&s.artist_names()) == artist
            || track.artist.split(',').any(|a| s.artists.iter().any(|b| plain(&b.name) == plain(a)))
            // Le virgole evitano di prendere un pezzo del nome di un altro.
            || s.artists.iter().any(|a| {
                plain(&a.name).chars().count() >= 3 && sources.contains(&format!(",{},", plain_artists(&a.name)))
            })
    };
    candidates
        .iter()
        .filter(|s| {
            plain_title(&s.title) == title && same_artist(s) && gap(s).is_none_or(|g| g <= 5)
        })
        .min_by_key(|s| {
            let same_album =
                !album.is_empty() && s.album.as_ref().is_some_and(|a| plain(&a.name) == album);
            (Reverse(same_album), gap(s).unwrap_or(u32::MAX))
        })
}

/// Che cosa cercare, in ordine.
pub(crate) fn queries(track: &Track, provider: Option<Provider>) -> Vec<String> {
    let unnamed = track.title.trim().is_empty() || track.artist.trim().is_empty();
    if track
        .reference
        .as_deref()
        .is_some_and(|r| is_local_reference(r) || unnamed)
    {
        return Vec::new();
    }
    let join = |parts: &[&String]| {
        let parts: Vec<&str> = parts
            .iter()
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .collect();
        parts.join(" ")
    };
    let mut all = vec![join(&[&track.title, &track.artist, &track.album])];
    if provider == Some(Provider::Spotify) && !track.album.trim().is_empty() {
        all.push(join(&[&track.title, &track.artist]));
    }
    all.retain(|q| !q.is_empty());
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalulu_youtube::pages::{AlbumRef, ArtistRef};

    fn song(id: &str, title: &str, artists: &[&str], album: &str, duration: u32) -> Song {
        Song {
            id: id.into(),
            title: title.into(),
            artists: artists
                .iter()
                .map(|a| ArtistRef {
                    id: None,
                    name: (*a).into(),
                })
                .collect(),
            album: Some(AlbumRef {
                id: None,
                name: album.into(),
            }),
            duration: Some(duration),
            ..Default::default()
        }
    }

    #[test]
    fn il_brano_giusto() {
        let track = |title: &str, artist: &str| Track::of(title, artist);
        let id = |t: &Track, s: &[Song]| best(t, s).map(|s| s.id.clone());
        let starboy = [song(
            "a",
            "Starboy (feat. Daft Punk)",
            &["The Weeknd"],
            "",
            230,
        )];
        assert_eq!(
            id(&track("Starboy", "The Weeknd, Daft Punk"), &starboy).as_deref(),
            Some("a")
        );
        assert_eq!(id(&track("Starboy", "Weeknd"), &starboy), None);
        assert_eq!(id(&track("Starboy live", "The Weeknd"), &starboy), None);
        // Un nome con la virgola resta intero, e "Tyler" non è "Tyler, The Creator".
        let tyler = [song("t", "EARFQUAKE", &["Tyler, The Creator"], "", 190)];
        assert_eq!(
            id(
                &track("Earfquake", "Tyler, The Creator, Playboi Carti"),
                &tyler
            )
            .as_deref(),
            Some("t")
        );
        let two = [
            song("x", "Uno", &["Mina"], "Raccolta", 200),
            song("y", "Uno", &["Mina"], "Disco", 204),
        ];
        assert_eq!(
            id(
                &Track {
                    album: "Disco".into(),
                    ..track("Uno", "Mina")
                },
                &two
            )
            .as_deref(),
            Some("y")
        );
        assert_eq!(
            id(
                &Track {
                    duration: Some(203),
                    ..track("Uno", "Mina")
                },
                &two
            )
            .as_deref(),
            Some("y")
        );
        assert_eq!(
            id(
                &Track {
                    duration: Some(100),
                    ..track("Uno", "Mina")
                },
                &two
            ),
            None
        );
    }

    #[test]
    fn che_cosa_si_cerca() {
        let track = Track {
            album: "C".into(),
            ..Track::of("A", "B")
        };
        assert_eq!(queries(&track, Some(Provider::Spotify)), ["A B C", "A B"]);
        assert_eq!(queries(&track, None), ["A B C"]);
        let link = |r: &str, t: &str| Track {
            reference: Some(r.into()),
            ..Track::of(t, "B")
        };
        assert!(queries(&link("/musica/a.mp3", "A"), None).is_empty());
        assert!(queries(&link("spotify:track:1", ""), None).is_empty());
        assert_eq!(queries(&link("spotify:track:1", "A"), None), ["A B"]);
    }
}
