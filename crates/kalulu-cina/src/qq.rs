//! Le richieste di QQ Music, firmate come le fa il programma per computer.

use crate::*;
use base64::{Engine, prelude::BASE64_STANDARD};
use kalulu_youtube::pages::{AlbumRef, ArtistRef};
use serde_json::json;
use sha1::{Digest, Sha1};
use std::hash::{BuildHasher, Hasher, RandomState};

const AGENT: &str = "Mozilla/5.0 (compatible; MSIE 9.0; Windows NT 6.1; WOW64; Trident/5.0)";
const ME: Service = Service::Qq;
/// Le classifiche hanno un codice loro.
const CHART: &str = "top";
const PAGE: usize = 500;
/// Oltre non si legge: nessuna playlist è così lunga.
const PAGES: usize = 20;

fn random() -> u64 {
    RandomState::new().build_hasher().finish()
}

pub(crate) fn guid() -> String {
    format!("{:016X}{:016X}", random(), random())
}

pub(crate) fn sign(body: &str) -> String {
    const FIRST: [usize; 7] = [23, 14, 6, 36, 16, 7, 19];
    const LAST: [usize; 8] = [16, 1, 32, 12, 19, 27, 8, 5];
    const MIX: [u8; 20] = [89, 39, 179, 150, 218, 82, 58, 252, 177, 52, 186, 123, 120, 64, 242, 133, 143, 161, 121, 179];
    let hash = Sha1::digest(body);
    let letters: Vec<char> = hash.iter().flat_map(|b| format!("{b:02X}").chars().collect::<Vec<_>>()).collect();
    let pick = |places: &[usize]| places.iter().map(|i| letters[*i]).collect::<String>();
    let mixed: Vec<u8> = hash.iter().zip(MIX).map(|(a, b)| a ^ b).collect();
    let middle = BASE64_STANDARD.encode(mixed).replace(['/', '\\', '+', '='], "");
    format!("zzc{}{middle}{}", pick(&FIRST), pick(&LAST)).to_lowercase()
}

fn key(cookie: &str) -> Option<&str> {
    ["qm_keyst", "qqmusic_key"].iter().find_map(|n| cookie_value(cookie, n))
}

/// Il numero di chi è entrato, con QQ o con WeChat.
fn number(cookie: &str) -> Option<String> {
    let raw = ["uin", "wxuin", "qqmusic_uin", "p_uin"].iter().find_map(|n| cookie_value(cookie, n))?;
    full(raw.trim_start_matches(|c: char| !c.is_ascii_digit()).trim_start_matches('0').into())
}

fn hash33(key: &str) -> u64 {
    key.chars().fold(5381u64, |h, c| h.wrapping_mul(33).wrapping_add(c as u64)) & 0x7fff_ffff
}

fn cover(kind: &str, mid: &str) -> String {
    if mid.is_empty() { String::new() } else { format!("https://y.gtimg.cn/music/photo_new/{kind}R500x500M000{mid}.jpg") }
}

pub(crate) fn song(v: &Value) -> Option<Song> {
    // In certi elenchi il brano sta dentro a un'altra scheda.
    let v = ["songInfo", "track"].iter().map(|k| &v[*k]).find(|v| v.is_object()).unwrap_or(v);
    let id = full(text(&v["mid"]))?;
    let title = full(text(&v["title"])).or_else(|| full(text(&v["name"])))?;
    let artists = list(&v["singer"]).iter().filter_map(|a| Some(ArtistRef { name: full(text(&a["name"]))?, id: full(text(&a["mid"])).map(|id| ME.id(&id)) }));
    let artists: Vec<_> = artists.collect();
    let album = text(&v["album"]["mid"]);
    let picture = full(cover("T002", &album)).or_else(|| full(cover("T001", &text(&v["singer"][0]["mid"]))));
    Some(Song {
        id: ME.id(&id),
        title,
        artists,
        thumbnail: picture,
        album: full(text(&v["album"]["name"])).map(|name| AlbumRef { name, id: full(album).map(|id| ME.id(&id)) }),
        duration: v["interval"].as_u64().map(|s| s as u32).filter(|s| *s > 0),
        ..Default::default()
    })
}

