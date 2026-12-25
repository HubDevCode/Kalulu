//! Le richieste di NetEase Cloud Music, cifrate come le fa il programma per computer.

use crate::*;
use aes::Aes128;
use aes::cipher::{BlockEncrypt, KeyInit};
use kalulu_youtube::pages::{AlbumRef, ArtistRef};
use md5::Md5;
use serde_json::json;

const KEY: &[u8; 16] = b"e82ckenh8dichen8";
const MARK: &str = "36cd479b6b5";
const AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; WOW64) AppleWebKit/537.36 (KHTML, like Gecko) Safari/537.36 Chrome/91.0.4472.164 NeteaseMusicDesktop/3.0.18.203152";
const DEVICE: &str = "os=pc; appver=3.1.17.204416; osver=Microsoft-Windows-10-Professional-build-19045-64bit; channel=netease";
/// Quanti brani si chiedono insieme.
const BATCH: usize = 500;
const ME: Service = Service::NetEase;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

pub(crate) fn sealed(path: &str, body: &str) -> String {
    let digest = hex(&Md5::digest(format!("nobody{path}use{body}md5forencrypt"))).to_lowercase();
    let mut data = format!("{path}-{MARK}-{body}-{MARK}-{digest}").into_bytes();
    let pad = 16 - data.len() % 16;
    data.extend(std::iter::repeat_n(pad as u8, pad));
    let cipher = Aes128::new(KEY.into());
    for block in data.chunks_exact_mut(16) {
        cipher.encrypt_block(block.into());
    }
    hex(&data)
}

pub(crate) fn song(v: &Value) -> Option<Song> {
    let either = |a: &str, b: &str| if v[a].is_null() { v[b].clone() } else { v[a].clone() };
    let (id, title) = (text(&v["id"]), text(&v["name"]));
    if id.is_empty() || title.is_empty() {
        return None;
    }
    let album = either("al", "album");
    let named = either("ar", "artists");
    let artists = list(&named).iter().filter_map(|a| {
        Some(ArtistRef { name: full(text(&a["name"]))?, id: full(text(&a["id"])).map(|id| ME.id(&id)) })
    });
    Some(Song {
        id: ME.id(&id),
        title,
        artists: artists.collect(),
        thumbnail: image(&album["picUrl"]),
        album: full(text(&album["name"])).map(|name| AlbumRef { name, id: full(text(&album["id"])).map(|id| ME.id(&id)) }),
        duration: either("dt", "duration").as_u64().map(|ms| (ms / 1000) as u32).filter(|s| *s > 0),
        ..Default::default()
    })
}

fn image(v: &Value) -> Option<String> {
    let url = https(text(v));
    full(url).map(|u| if u.contains('?') { u } else { format!("{u}?param=500y500") })
}

fn songs(v: &Value) -> Vec<Song> {
    list(v).iter().filter_map(song).collect()
}

fn album(v: &Value) -> Option<Album> {
    let (id, title) = (full(text(&v["id"]))?, full(text(&v["name"]))?);
    let artists = list(&v["artists"]).iter().filter_map(|a| Some(ArtistRef { name: full(text(&a["name"]))?, id: full(text(&a["id"])).map(|id| ME.id(&id)) }));
    Some(Album {
        id: ME.id(&id),
        title,
        thumbnail: image(&v["picUrl"]),
        artists: artists.collect(),
        year: v["publishTime"].as_i64().and_then(year),
        song_count: v["size"].as_u64().map(|n| n as u32).filter(|n| *n > 0),
        ..Default::default()
    })
}

/// L'anno di una data in millisecondi.
pub(crate) fn year(ms: i64) -> Option<String> {
    (ms > 0).then(|| (1970 + (ms as f64 / 31_556_952_000.0) as i64).to_string())
}

fn list_item(v: &Value) -> Option<Item> {
    let picture = ["coverImgUrl", "picUrl"].iter().find_map(|k| image(&v[*k])).unwrap_or_default();
    playlist(ME, text(&v["id"]), text(&v["name"]), picture, v["trackCount"].as_u64(), text(&v["creator"]["nickname"]))
}

impl China {
    pub(crate) fn netease(&self, path: &str, body: Value) -> Result<Value> {
        let cookie = self.account(ME).map(|a| a.cookie).unwrap_or_default();
        self.steady(&format!("{path}{body}"), || self.netease_as(path, body.clone(), &cookie))
    }

