use super::*;

fn song_of(v: Value) -> Song {
    match item(&v) {
        Some(Item::Song(s)) => s,
        other => panic!("non è un brano: {other:?}"),
    }
}

fn row(title: Value, line: Value) -> Value {
    json!({ "musicResponsiveListItemRenderer": {
        "flexColumns": [
            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [title] } } },
            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": line } } },
        ],
        "playlistItemData": { "videoId": "video", "playlistSetVideoId": "posto" },
    }})
}

fn linked(text: &str, id: &str) -> Value {
    json!({ "text": text, "navigationEndpoint": { "browseEndpoint": { "browseId": id } } })
}

fn plain(text: &str) -> Value {
    json!({ "text": text })
}

fn names(m: &Metadata) -> (Option<&str>, Option<&str>) {
    (
        m.artists.first().map(|a| a.name.as_str()),
        m.album.as_ref().map(|a| a.name.as_str()),
    )
}

#[test]
fn l_album_vince_sul_tasto_di_riproduzione() {
    let v = json!({ "musicResponsiveListItemRenderer": {
        "flexColumns": [{ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Album" }] } } }],
        "navigationEndpoint": { "browseEndpoint": { "browseId": "MPREb_album" } },
        "overlay": { "musicItemThumbnailOverlayRenderer": { "content": { "musicPlayButtonRenderer": {
            "playNavigationEndpoint": { "watchEndpoint": { "videoId": "primo" } } } } } },
    }});
    assert!(
        matches!(item(&v), Some(Item::Album(a)) if a.id == "MPREb_album" && a.title == "Album")
    );
}

#[test]
fn le_righe_grigie_con_durata_o_video_si_ascoltano() {
    let grey = "MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT";
    let mut v = row(plain("Track"), json!([]));
    v["musicResponsiveListItemRenderer"]["musicItemRendererDisplayPolicy"] = grey.into();
    assert!(song_of(v.clone()).unavailable);
    v["musicResponsiveListItemRenderer"]["fixedColumns"] = json!([{ "musicResponsiveListItemFixedColumnRenderer": { "text": { "runs": [{ "text": "2:08" }] } } }]);
    let song = song_of(v);
    assert_eq!((song.unavailable, song.duration), (false, Some(128)));

    let watch = json!({ "watchEndpoint": { "videoId": "track" } });
    for (name, key) in [
        ("musicMultiRowListItemRenderer", "onTap"),
        ("musicTwoRowItemRenderer", "navigationEndpoint"),
    ] {
        let mut inner = json!({ "title": { "runs": [{ "text": "Track" }] }, "musicItemRendererDisplayPolicy": grey });
        inner[key] = watch.clone();
        let song = song_of(json!({ name: inner }));
        assert!(
            !song.unavailable && song.id == "track" && song.duration.is_none(),
            "{name}"
        );
    }
}

#[test]
fn artisti_senza_link() {
    for artist in ["90's or 20's cartoons", "2Pac", "311", "21 Savage", "Titel"] {
        let song = song_of(row(
            plain("Track"),
            json!([
                plain(artist),
                plain(" • "),
                plain("2024"),
                plain(" • "),
                plain("58K views")
            ]),
        ));
        assert_eq!(song.artists[0].name, artist);
        assert_eq!(
            (song.artists[0].id.as_ref(), song.album.as_ref()),
            (None, None)
        );
        assert_eq!(song.plays.as_deref(), Some("58K views"));
    }
}

#[test]
fn quantita_in_altre_lingue_e_pezzi_vuoti() {
    for (line, wanted) in [
        ("1,2 Mio. Aufrufe", (None, None)),
        ("Artist • 1,2 Mio. Aufrufe", (Some("Artist"), None)),
        (
            "Artist • 3,4 Mln di visualizzazioni",
            (Some("Artist"), None),
        ),
        ("Artist •  • Album", (Some("Artist"), None)),
        ("Artist •  • An Album", (Some("Artist"), Some("An Album"))),
        (
            "Brano • Artist • An Album • 3:20",
            (Some("Artist"), Some("An Album")),
        ),
        (
            "Seven Lions, Last Heroes & HALIENE • 3:52",
            (Some("Seven Lions, Last Heroes & HALIENE"), None),
        ),
    ] {
        assert_eq!(names(&metadata(&[plain(line)])), wanted, "{line}");
    }
    let two = metadata(&[
        linked("Uno", "UC1"),
        plain(" e "),
        linked("Due", "UC2"),
        plain(" • "),
        plain("Disco"),
    ]);
    assert_eq!(
        (two.artists.len(), names(&two)),
        (2, (Some("Uno"), Some("Disco")))
    );
    let m = metadata(&[
        linked("Artist", "UCartist"),
        plain(" • "),
        plain("1,2 Mio. Aufrufe"),
    ]);
    assert_eq!(names(&m), (Some("Artist"), None));
}

#[test]
fn nomi_che_sembrano_date() {
    for name in ["1989", "Today", "Yesterday"] {
        let m = metadata(&[
            linked(name, "UCartist"),
            plain(" • "),
            linked(name, "MPREbalbum"),
            plain(" • "),
            plain("2026"),
            plain(" • "),
            plain("3:45"),
        ]);
        assert_eq!(names(&m), (Some(name), Some(name)));
        assert_eq!((m.duration, m.plays), (Some(225), None));
    }
}

#[test]
fn collegamenti_ambigui() {
    let song = song_of(row(
        plain("Track"),
        json!([linked("Artist", "artist-id"), linked("Album", "album-id")]),
    ));
    assert_eq!(song.artists[0].id.as_deref(), Some("artist-id"));
    assert_eq!(song.album.unwrap().id.as_deref(), Some("album-id"));
    let song = song_of(row(
        plain("Track"),
        json!([
            plain("Unknown artist"),
            plain(" • "),
            linked("Album", "album-id")
        ]),
    ));
    assert_eq!(
        (song.artists[0].name.as_str(), song.artists[0].id.as_ref()),
        ("Unknown artist", None)
    );
    assert_eq!(song.album.unwrap().name, "Album");
    let song = song_of(row(
        plain("Track"),
        json!([
            linked("Artist", "artist-id"),
            plain(" • "),
            linked("Album", "MPREb_album")
        ]),
    ));
    assert_eq!(
        (
            song.artists[0].name.as_str(),
            song.album.unwrap().name.as_str()
        ),
        ("Artist", "Album")
    );
    assert_eq!(song.set_video_id.as_deref(), Some("posto"));
}

#[test]
fn quantita_delle_playlist() {
    for (line, wanted) in [("12 songs", Some("12 songs")), ("58K views", None)] {
        let v = json!({
            "title": { "runs": [{ "text": "Playlist" }] },
            "subtitle": { "runs": [linked("Owner", "UC_owner"), plain(" • "), plain(line)] },
            "thumbnailRenderer": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [
                { "url": "https://example.com/cover=w120-h120-l90-rj", "width": 120, "height": 120 } ] } } },
            "navigationEndpoint": { "browseEndpoint": { "browseId": "VLPLremote", "browseEndpointContextSupportedConfigs": {
                "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_PLAYLIST" } } } },
        });
        let Some(Item::Playlist(p)) = item(&v) else {
            panic!()
        };
        assert_eq!(
            (p.count.as_deref(), p.author.unwrap().name.as_str()),
            (wanted, "Owner")
        );
        assert_eq!(p.thumbnail.as_deref(), Some("https://example.com/cover=s0"));
    }
}

