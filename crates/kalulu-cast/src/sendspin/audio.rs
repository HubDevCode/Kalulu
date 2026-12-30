//! Il suono da mandare: pezzi di 20 ms in FLAC o PCM. Portato da Meld 1.1.0, `cast/sendspin/SendspinAudio.kt` (GPL-3.0).

use super::flac::{self, Flac};
use super::wire::Fields;
use super::{Fault, Problem};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kalulu_player::Opened;
use kalulu_player::decoder::Decoder;
use serde_json::{Value, json};

pub const CHUNK_MS: u64 = 20;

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

    fn max_chunk(&self) -> usize {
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

/// Il brano già decodificato, un pezzo alla volta.
pub struct Pcm {
    decoder: Decoder,
    ready: Vec<[f32; 2]>,
    over: bool,
}

fn broken<E>(_: E) -> Fault {
    Problem::PlaybackFailed.into()
}

impl Pcm {
    pub fn open(opened: &Opened, position_ms: u64, rate: u32) -> Result<Self, Fault> {
        let mut decoder = Decoder::stereo(opened.media().map_err(broken)?, rate).map_err(broken)?;
        if position_ms > 0 {
            decoder.seek(position_ms).map_err(broken)?;
        }
        Ok(Self { decoder, ready: Vec::new(), over: false })
    }

    /// I prossimi `frames` istanti, col silenzio in fondo al brano. `None` se è finito.
    pub fn chunk(&mut self, frames: usize) -> Result<Option<Vec<[i16; 2]>>, Fault> {
        while !self.over && self.ready.len() < frames {
            self.over = !self.decoder.next(&mut self.ready).map_err(broken)?;
        }
        if self.ready.is_empty() {
            return Ok(None);
        }
        let len = frames.min(self.ready.len());
        let mut out: Vec<[i16; 2]> = self.ready.drain(..len).map(|f| f.map(|s| (s * 32_768.0).round() as i16)).collect();
        out.resize(frames, [0; 2]);
        Ok(Some(out))
    }
}
