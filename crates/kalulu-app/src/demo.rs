//! Brani, testi e forme d'onda inventati, per le immagini delle schermate.

use kalulu_lang::{mark, tr, trf};
use crate::*;
use slint::{ModelRc, VecModel};

const SONGS: [(&str, &str, u32, u32); 12] = [
    (mark("Midnight Lights"), "Vera Nova", 0xd9583a, 0x3a1420),
    (mark("Slow Waves"), "Marea", 0x2f8fb5, 0x10263f),
    ("Neon", "Quartiere 9", 0x9b4de0, 0x1d1040),
    (mark("Out of Season"), "Alba Conti", 0xd8a13a, 0x4a2a10),
    (mark("Glass"), "I Satelliti", 0x3aa77a, 0x0f2e2a),
    (mark("Run Softly"), "Leo Brando", 0xd6457a, 0x36102e),
    (mark("August Rain"), "Marea", 0x5b78d6, 0x151d45),
    (mark("Last Train"), "Quartiere 9", 0xc9c14a, 0x36350f),
    (mark("No Map"), "Vera Nova", 0xe07b4a, 0x40190f),
    (mark("Cobalt Blue"), "Nadir", 0x3557d1, 0x0d1238),
    (mark("Breathe"), "Alba Conti", 0x58b89a, 0x12352f),
    (mark("Sunday"), "I Satelliti", 0xb85ac4, 0x2f1238),
];

const LYRICS: [&str; 8] = [
    mark("The city slowly lights up"),
    mark("over rooftops and antennas"),
    mark("I count my steps along the road"),
    mark("and the night answers me"),
    mark("Stay for just one more spin"),
    mark("until the record stops turning"),
    mark("Midnight Lights"),
    mark("inside your eyes, inside the sea"),
];

/// Una copertina inventata: un sole e delle onde nei colori del brano.
fn picture(tint: u32, shade: u32, side: u32) -> slint::Image {
    let part = |c: u32, at: u32| ((c >> at) & 255) as f32;
    let pixels = (0..side * side).flat_map(|i| {
        let (x, y) = ((i % side) as f32 / side as f32, (i / side) as f32 / side as f32);
        let wave = ((x * 9.0).sin() * 0.05 + y - 0.62) * 9.0;
        let sun = 1.0 - ((x - 0.62).hypot(y - 0.36) / 0.24).powi(6).min(1.0);
        let light = (0.25 + 0.5 * (1.0 - y) + 0.6 * sun - 0.3 * wave.clamp(0.0, 1.0)).clamp(0.0, 1.0);
        [16, 8, 0].map(|at| (part(shade, at) + (part(tint, at) * 1.25 - part(shade, at)) * light).clamp(0.0, 255.0) as u8)
    });
    let bytes: Vec<u8> = pixels.collect();
    slint::Image::from_rgb8(slint::SharedPixelBuffer::clone_from_slice(&bytes, side, side))
}

