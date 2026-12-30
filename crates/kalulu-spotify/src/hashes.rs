//! I codici delle richieste GraphQL di Spotify. Cambiano ogni tanto: si provano quelli noti e poi si scarica l'elenco.

use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::LazyLock;

/// L'elenco che tiene aggiornato Meld.
pub const URL: &str = "https://francescograzioso.github.io/Meld/spotify-gql-hashes-v2.json";
const REFRESH_MS: i64 = 10 * 60_000;
const BUNDLED_UPDATED: &str = "2026-12-05T13:09:56Z";
/// Operazione, codice attuale e precedente.
#[rustfmt::skip]
const BUNDLED: &[(&str, &str, &str)] = &[
    ("profileAttributes", "08ffb4730af3746e04a8301396f20875dbbce10c75243803091a9274eacc8ac0", "b197b5adb4b761690f76ad9d9fb278c14c14e7331f357c04a56e7001af7106e0"),
    ("libraryV3", "83c39c86ce0bd2f045ba068154ef1bf7a75483951fa1c7f1bf28a77b9540f38c", "390c78e5b951029bad359785e69b07b536a509c581cbcd0aded5e5067f187455"),
    ("fetchPlaylist", "9d10e82a075b6d371a5a8161fc8b1b802ca55971d52bb79d127a0251a432c57e", "21ea11a6ac75a5f3e01fd365d29c18e0a4a8b7dc09f89bbb5d73910190c6acaf"),
    ("fetchLibraryTracks", "087278b20b743578a6262c2b0b4bcd20d879c503cc359a2285baf083ef944240", ""),
    ("searchDesktop", "dd4baf2c2759133c5422531bda654eadd8363589991778e0496abb8b9d9a40bc", "eef7cc54888d91bdd6802623477873caa3948ae173a0c34fd86827b267e94c03"),
    ("queryArtistOverview", "eafb1620d783ece118e72fbfede2b0064483e029d3c1aafafa1c2de0e25a89e7", "9f8134ef565e78621f1e1793555bd6633c5ac144ae0f89604ed3ae3f80b3c8e6"),
    // Non è nell'elenco di Meld: se smette di andare, la pagina di un artista resta con le prime dieci uscite per gruppo.
    ("queryArtistDiscographyAll", "5e07d323febb57b4a56a42abbf781490e58764aa45feb6e3dc0591564fc56599", "9380995a9d4663cbcb5113fef3c6aabf70ae6d407ba61793fd01e2a1dd6929b0"),
    ("getAlbum", "0b6ce3511e1b02e4a40fa95440f992acbe85080eb308af9194322d708fc1914f", "11c9cad9cb24c4f9e25ef9456f68621cfd6006a90f679e729c1d2f2fd70dfe16"),
    ("queryWhatsNewFeed", "d889c8c936ab192af8ced595427f5ba2acdf63478fdc0a181c8d477f8322630e", "3b53dede3c6054e8b7c962dd280eb6761c5d1c82b06b039f4110d76a62b4966b"),
    ("addToPlaylist", "b907ad6b088d5bf7680fa81198996d58398c2d55dfcdf59fcc959e0be98a418a", "47b2a1234b17748d332dd0431534f22450e9ecbb3d5ddcdacbd83368636a0990"),
    ("removeFromPlaylist", "b907ad6b088d5bf7680fa81198996d58398c2d55dfcdf59fcc959e0be98a418a", "47b2a1234b17748d332dd0431534f22450e9ecbb3d5ddcdacbd83368636a0990"),
    ("moveItemsInPlaylist", "b907ad6b088d5bf7680fa81198996d58398c2d55dfcdf59fcc959e0be98a418a", "47b2a1234b17748d332dd0431534f22450e9ecbb3d5ddcdacbd83368636a0990"),
    ("editablePlaylists", "d5c4b8096437dcc2ac9528c91dfcd299e35b747cda2f8f75d28f41f49c5092ba", ""),
    ("addToLibrary", "896ebcb47815681340860d121cb5d494e157e2a78d3950385cd54e0393c67148", "1ad0d40b3c09660d818b9e770eb1e84745dfbe941df159a64f8772b6fa2bfc3a"),
    ("removeFromLibrary", "896ebcb47815681340860d121cb5d494e157e2a78d3950385cd54e0393c67148", "1ad0d40b3c09660d818b9e770eb1e84745dfbe941df159a64f8772b6fa2bfc3a"),
    ("browsePage", "6725ed9af4252225fb94a93debf333e019889f1e2ee732642a3285d0f342ed2d", "f5c4e6d668f5716464a231c1cc8b22c1cbf6ad68b09929fd7de813a30581298b"),
    ("home", "e8cedfc1aa7cc8bad7a83a3f39456164fbca7eb92dd626640a5910991ec898c0", "5fb7da7a03ee2776c0670856609cb85a189a3cecc36cc160b91cde79063b9cf1"),
    ("canvas", "575138ab27cd5c1b3e54da54d0a7cc8d85485402de26340c2145f0f6bb5e7a9f", ""),
];

