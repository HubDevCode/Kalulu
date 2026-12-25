use super::*;
use kalulu_spotify::matching;
use kalulu_youtube::pages::ArtistRef;
use kalulu_youtube::{AudioQuality, Locale};
use serde_json::json;

fn song(title: &str, artist: &str, seconds: u32) -> Song {
    Song {
        id: title.into(),
        title: title.into(),
        artists: vec![ArtistRef { name: artist.into(), id: None }],
        duration: Some(seconds),
        ..Default::default()
    }
}

fn matches(ours: &Song, theirs: &Song) -> bool {
    let query = twin::query(ours);
    matching::best(&query, vec![twin::alike(&query, theirs)]).is_some()
}

#[test]
fn requests_are_sealed_like_the_original() {
    // Valori della libreria originale e di un'implementazione a parte in Python.
    assert_eq!(qq::sign(r#"{"foo":"bar","num":1}"#), "zzcf3ea51dcp3xdwnxisjgufsk0znclehf2t85bc1d3d4");
    let sealed = netease::sealed("/api/toplist", "{}");
    assert!(sealed.len() % 32 == 0 && sealed.bytes().all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b)));
    let guid = qq::guid();
    assert!(guid.len() == 32 && guid != qq::guid());
}

#[test]
fn a_code_says_where_it_comes_from() {
    assert_eq!(Service::of("netease_186016"), Some((Service::NetEase, "186016")));
    assert_eq!(Service::of("qqmusic_top26"), Some((Service::Qq, "top26")));
    assert_eq!(Service::of("dQw4w9WgXcQ"), None);
    for service in Service::ALL {
        assert!(elsewhere::is_unknown(&service.id("1")) && elsewhere::is_chinese(&service.id("1")));
    }
    assert!(elsewhere::song_page("local_1").is_none());
    assert_eq!(elsewhere::song_page("netease_5").unwrap(), "https://music.163.com/song?id=5");
}

#[test]
fn songs_are_read_in_every_shape() {
    let short = json!({ "id": 1, "name": "晴天", "ar": [{ "id": 6452, "name": "周杰伦" }], "al": { "id": 2, "name": "叶惠美", "picUrl": "http://p.net/a.jpg" }, "dt": 269_000 });
    let long = json!({ "id": 1, "name": "晴天", "artists": [{ "id": 6452, "name": "周杰伦" }], "album": { "id": 2, "name": "叶惠美", "picUrl": "http://p.net/a.jpg" }, "duration": 269_000 });
    let one = netease::song(&short).unwrap();
    assert_eq!(one, netease::song(&long).unwrap());
    assert_eq!((one.duration, one.thumbnail.as_deref()), (Some(269), Some("https://p.net/a.jpg?param=500y500")));
    assert_eq!(one.album.unwrap().id.unwrap(), "netease_2");
    // I brani tolti dal catalogo restano senza nome.
    assert!(netease::song(&json!({ "id": 3, "name": null })).is_none());

    let inner = json!({ "mid": "m", "title": "晴天", "singer": [{ "mid": "s", "name": "周杰伦" }], "album": { "mid": "a", "name": "叶惠美" }, "interval": 269 });
    let two = qq::song(&json!({ "songInfo": inner })).unwrap();
    assert_eq!(Some(&two), qq::song(&json!({ "track": inner })).as_ref());
    assert_eq!((two.id.as_str(), two.artists[0].id.as_deref()), ("qqmusic_m", Some("qqmusic_s")));
}

#[test]
fn cookies_are_read_by_name() {
    let cookie = "a=1; MUSIC_U=xyz; uin=o0123";
    assert_eq!(cookie_value(cookie, "MUSIC_U"), Some("xyz"));
    assert_eq!(cookie_value(cookie, "MUSIC"), None);
    assert_eq!(cookie_value("MUSIC_U=;", "MUSIC_U"), None);
}

