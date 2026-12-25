//! I brani che non sono di YouTube si riconoscono dall'inizio del codice.

pub const FILE: &str = "local_";
pub const NETEASE: &str = "netease_";
pub const QQ: &str = "qqmusic_";

/// Viene da NetEase Cloud Music o da QQ Music.
pub fn is_chinese(id: &str) -> bool {
    id.starts_with(NETEASE) || id.starts_with(QQ)
}

/// YouTube non conosce questo codice: non gli si mandano voti, playlist e ascolti.
pub fn is_unknown(id: &str) -> bool {
    id.starts_with(FILE) || is_chinese(id)
}

/// La pagina di un brano sul sito da cui viene; `None` per i file.
pub fn song_page(id: &str) -> Option<String> {
    if id.is_empty() || id.starts_with(FILE) {
        None
    } else if let Some(id) = id.strip_prefix(NETEASE) {
        Some(format!("https://music.163.com/song?id={id}"))
    } else if let Some(id) = id.strip_prefix(QQ) {
        Some(format!("https://y.qq.com/n/ryqq/songDetail/{id}"))
    } else {
        Some(format!("https://music.youtube.com/watch?v={id}"))
    }
}
