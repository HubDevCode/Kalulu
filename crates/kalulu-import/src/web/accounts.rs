//! Le playlist private, con i cookie presi dalla pagina di accesso di ogni servizio. Per Spotify c'è `kalulu-spotify`.

use super::{Loading, Pages, Provider, Web, amazon, apple, deezer, json, list, number, text};
use crate::{Error, MAX_TRACKS, Source, Track};
use serde_json::Value;

const MAX_PLAYLISTS: usize = 500;
const LIKED: &str = "liked";

/// L'accesso a un servizio. Si tiene solo in memoria.
#[derive(Clone)]
pub enum Login {
    AppleMusic { token: String },
    Deezer { arl: String },
    Tidal { session: String, user: String },
    Amazon { cookies: String, host: String },
}

impl std::fmt::Debug for Login {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Login({})", self.provider().name())
    }
}

/// Una playlist dell'account.
#[derive(Debug, Clone, PartialEq)]
pub struct RemotePlaylist {
    pub id: String,
    /// Vuoto per i brani che piacciono.
    pub name: String,
    pub cover: Option<String>,
    pub count: Option<usize>,
    /// Sono i brani che piacciono.
    pub liked: bool,
}

fn cookie(cookies: &str, name: &str) -> Option<String> {
    let find = |c: &str| {
        let (key, value) = c.trim().split_once('=')?;
        (key == name && !value.trim().is_empty()).then(|| value.trim().to_string())
    };
    cookies.split(';').find_map(find)
}

impl Login {
    /// `None` finché tra i cookie non c'è quello dell'accesso. `host` è il sito, che Amazon ha diverso per ogni paese.
    pub fn from_cookies(provider: Provider, cookies: &str, host: &str) -> Option<Self> {
        match provider {
            Provider::AppleMusic => Some(Login::AppleMusic {
                token: cookie(cookies, "media-user-token")?,
            }),
            Provider::Deezer => Some(Login::Deezer {
                arl: cookie(cookies, "arl")?,
            }),
            Provider::Tidal => Some(Login::Tidal {
                session: cookie(cookies, "sid")?,
                user: cookie(cookies, "userId")?,
            }),
            Provider::Amazon => {
                let names = ["session-token", "session-id", "at-main", "ubid-main"];
                let signed = names.iter().any(|n| cookie(cookies, n).is_some());
                (signed && amazon::is_host(host)).then(|| Login::Amazon {
                    cookies: cookies.into(),
                    host: host.into(),
                })
            }
            Provider::Spotify | Provider::YouTube => None,
        }
    }

    pub fn provider(&self) -> Provider {
        match self {
            Login::AppleMusic { .. } => Provider::AppleMusic,
            Login::Deezer { .. } => Provider::Deezer,
            Login::Tidal { .. } => Provider::Tidal,
            Login::Amazon { .. } => Provider::Amazon,
        }
    }

