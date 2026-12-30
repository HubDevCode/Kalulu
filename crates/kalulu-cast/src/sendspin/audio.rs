//! Il suono da mandare: pezzi di 20 ms in FLAC o PCM. Portato da Meld 1.1.0, `cast/sendspin/SendspinAudio.kt` (GPL-3.0).

use super::flac::{self, Flac};
use super::wire::Fields;
use super::Fault;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

pub const CHUNK_MS: u64 = 20;
/// Quanti istanti del motore in un pezzo, qualunque sia il formato.
pub const BLOCK: usize = kalulu_player::RATE as usize * CHUNK_MS as usize / 1000;

pub type Frame = [f32; 2];

#[derive(Debug, Clone, PartialEq)]
pub struct Format {
    pub codec: String,
    pub rate: u32,
    pub channels: u32,
    pub bits: u32,
}

impl Format {
    /// `None` se è un formato che qui non si conosce.
    pub fn read(value: &Value) -> Result<Option<Self>, Fault> {
        let codec = value.text("codec")?;
        if codec != "flac" && codec != "pcm" {
            return Ok(None);
        }
        let number = |key| value.number(key).map(|n| n.clamp(0, 1 << 24) as u32);
        Ok(Some(Self { codec: codec.into(), rate: number("sample_rate")?, channels: number("channels")?, bits: number("bit_depth")? }))
    }

    fn can_make(&self) -> bool {
        matches!(self.rate, 44_100 | 48_000) && matches!(self.channels, 1 | 2) && matches!(self.bits, 16 | 24)
    }

    /// Vero se si sa fare e se un pezzo sta nella memoria della cassa.
    pub fn fits(&self, capacity: usize, header: usize) -> bool {
        self.can_make() && self.max_chunk() + header <= capacity
    }

    /// Quanti istanti in un pezzo.
    pub fn frames(&self) -> usize {
        self.rate as usize * CHUNK_MS as usize / 1000
    }

    pub fn max_chunk(&self) -> usize {
        let over = if self.codec == "flac" { flac::MAX_OVERHEAD } else { 0 };
        self.frames() * (self.channels * self.bits / 8) as usize + over
    }
}

pub struct Encoder {
    pub format: Format,
    flac: Option<Flac>,
}

impl Encoder {
    pub fn new(format: Format) -> Self {
        let flac = (format.codec == "flac").then(|| Flac::new(&format, format.frames()));
        Self { format, flac }
    }

    /// Il formato come si annuncia all'altro.
    pub fn describe(&self) -> Value {
        let f = &self.format;
        let mut out = json!({"codec": f.codec, "sample_rate": f.rate, "channels": f.channels, "bit_depth": f.bits});
        if let Some(flac) = &self.flac {
            out["codec_header"] = STANDARD.encode(flac.header()).into();
        }
        out
    }

    /// `stereo` ha [`Format::frames`] istanti.
    pub fn encode(&mut self, stereo: &[[i16; 2]]) -> Vec<u8> {
        let samples: Vec<i16> = if self.format.channels == 2 {
            stereo.as_flattened().to_vec()
        } else {
            stereo.iter().map(|[l, r]| ((i32::from(*l) + i32::from(*r)) / 2) as i16).collect()
        };
        if let Some(flac) = &mut self.flac {
            return flac.encode(&samples);
        }
        let empty = self.format.bits as usize / 8 - 2;
        let mut out = Vec::with_capacity(samples.len() * (2 + empty));
        for sample in samples {
            out.resize(out.len() + empty, 0);
            out.extend(sample.to_le_bytes());
        }
        out
    }
}

/// Dal suono del motore ai campioni del formato, un pezzo alla volta.
#[derive(Default)]
pub struct Shaper {
    /// Gli ultimi istanti del pezzo di prima: servono a passare a 44100 senza giunte.
    last: [Frame; 3],
}

impl Shaper {
    /// `block` ha [`BLOCK`] istanti; ne escono [`Format::frames`].
    pub fn shape(&mut self, block: &[Frame], format: &Format) -> Vec<[i16; 2]> {
        let sample = |s: f32| (s * 32_768.0).round() as i16;
        if format.frames() == block.len() {
            return block.iter().map(|f| f.map(sample)).collect();
        }
        let all = [&self.last[..], block].concat();
        self.last.copy_from_slice(&all[block.len()..]);
        let step = block.len() as f64 / format.frames() as f64;
        (0..format.frames())
            .map(|i| {
                let at = i as f64 * step;
                let (k, t) = (at as usize, at.fract() as f32);
                [0, 1].map(|c| {
                    let [a, b, d, e] = [0, 1, 2, 3].map(|n| all[k + n][c]);
                    let (one, two, three) = ((d - a) / 2.0, a - 2.5 * b + 2.0 * d - e / 2.0, (e - a) / 2.0 + 1.5 * (b - d));
                    sample(((three * t + two) * t + one) * t + b)
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_44100_resta_la_stessa_nota_senza_giunte() {
        let format = Format { codec: "pcm".into(), rate: 44_100, channels: 2, bits: 16 };
        let note = |i: usize, rate: f32| (i as f32 / rate * 440.0 * std::f32::consts::TAU).sin() * 0.5;
        let mut shaper = Shaper::default();
        let sound: Vec<Frame> = (0..BLOCK * 5).map(|i| [note(i, 48_000.0), 0.0]).collect();
        let out: Vec<[i16; 2]> = sound.chunks(BLOCK).flat_map(|b| shaper.shape(b, &format)).collect();
        assert_eq!(out.len(), 882 * 5);
        // Due istanti di ritardo, per guardare avanti.
        let late = 2.0 / 48_000.0;
        for (i, f) in out.iter().enumerate().skip(10) {
            let wanted = ((i as f32 / 44_100.0 - late) * 440.0 * std::f32::consts::TAU).sin() * 0.5;
            assert!((f32::from(f[0]) / 32_768.0 - wanted).abs() < 0.002, "{i}");
        }
    }
}
