//! I codici di Spotify: 23 barre, ognuna alta uno di otto livelli. La prima e l'ultima sono sempre le più basse
//! e quella in mezzo la più alta: servono da metro. Le altre venti portano 60 bit, cioè un numero di 37 bit con
//! 8 di controllo e il resto di correzione. Che cosa ci sia dietro al numero lo sa solo Spotify.
//!
//! Come sono fatti l'hanno ricostruito Peter Boone e altri: <https://boonepeter.github.io/posts/spotify-codes-part-2>.

mod qr;
mod see;

pub use qr::find as find_qr;
pub use see::{Look, find};

pub const BARS: usize = 23;
/// La barra alta che fa da riferimento.
const MIDDLE: usize = 11;
const DATA: usize = 45;
const SENT: usize = 60;
/// I bit che si combinano per la correzione, dal più nuovo al più vecchio.
const TAPS: [[u8; 7]; 2] = [[1, 0, 1, 1, 0, 1, 1], [1, 1, 1, 1, 0, 0, 1]];
/// Oltre questa distanza dalle altezze giuste non è un codice, è un caso.
const FARTHEST: f32 = 3.0;

/// Un codice letto. `distance` dice quanto le barre viste erano lontane da quelle giuste: zero è perfetto.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Code {
    pub number: u64,
    pub distance: f32,
}

fn check(number: u64) -> u8 {
    number.to_le_bytes()[..5].iter().fold(0, |sum, byte| {
        (0..8).fold(sum ^ byte, |s, _| if s & 0x80 != 0 { s << 1 ^ 0x07 } else { s << 1 })
    })
}

fn data(number: u64) -> [u8; DATA] {
    let check = !check(number);
    std::array::from_fn(|i| if i < 37 { (number >> i & 1) as u8 } else { check >> (i - 37) & 1 })
}

/// Il posto di ogni bit delle barre tra i 90 che produce la correzione: uno su tre non si manda, e quelli
/// rimasti sono sparpagliati, così una barra illeggibile non ne rovina tre di fila.
fn place(sent: usize) -> usize {
    let kept = sent * 7 % SENT;
    kept / 2 * 3 + kept % 2
}

/// Le altezze delle barre di un codice, da 0 a 7.
pub fn heights(number: u64) -> [u8; BARS] {
    let data = data(number);
    let bit = |sent: usize| {
        let (at, taps) = (place(sent) / 2, TAPS[place(sent) % 2]);
        (0..7).fold(0, |sum, back| sum ^ (data[(at + DATA - back) % DATA] & taps[back]))
    };
    let mut all = [0; BARS];
    all[MIDDLE] = 7;
    for bar in 0..20 {
        // Il codice di Gray al contrario.
        let gray = bit(bar * 3) << 2 | bit(bar * 3 + 1) << 1 | bit(bar * 3 + 2);
        all[slot(bar)] = gray ^ gray >> 1 ^ gray >> 2;
    }
    all
}

/// Dove sta, tra le 23, una delle venti barre che portano il codice.
fn slot(bar: usize) -> usize {
    if bar < 10 { bar + 1 } else { bar + 2 }
}