    /// Le playlist dell'account; per prima quella dei brani che piacciono, dove c'è.
    pub fn playlists(&self, web: &dyn Web) -> Result<Vec<RemotePlaylist>, Error> {
        let liked = RemotePlaylist {
            id: LIKED.into(),
            name: String::new(),
            cover: None,
            count: None,
            liked: true,
        };
        let mut all = if matches!(self, Login::AppleMusic { .. }) {
            Vec::new()
        } else {
            vec![liked]
        };
        let mut add = |item: &Value, id: &str, name: &str, cover: &[&str], count: &str| {
            let Some(code) = text(item, id).or_else(|| number(item, id).map(|n| n.to_string()))
            else {
                return;
            };
            let Some(name) = text(item, name) else {
                return;
            };
            let cover = cover.iter().find_map(|c| text(item, c));
            let cover = cover.map(|c| c.replace("{w}", "300").replace("{h}", "300"));
            all.push(RemotePlaylist {
                id: code,
                name,
                cover,
                count: number(item, count),
                liked: false,
            });
        };
        match self {
            Login::AppleMusic { token } => {
                let bearer = format!("Bearer {}", apple::token(web)?);
                let headers = [
                    ("Authorization", bearer.as_str()),
                    ("Music-User-Token", token),
                    ("Origin", "https://music.apple.com"),
                ];
                let mut next = Some("/v1/me/library/playlists?limit=100".to_string());
                for _ in 0..MAX_PLAYLISTS / 100 {
                    let Some(path) = next else { break };
                    let page = json(
                        web,
                        &Pages {
                            web,
                            headers: &[],
                            origin: apple::API,
                            total: None,
                        }
                        .url(&path)?,
                        &headers,
                    )?;
                    for item in list(&page, "/data")? {
                        add(
                            item,
                            "/id",
                            "/attributes/name",
                            &["/attributes/artwork/url"],
                            "/attributes/trackCount",
                        );
                    }
                    next = text(&page, "/next");
                }
            }
            Login::Deezer { arl } => {
                let mut next = Some("/user/me/playlists".to_string());
                for _ in 0..MAX_PLAYLISTS / 25 {
                    let Some(path) = next else { break };
                    let page = json(web, &deezer_url(web, &path, arl)?, &[])?;
                    if page.get("error").is_some() {
                        return Err(Error::SignedOut);
                    }
                    for item in list(&page, "/data")? {
                        add(
                            item,
                            "/id",
                            "/title",
                            &["/picture_medium", "/picture"],
                            "/nb_tracks",
                        );
                    }
                    next = text(&page, "/next");
                }
            }
            Login::Tidal { session, user } => {
                for offset in (0..MAX_PLAYLISTS).step_by(50) {
                    let url = format!(
                        "https://api.tidal.com/v1/users/{user}/playlists?offset={offset}&limit=50"
                    );
                    let page = json(web, &url, &[("x-tidal-session-id", session)])?;
                    let items = list(&page, "/items")?;
                    if items.is_empty() {
                        break;
                    }
                    for item in items {
                        add(item, "/uuid", "/title", &[], "/numberOfTracks");
                    }
                }
            }
            Login::Amazon { cookies, host } => {
                let url = format!(
                    "https://{host}/api/library/playlists?adjustedTracks=true&maxResults=500&sortColumn=default&sortDirection=ASC"
                );
                let page = json(
                    web,
                    &url,
                    &[("Cookie", cookies), ("Accept", "application/json")],
                )?;
                for item in list(&page, "/playlists")? {
                    add(item, "/playlistId", "/title", &["/imageUrl"], "/trackCount");
                }
            }
        }
        Ok(all)
    }

    pub fn playlist(
        &self,
        web: &dyn Web,
        playlist: &RemotePlaylist,
        loading: Loading,
    ) -> Result<Source, Error> {
        let mut tracks = Vec::new();
        match self {
            Login::AppleMusic { token } => {
                let bearer = format!("Bearer {}", apple::token(web)?);
                let headers = [
                    ("Authorization", bearer.as_str()),
                    ("Music-User-Token", token),
                    ("Origin", "https://music.apple.com"),
                ];
                let pages = Pages {
                    web,
                    headers: &headers,
                    origin: apple::API,
                    total: playlist.count,
                };
                let first = format!("/v1/me/library/playlists/{}/tracks?limit=100", playlist.id);
                pages.follow(Some(first), &mut tracks, apple::track, loading)?;
            }
            Login::Deezer { arl } => {
                let path = if playlist.liked {
                    "/user/me/tracks".into()
                } else {
                    format!("/playlist/{}/tracks", playlist.id)
                };
                let mut next = Some(path);
                while let Some(path) = next {
                    let page = json(web, &deezer_url(web, &path, arl)?, &[])?;
                    if page.get("error").is_some() {
                        return Err(Error::SignedOut);
                    }
                    let before = tracks.len();
                    tracks.extend(list(&page, "/data")?.iter().filter_map(deezer::track));
                    step(&tracks, playlist, loading)?;
                    next = text(&page, "/next").filter(|_| tracks.len() > before);
                }
            }
            Login::Tidal { session, user } => {
                let path = if playlist.liked {
                    format!("users/{user}/favorites/tracks")
                } else {
                    format!("playlists/{}/tracks", playlist.id)
                };
                for offset in (0..=MAX_TRACKS).step_by(50) {
                    let url = format!("https://api.tidal.com/v1/{path}?offset={offset}&limit=50");
                    let page = json(web, &url, &[("x-tidal-session-id", session)])?;
                    let items = list(&page, "/items")?;
                    if items.is_empty() {
                        break;
                    }
                    // I preferiti stanno dentro a "item".
                    tracks.extend(
                        items
                            .iter()
                            .filter_map(|t| deezer::track(t.get("item").unwrap_or(t))),
                    );
                    step(&tracks, playlist, loading)?;
                }
            }
            Login::Amazon { cookies, host } => {
                let path = if playlist.liked {
                    "tracks?maxResults=500&sortColumn=default&sortDirection=ASC".into()
                } else {
                    format!("playlists/{}/tracks?maxResults=500", playlist.id)
                };
                let url = format!("https://{host}/api/library/{path}");
                let page = json(
                    web,
                    &url,
                    &[("Cookie", cookies), ("Accept", "application/json")],
                )?;
                let rows = list(&page, "/tracks")?;
                let track = |t: &Value| {
                    Some(Track::of(
                        text(t, "/title")?,
                        text(t, "/artist").unwrap_or_default(),
                    ))
                };
                tracks.extend(rows.iter().filter_map(track));
                let expected = playlist.count.filter(|c| *c > 0);
                let cut = expected.map_or(rows.len() >= 500, |c| tracks.len() < c);
                if cut || text(&page, "/nextToken").is_some() {
                    return Err(Error::Incomplete);
                }
                step(&tracks, playlist, loading)?;
            }
        }
        if tracks.is_empty() {
            return Err(Error::Empty);
        }
        Ok(Source {
            title: playlist.name.clone(),
            tracks,
            cover: playlist.cover.clone(),
            provider: Some(self.provider()),
            csv: None,
            origin: None,
        })
    }
}

