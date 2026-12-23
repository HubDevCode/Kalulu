//! Volume dei brani e durata della dissolvenza.

use kalulu_dj::Frame;
use kalulu_youtube::pages::Song;
use serde::{Deserialize, Serialize};

/// Quanto forte si pareggiano i brani.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Loudness {
    Quiet,
    #[default]
    Balanced,
    Loud,
    Aggressive,
}

impl Loudness {
    fn lufs(self) -> f64 {
        match self {
            Loudness::Quiet => -19.0,
            Loudness::Balanced => -14.0,
            Loudness::Loud => -11.0,
            Loudness::Aggressive => -7.0,
        }
    }
}

/// Volume per un brano, da `loudnessDb` di YouTube. Tra -15 e +3 dB, come Meld.
pub fn normalization(loudness_db: Option<f64>, level: Option<Loudness>) -> f32 {
    let (Some(db), Some(level)) = (loudness_db.filter(|d| d.is_finite()), level) else {
        return 1.0;
    };
    let gain = (level.lufs() - (db + Loudness::Aggressive.lufs())).clamp(-15.0, 3.0);
    10f64.powf(gain / 20.0) as f32
}

/// Arrotonda i picchi sopra 0,9 invece di tagliarli.
pub fn limit(frame: Frame) -> Frame {
    frame.map(|s| {
        if s.abs() <= 0.9 {
            s
        } else {
            s.signum() * (0.9 + 0.1 * ((s.abs() - 0.9) / 0.1).tanh())
        }
    })
}

/// Due brani dello stesso album si attaccano senza dissolvenza.
pub fn same_album(a: &Song, b: &Song) -> bool {
    let (Some(x), Some(y)) = (&a.album, &b.album) else {
        return false;
    };
    if x.id.is_some() || y.id.is_some() {
        return x.id == y.id;
    }
    let names = |s: &Song| {
        let mut names: Vec<String> = s
            .artists
            .iter()
            .map(|a| a.id.clone().unwrap_or_else(|| a.name.clone()))
            .collect();
        names.sort();
        names
    };
    !x.name.trim().is_empty() && x.name == y.name && !a.artists.is_empty() && names(a) == names(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalulu_youtube::pages::{AlbumRef, ArtistRef};

    #[test]
    fn volume_dei_brani() {
        let db = |g: f32| f64::from(g).log10() * 20.0;
        let gain = |loudness, level| db(normalization(Some(loudness), Some(level)));
        assert!((gain(0.0, Loudness::Balanced) + 7.0).abs() < 0.01);
        assert!((gain(0.0, Loudness::Aggressive)).abs() < 0.01);
        assert!((gain(-20.0, Loudness::Balanced) - 3.0).abs() < 0.01);
        assert!((gain(20.0, Loudness::Quiet) + 15.0).abs() < 0.01);
        assert_eq!(normalization(None, Some(Loudness::Loud)), 1.0);
        assert_eq!(normalization(Some(-3.0), None), 1.0);
    }

    #[test]
    fn i_picchi_non_superano_uno() {
        assert_eq!(limit([0.5, -0.9]), [0.5, -0.9]);
        let [a, b] = limit([1.4, -3.0]);
        assert!(a > 0.9 && a <= 1.0 && b >= -1.0);
    }

    #[test]
    fn stesso_album() {
        let song = |id: Option<&str>, artist: &str| Song {
            album: Some(AlbumRef {
                id: id.map(Into::into),
                name: "Disco".into(),
            }),
            artists: vec![ArtistRef {
                id: None,
                name: artist.into(),
            }],
            ..Default::default()
        };
        assert!(same_album(&song(Some("a"), "x"), &song(Some("a"), "y")));
        assert!(!same_album(&song(Some("a"), "x"), &song(None, "x")));
        assert!(same_album(&song(None, "x"), &song(None, "x")));
        assert!(!same_album(&song(None, "x"), &song(None, "y")));
        assert!(!same_album(&Song::default(), &Song::default()));
    }
}
