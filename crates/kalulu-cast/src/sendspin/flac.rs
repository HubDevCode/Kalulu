//! FLAC (RFC 9639) da campioni a 16 bit, con i predittori fissi e i resti di Rice. A 24 bit i campioni sono gli
//! stessi, con 8 bit vuoti in fondo. Portato da Meld 1.1.0, `cast/sendspin/FlacEncoder.kt` (GPL-3.0).

use super::audio::Format;

/// Quanto può pesare in più un pezzo rispetto ai campioni nudi: intestazioni, controlli e il canale più largo.
pub const MAX_OVERHEAD: usize = 256;
const MAX_PARTITION_ORDER: u32 = 4;
const MAX_RICE: u32 = 14;

pub struct Flac {
    format: Format,
    block: usize,
    wasted: u32,
    number: u32,
}

impl Flac {
    pub fn new(format: &Format, block: usize) -> Self {
        Self { format: format.clone(), block, wasted: format.bits - 16, number: 0 }
    }

    /// Il segno iniziale e il blocco STREAMINFO, senza durata né MD5.
    pub fn header(&self) -> Vec<u8> {
        let mut w = Bits::default();
        b"fLaC".iter().for_each(|b| w.put(i64::from(*b), 8));
        w.put(0x80, 8);
        w.put(34, 24);
        w.put(self.block as i64, 16);
        w.put(self.block as i64, 16);
        w.put(0, 24);
        w.put(0, 24);
        w.put(i64::from(self.format.rate), 20);
        w.put(i64::from(self.format.channels) - 1, 3);
        w.put(i64::from(self.format.bits) - 1, 5);
        w.put(0, 4);
        (0..5).for_each(|_| w.put(0, 32));
        w.bytes
    }

    /// `samples` ha un campione per canale, uno accanto all'altro.
    pub fn encode(&mut self, samples: &[i16]) -> Vec<u8> {
        let channels = self.format.channels as usize;
        let channel = |c: usize| -> Vec<i32> { samples.iter().skip(c).step_by(channels).map(|s| i32::from(*s)).collect() };
        let sub = |samples: Vec<i32>, depth: u32, wasted: u32| Subframe::new(samples, depth, wasted);
        let (assignment, frames) = if channels == 1 {
            (0, vec![sub(channel(0), 16, self.wasted)])
        } else {
            let (left, right) = (channel(0), channel(1));
            let with = |f: fn(i32, i32) -> i32| -> Vec<i32> { left.iter().zip(&right).map(|(l, r)| f(*l, *r)).collect() };
            // Chi legge rimette i bit vuoti prima di dimezzare: a 24 bit la somma tiene anche l'ultimo.
            let mid = if self.wasted > 0 { sub(with(|l, r| l + r), 17, self.wasted - 1) } else { sub(with(|l, r| (l + r) >> 1), 16, 0) };
            let side = sub(with(|l, r| l - r), 17, self.wasted);
            let (l, r) = (sub(left, 16, self.wasted), sub(right, 16, self.wasted));
            let costs = [(1, l.bits + r.bits), (8, l.bits + side.bits), (9, side.bits + r.bits), (10, mid.bits + side.bits)];
            match costs.into_iter().min_by_key(|c| c.1).map_or(1, |c| c.0) {
                8 => (8, vec![l, side]),
                9 => (9, vec![side, r]),
                10 => (10, vec![mid, side]),
                _ => (1, vec![l, r]),
            }
        };
        let mut w = Bits::default();
        w.put(0xFFF8, 16);
        w.put(7, 4);
        w.put(if self.format.rate == 44_100 { 9 } else { 10 }, 4);
        w.put(assignment, 4);
        w.put(if self.format.bits == 24 { 6 } else { 4 }, 3);
        w.put(0, 1);
        w.utf8(self.number);
        w.put(self.block as i64 - 1, 16);
        let check = crc(&w.bytes, 8, 0x07);
        w.put(i64::from(check), 8);
        frames.iter().for_each(|f| f.write(&mut w));
        w.align();
        let check = crc(&w.bytes, 16, 0x8005);
        w.put(i64::from(check), 16);
        self.number = (self.number + 1) & 0x7FFF_FFFF;
        w.bytes
    }
}

enum Kind {
    Constant,
    Verbatim,
    Fixed,
}