#[test]
fn small_things() {
    assert_eq!(audio::whole("bytes 0-1/5234"), Some(5234));
    assert_eq!(audio::whole("bytes 0-1/*"), None);
    assert_eq!(audio::mime("https://a.b/c.flac?x=1.mp3", ""), "audio/flac");
    assert_eq!(audio::mime("https://a.b/c", "audio/mp4; q=1"), "audio/mp4");
    assert_eq!(netease::year(1_059_580_800_000).as_deref(), Some("2003"));
    assert_eq!(netease::year(0), None);
}

#[test]
fn the_same_song_written_in_other_ways() {
    let ours = song("发如雪", "周杰伦", 299);
    assert!(matches(&ours, &song("髮如雪", "周杰倫", 299)));
    assert!(matches(&ours, &song("发如雪", "Jay Chou", 300)));
    assert!(matches(&ours, &song("髮如雪 Hair Like Snow", "Jay Chou", 299)));
    assert!(matches(&song("光年之外", "G.E.M.邓紫棋", 235), &song("光年之外 (Light Years Away)", "G.E.M.", 236)));
}

#[test]
fn another_song_stays_out() {
    let ours = song("发如雪", "周杰伦", 299);
    // Una cover con lo stesso titolo, un nome latino con un'altra durata, un altro brano.
    assert!(!matches(&ours, &song("髮如雪", "王力宏", 299)));
    assert!(!matches(&ours, &song("髮如雪", "Somebody", 250)));
    assert!(!matches(&ours, &song("晴天", "周杰倫", 299)));
    assert_eq!(twin::untranslated("晴天 (Live)", "晴天"), "晴天 (Live)");
    assert_eq!(twin::untranslated("Faded", "Faded"), "Faded");
}

#[test]
fn a_verse_in_brackets_can_go() {
    assert_eq!(twin::bare("甲乙丙丁 (你我怎么两清)").as_deref(), Some("甲乙丙丁"));
    for kept in ["晴天", "晴天 (Live)", "过渡期 (Piano)", "风吹过 (烟嗓版)", "（只有括号）"] {
        assert_eq!(twin::bare(kept), None, "{kept}");
    }
}

/// Quando il servizio non risponde vale l'ultima copia; per le ricerche no.
#[test]
fn a_copy_stands_in_for_a_silent_service() {
    let (china, _folder) = real();
    let good = china.steady("/api/toplist{}", || Ok(json!({ "list": [1] })));
    assert_eq!(good, china.steady("/api/toplist{}", || Err(Error::Refused("rotto".into()))));
    assert!(china.steady("/api/toplist{}", || Err(Error::SignedOut)).is_err());
    china.steady("/api/cloudsearch/pc{}", || Ok(json!({}))).unwrap();
    assert!(china.steady("/api/cloudsearch/pc{}", || Err(Error::Refused("rotto".into()))).is_err());
    let tries = std::cell::Cell::new(0);
    let late = china.steady("altro", || {
        tries.set(tries.get() + 1);
        if tries.get() < 3 { Err(Error::Busy) } else { Ok(json!(1)) }
    });
    assert_eq!((late, tries.get()), (Ok(json!(1)), 3));
}

fn real() -> (China, tempfile::TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let data = Data::open(&folder.path().join("prova.db")).unwrap();
    (China::new(YouTube::new(Locale::system(), None), data), folder)
}