    fn netease_as(&self, path: &str, mut body: Value, cookie: &str) -> Result<Value> {
        body["e_r"] = false.into();
        body["header"] = "{}".into();
        // Del cookie si manda solo ciò che prova l'accesso.
        let mine = ["MUSIC_U", "__csrf"].iter().filter_map(|n| Some(format!("{n}={}; ", cookie_value(cookie, n)?)));
        // Senza il codice del dispositivo certe pagine vengono rifiutate come "rete a rischio".
        let cookie = format!("{}{DEVICE}; deviceId={}", mine.collect::<String>(), self.0.device);
        let url = format!("https://interface.music.163.com/eapi/{}", path.trim_start_matches("/api/"));
        let reply = self.0.agent.post(&url).header("User-Agent", AGENT).header("Cookie", &cookie).send_form([("params", sealed(path, &body.to_string()))]);
        let reply: Value = reply?.body_mut().with_config().limit(32 << 20).read_json()?;
        match reply["code"].as_i64() {
            Some(200) | None => Ok(reply),
            Some(-460 | -462 | -447) => Err(Error::Busy),
            Some(301) => Err(Error::SignedOut),
            Some(code) => Err(Error::Refused(full(text(&reply["message"])).unwrap_or_else(|| format!("NetEase: {code}")))),
        }
    }

    pub(crate) fn netease_who(&self, cookie: &str) -> Result<Account> {
        // Va bene anche il valore da solo.
        let cookie = if cookie.contains("MUSIC_U=") { cookie.to_owned() } else { format!("MUSIC_U={}", cookie.trim()) };
        let who = self.netease_as("/api/w/nuser/account/get", json!({}), &cookie)?;
        let profile = &who["profile"];
        let id = text(&profile["userId"]);
        if id.is_empty() {
            return Err(Error::SignedOut);
        }
        let name = full(text(&profile["nickname"])).unwrap_or_else(|| id.clone());
        Ok(Account { cookie, id, name, photo: image(&profile["avatarUrl"]) })
    }

    pub(crate) fn netease_search(&self, text: &str, kind: Kind, limit: usize) -> Result<Vec<Item>> {
        let number = match kind {
            Kind::Songs => 1,
            Kind::Albums => 10,
            Kind::Artists => 100,
            Kind::Playlists => 1000,
        };
        let found = self.netease("/api/cloudsearch/pc", json!({ "s": text, "type": number, "limit": limit, "offset": 0, "total": true }))?;
        let found = &found["result"];
        Ok(match kind {
            Kind::Songs => songs(&found["songs"]).into_iter().map(Item::Song).collect(),
            Kind::Albums => list(&found["albums"]).iter().filter_map(album).map(Item::Album).collect(),
            Kind::Artists => list(&found["artists"])
                .iter()
                .filter_map(|a| artist_item(ME, crate::text(&a["id"]), crate::text(&a["name"]), image(&a["img1v1Url"]).unwrap_or_default()))
                .collect(),
            Kind::Playlists => list(&found["playlists"]).iter().filter_map(list_item).collect(),
        })
    }

    pub(crate) fn netease_suggestions(&self, text: &str) -> Result<Vec<String>> {
        let found = self.netease("/api/search/suggest/keyword", json!({ "s": text, "limit": 8 }))?;
        Ok(list(&found["result"]["allMatch"]).iter().filter_map(|m| full(crate::text(&m["keyword"]))).collect())
    }

    pub(crate) fn netease_album(&self, id: &str) -> Result<Page> {
        let page = self.netease(&format!("/api/v1/album/{id}"), json!({}))?;
        let info = album(&page["album"]);
        let mut songs = songs(&page["songs"]);
        for song in &mut songs {
            song.thumbnail = song.thumbnail.take().or_else(|| info.as_ref()?.thumbnail.clone());
        }
        Ok(Page { item: info.map(Item::Album), songs, ..Default::default() })
    }

    pub(crate) fn netease_artist(&self, id: &str) -> Result<Page> {
        let (top, albums) = std::thread::scope(|s| {
            let albums = s.spawn(|| self.netease(&format!("/api/artist/albums/{id}"), json!({ "limit": 50, "offset": 0, "total": true })));
            let top = self.netease("/api/v2/artist/songs", json!({ "id": id, "limit": 100, "offset": 0, "order": "hot" }));
            (top, albums.join().unwrap_or(Err(Error::Network)))
        });
        let (top, albums) = (top?, albums.unwrap_or_default());
        let who = &albums["artist"];
        let item = artist_item(ME, id.into(), text(&who["name"]), image(&who["picUrl"]).unwrap_or_default());
        Ok(Page { item, songs: self.netease_covers(songs(&top["songs"])), albums: list(&albums["hotAlbums"]).iter().filter_map(album).collect() })
    }