pub fn fill(app: &App) {
    let color = |c: u32| Color::from_argb_encoded(0xff00_0000 | c);
    let songs = SONGS.map(|(title, artist, tint, shade)| Song {
        title: tr(title).into(),
        artist: artist.into(),
        tint: color(tint),
        shade: color(shade),
        id: title.into(),
        cover: picture(tint, shade, 168),
        length: "3:24".into(),
        ..Song::default()
    });
    let items = |list: &[(Kind, usize, &str, &str)]| {
        let item = |&(kind, at, title, note): &(Kind, usize, &str, &str)| Item {
            kind,
            song: Song { title: title.into(), artist: note.into(), ..songs[at].clone() },
        };
        ModelRc::new(VecModel::from(list.iter().map(item).collect::<Vec<_>>()))
    };
    let (player, catalog) = (app.global::<Player>(), app.global::<Catalog>());
    let recent = items(&[
        (Kind::Album, 4, tr("Orbits"), "I Satelliti"),
        (Kind::Artist, 0, "Vera Nova", tr("Artist")),
        (Kind::Playlist, 6, tr("Night Drive"), tr("Playlist · 42 songs")),
        (Kind::Song, 5, tr("Run Softly"), "Leo Brando"),
        (Kind::Artist, 2, "Quartiere 9", tr("Artist")),
        (Kind::Album, 10, tr("Breath"), "Alba Conti"),
        (Kind::Playlist, 8, tr("On the go"), tr("Playlist · 18 songs")),
        (Kind::Song, 7, tr("Last Train"), "Quartiere 9"),
        (Kind::Song, 9, tr("Cobalt Blue"), "Nadir"),
    ]);
    let news = items(&[
        (Kind::Playlist, 9, tr("New release mix"), tr("For you")),
        (Kind::Album, 1, tr("Low Tide"), "Marea"),
        (Kind::Album, 3, tr("Out of Season"), "Alba Conti"),
        (Kind::Album, 11, tr("Sunday"), tr("I Satelliti · Single")),
        (Kind::Album, 7, tr("Line 9"), "Quartiere 9 · EP"),
        (Kind::Album, 5, tr("On the Run"), "Leo Brando"),
        (Kind::Album, 6, tr("August"), "Marea"),
        (Kind::Album, 8, tr("Maps"), "Vera Nova"),
    ]);
    let library = app.global::<Library>();
    library.set_loading(false);
    library.set_sorts(list([tr("Recently added"), tr("Name"), tr("Last updated"), tr("Number of songs"), tr("Time played"), tr("Manual order")].map(slint::SharedString::from).to_vec()));
    library.set_fixed(2);
    library.set_songs(list(songs.clone()));
    library.set_items(items(&[
        (Kind::Playlist, 5, tr("Liked songs"), tr("Playlist · 264 songs")),
        (Kind::Album, 4, tr("Orbits"), "Album · I Satelliti"),
        (Kind::Playlist, 6, tr("Night Drive"), tr("Playlist · 42 songs")),
        (Kind::Artist, 0, "Vera Nova", tr("Artist")),
        (Kind::Album, 1, tr("Low Tide"), "Album · Marea"),
        (Kind::Playlist, 10, tr("Downloaded"), tr("Playlist · 87 songs")),
        (Kind::Artist, 2, "Quartiere 9", tr("Artist")),
        (Kind::Album, 3, tr("Out of Season"), "Album · Alba Conti"),
    ]));
    // Le raccolte con le loro copertine.
    let own = ["liked", "downloaded", "top100", "cached", "uploaded"].map(|name| {
        let item = engine::sample_collection(name);
        Item { song: Song { cover: drawn(name), ..item.song }, ..item }
    });
    library.set_items(list(own.into_iter().chain(library.get_items().iter())));
    library.set_fixed(5);
    let pictured = |all: ModelRc<Item>| {
        list(all.iter().map(|mut item| {
            let at = SONGS.iter().position(|s| color(s.2) == item.song.tint).unwrap_or_default();
            item.song.cover = picture(SONGS[at].2, SONGS[at].3, 96);
            item
        }))
    };
    catalog.set_genres(pictured(items(&[
        (Kind::Playlist, 2, "Pop", ""),
        (Kind::Playlist, 7, "Indie", ""),
        (Kind::Playlist, 9, "Hip hop", ""),
        (Kind::Playlist, 0, "Rock", ""),
        (Kind::Playlist, 4, "Relax", ""),
        (Kind::Playlist, 5, tr("Party"), ""),
        (Kind::Playlist, 3, "Jazz", ""),
        (Kind::Playlist, 1, tr("Charts"), ""),
    ])));
    let large = picture(SONGS[1].2, SONGS[1].3, 700);
    catalog.set_portrait(large.clone());
    catalog.set_portrait_veil(large);
    catalog.set_portrait_haze(picture(SONGS[1].2, SONGS[1].3, 48));
    app.global::<Player>().set_haze_odd(picture(SONGS[0].2, SONGS[0].3, 48));
    let weak = app.as_weak();
    player.on_play(move |at| {
        let Some(app) = weak.upgrade() else { return };
        let player = app.global::<Player>();
        player.set_current(at);
        player.set_progress(0.0);
        recolor(&app, player.get_song().tint);
    });
    let all = ModelRc::new(VecModel::from(songs.to_vec()));
    let heard = |title: &str, from: usize, count: usize, when: &str| Day {
        title: title.into(),
        rows: list((from..from + count).map(|i| Played { key: i.to_string().into(), song: songs[i % 12].clone(), when: when.into() }).collect::<Vec<_>>()),
    };
    let past = app.global::<Past>();
    past.set_covers(all.clone());
    past.set_total(132);
    past.set_days(list(vec![heard(tr("Today"), 0, 4, tr("2 hours ago")), heard(tr("Yesterday"), 4, 3, tr("1 day ago")), heard(tr("This week"), 7, 5, tr("3 days ago"))]));
    let shelf = |key: &str, title: &str, style, action, items: ModelRc<Item>| HomeShelf { key: key.into(), title: title.into(), style, action, rows: 4, items, ..Default::default() };
    let picks = list(songs.iter().map(|s| Item { kind: Kind::Song, song: s.clone() }));
    let moods = catalog.get_genres();
    let mut similar = shelf("similar", "Vera Nova", 1, 1, news.clone());
    (similar.label, similar.thumb, similar.pictured) = (tr("Similar to").into(), songs[0].clone(), true);
    let mut dial: Vec<Item> = library.get_items().iter().collect();
    dial.extend(recent.iter());
    catalog.set_shelves(list(vec![
        shelf("speed_dial", tr("Quick access"), 0, 0, list(dial)),
        shelf("keep_listening", tr("Keep listening"), 1, 1, recent.clone()),
        shelf("quick_picks", tr("Quick picks"), 2, 2, picks),
        shelf("new_releases", tr("New releases"), 1, 1, news.clone()),
        similar,
        shelf("moods", tr("Moods and genres"), 3, 0, moods),
    ]));
    app.global::<Recap>().set_covers(list(songs[..3].to_vec()));
    app.global::<Recap>().set_teaser(tr("4,218 minutes, 312 songs and 96 artists").into());
    catalog.set_songs(all.clone());
    catalog.set_related(list(vec![Row { title: tr("From the same artist").into(), items: news }]));
    player.set_songs(all);
    player.set_playing(true);
    player.set_progress(0.38);
    player.set_seconds(164);
    lyrics(app);
    more(app, &songs);
    let deck = |tempo: &str, key: &str, clock: &str, chip, seed, mark| DeckInfo {
        tempo: tempo.into(),
        key: key.into(),
        clock: clock.into(),
        sections: slint::ModelRc::new(slint::VecModel::from(
            [(0.0, 0.08, 0), (0.08, 0.28, 1), (0.28, 0.44, 2), (0.44, 0.6, 1), (0.6, 0.68, 0), (0.68, 0.9, 2), (0.9, 1.0, 0)]
                .map(|(from, to, kind)| crate::SectionInfo { from, to, kind })
                .to_vec(),
        )),
        chip: color(chip),
        wave: wave(seed),
        mark,
    };
    player.set_deck(deck("124 BPM", "8A · Am", "2:18", 0x86a5f2, 1.0, 0.84));
    player.set_next_deck(deck("126 BPM", "9A · Em", "0:12", 0xa586f2, 4.0, 0.07));
    let (view, mixing) = (mixing::example(), app.global::<Mixing>());
    mixing::show(&mixing, Some(&view), Some(&view.as_edit()));
    mixing.set_playhead(0.36);
    mixing.on_shape(move |deck, lane, w, h, _| view.shape(deck as usize, lane, w, h).into());
    player.set_mix_title(tr("Beat-matched mix · 124 → 126 BPM · 8A → 9A · 64 beats").into());
    player.set_mix_facts(slint::ModelRc::new(slint::VecModel::from(vec![tr("Match 92%").into(), tr("Mid-song, 2:04").into(), tr("Separate vocals and backing").into()])));
    player.set_mix_note(tr("The bass swaps halfway, then the outgoing song thins out").into());
    recolor(app, songs[0].tint);
}

