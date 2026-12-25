//! I siti dove si entra: li apre WebKit su Linux, WebView2 su Windows e la WebView sul telefono.

use std::ffi::CStr;

/// Un sito, dove si è quando l'accesso è fatto e il cookie che lo prova.
pub(crate) struct Site {
    pub(crate) start: &'static CStr,
    /// Google controlla da che browser si arriva; Spotify vuole invece quello vero.
    #[cfg_attr(not(target_os = "linux"), expect(dead_code, reason = "le altre pagine dicono il vero"))]
    pub(crate) agent: Option<&'static CStr>,
    pub(crate) home: &'static CStr,
    pub(crate) proof: &'static [&'static str],
}

pub(crate) const GOOGLE: Site = Site {
    start: c"https://accounts.google.com/ServiceLogin?continue=https%3A%2F%2Fmusic.youtube.com",
    // WebView2 è un Chrome vero: dirsi un altro lo farebbe solo notare.
    #[cfg(windows)]
    agent: None,
    #[cfg(not(windows))]
    agent: Some(c"Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36"),
    home: c"https://music.youtube.com/",
    proof: &["SAPISID", "__Secure-3PAPISID"],
};
pub(crate) const SPOTIFY: Site = Site {
    start: c"https://accounts.spotify.com/login?continue=https%3A%2F%2Fopen.spotify.com%2F",
    agent: None,
    home: c"https://open.spotify.com/",
    proof: &["sp_dc"],
};