    /// Qualche elenco arriva senza copertine: si chiedono a parte.
    fn netease_covers(&self, songs: Vec<Song>) -> Vec<Song> {
        if songs.iter().all(|s| s.thumbnail.is_some()) {
            return songs;
        }
        let ids: Vec<String> = songs.iter().filter_map(|s| Some(Service::of(&s.id)?.1.into())).collect();
        self.netease_songs(&ids).ok().filter(|full| full.len() == songs.len()).unwrap_or(songs)
    }

    fn netease_songs(&self, ids: &[String]) -> Result<Vec<Song>> {
        let mut all = Vec::with_capacity(ids.len());
        for some in ids.chunks(BATCH) {
            let wanted: Vec<Value> = some.iter().map(|id| json!({ "id": id })).collect();
            all.extend(songs(&self.netease("/api/v3/song/detail", json!({ "c": Value::from(wanted).to_string() }))?["songs"]));
        }
        Ok(all)
    }

    pub(crate) fn netease_playlist(&self, id: &str) -> Result<Page> {
        // I consigli del giorno non hanno un codice: sono una lista di chi è entrato.
        if id == DAILY {
            return Ok(Page { songs: self.netease_daily_songs()?, ..Default::default() });
        }
        let page = self.netease("/api/v6/playlist/detail", json!({ "id": id, "n": 1, "s": 0 }))?;
        let info = &page["playlist"];
        let ids: Vec<String> = list(&info["trackIds"]).iter().map(|t| text(&t["id"])).filter(|t| !t.is_empty()).collect();
        let songs = if ids.is_empty() { songs(&info["tracks"]) } else { self.netease_songs(&ids)? };
        Ok(Page { item: list_item(info), songs, ..Default::default() })
    }

    pub(crate) fn netease_words(&self, id: &str) -> Result<Words> {
        let found = self.netease("/api/song/lyric", json!({ "id": id, "lv": 1, "tv": 1, "yv": 1 }))?;
        Ok(Words { lines: text(&found["lrc"]["lyric"]), timed: text(&found["yrc"]["lyric"]), translated: text(&found["tlyric"]["lyric"]) })
    }

    pub(crate) fn netease_recommended(&self) -> Result<Vec<Item>> {
        let found = self.netease("/api/personalized/playlist", json!({ "limit": 30, "total": true, "n": 1000 }))?;
        Ok(list(&found["result"]).iter().filter_map(list_item).collect())
    }

    pub(crate) fn netease_charts(&self) -> Result<Vec<Item>> {
        let found = self.netease("/api/toplist", json!({}))?;
        Ok(list(&found["list"]).iter().filter_map(list_item).take(30).collect())
    }

    pub(crate) fn netease_mine(&self) -> Result<Vec<Item>> {
        let id = self.account(ME).ok_or(Error::SignedOut)?.id;
        let found = self.netease("/api/user/playlist", json!({ "uid": id, "limit": 1000, "offset": 0, "includeVideo": false }))?;
        Ok(list(&found["playlist"]).iter().filter_map(list_item).collect())
    }

    fn netease_daily_songs(&self) -> Result<Vec<Song>> {
        let found = self.netease("/api/v3/discovery/recommend/songs", json!({}))?;
        Ok(songs(&found["data"]["dailySongs"]))
    }

    pub(crate) fn netease_daily(&self) -> Result<Vec<Item>> {
        Ok(self.netease_daily_songs()?.into_iter().map(Item::Song).collect())
    }

    pub(crate) fn netease_similar(&self, id: &str) -> Result<Vec<Song>> {
        let found = self.netease("/api/v1/discovery/simiSong", json!({ "songid": id, "limit": 50, "offset": 0 }))?;
        Ok(songs(&found["songs"]))
    }

    /// L'indirizzo del brano intero, se l'account può ascoltarlo; mai l'assaggio di chi non può.
    pub(crate) fn netease_address(&self, id: &str, level: &str) -> Result<Option<String>> {
        let found = self.netease("/api/song/enhance/player/url/v1", json!({ "ids": json!([id]).to_string(), "level": level, "encodeType": "aac" }))?;
        let one = &found["data"][0];
        Ok(full(text(&one["url"])).filter(|_| one["code"] == 200 && one["freeTrialInfo"].is_null()))
    }
}

const DAILY: &str = "daily";