fn songs(v: &Value) -> Vec<Song> {
    list(v).iter().filter_map(song).collect()
}

fn album(v: &Value) -> Option<Album> {
    let id = full(text(&v["albumMID"])).or_else(|| full(text(&v["albumMid"])))?;
    let named = list(&v["singer_list"]).iter().filter_map(|a| Some(ArtistRef { name: full(text(&a["name"]))?, id: full(text(&a["mid"])).map(|id| ME.id(&id)) }));
    let mut artists: Vec<_> = named.collect();
    if artists.is_empty() {
        artists.extend(full(text(&v["singerName"])).map(|name| ArtistRef { name, id: None }));
    }
    let date = full(text(&v["publicTime"])).or_else(|| full(text(&v["publishDate"])));
    Some(Album {
        title: full(text(&v["albumName"]))?,
        thumbnail: full(cover("T002", &id)),
        id: ME.id(&id),
        artists,
        year: date.and_then(|d| d.get(..4).map(Into::into)),
        song_count: v["song_count"].as_u64().map(|n| n as u32).filter(|n| *n > 0),
        ..Default::default()
    })
}

impl China {
    pub(crate) fn qq(&self, module: &str, method: &str, param: Value) -> Result<Value> {
        let cookie = self.account(ME).map(|a| a.cookie).unwrap_or_default();
        self.steady(&format!("{method}{param}"), || self.qq_as(module, method, param.clone(), &cookie))
    }

    fn qq_as(&self, module: &str, method: &str, param: Value, cookie: &str) -> Result<Value> {
        let mut common = json!({ "ct": 19, "cv": 2201, "chid": "0", "guid": self.0.guid });
        let mut proof = String::new();
        if let (Some(uin), Some(key)) = (number(cookie), key(cookie)) {
            let kind = if key.starts_with("W_X") { 1 } else { 2 };
            common["uin"] = uin.as_str().into();
            common["qq"] = uin.as_str().into();
            common["authst"] = key.into();
            common["g_tk"] = hash33(key).into();
            common["tmeLoginType"] = kind.into();
            proof = format!("uin={uin}; qqmusic_key={key}; qm_keyst={key}; tmeLoginType={kind}");
        }
        let body = json!({ "comm": common, "result": { "module": module, "method": method, "param": param } }).to_string();
        let mut request = self.0.agent.post("https://u.y.qq.com/cgi-bin/musics.fcg").query("sign", sign(&body)).header("User-Agent", AGENT).content_type("application/json");
        if !proof.is_empty() {
            request = request.header("Cookie", &proof);
        }
        let mut reply: Value = request.send(body)?.body_mut().with_config().limit(32 << 20).read_json()?;
        match reply["result"]["code"].as_i64() {
            Some(0) => Ok(reply["result"]["data"].take()),
            Some(1000 | 104_400 | 104_401) => Err(Error::SignedOut),
            Some(2001) => Err(Error::Busy),
            code => Err(Error::Refused(format!("QQ Music: {}", code.or(reply["code"].as_i64()).unwrap_or(-1)))),
        }
    }

    pub(crate) fn qq_who(&self, cookie: &str) -> Result<Account> {
        let (Some(id), Some(_)) = (number(cookie), key(cookie)) else { return Err(Error::SignedOut) };
        // Le playlist si vedono anche senza accesso: questa risponde solo a chi è entrato davvero.
        self.qq_as("music.UserInfo.userInfoServer", "GetLoginUserInfo", json!({}), cookie)?;
        let home = self.qq_as("music.UnifiedHomepage.UnifiedHomepageSrv", "GetHomepageHeader", json!({ "uin": id, "IsQueryTabDetail": 1 }), cookie).unwrap_or_default();
        let info = &home["Info"]["BaseInfo"];
        let name = full(text(&info["Name"])).unwrap_or_else(|| id.clone());
        Ok(Account { cookie: cookie.into(), id, name, photo: full(https(text(&info["Avatar"]))) })
    }