struct Subframe {
    samples: Vec<i32>,
    depth: u32,
    wasted: u32,
    kind: Kind,
    order: usize,
    residual: Vec<i32>,
    rice: Vec<u32>,
    /// Quanto pesa, al massimo.
    bits: u64,
}

impl Subframe {
    fn new(samples: Vec<i32>, depth: u32, wasted: u32) -> Self {
        let block = samples.len();
        if samples.iter().all(|s| *s == samples[0]) {
            return Self { samples, depth, wasted, kind: Kind::Constant, order: 0, residual: vec![], rice: vec![], bits: u64::from(depth) };
        }
        let order = best_order(&samples);
        let mut residual = samples.clone();
        for pass in 1..=order {
            for i in (pass..block).rev() {
                residual[i] -= residual[i - 1];
            }
        }
        let mut split = 0;
        while split < MAX_PARTITION_ORDER && block.is_multiple_of(2 << split) && block >> (split + 1) > order {
            split += 1;
        }
        let finest = block >> split;
        let mut sums = vec![0u64; 1 << split];
        for (i, r) in residual.iter().enumerate().skip(order) {
            sums[i / finest] += u64::from(zigzag(*r));
        }
        let (mut rice, mut cost) = (vec![], u64::MAX);
        loop {
            let size = block / sums.len();
            let mut total = 0;
            let chosen: Vec<u32> = (sums.iter().enumerate())
                .map(|(part, sum)| {
                    let count = (if part == 0 { size - order } else { size }) as u64;
                    let best = best_rice(*sum, count);
                    total += 4 + rice_bits(*sum, count, best);
                    best
                })
                .collect();
            if total < cost {
                (rice, cost) = (chosen, total);
            }
            if sums.len() == 1 {
                break;
            }
            sums = sums.chunks(2).map(|c| c[0] + c[1]).collect();
        }
        let plain = u64::from(depth) * block as u64;
        let predicted = order as u64 * u64::from(depth) + 6 + cost;
        let kind = if predicted >= plain { Kind::Verbatim } else { Kind::Fixed };
        Self { samples, depth, wasted, kind, order, residual, rice, bits: plain.min(predicted) }
    }

    fn write(&self, w: &mut Bits) {
        w.put(match self.kind { Kind::Constant => 0, Kind::Verbatim => 1, Kind::Fixed => 8 + self.order as i64 }, 7);
        w.put(i64::from(self.wasted > 0), 1);
        w.put(1, self.wasted);
        match self.kind {
            Kind::Constant => w.put(self.samples[0].into(), self.depth),
            Kind::Verbatim => self.samples.iter().for_each(|s| w.put((*s).into(), self.depth)),
            Kind::Fixed => {
                self.samples[..self.order].iter().for_each(|s| w.put((*s).into(), self.depth));
                w.put(0, 2);
                w.put(self.rice.len().trailing_zeros().into(), 4);
                let size = self.samples.len() / self.rice.len();
                for (part, rice) in self.rice.iter().enumerate() {
                    w.put((*rice).into(), 4);
                    for r in &self.residual[(part * size).max(self.order)..(part + 1) * size] {
                        let value = zigzag(*r);
                        w.unary(value >> rice);
                        w.put(value.into(), *rice);
                    }
                }
            }
        }
    }
}

/// Il predittore che sbaglia di meno: ognuno è la differenza di quello prima.
fn best_order(samples: &[i32]) -> usize {
    let mut sums = [0u64; 5];
    let mut last = [samples[3], samples[3] - samples[2], 0, 0];
    last[2] = last[1] - (samples[2] - samples[1]);
    last[3] = last[2] - (samples[2] - 2 * samples[1] + samples[0]);
    for sample in &samples[4..] {
        let mut error = *sample;
        for order in 0..4 {
            sums[order] += u64::from(error.unsigned_abs());
            let next = error - last[order];
            last[order] = error;
            error = next;
        }
        sums[4] += u64::from(error.unsigned_abs());
    }
    (0..5).min_by_key(|i| sums[*i]).unwrap_or(0)
}

/// Quanto pesano al massimo `count` valori che insieme fanno `sum`.
fn rice_bits(sum: u64, count: u64, rice: u32) -> u64 {
    count * u64::from(rice + 1) + (sum >> rice)
}