fn list<T: Clone + 'static>(rows: impl IntoIterator<Item = T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(rows.into_iter().collect::<Vec<_>>()))
}

fn lyrics(app: &App) {
    let ui = app.global::<Lyrics>();
    let verses = LYRICS.iter().enumerate().map(|(i, text)| {
        let text = tr(text);
        let (start, count) = (i as i32 * 4000, text.split(' ').count() as i32);
        let word = |(n, w): (usize, &str)| {
            let (from, to) = (start + n as i32 * 3600 / count, start + (n as i32 + 1) * 3600 / count);
            let part = Syllable { text: w.into(), start: from, end: to, ..Default::default() };
            Word { parts: list([part]), start: from, end: to, count: w.chars().count() as i32, space: true, held: false }
        };
        Verse {
            text: text.into(),
            start,
            end: start + 3600,
            words: list(text.split(' ').enumerate().map(word)),
            translation: if i == 3 { "e la notte mi risponde".into() } else { Default::default() },
            echo: if i == 4 { tr("(for one more spin)").into() } else { Default::default() },
            ..Default::default()
        }
    });
    ui.set_verses(list(verses));
    ui.set_synced(true);
    ui.set_lit(list((0..LYRICS.len()).map(|i| i == 3)));
    ui.set_last_lit(3);
    ui.set_line(3);
    ui.set_now(14_100);
    ui.set_source("LrcLib".into());
}

