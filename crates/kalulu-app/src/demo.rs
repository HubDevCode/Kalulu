//! Brani, testi e forme d'onda inventati, da togliere quando si collega il motore.

use crate::{App, Item, Kind, Song};
use slint::{Color, ModelRc, VecModel};

const SONGS: [(&str, &str, u32, u32); 12] = [
    ("Luci di mezzanotte", "Vera Nova", 0xd9583a, 0x3a1420),
    ("Onde lente", "Marea", 0x2f8fb5, 0x10263f),
    ("Neon", "Quartiere 9", 0x9b4de0, 0x1d1040),
    ("Fuori stagione", "Alba Conti", 0xd8a13a, 0x4a2a10),
    ("Vetro", "I Satelliti", 0x3aa77a, 0x0f2e2a),
    ("Corri piano", "Leo Brando", 0xd6457a, 0x36102e),
    ("Pioggia d'agosto", "Marea", 0x5b78d6, 0x151d45),
    ("Ultimo metrò", "Quartiere 9", 0xc9c14a, 0x36350f),
    ("Senza mappa", "Vera Nova", 0xe07b4a, 0x40190f),
    ("Blu cobalto", "Nadir", 0x3557d1, 0x0d1238),
    ("Respira", "Alba Conti", 0x58b89a, 0x12352f),
    ("Domenica", "I Satelliti", 0xb85ac4, 0x2f1238),
];

const LYRICS: [&str; 8] = [
    "La città si accende piano",
    "sopra i tetti e le antenne",
    "Conto i passi sulla strada",
    "e la notte mi risponde",
    "Resta ancora un altro giro",
    "finché il disco non si ferma",
    "Luci di mezzanotte",
    "dentro agli occhi, dentro al mare",
];

pub fn fill(app: &App) {
    let color = |c: u32| Color::from_argb_encoded(0xff00_0000 | c);
    let songs = SONGS.map(|(title, artist, tint, shade)| Song {
        title: title.into(),
        artist: artist.into(),
        tint: color(tint),
        shade: color(shade),
    });
    let items = |list: &[(Kind, usize, &str, &str)]| {
        let item = |&(kind, at, title, note): &(Kind, usize, &str, &str)| Item {
            kind,
            song: Song { title: title.into(), artist: note.into(), ..songs[at].clone() },
        };
        ModelRc::new(VecModel::from(list.iter().map(item).collect::<Vec<_>>()))
    };
    app.set_recent(items(&[
        (Kind::Album, 4, "Orbite", "I Satelliti"),
        (Kind::Artist, 0, "Vera Nova", "Artista"),
        (Kind::Playlist, 6, "Viaggio di notte", "Playlist · 42 brani"),
        (Kind::Song, 5, "Corri piano", "Leo Brando"),
        (Kind::Artist, 2, "Quartiere 9", "Artista"),
    ]));
    app.set_releases(items(&[
        (Kind::Playlist, 9, "Mix di nuove uscite", "Per te"),
        (Kind::Album, 1, "Bassa marea", "Marea"),
        (Kind::Album, 3, "Fuori stagione", "Alba Conti"),
        (Kind::Album, 11, "Domenica", "I Satelliti · Singolo"),
        (Kind::Album, 7, "Linea 9", "Quartiere 9 · EP"),
    ]));
    app.set_songs(ModelRc::new(VecModel::from(songs.to_vec())));
    app.set_lyrics(ModelRc::new(VecModel::from(LYRICS.map(Into::into).to_vec())));
    app.set_wave_a(wave(1.0));
    app.set_wave_b(wave(4.0));
}

fn wave(seed: f32) -> ModelRc<f32> {
    let level = |i: u8| {
        let x = f32::from(i);
        let edge = (x.min(119.0 - x) / 12.0).min(1.0);
        (0.18 + 0.75 * edge * (0.6 + 0.4 * ((x * 0.7 + seed).sin() * (x * 0.13 * seed).cos()))).clamp(0.08, 1.0)
    };
    ModelRc::new(VecModel::from((0..120).map(level).collect::<Vec<_>>()))
}
