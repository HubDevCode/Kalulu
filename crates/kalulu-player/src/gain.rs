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
}

impl Loudness {
    fn lufs(self) -> f64 {
        match self {
            Loudness::Quiet => QUIET_LUFS,
            Loudness::Balanced => BALANCED_LUFS,
            Loudness::Loud => LOUD_LUFS,
        }
    }
}

/// Volume per un brano, da `loudnessDb` di YouTube. Tra -15 e +3 dB, come Meld.
pub fn normalization(loudness_db: Option<f64>, level: Option<Loudness>) -> f32 {
    let (Some(db), Some(level)) = (loudness_db.filter(|d| d.is_finite()), level) else { return 1.0 };
    let gain = (level.lufs() - (db + LOUD_LUFS)).clamp(-15.0, 3.0);
    10f64.powf(gain / 20.0) as f32
}

/// Arrotonda i picchi sopra 0,9 invece di tagliarli.
pub fn limit(frame: Frame) -> Frame {
    frame.map(|s| if s.abs() <= 0.9 { s } else { s.signum() * (0.9 + 0.1 * ((s.abs() - 0.9) / 0.1).tanh()) })
}

/// Due brani dello stesso album si attaccano senza dissolvenza.
pub fn same_album(a: &Song, b: &Song) -> bool {
    let (Some(x), Some(y)) = (&a.album, &b.album) else { return false };
    if x.id.is_some() || y.id.is_some() {
        return x.id == y.id;
    }
    let names = |s: &Song| {
        let mut names: Vec<String> = s.artists.iter().map(|a| a.id.clone().unwrap_or_else(|| a.name.clone())).collect();
        names.sort();
        names
    };
    !x.name.trim().is_empty() && x.name == y.name && !a.artists.is_empty() && names(a) == names(b)
}