#[test]
fn copertina_piu_grande_anche_se_fuori_ordine() {
    let t = |side: u32| json!({ "url": format!("https://x/{side}=w{side}-h{side}-l90"), "width": side, "height": side });
    let mut v = row(plain("Track"), json!([]));
    v["musicResponsiveListItemRenderer"]["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"] =
        json!([t(544), t(1200), t(720)]);
    assert_eq!(song_of(v).thumbnail.as_deref(), Some("https://x/1200=s0"));
}

#[test]
fn tipo_di_video_dal_titolo() {
    let with_size = |title: &str, w: u32| {
        let mut v = row(plain(title), json!([]));
        v["musicResponsiveListItemRenderer"]["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]
            ["thumbnails"] = json!([{ "url": "https://x/a.jpg", "width": w, "height": 270 }]);
        song_of(v).kind
    };
    assert_eq!(
        with_size("KATSEYE 'Hootie Frutti' Official MV", 270),
        Some(VideoKind::Official)
    );
    for title in [
        "A - T (Live)",
        "A - T (Live Performance)",
        "A - T - Live Session",
        "A - T Live at Wembley",
        "A - T - Live",
    ] {
        assert_eq!(with_size(title, 480), Some(VideoKind::Live), "{title}");
        assert_eq!(with_size(title, 270), None, "{title}");
    }
    assert_eq!(with_size("Oasis - Live Forever", 480), None);
}

#[test]
fn riga_della_coda() {
    for (width, kind, wanted) in [
        (480, None, Some(VideoKind::Live)),
        (270, None, None),
        (480, Some("MUSIC_VIDEO_TYPE_ATV"), Some(VideoKind::Song)),
    ] {
        let mut v = json!({ "playlistPanelVideoRenderer": {
            "videoId": "live", "title": { "runs": [{ "text": "Track (Live)" }] },
            "thumbnail": { "thumbnails": [{ "url": "https://x/a.jpg", "width": width, "height": 270 }] },
            "longBylineText": { "runs": [{ "text": "Titel • A record" }] },
            "lengthText": { "runs": [{ "text": "3:00" }] },
        }});
        if let Some(kind) = kind {
            v["playlistPanelVideoRenderer"]["navigationEndpoint"]["watchEndpoint"]["musicVideoType"] =
                kind.into();
        }
        let song = queue_song(&v).unwrap();
        assert_eq!((song.kind, song.duration), (wanted, Some(180)));
        assert_eq!(
            (
                song.artists[0].name.as_str(),
                song.album.unwrap().name.as_str()
            ),
            ("Titel", "A record")
        );
        assert_eq!(song.thumbnail.as_deref(), Some("https://x/a.jpg"));
    }
}

#[test]
fn espliciti_solo_con_il_segno() {
    for badge in ["", "MUSIC_EXPLICIT_BADGE"] {
        let v = json!({ "title": { "runs": [{ "text": "An explicit title" }] }, "navigationEndpoint": { "watchEndpoint": { "videoId": "t" } },
            "badges": [{ "musicInlineBadgeRenderer": { "icon": { "iconType": badge } } }] });
        assert_eq!(song_of(v).explicit, !badge.is_empty());
    }
}

#[test]
fn risultato_migliore_senza_il_tipo() {
    let card = json!({ "title": { "runs": [{ "text": "Nome" }] }, "onTap": { "watchEndpoint": { "videoId": "v" } },
        "subtitle": { "runs": [plain("Lagu"), plain(" • "), linked("Artista", "UCa"), plain(" • "), plain("3:10")] } });
    let Some(Item::Song(song)) = card_item(&card) else {
        panic!()
    };
    assert_eq!(
        (
            song.artists.len(),
            song.artists[0].name.as_str(),
            song.album,
            song.duration
        ),
        (1, "Artista", None, Some(190))
    );
}

#[test]
fn numeri_del_pubblico() {
    assert_eq!(audience("1,2 Mln di ascoltatori mensili"), "1,2 Mln");
    assert_eq!(audience("45.6M monthly audience"), "45.6M");
    assert_eq!(audience("Iscritti: 320"), "320");
}