/// `cargo test -p kalulu-cina -- --ignored --nocapture catalogo`
#[test]
#[ignore = "usa la rete"]
fn catalogo_dal_vivo() {
    let (china, _folder) = real();
    std::thread::scope(|s| {
        for service in Service::ALL {
            let china = &china;
            s.spawn(move || {
                let name = service.name();
                for kind in [Kind::Songs, Kind::Albums, Kind::Artists, Kind::Playlists] {
                    let found = china.search(service, "周杰伦", kind, 10).unwrap();
                    assert!(found.len() > 3, "{name} {kind:?}");
                    let page = match &found[0] {
                        Item::Album(a) => china.album(&a.id).unwrap(),
                        Item::Artist(a) => china.artist(&a.id).unwrap(),
                        Item::Playlist(p) => china.playlist(&p.id).unwrap(),
                        _ => continue,
                    };
                    println!("{name} {kind:?}: {} → {} brani, {} album", found[0].title(), page.songs.len(), page.albums.len());
                    assert!(!page.songs.is_empty() && page.item.is_some());
                    assert!(page.songs.iter().all(|s| s.thumbnail.is_some() && !s.artists.is_empty()));
                    assert!(kind != Kind::Artists || page.albums.len() > 5);
                }
                assert!(china.search(service, "周杰伦", Kind::Artists, 50).unwrap().len() > 3, "{name}");
                assert!(!china.suggestions(service, "周杰").unwrap().is_empty());
                let rows = china.home(service).unwrap();
                assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), [Row::Recommended, Row::Charts]);
                for (row, section) in rows {
                    let page = china.playlist(section.items[0].id()).unwrap();
                    println!("{name} {row:?}: {} liste, la prima ha {} brani", section.items.len(), page.songs.len());
                    assert!(page.songs.len() > 5);
                }
                assert_eq!(china.who(service, "MUSIC_U=falso; uin=1; qm_keyst=falso").err(), Some(Error::SignedOut), "{name}");
            });
        }
    });
    assert!(china.qq_site_search("周杰伦", 10).unwrap().len() > 3);
    let words = china.words("netease_33894312").unwrap().unwrap();
    assert!(words.lines.contains("[00:") && words.timed.contains('('));
    assert!(china.words("qqmusic_0039MnYb0qxYhV").unwrap().unwrap().lines.contains("[00:"));
}

/// Quanti brani delle classifiche si trovano: dal servizio o su YouTube Music.
#[test]
#[ignore = "usa la rete"]
fn quanti_se_ne_trovano() {
    let (china, _folder) = real();
    let charts = [("qqmusic_top26", 0), ("netease_3778678", 0), ("netease_19723756", 40), ("qqmusic_top5", 40)];
    for (chart, from) in charts {
        let songs: Vec<Song> = china.playlist(chart).unwrap().songs.into_iter().skip(from).take(20).collect();
        let lines = Mutex::new((0, 0));
        std::thread::scope(|s| {
            for some in songs.chunks(5) {
                let (china, lines) = (&china, &lines);
                s.spawn(move || {
                    for song in some {
                        let own = china.stream(song, AudioQuality::Auto).is_some();
                        let twin = china.find_twin(song);
                        let missing = !own && !matches!(twin, Ok(Some(_)));
                        let other = missing && kalulu_player::Elsewhere::audio(china, song, &Default::default(), AudioQuality::Auto).is_some();
                        let mut n = lines.lock().unwrap();
                        n.0 += usize::from(own);
                        n.1 += usize::from(other || !missing);
                        let shown = match &twin {
                            Ok(Some(t)) => format!("{} — {} ({:?}s)", t.title, t.artist_names(), t.duration),
                            other => format!("{other:?}"),
                        };
                        println!("{} {} — {} ({:?}s) → {shown}", if own { "*" } else if other { "+" } else { " " }, song.title, song.artist_names(), song.duration);
                    }
                });
            }
        });
        let n = lines.into_inner().unwrap();
        println!("== {chart}: {} dal servizio, {} in tutto su {}", n.0, n.1, songs.len());
    }
}

#[test]
fn old_copies_go_and_the_others_stay() {
    let data = Data::in_memory().unwrap();
    data.put(COPIES, "a", &1).unwrap();
    data.put("altro", "a", &1).unwrap();
    data.drop_older(COPIES, COPY_MS).unwrap();
    assert_eq!(data.get::<i32>(COPIES, "a").unwrap(), Some(1));
    data.drop_older(COPIES, -1000).unwrap();
    assert_eq!(data.get::<i32>(COPIES, "a").unwrap(), None);
    assert_eq!(data.get::<i32>("altro", "a").unwrap(), Some(1));
}
