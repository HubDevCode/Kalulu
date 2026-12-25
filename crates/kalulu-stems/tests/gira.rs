//! Il modello vero, su un suono finto. `cargo test -p kalulu-stems --test gira -- --ignored --nocapture`

use kalulu_player::Splitter;
use kalulu_stems::Model;
use std::time::Instant;

#[test]
#[ignore = "vuole il modello da 166 MB"]
fn il_modello_separa_la_batteria_dal_basso() {
    let dir = std::env::var("MODELLI").map_or_else(|_| std::path::PathBuf::from(std::env::var("HOME").unwrap()).join(".cache/kalulu/modelli"), Into::into);
    let model = Model::find(&dir).expect("il modello non è scaricato");
    // Basso continuo a 55 Hz e un colpo di rumore a ogni mezzo secondo.
    let mut seed = 1u32;
    let mix: Vec<[f32; 2]> = (0..44_100 * 12)
        .map(|i| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let t = i as f32 / 44_100.0;
            let noise = (seed >> 16) as f32 / 32_768.0 - 1.0;
            let bass = 0.25 * (t * 55.0 * std::f32::consts::TAU).sin() + 0.1 * (t * 110.0 * std::f32::consts::TAU).sin();
            [bass + 0.5 * noise * (-40.0 * (t * 2.0).fract()).exp(); 2]
        })
        .collect();
    let start = Instant::now();
    let [drums, bass, voice] = model.split(&mix, &|| true).unwrap();
    let time = start.elapsed().as_secs_f32();
    let power = |v: &[[f32; 2]]| (v.iter().map(|f| f[0] * f[0]).sum::<f32>() / v.len() as f32).sqrt();
    println!("12 s separati in {time:.1} s: batteria {:.3}, basso {:.3}, voce {:.3}", power(&drums), power(&bass), power(&voice));
    assert!(power(&voice) < 0.3 * power(&bass) && power(&drums) > 0.02 && power(&bass) > 0.1);
}

/// Due brani inventati a 120 BPM: si conosce già l'analisi, l'audio è un suono finto.
struct Shelf(tempfile::TempDir);

impl kalulu_player::Library for Shelf {
    fn open(&self, song: &kalulu_youtube::pages::Song, _: &std::collections::HashSet<String>) -> Result<kalulu_player::Opened, kalulu_player::OpenError> {
        let path = self.0.path().join(&song.id);
        let data: Vec<u8> = (0..44_100 * 90)
            .flat_map(|i| {
                let t = i as f32 / 44_100.0;
                let kick = 0.5 * (-20.0 * (t * 2.0).fract()).exp() * (t * 60.0 * std::f32::consts::TAU).sin();
                let v = kick + 0.1 * (t * 440.0 * std::f32::consts::TAU).sin();
                ((v * 32_000.0) as i16).to_le_bytes()
            })
            .collect();
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + data.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1u16, 1].map(u16::to_le_bytes).concat());
        wav.extend([44_100u32, 88_200].map(u32::to_le_bytes).concat());
        wav.extend([2u16, 16].map(u16::to_le_bytes).concat());
        wav.extend(b"data");
        wav.extend((data.len() as u32).to_le_bytes());
        wav.extend(data);
        std::fs::write(&path, wav).unwrap();
        let meta = kalulu_player::cache::Meta { duration_ms: 90_000, ..Default::default() };
        Ok(kalulu_player::Opened { meta, body: kalulu_player::library::Body::File(path) })
    }

    fn analysis(&self, _: &str) -> Option<kalulu_dj::Analysis> {
        Some(kalulu_dj::Analysis { duration: 90.0, last_sound: 90.0, outro_start: 90.0, bpm: 120.0, beat_confidence: 0.9, energy: vec![0.8; 90], mean_energy: 0.8, ..Default::default() })
    }

    fn radio(&self, _: &kalulu_youtube::pages::Song) -> Result<kalulu_player::More, kalulu_player::OpenError> {
        Ok(Default::default())
    }
    fn radio_more(&self, _: &str) -> Result<kalulu_player::More, kalulu_player::OpenError> {
        Ok(Default::default())
    }
    fn list_more(&self, _: &str) -> Result<kalulu_player::More, kalulu_player::OpenError> {
        Ok(Default::default())
    }
}

#[test]
#[ignore = "vuole il modello da 166 MB"]
fn il_player_mescola_con_le_parti_del_modello() {
    use kalulu_player::{Player, Separation, Settings, Silent};
    let dir = std::env::var("MODELLI").map_or_else(|_| std::path::PathBuf::from(std::env::var("HOME").unwrap()).join(".cache/kalulu/modelli"), Into::into);
    let model = Model::find(&dir).expect("il modello non è scaricato");
    let transition = kalulu_dj::Settings { mode: kalulu_dj::Mode::Dj, mix_length: 8.0, ..Default::default() };
    let settings = Settings { transition, autoplay: false, ..Default::default() };
    let player = Player::new(std::sync::Arc::new(Shelf(tempfile::tempdir().unwrap())), Box::new(Silent::new(1.0, false)), settings);
    player.set_splitter(Some(std::sync::Arc::new(model)));
    let song = |id: &str| kalulu_youtube::pages::Song { id: id.into(), title: id.into(), ..Default::default() };
    player.play(vec![song("uno"), song("due")], 0, None);
    let start = Instant::now();
    let mut seen = Separation::Unused;
    while seen != Separation::Ready && start.elapsed().as_secs() < 70 {
        let now = player.dj_status().separation;
        if now != seen {
            println!("{:.1} s: {now:?} {:?}", start.elapsed().as_secs_f32(), player.next_transition().map(|t| (t.style, t.out_start, t.length, t.parts)));
            seen = now;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(seen, Separation::Ready);
    assert!(player.next_transition().unwrap().parts);
}