type Entries = HashMap<String, Vec<String>>;

#[derive(Default)]
pub struct Hashes {
    accepted: HashMap<String, String>,
    remote: Option<(String, Entries)>,
    refreshed_at: Option<i64>,
}

impl Hashes {
    /// `saved` è l'ultimo elenco scaricato, se c'è.
    pub fn new(saved: Option<&str>) -> Self {
        let remote = saved
            .and_then(parse)
            .filter(|(updated, _)| updated.as_str() >= BUNDLED_UPDATED);
        Self {
            remote,
            ..Default::default()
        }
    }

    /// Prima l'ultimo accettato, poi quelli scaricati, poi quelli di serie.
    pub fn candidates(&self, operation: &str) -> Vec<String> {
        let remote = self
            .remote
            .as_ref()
            .and_then(|(_, e)| e.get(operation))
            .into_iter()
            .flatten()
            .cloned();
        let bundled = BUNDLED
            .iter()
            .find(|b| b.0 == operation)
            .into_iter()
            .flat_map(|b| [b.1, b.2]);
        let mut all: Vec<String> = Vec::new();
        for hash in self
            .accepted
            .get(operation)
            .cloned()
            .into_iter()
            .chain(remote)
            .chain(bundled.map(String::from))
        {
            if !hash.is_empty() && !all.contains(&hash) {
                all.push(hash);
            }
        }
        all
    }

    pub fn accept(&mut self, operation: &str, hash: &str) {
        self.accepted.insert(operation.into(), hash.into());
    }

    /// Vero se è ora di scaricare un elenco nuovo; lo conta come fatto.
    pub fn should_refresh(&mut self, now: i64) -> bool {
        let due = self.refreshed_at.is_none_or(|at| now - at >= REFRESH_MS);
        if due {
            self.refreshed_at = Some(now);
        }
        due
    }

    /// Vero se l'elenco scaricato porta novità.
    pub fn update(&mut self, text: &str) -> bool {
        let Some((updated, entries)) = parse(text) else {
            return false;
        };
        let current = self
            .remote
            .as_ref()
            .map_or(BUNDLED_UPDATED, |(u, _)| u.as_str());
        if updated.as_str() < current || self.remote.as_ref().is_some_and(|(_, e)| *e == entries) {
            return false;
        }
        self.remote = Some((updated, entries));
        self.accepted.clear();
        true
    }
}

fn parse(text: &str) -> Option<(String, Entries)> {
    static HASH: LazyLock<Regex> = LazyLock::new(|| Regex::new("^[0-9a-f]{64}$").unwrap());
    let root: Value = serde_json::from_str(text).ok()?;
    if root["schema_version"] != 1 {
        return None;
    }
    let mut entries = Entries::new();
    for (name, entry) in root["operations"].as_object()? {
        let valid = |key: &str| {
            entry[key]
                .as_str()
                .filter(|h| HASH.is_match(h))
                .map(String::from)
        };
        let known = BUNDLED.iter().any(|b| b.0 == name) && entry["status"] != "not_in_bundle";
        if let Some(hash) = valid("hash").filter(|_| known) {
            entries.insert(
                name.clone(),
                [Some(hash), valid("previous_hash")]
                    .into_iter()
                    .flatten()
                    .collect(),
            );
        }
    }
    (!entries.is_empty()).then_some((root["last_updated"].as_str()?.to_owned(), entries))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(date: &str, hash: &str) -> String {
        format!(
            r#"{{"schema_version":1,"last_updated":"{date}","operations":{{"home":{{"hash":"{hash}"}},"altro":{{"hash":"{hash}"}}}}}}"#
        )
    }

    #[test]
    fn ordine_e_aggiornamento() {
        let mut hashes = Hashes::default();
        let new = "a".repeat(64);
        assert_eq!(hashes.candidates("home").len(), 2);
        assert_eq!(hashes.candidates("fetchLibraryTracks").len(), 1);
        let old = hashes.candidates("home")[1].clone();
        hashes.accept("home", &old);
        assert_eq!(hashes.candidates("home")[0], old);
        assert!(
            !hashes.update(&list("2020-01-01T00:00:00Z", &new)),
            "più vecchio di quello di serie"
        );
        assert!(!hashes.update("{}") && !hashes.update(&list("2099-01-01T00:00:00Z", "corto")));
        assert!(hashes.update(&list("2099-01-01T00:00:00Z", &new)));
        assert!(
            !hashes.update(&list("2099-01-01T00:00:00Z", &new)),
            "uguale"
        );
        assert_eq!(hashes.candidates("home")[0], new);
        assert!(hashes.candidates("altro").is_empty());
        assert!(
            hashes.should_refresh(0)
                && !hashes.should_refresh(1000)
                && hashes.should_refresh(REFRESH_MS)
        );
    }
}