    pub(crate) fn qq_search(&self, text: &str, kind: Kind, limit: usize) -> Result<Vec<Item>> {
        let number = match kind {
            Kind::Songs => 0,
            Kind::Artists => 1,
            Kind::Albums => 2,
            Kind::Playlists => 3,
        };
        // Con più di 40 artisti per volta risponde che non ce n'è nessuno.
        let limit = limit.min(30);
        let param = json!({ "grp": 0, "num_per_page": limit, "page_num": 1, "query": text, "search_type": number, "searchid": random().to_string() });
        let found = self.qq("music.search.SearchCgiService", "DoSearchForQQMusicDesktop", param);
        if kind == Kind::Songs && !found.as_ref().is_ok_and(|f| !list(&f["body"]["song"]["list"]).is_empty()) {
            // La ricerca del sito è un'altra strada: se non va neanche lei vale la prima risposta.
            if let Ok(songs) = self.qq_site_search(text, limit)
                && !songs.is_empty()
            {
                return Ok(songs.into_iter().map(Item::Song).collect());
            }
        }
        let found = &found?["body"];
        let t = crate::text;
        Ok(match kind {
            Kind::Songs => songs(&found["song"]["list"]).into_iter().map(Item::Song).collect(),
            Kind::Albums => list(&found["album"]["list"]).iter().filter_map(album).map(Item::Album).collect(),
            Kind::Artists => {
                let all = list(&found["singer"]["list"]).iter();
                all.filter_map(|a| artist_item(ME, t(&a["singerMID"]), t(&a["singerName"]), cover("T001", &t(&a["singerMID"])))).collect()
            }
            Kind::Playlists => {
                let all = list(&found["songlist"]["list"]).iter();
                all.filter_map(|p| playlist(ME, t(&p["dissid"]), t(&p["dissname"]), t(&p["imgurl"]), p["song_count"].as_u64(), t(&p["creator"]["name"]))).collect()
            }
        })
    }

    pub(crate) fn qq_site_search(&self, text: &str, limit: usize) -> Result<Vec<Song>> {
        let request = self.0.agent.get("https://c.y.qq.com/soso/fcgi-bin/client_search_cp").query_pairs([("format", "json"), ("p", "1"), ("cr", "1"), ("new_json", "1")]);
        let request = request.query("n", limit.to_string()).query("w", text).header("User-Agent", AGENT).header("Referer", "https://y.qq.com/");
        let reply: Value = request.call()?.body_mut().read_json()?;
        Ok(songs(&reply["data"]["song"]["list"]))
    }

    pub(crate) fn qq_suggestions(&self, text: &str) -> Result<Vec<String>> {
        let param = json!({ "num_per_page": 8, "page_idx": 0, "query": text, "search_id": random().to_string() });
        let found = self.qq("music.smartboxCgi.SmartBoxCgi", "GetSmartBoxResult", param)?;
        Ok(list(&found["items"]).iter().filter_map(|i| full(crate::text(&i["hint"]))).take(8).collect())
    }

    pub(crate) fn qq_album(&self, id: &str) -> Result<Page> {
        let (info, songs_of) = std::thread::scope(|s| {
            let info = s.spawn(|| self.qq("music.musichallAlbum.AlbumInfoServer", "GetAlbumDetail", json!({ "albumMid": id })));
            let songs = self.qq("music.musichallAlbum.AlbumSongList", "GetAlbumSongList", json!({ "albumMid": id, "begin": 0, "num": 1000, "order": 2 }));
            (info.join().unwrap_or(Err(Error::Network)), songs)
        });
        let songs = songs(&songs_of?["songList"]);
        let info = info.unwrap_or_default();
        let mut item = album(&info["basicInfo"]);
        if let Some(item) = &mut item {
            let singers = list(&info["singer"]["singerList"]).iter();
            item.artists = singers.filter_map(|a| Some(ArtistRef { name: full(text(&a["name"]))?, id: full(text(&a["mid"])).map(|id| ME.id(&id)) })).collect();
            item.song_count = Some(songs.len() as u32);
        }
        Ok(Page { item: item.map(Item::Album), songs, ..Default::default() })
    }