/// Equalizzatore, scarichi, statistiche e stanza inventati.
fn more(app: &App, songs: &[Song]) {
    let sound = app.global::<Sound>();
    sound.set_levels(list((0..18).map(|i| 0.25 + 0.6 * ((i as f32 * 0.9).sin().abs() * (1.0 - i as f32 / 26.0)))));
    sound.set_equalizer(true);
    let gains = [5.0, 4.0, 2.0, 0.0, -2.0, -2.0, 0.0, 2.0, 4.0, 5.0];
    let labels = ["28", "56", "112", "224", "447", "893", "1.8k", "3.6k", "7.1k", "14k"];
    sound.set_bands(list(gains.iter().zip(labels).enumerate().map(|(i, (gain, label))| Band {
        at: (i as f32 + 0.5) / 10.0,
        gain: *gain,
        label: label.into(),
    })));
    sound.set_preset(10);
    sound.on_curve(|w, h, closed, _| {
        let points = (0..=60).map(|i| {
            let x = i as f32 / 60.0;
            let db = 5.5 * (2.0 * x - 1.0).powi(2) * 1.4 - 2.2;
            format!("{} {:.1} {:.1}", if i == 0 { "M" } else { "L" }, x * w, h * (0.5 - db / 30.0))
        });
        let mut path = points.collect::<Vec<_>>().join(" ");
        if closed {
            path += &format!(" L {w} {h} L 0 {h} Z");
        }
        path.into()
    });
    let lists = app.global::<Lists>();
    lists.set_ready(list(songs[..6].to_vec()));
    lists.set_space("214 MB".into());
    lists.set_loading(list([
        Loading { song: songs[7].clone(), progress: 0.6, failed: Default::default() },
        Loading { song: songs[8].clone(), progress: 0.0, failed: tr("No connection").into() },
    ]));
    lists.set_playlists(list([tr("Night Drive"), tr("Running"), tr("Study")].iter().enumerate().map(|(i, name)| Choice {
        id: (*name).into(),
        name: (*name).into(),
        note: trf!("{} songs", 12 + i * 9).into(),
        has: i == 0,
    })));
    let stats = app.global::<Stats>();
    stats.set_time("38 h 20 min".into());
    stats.set_plays("641".into());
    stats.set_streak("2 h 5 min".into());
    stats.set_favourite_hour("18:00".into());
    stats.set_hours(list((0..24).map(|h| ((h as f32 - 6.0) / 5.5).sin().abs() * if h > 6 { 1.0 } else { 0.15 })));
    stats.set_days(list((0..30).map(|d| 0.2 + 0.8 * (d as f32 * 1.7).sin().abs())));
    stats.set_first_day("25/11".into());
    stats.set_last_day("24/12".into());
    let ranking = |from: usize| {
        list(songs[from..from + 5].iter().enumerate().map(|(i, song)| Ranked {
            song: song.clone(),
            note: trf!("{} plays", 42 - i * 6).into(),
            part: 1.0 - i as f32 * 0.17,
        }))
    };
    stats.set_songs(ranking(0));
    stats.set_artists(ranking(4));
    stats.set_albums(ranking(7));
    let together = app.global::<Together>();
    together.set_name("Alba".into());
    together.set_letter("A".into());
    together.set_shown("K4LU LU26".into());
    together.set_qr(crate::engine::share::code("https://kalulu.vercel.app/insieme/?code=K4LULU26").unwrap_or_default());
    together.on_letter_at(|t, i| t.chars().nth(i as usize).map(String::from).unwrap_or_default().into());
    together.set_title(songs[0].title.clone());
    together.set_artist(songs[0].artist.clone());
    let person = |name: &str, host, me| Person { id: name.into(), name: name.into(), letter: name[..1].into(), host, me, online: true };
    together.set_people(list([person("Alba", true, true), person("Leo", false, false)]));
    together.set_joins(list([person("Vera", false, false)]));
    together.set_wishes(list([Wish { id: "1".into(), from: "Leo".into(), song: songs[2].clone() }]));
    stats.set_habits(list((0..105).map(|d| if d > 102 { -1.0 } else { (d as f32 * 2.3).sin().max(0.0) })));
    let recap = app.global::<Recap>();
    recap.set_year(2026);
    recap.set_invited(true);
    let songs = songs.to_vec();
    recap.on_start({
        let app = app.as_weak();
        move || {
            if let Some(app) = app.upgrade() {
                tell(&app, &songs);
            }
        }
    });
    crate::story::connect(app);
    // Senza motore chi chiude la storia deve anche liberarla.
    recap.on_turned({
        let app = app.as_weak();
        move || {
            if let Some(app) = app.upgrade().filter(|app| !app.global::<Recap>().get_open()) {
                crate::story::close(&app);
            }
        }
    });
    let devices = app.global::<Devices>();
    let device = |id: &str, name: &str, note: &str, kind, active| Device {
        id: id.into(),
        name: name.into(),
        note: note.into(),
        kind,
        active,
        paired: kind == 1,
        ..Default::default()
    };
    devices.set_enabled(true);
    devices.set_casts(list([device("1", tr("Living room"), "Google Cast", 2, false), device("2", tr("Kitchen"), "Sonos", 2, false)]));
    devices.set_near(list([device("3", tr("Alba's phone"), tr("Music is playing here"), 1, true)]));
    devices.set_elsewhere(tr("Alba's phone").into());
    if let Ok(kind) = std::env::var("KALULU_PAIRING") {
        let text = if kind == "show-token" { format!("SP:0{}", "A7K2".repeat(26)) } else { "123-456".into() };
        devices.set_pairing(Pairing { text: if kind == "wait" { "".into() } else { text.into() }, kind: kind.into(), name: tr("Kitchen").into(), digits: 6, ..Default::default() });
    }
    devices.set_address("192.168.1.5:4000".into());
    let key = |group: &str, name: &str, text: &str| Keys { group: group.into(), name: name.into(), text: text.into() };
    app.global::<Help>().set_keys(list([key(tr("Playback"), tr("Space"), tr("Play or pause")), key("", "S", tr("Shuffle")), key(tr("View"), "F", tr("Full screen"))]));
    let outside = app.global::<Outside>();
    outside.set_enabled(true);
    outside.set_note("http://127.0.0.1:8765/api/v1/operations".into());
    outside.set_clients(list([Choice { id: "1".into(), name: tr("Home scripts").into(), note: tr("Never used").into(), has: false }]));
    engine::sample_prefs(app);
    engine::sample_spots(app);
    app.global::<Motion>().set_space(tr("12 MB of saved clips").into());
    sample_podcasts(app);
    let about = About { liked: true, has_artist: true, has_album: true, ..Default::default() };
    let nav = app.global::<Nav>();
    let weak = app.as_weak();
    nav.on_menu_opened(move || {
        let Some(app) = weak.upgrade() else { return };
        let nav = app.global::<Nav>();
        let asked = crate::menu::Asked { kind: nav.get_subject().kind, about: &nav.get_about(), player: nav.get_menu_player(), library: false };
        let (tiles, groups) = crate::menu::models(crate::menu::build(&asked));
        nav.set_menu_tiles(tiles);
        nav.set_menu_groups(groups);
    });
    let song = app.global::<Player>().get_song();
    app.global::<Player>().set_has_video(true);
    let show = app.global::<Show>();
    show.set_styles(list(crate::visualizer::STYLES.map(|s| tr(s).into())));
    show.set_palettes(list(crate::visualizer::PALETTES.map(|s| tr(s).into())));
    show.on_room({
        let app = app.as_weak();
        move |w, h| {
            // Un accordo coi bassi forti, fermato a metà.
            let mut scene = crate::visualizer::Scene::default();
            for n in 0..90 {
                let sound: Vec<f32> = (0..crate::visualizer::FRAME)
                    .map(|i| {
                        let t = (i + n * 800) as f32 / 48_000.0;
                        (1..60).map(|k| (t * (k * k) as f32 * 9.0 + k as f32 + n as f32 * 0.1).sin() * (0.3 + 0.7 * (k as f32 * 1.7 + n as f32 * 0.09).sin().abs()) / k as f32).sum::<f32>() * 0.3
                    })
                    .collect();
                scene.step(&sound, 0.016);
            }
            if let Some(app) = app.upgrade() {
                crate::engine::stage::draw(&app, &scene, w, h);
            }
        }
    });
    let accounts = app.global::<Accounts>();
    accounts.set_window(true);
    accounts.set_handle("@alba".into());
    accounts.set_token("***INNERTUBE COOKIE*** =…".into());
    let channel = |name: &str, note: &str, chosen| Channel { name: name.into(), note: note.into(), photo: song.cover.clone(), chosen };
    accounts.set_channels(list([channel("Alba", "@alba", true), channel(tr("Alba live"), "@albalive", false)]));
    app.global::<Poster>().set_address("https://song.link/y/abc".into());
    nav.set_about(about);
}

