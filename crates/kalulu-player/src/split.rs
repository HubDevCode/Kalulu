//! Prepara le parti separate (batteria, basso, strumenti, voce) dei due brani attorno a una transizione.

use kalulu_lang::tr;
use crate::{
    decoder::{Decoder, Error, Media, RATE},
    library::Opened,
};
use kalulu_dj::{Frame, Parts, Transition};
use std::sync::Arc;

/// Chi sa dividere un brano nelle sue parti. È lento: gira fuori dal thread del player.
pub trait Splitter: Send + Sync {
    /// Batteria, basso e voce di `mix`, a [`SPLIT_RATE`]. Si ferma presto se `go` risponde `false`.
    fn split(&self, mix: &[Frame], go: &dyn Fn() -> bool) -> Result<[Vec<Frame>; 3], String>;
}

pub const SPLIT_RATE: u32 = 44_100;
/// Audio in più attorno al pezzo che serve: aiuta la separazione ai bordi.
const MARGIN: f64 = 1.5;

/// Le parti dei due brani, dal punto in cui ciascuno entra nella transizione.
pub fn prepare(
    splitter: &dyn Splitter,
    [out, incoming]: [&Opened; 2],
    plan: &Transition,
    go: &dyn Fn() -> bool,
) -> Result<[Arc<Parts>; 2], String> {
    let start = plan.out_start.ok_or(tr("unknown mix point"))?;
    let out = piece(splitter, out, start, plan.length + 0.5, go)?;
    // Il Drop lascia intero il brano che entra.
    let incoming = if plan.style == kalulu_dj::Style::Drop {
        Parts::new(&[], Default::default())
    } else {
        piece(
            splitter,
            incoming,
            plan.in_offset,
            plan.in_end() - plan.in_offset + 1.0,
            go,
        )?
    };
    Ok([Arc::new(out), Arc::new(incoming)])
}

pub(crate) fn piece(
    splitter: &dyn Splitter,
    opened: &Opened,
    from: f64,
    length: f64,
    go: &dyn Fn() -> bool,
) -> Result<Parts, String> {
    let read = |rate, from: f64, length: f64| {
        let media = opened.media().map_err(|e| e.to_string())?;
        read(media, rate, from, length).map_err(|e| e.to_string())
    };
    // Lo stesso arrotondamento dei salti del player.
    let from = (from * 1000.0).round() / 1000.0;
    let before = from.min(MARGIN);
    let wide = read(SPLIT_RATE, from - before, before + length + MARGIN)?;
    let parts = splitter.split(&wide, go)?;
    let mix = read(RATE, from, length)?;
    let skip = (before * f64::from(RATE)).round() as usize;
    Ok(Parts::new(
        &mix,
        parts.map(|p| resample(&p, skip, mix.len())),
    ))
}

pub(crate) fn read(media: Box<dyn Media>, rate: u32, from: f64, length: f64) -> Result<Vec<Frame>, Error> {
    let mut decoder = Decoder::stereo(media, rate)?;
    if from > 0.0 {
        decoder.seek((from * 1000.0).round() as u64)?;
    }
    let wanted = (length * f64::from(rate)) as usize;
    let mut out = Vec::with_capacity(wanted + 4096);
    while out.len() < wanted && decoder.next(&mut out)? {}
    out.truncate(wanted);
    Ok(out)
}

/// Da [`SPLIT_RATE`] a [`RATE`], da `skip` istanti in poi (contati all'uscita).
fn resample(x: &[Frame], skip: usize, len: usize) -> Vec<Frame> {
    const HALF: i64 = 16;
    // 44100 : 48000 = 147 : 160
    let taps: Vec<[f32; 2 * HALF as usize]> = (0..160)
        .map(|phase| {
            let shift = f64::from(phase) / 160.0;
            let tap = |i: usize| {
                let t = (i as i64 - HALF + 1) as f64 - shift;
                let pi = std::f64::consts::PI;
                let sinc = if t.abs() < 1e-9 {
                    1.0
                } else {
                    (pi * t).sin() / (pi * t)
                };
                sinc * (0.5 + 0.5 * (pi * t / HALF as f64).cos())
            };
            let all: Vec<f64> = (0..2 * HALF as usize).map(tap).collect();
            let sum: f64 = all.iter().sum();
            std::array::from_fn(|i| (all[i] / sum) as f32)
        })
        .collect();
    (skip..skip + len)
        .map(|n| {
            let at = n as i64 * 147;
            let (base, taps) = (at / 160, &taps[(at % 160) as usize]);
            let mut out = [0.0; 2];
            for (i, tap) in taps.iter().enumerate() {
                let from = usize::try_from(base + i as i64 - HALF + 1).ok();
                if let Some(f) = from.and_then(|i| x.get(i)) {
                    out[0] += tap * f[0];
                    out[1] += tap * f[1];
                }
            }
            out
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn il_cambio_di_frequenza_non_sposta_il_suono() {
        let wave = |rate: u32, n: usize| {
            let v = (std::f64::consts::TAU * 440.0 * n as f64 / f64::from(rate)).sin() as f32;
            [v, -v]
        };
        let x: Vec<Frame> = (0..SPLIT_RATE as usize)
            .map(|n| wave(SPLIT_RATE, n))
            .collect();
        let y = resample(&x, 1000, 40_000);
        assert_eq!(y.len(), 40_000);
        for (n, f) in y.iter().enumerate() {
            let real = wave(RATE, n + 1000);
            assert!(
                (f[0] - real[0]).abs() < 2e-3 && (f[1] - real[1]).abs() < 2e-3,
                "istante {n}"
            );
        }
    }
}