    pub(crate) fn qq_artist(&self, id: &str) -> Result<Page> {
        let (top, albums, who) = std::thread::scope(|s| {
            let albums = s.spawn(|| self.qq("music.musichallAlbum.AlbumListServer", "GetAlbumList", json!({ "singerMid": id, "begin": 0, "num": 50, "order": 0 })));
            let who = s.spawn(|| self.qq("music.musichallSinger.SingerInfoInter", "GetSingerDetail", json!({ "singer_mids": [id], "pic": 0, "group_singer": 0, "wiki_singer": 0, "ex_singer": 1 })));
            let top = self.qq("music.musichallSong.SongListInter", "GetSingerSongList", json!({ "singerMid": id, "begin": 0, "num": 100, "order": 1 }));
            (top, albums.join().unwrap_or(Err(Error::Network)), who.join().unwrap_or(Err(Error::Network)))
        });
        let (top, albums, who) = (top?, albums.unwrap_or_default(), who.unwrap_or_default());
        let name = text(&who["singer_list"][0]["basic_info"]["name"]);
        Ok(Page {
            item: artist_item(ME, id.into(), name, cover("T001", id)),
            songs: songs(&top["songList"]),
            albums: list(&albums["albumList"]).iter().filter_map(album).collect(),
        })
    }

    pub(crate) fn qq_playlist(&self, id: &str) -> Result<Page> {
        if let Some(chart) = id.strip_prefix(CHART) {
            return self.qq_chart(chart);
        }
        let number: u64 = id.parse().map_err(|_| missing())?;
        let (mut all, mut item, mut from) = (Vec::new(), None, 0);
        for _ in 0..PAGES {
            let param = json!({ "disstid": number, "userinfo": 1, "tag": 0, "is_pc": 1, "guid": self.0.guid, "song_begin": from, "song_num": PAGE });
            let page = self.qq("music.srfDissInfo.aiDissInfo", "uniform_get_Dissinfo", param)?;
            let info = &page["dirinfo"];
            let count = info["songnum"].as_u64().unwrap_or(0);
            item = item.or_else(|| playlist(ME, id.into(), text(&info["title"]), text(&info["picurl"]), Some(count), text(&info["host_nick"])));
            let read = list(&page["songlist"]).len();
            all.extend(songs(&page["songlist"]));
            from += read;
            if read == 0 || from as u64 >= count {
                break;
            }
        }
        Ok(Page { item, songs: all, ..Default::default() })
    }

    fn qq_chart(&self, id: &str) -> Result<Page> {
        let number: u64 = id.parse().map_err(|_| missing())?;
        let page = self.qq("music.musicToplist.Toplist", "GetDetail", json!({ "topid": number, "num": 300, "offset": 0 }))?;
        let info = &page["data"];
        let item = playlist(ME, format!("{CHART}{id}"), text(&info["title"]), text(&info["frontPicUrl"]), info["totalNum"].as_u64(), String::new());
        Ok(Page { item, songs: songs(&page["songInfoList"]), ..Default::default() })
    }

    pub(crate) fn qq_words(&self, id: &str) -> Result<Words> {
        let found = self.qq("music.musichallSong.PlayLyricInfo", "GetPlayLyricInfo", json!({ "crypt": 0, "roma": 0, "songMID": id, "trans": 1, "type": 0 }))?;
        let read = |v: &Value| BASE64_STANDARD.decode(text(v)).ok().and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
        Ok(Words { lines: read(&found["lyric"]), translated: read(&found["trans"]), ..Default::default() })
    }