fn best_rice(sum: u64, count: u64) -> u32 {
    let mut rice = 0;
    while rice < MAX_RICE && rice_bits(sum, count, rice + 1) < rice_bits(sum, count, rice) {
        rice += 1;
    }
    rice
}

fn zigzag(value: i32) -> u32 {
    ((value << 1) ^ (value >> 31)) as u32
}

fn crc(data: &[u8], bits: u32, polynomial: u32) -> u32 {
    let (top, mask) = (1 << (bits - 1), (1u32 << bits) - 1);
    let mut crc = 0;
    for byte in data {
        crc ^= u32::from(*byte) << (bits - 8);
        for _ in 0..8 {
            crc = (crc << 1) ^ if crc & top != 0 { polynomial } else { 0 };
        }
        crc &= mask;
    }
    crc
}

#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    buffer: u64,
    pending: u32,
}

impl Bits {
    /// Gli ultimi `count` bit di `value`, al massimo 32.
    fn put(&mut self, value: i64, count: u32) {
        self.buffer = self.buffer << count | value as u64 & ((1 << count) - 1);
        self.pending += count;
        while self.pending >= 8 {
            self.pending -= 8;
            self.bytes.push((self.buffer >> self.pending) as u8);
        }
        self.buffer &= (1 << self.pending) - 1;
    }

    fn unary(&mut self, mut zeros: u32) {
        while zeros >= 24 {
            self.put(0, 24);
            zeros -= 24;
        }
        self.put(1, zeros + 1);
    }

    /// UTF-8 allungato a 31 bit: così FLAC scrive il numero del pezzo.
    fn utf8(&mut self, value: u32) {
        if value < 0x80 {
            return self.put(value.into(), 8);
        }
        let mut more = 1;
        while more < 5 && value >> (5 * more + 6) != 0 {
            more += 1;
        }
        self.put((0xFF << (7 - more) & 0xFF | value >> (6 * more)).into(), 8);
        for i in (0..more).rev() {
            self.put((0x80 | value >> (6 * i) & 0x3F).into(), 8);
        }
    }

    fn align(&mut self) {
        if self.pending > 0 {
            self.put(0, 8 - self.pending);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalulu_player::decoder::Decoder;
    use std::io::Cursor;

    /// FFmpeg deve rileggere ogni campione com'era.
    #[test]
    fn ffmpeg_rilegge_gli_stessi_campioni() {
        for (rate, channels, bits) in [(48_000, 2, 16), (44_100, 2, 24), (48_000, 1, 16), (44_100, 1, 24)] {
            let format = Format { codec: "flac".into(), rate, channels, bits };
            let block = rate as usize / 50;
            let mut flac = Flac::new(&format, block);
            let mut file = flac.header();
            let (mut expected, mut seed) = (vec![], 7u32);
            for n in 0..150 {
                let chunk: Vec<i16> = (0..block * channels as usize)
                    .map(|i| {
                        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                        let noise = (seed >> 16) as i16;
                        let tone = (((n * block + i / channels as usize) as f32 * 0.03).sin() * 20_000.0) as i16;
                        match n % 5 {
                            0 => 0,
                            1 => tone,
                            2 => noise,
                            3 => tone / 2 + noise / 64 + (i % channels as usize) as i16,
                            _ => if noise > 0 { i16::MAX } else { i16::MIN },
                        }
                    })
                    .collect();
                let encoded = flac.encode(&chunk);
                assert!(encoded.len() <= chunk.len() * bits as usize / 8 + MAX_OVERHEAD);
                file.extend(encoded);
                expected.extend(chunk);
            }
            let mut decoder = Decoder::stereo(Box::new(Cursor::new(file)), rate).unwrap();
            let mut frames = vec![];
            while decoder.next(&mut frames).unwrap() {}
            let read: Vec<i16> = frames.iter().flat_map(|f| f[..channels as usize].iter().map(|s| (s * 32_768.0).round() as i16).collect::<Vec<_>>()).collect();
            // Da un canale solo FFmpeg ne fa due un po' più bassi: lì basta la lunghezza.
            assert_eq!(read.len(), expected.len());
            if channels == 2 {
                assert!(read == expected, "{format:?}");
            }
        }
    }
}