/// Il popup per condividere col brano d'esempio, coi disegni veri: ci vuole un attimo.
pub fn sample_share(app: &App, moving: bool) {
    let song = app.global::<Player>().get_song();
    let poster = kalulu_share::Poster {
        lines: [tr("I count my steps along the road"), tr("and the night answers me"), tr("Stay for just one more spin")].map(Into::into).into(),
        title: song.title.to_string(),
        artist: song.artist.to_string(),
        cover: song.cover.to_rgb8().and_then(|p| image::RgbImage::from_raw(p.width(), p.height(), p.as_bytes().to_vec())).map(Into::into),
        tint: [song.tint.red(), song.tint.green(), song.tint.blue()],
        icon: "natale".into(),
        address: "https://song.link/y/abc".into(),
        at: 74.0,
        length: 213.0,
        ..Default::default()
    };
    engine::share::sample(app, &poster, moving);
}

fn wave(seed: f32) -> ModelRc<f32> {
    let level = |i: u8| {
        let x = f32::from(i);
        let edge = (x.min(119.0 - x) / 12.0).min(1.0);
        (0.18 + 0.75 * edge * (0.6 + 0.4 * ((x * 0.7 + seed).sin() * (x * 0.13 * seed).cos()))).clamp(0.08, 1.0)
    };
    ModelRc::new(VecModel::from((0..120).map(level).collect::<Vec<_>>()))
}