fn step(tracks: &[Track], playlist: &RemotePlaylist, loading: Loading) -> Result<(), Error> {
    if tracks.len() > MAX_TRACKS {
        return Err(Error::TooMany);
    }
    if !loading(tracks.len(), playlist.count) {
        return Err(Error::Cancelled);
    }
    Ok(())
}

fn deezer_url(web: &dyn Web, path: &str, arl: &str) -> Result<String, Error> {
    let url = Pages {
        web,
        headers: &[],
        origin: deezer::API,
        total: None,
    }
    .url(path)?;
    let mut url = url::Url::parse(&url).map_err(|_| Error::Incomplete)?;
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .filter(|q| q.0 != "access_token")
        .map(|(k, v)| (k.into(), v.into()))
        .collect();
    url.query_pairs_mut()
        .clear()
        .extend_pairs(kept)
        .append_pair("access_token", arl);
    Ok(url.into())
}

#[cfg(test)]
mod tests {
    use super::super::tests::Fake;
    use super::*;

    #[test]
    fn cookie_di_accesso() {
        let login = |p, c| Login::from_cookies(p, c, "music.amazon.it");
        let Some(Login::AppleMusic { token }) = login(
            Provider::AppleMusic,
            "itunes=test; media-user-token=token_abc_123",
        ) else {
            panic!()
        };
        assert_eq!(token, "token_abc_123");
        assert!(login(Provider::AppleMusic, "session=xyz; token=abc").is_none());
        assert!(login(Provider::Tidal, "sid=a").is_none());
        assert!(login(Provider::Amazon, "session-id=a").is_some());
        assert!(Login::from_cookies(Provider::Amazon, "session-id=a", "example.com").is_none());
        assert_eq!(
            format!("{:?}", login(Provider::Deezer, "arl=segreto").unwrap()),
            "Login(Deezer)"
        );
    }

    #[test]
    fn playlist_dell_account() {
        let row = r#"{"title":"a","artist":{"name":"X"}}"#;
        let web = Fake::new(&[
            (
                "deezer.com/user/me/playlists",
                r#"{"data":[{"id":7,"title":"Mia","nb_tracks":1}]}"#,
            ),
            (
                "deezer.com/playlist/7/tracks",
                &format!(r#"{{"data":[{row}]}}"#),
            ),
            (
                "users/u/playlists?offset=0",
                r#"{"items":[{"uuid":"t1","title":"Tua","numberOfTracks":1}]}"#,
            ),
            ("users/u/playlists", r#"{"items":[]}"#),
            (
                "favorites/tracks?offset=0",
                &format!(r#"{{"items":[{{"item":{row}}}]}}"#),
            ),
            ("favorites/tracks", r#"{"items":[]}"#),
            (
                "api/library/playlists?",
                r#"{"playlists":[{"playlistId":"p","title":"Sua","trackCount":3}]}"#,
            ),
            (
                "api/library/playlists/p",
                r#"{"tracks":[{"title":"a","artist":"X"}]}"#,
            ),
        ]);
        let read = |login: &Login, i: usize| {
            let all = login.playlists(&web).unwrap();
            login
                .playlist(&web, &all[i], &mut |_, _| true)
                .map(|s| (s.title, s.tracks))
        };
        let one = || vec![Track::of("a", "X")];
        let deezer = Login::Deezer { arl: "k".into() };
        assert_eq!(read(&deezer, 1), Ok(("Mia".into(), one())));
        assert!(
            web.asked
                .lock()
                .unwrap()
                .iter()
                .all(|u| u.contains("access_token=k"))
        );
        let tidal = Login::Tidal {
            session: "s".into(),
            user: "u".into(),
        };
        assert_eq!(read(&tidal, 0), Ok((String::new(), one())));
        let amazon = Login::Amazon {
            cookies: "c".into(),
            host: "music.amazon.it".into(),
        };
        assert_eq!(read(&amazon, 1), Err(Error::Incomplete));
    }
}
