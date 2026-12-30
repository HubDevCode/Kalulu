//! I siti dove si entra: li apre WebKit su Linux, WebView2 su Windows e la WebView sul telefono.

use std::ffi::CStr;

/// Un sito, dove si è quando l'accesso è fatto e il cookie che lo prova.
pub(crate) struct Site {
    pub(crate) start: &'static CStr,
    /// Google controlla da che browser si arriva; Spotify vuole invece quello vero.
    #[cfg_attr(not(any(target_os = "linux", target_os = "android", target_os = "ios")), expect(dead_code, reason = "le altre pagine dicono il vero"))]
    pub(crate) agent: Option<&'static CStr>,
    pub(crate) home: &'static CStr,
    pub(crate) proof: &'static [&'static str],
}

pub(crate) const GOOGLE: Site = Site {
    start: c"https://accounts.google.com/ServiceLogin?continue=https%3A%2F%2Fmusic.youtube.com",
    // WebView2 è un Chrome vero: dirsi un altro lo farebbe solo notare.
    #[cfg(any(windows, target_os = "android", target_os = "ios"))]
    agent: None,
    #[cfg(not(any(windows, target_os = "android", target_os = "ios")))]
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
pub(crate) const NETEASE: Site = Site {
    // Quella per telefoni, da un computer, rimanda all'altra.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    start: c"https://music.163.com/#/login",
    #[cfg(any(target_os = "android", target_os = "ios"))]
    start: c"https://y.music.163.com/m/login",
    home: c"https://music.163.com/",
    agent: None,
    proof: &["MUSIC_U"],
};
pub(crate) const QQ: Site = Site {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    start: c"https://y.qq.com/n/ryqq/profile",
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    agent: None,
    // Il loro sito non ha una pagina per telefoni: qui si apre solo il modulo di QQ, quello che poi riporta lì.
    // A un telefono direbbe di passare dall'app di QQ, che non sa tornare in Kalulu.
    #[cfg(any(target_os = "android", target_os = "ios"))]
    start: c"https://graph.qq.com/oauth2.0/authorize?response_type=code&client_id=100497308&redirect_uri=https%3A%2F%2Fy.qq.com%2Fportal%2Fwx_redirect.html%3Flogin_type%3D1%26surl%3Dhttps%253A%252F%252Fy.qq.com%252Fn%252Fryqq%252Fprofile&state=state&display=pc&scope=get_user_info",
    #[cfg(any(target_os = "android", target_os = "ios"))]
    agent: Some(c"Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36"),
    home: c"https://y.qq.com/",
    proof: &["qm_keyst", "qqmusic_key"],
};

/// I siti che si aprono per nome.
pub(crate) fn known(name: &str) -> Option<&'static Site> {
    static ALL: [(&str, Site); 4] = [("google", GOOGLE), ("spotify", SPOTIFY), ("netease", NETEASE), ("qqmusic", QQ)];
    ALL.iter().find(|s| s.0 == name).map(|s| &s.1)
}