    pub(crate) fn qq_recommended(&self) -> Result<Vec<Item>> {
        let found = self.qq("music.playlist.PlaylistSquare", "GetRecommendFeed", json!({ "From": 0, "Size": 30 }))?;
        let all = list(&found["List"]).iter().map(|p| &p["Playlist"]["basic"]);
        let picture = |p: &Value| ["medium_url", "default_url", "small_url", "big_url"].iter().find_map(|k| full(text(&p["cover"][*k]))).unwrap_or_default();
        Ok(all.filter_map(|p| playlist(ME, text(&p["tid"]), text(&p["title"]), picture(p), p["song_cnt"].as_u64(), text(&p["creator"]["nick"]))).collect())
    }

    pub(crate) fn qq_charts(&self) -> Result<Vec<Item>> {
        let found = self.qq("music.musicToplist.Toplist", "GetAll", json!({}))?;
        let all = list(&found["group"]).iter().flat_map(|g| list(&g["toplist"]));
        // Quella dei videoclip non ha brani.
        let all = all.filter(|t| t["topId"] != 201);
        Ok(all.filter_map(|t| playlist(ME, format!("{CHART}{}", text(&t["topId"])), text(&t["title"]), text(&t["frontPicUrl"]), t["totalNum"].as_u64(), String::new())).collect())
    }

    pub(crate) fn qq_mine(&self) -> Result<Vec<Item>> {
        let id = self.account(ME).ok_or(Error::SignedOut)?.id;
        let found = self.qq("music.musicasset.PlaylistBaseRead", "GetPlaylistByUin", json!({ "uin": id }))?;
        let t = |p: &Value, a: &str, b: &str| full(text(&p[a])).unwrap_or_else(|| text(&p[b]));
        let all = list(&found["v_playlist"]).iter();
        Ok(all.filter_map(|p| playlist(ME, text(&p["tid"]), t(p, "dirName", "dirname"), t(p, "picUrl", "bigpicUrl"), p["songNum"].as_u64(), String::new())).collect())
    }

    pub(crate) fn qq_similar(&self, id: &str) -> Result<Vec<Song>> {
        let one = self.qq("music.trackInfo.UniformRuleCtrl", "CgiGetTrackInfo", json!({ "types": [0], "modify_stamp": [0], "ctx": 0, "client": 1, "mids": [id] }))?;
        let number = one["tracks"][0]["id"].as_u64().ok_or_else(missing)?;
        let found = self.qq("music.recommend.TrackRelationServer", "GetSimilarSongs", json!({ "songid": number }))?;
        Ok(songs(&found["vecSong"]))
    }

    /// L'indirizzo del primo file che l'account può ascoltare, dal migliore. L'assaggio non si chiede.
    pub(crate) fn qq_address(&self, id: &str, files: &[(&str, &str)]) -> Result<Option<String>> {
        let names: Vec<String> = files.iter().map(|(kind, end)| format!("{kind}{id}{id}.{end}")).collect();
        let uin = self.account(ME).map(|a| a.id).unwrap_or_default();
        let param = json!({ "uin": uin, "filename": names, "guid": self.0.guid, "songmid": vec![id; names.len()], "songtype": vec![0; names.len()], "ctx": 0 });
        let found = self.qq("music.vkey.GetVkey", "UrlGetVkey", param)?;
        let server = list(&found["sip"]).iter().map(text).find(|s| s.starts_with("http")).unwrap_or_else(|| "https://isure.stream.qqmusic.qq.com/".into());
        // Rispondono nell'ordine in cui si chiede.
        let first = list(&found["midurlinfo"]).iter().filter(|i| i["result"].as_i64().unwrap_or(0) == 0).find_map(|i| full(text(&i["purl"])));
        Ok(first.map(|path| format!("{server}{path}")))
    }
}
