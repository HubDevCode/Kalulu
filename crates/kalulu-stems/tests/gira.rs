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