/// Una copertina interna.
fn drawn(name: &str) -> slint::Image {
    let picture = crate::covers::built_in(&format!("{}{name}", crate::covers::BUILT_IN)).and_then(|b| image::load_from_memory(b).ok());
    let picture = picture.map(|p| p.thumbnail(320, 320).into_rgb8()).unwrap_or_default();
    slint::Image::from_rgb8(slint::SharedPixelBuffer::clone_from_slice(picture.as_raw(), picture.width(), picture.height()))
}

fn sample_podcasts(app: &App) {
    let p = app.global::<Podcasts>();
    let songs: Vec<Song> = app.global::<Library>().get_songs().iter().collect();
    let named = |at: usize, title: &str, artist: &str| Song { id: format!("episodio{at}").into(), title: title.into(), artist: artist.into(), ..songs[at % songs.len()].clone() };
    let episode = |at: usize, title: &str, stats: &str, part: f32, played: bool| Episode {
        song: named(at, title, "Radio Marea"),
        about: tr("A chat about the winter sea, the songs born on ferries and the people who wrote them. In the studio with Vera Nova, who plays us two songs never heard before.").into(),
        brief: tr("A chat about the winter sea, the songs born on ferries and the people who wrote them. In the studio with Vera Nova, who plays us two songs never heard before.").into(),
        stats: stats.into(),
        part,
        played,
    };
    let episodes = vec![
        episode(1, tr("The winter sea"), tr("12,480 plays • 2 days ago • 1 hour 5 minutes"), 0.0, false),
        episode(2, tr("Who writes the songs of the ferries, and why nobody remembers their names"), tr("9,310 plays • Dec 9 • 48 minutes"), 0.42, false),
        episode(3, tr("A night in the cabin"), tr("15,020 plays • Dec 2 • 52 minutes"), 1.0, true),
        episode(4, tr("Voices of the harbor"), tr("7,904 plays • Nov 25 • 1 hour"), 0.0, false),
    ];
    let show = |at: usize, title: &str, artist: &str, kind| Item { kind, song: named(at, title, artist) };
    let auto = |name: &str| {
        let item = engine::sample_collection(name);
        Item { song: Song { cover: drawn(name), ..item.song }, ..item }
    };
    p.set_lists(list(vec![auto("podcasts"), auto("episodes_for_later")]));
    let shows = vec![show(5, "Radio Marea", "Alba Conti", Kind::Playlist), show(6, tr("Railway Stories"), tr("Line 9"), Kind::Playlist), show(7, tr("Half an Hour of Sky"), "Leo Brando", Kind::Playlist)];
    app.global::<Catalog>().set_podcasts(list(shows.clone()));
    p.set_shows(list(shows));
    p.set_channels(list(vec![show(5, "Alba Conti", tr("Channel"), Kind::Artist), show(6, tr("Line 9"), tr("Channel"), Kind::Artist)]));
    p.set_going(list(vec![episodes[1].clone()]));
    p.set_kept(list(vec![episodes[3].clone(), episodes[2].clone()]));
    p.set_author("Alba Conti".into());
    p.set_has_author(true);
    p.set_about(tr("A story of sea and music every week, told by the people who were there. An hour of voices, waves and songs recorded in an old lighthouse. With guests, readings and letters from listeners on every coast, and from further away too. New episodes every Friday morning, before dawn.").into());
    p.set_episodes(list(episodes));
}