/// Il codice più vicino alle altezze viste, anche se alcune sono sbagliate o mancano.
pub fn read(seen: &[Option<f32>; BARS]) -> Option<Code> {
    // Quanto costa credere che ogni bit sia zero o uno. Quelli non mandati non dicono niente.
    let mut cost = [[0f32; 2]; DATA * 2];
    for bar in 0..20 {
        let Some(height) = seen[slot(bar)] else { continue };
        for part in 0..3 {
            let mut both = [f32::MAX; 2];
            for level in 0..8u8 {
                let bit = usize::from((level ^ level >> 1) >> (2 - part) & 1);
                both[bit] = both[bit].min((height - f32::from(level)).powi(2));
            }
            let least = both[0].min(both[1]);
            cost[place(bar * 3 + part)] = both.map(|c| (c - least).min(4.0));
        }
    }
    // Che cosa esce da ogni passo: lo stato sono gli ultimi sei bit, il più nuovo in fondo.
    let mut steps = [[0f32; 128]; DATA];
    for (at, step) in steps.iter_mut().enumerate() {
        for (bits, total) in step.iter_mut().enumerate() {
            *total = (0..2).map(|side| cost[at * 2 + side][(0..7).fold(0, |s, back| s ^ (bits >> back & usize::from(TAPS[side][back])))]).sum();
        }
    }
    // Il codice si morde la coda: comincia dallo stato in cui finisce, e si provano tutti.
    let mut best: Option<Code> = None;
    for start in 0..64 {
        let mut reach = [f32::INFINITY; 64];
        reach[start] = 0.0;
        let mut came = [[0u8; 64]; DATA];
        for (step, came) in steps.iter().zip(&mut came) {
            let mut next = [f32::INFINITY; 64];
            // Sette bit: lo stato di prima e quello nuovo, in fondo.
            for bits in 0..128 {
                let total = reach[bits >> 1] + step[bits];
                if total < next[bits & 63] {
                    next[bits & 63] = total;
                    came[bits & 63] = (bits >> 1) as u8;
                }
            }
            reach = next;
        }
        let distance = reach[start];
        if distance > FARTHEST || best.is_some_and(|b| b.distance <= distance) {
            continue;
        }
        let (mut state, mut bits) = (start, [0u8; DATA]);
        for at in (0..DATA).rev() {
            bits[at] = (state & 1) as u8;
            state = usize::from(came[at][state]);
        }
        let number = (0..37).fold(0, |n, i| n | u64::from(bits[i]) << i);
        if data(number) == bits {
            best = Some(Code { number, distance });
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Codici veri, con le altezze delle immagini di Spotify.
    const KNOWN: [(u64, [u8; BARS]); 3] = [
        (26560102031, [0, 6, 6, 0, 7, 6, 0, 2, 2, 3, 1, 7, 0, 7, 6, 4, 6, 1, 4, 7, 4, 1, 0]),
        (67775490487, [0, 2, 6, 7, 1, 7, 0, 0, 0, 0, 4, 7, 1, 7, 3, 4, 2, 7, 5, 6, 5, 6, 0]),
        (57639171874, [0, 5, 7, 4, 1, 4, 6, 6, 0, 2, 4, 7, 3, 4, 6, 7, 5, 5, 6, 0, 5, 0, 0]),
    ];

    fn seen(heights: [u8; BARS]) -> [Option<f32>; BARS] {
        heights.map(|h| Some(f32::from(h)))
    }

    #[test]
    fn real_codes() {
        for (number, bars) in KNOWN {
            assert_eq!(heights(number), bars);
            assert_eq!(read(&seen(bars)), Some(Code { number, distance: 0.0 }));
        }
    }

    #[test]
    fn wrong_and_missing_bars_are_repaired() {
        for (number, bars) in KNOWN {
            for at in (1..22).filter(|at| *at != MIDDLE) {
                let mut some = seen(bars);
                some[at] = None;
                assert_eq!(read(&some).map(|c| c.number), Some(number), "senza la barra {at}");
                some[at] = Some(if bars[at] < 7 { f32::from(bars[at]) + 1.0 } else { 6.0 });
                assert_eq!(read(&some).map(|c| c.number), Some(number), "barra {at} sbagliata di uno");
            }
        }
    }

    #[test]
    fn random_bars_are_rarely_a_code() {
        let mut dice = 7u64;
        let mut hits = 0;
        for _ in 0..3000 {
            let bars = std::array::from_fn(|_| {
                dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                Some((dice >> 61) as f32)
            });
            hits += usize::from(read(&bars).is_some());
        }
        assert!(hits <= 30, "{hits} su 3000");
    }
}
