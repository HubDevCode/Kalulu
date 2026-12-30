//! Curve25519: lo scambio di chiavi X25519 (RFC 7748) con chiavi che si tengono, che `ring` non offre, e
//! la mappa Elligator2 che serve a CPace. I calcoli non cambiano strada secondo i valori segreti.
//! Portato da Meld 1.1.0, `cast/sendspin/Curve25519.kt` (GPL-3.0).

/// Un numero modulo 2^255 - 19, in cinque pezzi da 51 bit.
#[derive(Clone, Copy)]
struct Field([u64; 5]);

const LOW: u64 = (1 << 51) - 1;
const ZERO: Field = Field([0; 5]);
const ONE: Field = Field([1, 0, 0, 0, 0]);
/// Il coefficiente A della curva.
const A: Field = Field([486_662, 0, 0, 0, 0]);

impl Field {
    fn from_bytes(bytes: &[u8; 32]) -> Self {
        let word = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().expect("otto byte"));
        Self([
            word(0) & LOW,
            word(6) >> 3 & LOW,
            word(12) >> 6 & LOW,
            word(19) >> 1 & LOW,
            // Il bit più alto non conta.
            word(24) >> 12 & LOW,
        ])
    }

    fn carry(self) -> Self {
        let mut l = self.0;
        for i in 0..4 {
            l[i + 1] += l[i] >> 51;
            l[i] &= LOW;
        }
        l[0] += 19 * (l[4] >> 51);
        l[4] &= LOW;
        Self(l)
    }

    fn to_bytes(self) -> [u8; 32] {
        let mut l = self.carry().carry().0;
        // Quante volte ci sta ancora il modulo: zero o una.
        let mut q = (l[0] + 19) >> 51;
        for limb in &l[1..] {
            q = (limb + q) >> 51;
        }
        l[0] += 19 * q;
        for i in 0..4 {
            l[i + 1] += l[i] >> 51;
            l[i] &= LOW;
        }
        l[4] &= LOW;
        let words = [
            l[0] | l[1] << 51,
            l[1] >> 13 | l[2] << 38,
            l[2] >> 26 | l[3] << 25,
            l[3] >> 39 | l[4] << 12,
        ];
        let mut out = [0; 32];
        for (to, word) in out.chunks_exact_mut(8).zip(words) {
            to.copy_from_slice(&word.to_le_bytes());
        }
        out
    }

    fn add(self, other: Self) -> Self {
        let mut out = self.0;
        out.iter_mut().zip(other.0).for_each(|(a, b)| *a += b);
        Self(out).carry()
    }

    fn sub(self, other: Self) -> Self {
        // Quattro volte il modulo in più: non si va mai sotto zero.
        const SPARE: [u64; 5] = [4 * (LOW - 18), 4 * LOW, 4 * LOW, 4 * LOW, 4 * LOW];
        let mut out = self.0;
        for i in 0..5 {
            out[i] += SPARE[i] - other.0[i];
        }
        Self(out).carry()
    }

    fn mul(self, other: Self) -> Self {
        let (a, b) = (self.0.map(u128::from), other.0.map(u128::from));
        let mut wide = [0u128; 5];
        for i in 0..5 {
            for j in 0..5 {
                // Ciò che supera 2^255 torna in fondo moltiplicato per 19.
                let again = if i + j >= 5 { 19 } else { 1 };
                wide[(i + j) % 5] += a[i] * b[j] * again;
            }
        }
        let mut out = [0; 5];
        let mut over = 0u128;
        for i in 0..5 {
            let sum = wide[i] + over;
            out[i] = sum as u64 & LOW;
            over = sum >> 51;
        }
        let first = u128::from(out[0]) + over * 19;
        out[0] = first as u64 & LOW;
        out[1] += (first >> 51) as u64;
        Self(out)
    }

    fn square(self) -> Self {
        self.mul(self)
    }

    /// `exponent` è pubblico, dal byte più alto.
    fn pow(self, exponent: &[u8; 32]) -> Self {
        let mut out = ONE;
        for bit in (0..256).rev() {
            out = out.square();
            if exponent[31 - bit / 8] >> (bit % 8) & 1 == 1 {
                out = out.mul(self);
            }
        }
        out
    }

    /// L'inverso; zero resta zero.
    fn invert(self) -> Self {
        let mut exponent = [0xff; 32];
        (exponent[0], exponent[31]) = (0x7f, 0xeb);
        self.pow(&exponent)
    }

    /// 1 se è un quadrato, -1 se non lo è.
    fn legendre(self) -> Self {
        let mut exponent = [0xff; 32];
        (exponent[0], exponent[31]) = (0x3f, 0xf6);
        self.pow(&exponent)
    }
}

fn swap(which: u64, a: &mut Field, b: &mut Field) {
    let mask = 0u64.wrapping_sub(which);
    for (a, b) in a.0.iter_mut().zip(&mut b.0) {
        let change = mask & (*a ^ *b);
        *a ^= change;
        *b ^= change;
    }
}