/// Un anno finto fatto coi brani della prova, per il racconto.
fn tell(app: &App, songs: &[Song]) {
    use kalulu_wrapped::tale::{Age, Diary, Play, Tale, Track};
    let chance = |seed: usize| kalulu_wrapped::motion::chance(seed as u32);
    let count = songs.len();
    let tracks = songs.iter().map(|s| Track { title: s.title.to_string(), artists: vec![s.artist.to_string()], album: Some(trf!("{} and other stories", s.title)), cover: Some(s.id.to_string()), playable: false });
    let mut plays: Vec<Play> = (0..3600)
        .map(|i| Play {
            track: (chance(i * 4).powf(1.8) * count as f32) as usize % count,
            day: if i % 50 == 0 { 171 } else { (chance(i * 4 + 1) * 355.0) as u16 },
            hour: Some(((20.0 + 8.0 * (chance(i * 4 + 2) - 0.5) + 6.0 * (chance(i * 4 + 3) - 0.5)) as u8) % 24),
            ms: 190_000,
        })
        .collect();
    plays.sort_by_key(|p| (p.day, p.hour));
    let diary = Diary { year: 2026, today: 358, tracks: tracks.collect(), plays, knows_before: true, age: Some(Age { age: 27, average: 2011, decade: 2010 }), ..Default::default() };
    let Some(tale) = Tale::new(&diary) else { return };
    crate::story::rehearse(app, tale.into());
    for song in songs {
        if let Some(pixels) = song.cover.to_rgba8() {
            let image = image::RgbImage::from_raw(pixels.width(), pixels.height(), pixels.as_slice().iter().flat_map(|p| [p.r, p.g, p.b]).collect());
            if let Some(image) = image {
                crate::story::hang(song.id.to_string(), crate::story::sized(&image, 320), [song.tint.red(), song.tint.green(), song.tint.blue()]);
            }
        }
    }
}