/// `secret` per il punto `u`.
fn multiply(secret: &[u8; 32], u: &[u8; 32]) -> [u8; 32] {
    let mut k = *secret;
    k[0] &= 248;
    k[31] = k[31] & 127 | 64;
    let x1 = Field::from_bytes(u);
    let (mut x2, mut z2, mut x3, mut z3) = (ONE, ZERO, x1, ONE);
    let mut swapped = 0;
    for bit in (0..255).rev() {
        let now = u64::from(k[bit / 8] >> (bit % 8) & 1);
        swap(swapped ^ now, &mut x2, &mut x3);
        swap(swapped ^ now, &mut z2, &mut z3);
        swapped = now;
        let (a, b) = (x2.add(z2), x2.sub(z2));
        let (aa, bb) = (a.square(), b.square());
        let e = aa.sub(bb);
        let da = x3.sub(z3).mul(a);
        let cb = x3.add(z3).mul(b);
        x3 = da.add(cb).square();
        z3 = da.sub(cb).square().mul(x1);
        x2 = aa.mul(bb);
        z2 = e.mul(aa.add(Field([121_665, 0, 0, 0, 0]).mul(e)));
    }
    swap(swapped, &mut x2, &mut x3);
    swap(swapped, &mut z2, &mut z3);
    x2.mul(z2.invert()).to_bytes()
}

/// La chiave in comune; `None` se quella dell'altro è un punto che dà sempre zero.
pub fn agree(secret: &[u8; 32], public: &[u8; 32]) -> Option<[u8; 32]> {
    let shared = multiply(secret, public);
    (shared.iter().fold(0, |all, b| all | b) != 0).then_some(shared)
}

pub fn public(secret: &[u8; 32]) -> [u8; 32] {
    let mut base = [0; 32];
    base[0] = 9;
    multiply(secret, &base)
}

/// Da 32 byte a caso a un punto della curva, come vuole CPace.
pub fn elligator2(bytes: &[u8; 32]) -> [u8; 32] {
    let r = Field::from_bytes(bytes);
    let below = r.square().add(r.square()).add(ONE);
    let v = ZERO.sub(A).mul(below.invert());
    let on_curve = v.square().mul(v).add(A.mul(v.square())).add(v).legendre();
    let half_a = Field([486_662 / 2, 0, 0, 0, 0]);
    on_curve.mul(v).sub(ONE.sub(on_curve).mul(half_a)).to_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::agreement;

    fn hex(text: &str) -> [u8; 32] {
        let byte = |i: usize| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).unwrap();
        std::array::from_fn(byte)
    }

    #[test]
    fn come_nella_rfc_7748() {
        let k = hex("a546e36bf0527c9d3b16154b82465edd62144c0ac1fc5a18506a2244ba449ac4");
        let u = hex("e6db6867583030db3594c1a424b15f7c726624ec26b3353b10a903a6d0ab1c4c");
        let out = hex("c3da55379de9c6908e94ea4df28d084f32eccf03491c71f754b4075577a28552");
        assert_eq!(multiply(&k, &u), out);
        // Il bit alto del punto si ignora.
        let k = hex("4b66e9d4d1b4673c5ad22691957d6af5c11b6421e0ea01d42ca4169e7918ba0d");
        let u = hex("e5210f12786811d3f4b7959d0538ae2c31dbe7106fc03c3efc4cd549c715a493");
        let out = hex("95cbde9476e8907d7aade45cb4b873f88b595a68799fa152e6f8f7647aac7957");
        assert_eq!(multiply(&k, &u), out);
        // Tutti in fila, mille volte.
        let mut k = hex("0900000000000000000000000000000000000000000000000000000000000000");
        let mut u = k;
        for _ in 0..1000 {
            (k, u) = (multiply(&k, &u), k);
        }
        assert_eq!(k, hex("684cf59ba83309552800ef566f2f4d3c1c3887c49360e3875f2eb94d99532c51"));
        assert_eq!(agree(&k, &[0; 32]), None);
    }

    #[test]
    fn d_accordo_con_ring() {
        let random = ring::rand::SystemRandom::new();
        for _ in 0..50 {
            let theirs = agreement::EphemeralPrivateKey::generate(&agreement::X25519, &random).unwrap();
            let their_public: [u8; 32] = theirs.compute_public_key().unwrap().as_ref().try_into().unwrap();
            let mine: [u8; 32] = crate::random();
            let my_public = agreement::UnparsedPublicKey::new(&agreement::X25519, public(&mine));
            let shared = agreement::agree_ephemeral(theirs, &my_public, <[u8]>::to_vec).unwrap();
            assert_eq!(agree(&mine, &their_public).unwrap().to_vec(), shared);
        }
    }

    #[test]
    fn i_numeri_vicini_al_modulo() {
        // 2^255 - 19 vale zero, uno in più vale uno.
        let mut p = [0xff; 32];
        (p[0], p[31]) = (0xed, 0x7f);
        assert_eq!(Field::from_bytes(&p).to_bytes(), [0; 32]);
        p[0] = 0xee;
        assert_eq!(Field::from_bytes(&p).to_bytes(), ONE.to_bytes());
        assert_eq!(ZERO.sub(ONE).add(ONE).to_bytes(), [0; 32]);
        let x = Field::from_bytes(&[0x5a; 32]);
        assert_eq!(x.mul(x.invert()).to_bytes(), ONE.to_bytes());
    }
}
