//! Le chiavi di un collegamento: ognuno mostra prima l'impronta della sua chiave e poi la chiave,
//! così il codice di sei cifre che si confronta a occhio non si può forzare.

use kalulu_lang::tr;
use crate::wire::{Identity, VERSION};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::agreement::{ECDH_P256, EphemeralPrivateKey, UnparsedPublicKey, agree_ephemeral};
use ring::rand::{SecureRandom, SystemRandom};
use ring::{digest, hmac};

const LABEL: &str = "metrolist-device-connect-v2";
/// Quello che precede il punto in una chiave pubblica P-256 scritta come X.509.
const SPKI: [u8; 26] = [
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
    0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];
pub const NONCE: usize = 16;
const MAX_KEY: usize = 512;

pub type Key = [u8; 32];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Initiator,
    Responder,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Self::Initiator => "initiator",
            Self::Responder => "responder",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Initiator => Self::Responder,
            Self::Responder => Self::Initiator,
        }
    }
}

pub fn encode(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

/// Accetta solo il modo giusto di scrivere quei byte.
pub fn decode(text: &str) -> Option<Vec<u8>> {
    STANDARD.decode(text).ok().filter(|b| encode(b) == text)
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .expect("niente numeri casuali dal sistema");
    bytes
}

pub fn sha256(data: &[u8]) -> Key {
    let mut out = [0; 32];
    out.copy_from_slice(digest::digest(&digest::SHA256, data).as_ref());
    out
}

pub fn hmac(key: &[u8], data: &[u8]) -> Key {
    let mut out = [0; 32];
    out.copy_from_slice(hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, key), data).as_ref());
    out
}

fn hkdf(secret: &[u8], salt: &[u8], info: &str) -> Key {
    hmac(&hmac(salt, secret), &[info.as_bytes(), &[1]].concat())
}

/// Ogni parte con la sua lunghezza davanti, così due elenchi diversi non danno mai gli stessi byte.
fn parts(list: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for part in list {
        out.extend((part.len() as u32).to_be_bytes());
        out.extend(*part);
    }
    out
}

pub struct Pair {
    private: EphemeralPrivateKey,
    pub public: Vec<u8>,
}

impl Pair {
    pub fn new() -> Self {
        let private = EphemeralPrivateKey::generate(&ECDH_P256, &SystemRandom::new())
            .expect("niente numeri casuali dal sistema");
        let point = private.compute_public_key().expect(tr("invalid key"));
        let public = [&SPKI, point.as_ref()].concat();
        Self { private, public }
    }

    pub fn agree(self, peer: &[u8]) -> Option<Vec<u8>> {
        let point = peer.strip_prefix(&SPKI)?;
        let peer = UnparsedPublicKey::new(&ECDH_P256, point);
        agree_ephemeral(self.private, &peer, <[u8]>::to_vec).ok()
    }
}

/// Quello con cui un dispositivo si presenta.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub role: Role,
    pub device: String,
    pub nonce: Vec<u8>,
    pub public: Vec<u8>,
}

impl Material {
    pub fn is_valid(&self) -> bool {
        crate::net::is_device_id(&self.device)
            && self.nonce.len() == NONCE
            && (1..=MAX_KEY).contains(&self.public.len())
    }

    pub fn commitment(&self) -> Key {
        sha256(&parts(&[
            format!("{LABEL}/hello-commit").as_bytes(),
            &VERSION.to_be_bytes(),
            self.role.name().as_bytes(),
            self.device.as_bytes(),
            &self.nonce,
            &self.public,
        ]))
    }

    pub fn matches(&self, commitment: &str) -> bool {
        self.is_valid() && decode(commitment).is_some_and(|c| same(&c, &self.commitment()))
    }
}

/// Ci mette lo stesso tempo ovunque sia la differenza.
fn same(a: &[u8], b: &[u8]) -> bool {
    let difference = a.iter().zip(b).fold(0, |d, (x, y)| d | (x ^ y));
    a.len() == b.len() && std::hint::black_box(difference) == 0
}

/// Riassume le due presentazioni: chi si mette in mezzo ne ottiene uno diverso da ogni parte.
pub fn transcript(a: &Material, b: &Material) -> Key {
    let (first, second) = if a.role == Role::Initiator {
        (a, b)
    } else {
        (b, a)
    };
    sha256(&parts(&[
        LABEL.as_bytes(),
        &VERSION.to_be_bytes(),
        &first.commitment(),
        &second.commitment(),
        first.role.name().as_bytes(),
        first.device.as_bytes(),
        &first.nonce,
        &first.public,
        second.role.name().as_bytes(),
        second.device.as_bytes(),
        &second.nonce,
        &second.public,
    ]))
}

/// Come [`transcript`], legando anche quello che i due hanno detto del loro account.
pub fn pairing_transcript(hello: &Key, role: Role, local: &Identity, peer: &Identity) -> Key {
    let (first, second) = if role == Role::Initiator {
        (local, peer)
    } else {
        (peer, local)
    };
    let describe = |i: &Identity| {
        let flags = [i.anonymous, i.resolved, i.has_pair, i.supports_code_pairing];
        parts(&[i.fingerprint.as_bytes(), &flags.map(u8::from)])
    };
    sha256(&parts(&[
        format!("{LABEL}/mutual-code-pairing").as_bytes(),
        hello,
        &describe(first),
        &describe(second),
    ]))
}

pub fn traffic_key(shared: &[u8], transcript: &Key, sender: Role) -> Key {
    hkdf(shared, transcript, &format!("{LABEL}/{}", sender.name()))
}

pub fn pair_secret(shared: &[u8], transcript: &Key) -> Key {
    hkdf(shared, transcript, &format!("{LABEL}/pair-secret"))
}

/// Il codice da confrontare sui due schermi.
pub fn code(secret: &Key) -> String {
    let bytes = hmac(secret, format!("{LABEL}/sas").as_bytes());
    let value = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    format!("{:06}", value % 1_000_000)
}

/// Chi dice che cosa a chi: senza tutto questo una prova si potrebbe rimandare indietro.
pub struct Claim<'a> {
    pub phase: &'a str,
    pub role: Role,
    pub from: &'a str,
    pub to: &'a str,
    pub transcript: &'a Key,
}

impl Claim<'_> {
    pub fn prove(&self, secret: &[u8]) -> String {
        let data = parts(&[
            LABEL.as_bytes(),
            self.phase.as_bytes(),
            self.role.name().as_bytes(),
            self.from.as_bytes(),
            self.to.as_bytes(),
            self.transcript,
        ]);
        encode(&hmac(secret, &data))
    }

    pub fn check(&self, secret: &[u8], proof: &str) -> bool {
        same(self.prove(secret).as_bytes(), proof.as_bytes())
    }
}

/// L'impronta dell'account: dice solo se due dispositivi hanno lo stesso.
pub fn fingerprint(account: &str) -> String {
    encode(&sha256(
        format!("{LABEL}/account-scope/{account}").as_bytes(),
    ))
}

fn cipher(key: &Key) -> LessSafeKey {
    LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).expect("chiave di lunghezza sbagliata"))
}

fn label(kind: &str, seq: i64) -> Aad<Vec<u8>> {
    Aad::from(format!("{LABEL}:{kind}:{seq}").into_bytes())
}

pub fn seal(key: &Key, kind: &str, seq: i64, text: &str) -> String {
    let nonce: [u8; NONCE_LEN] = random();
    let mut data = text.as_bytes().to_vec();
    cipher(key)
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            label(kind, seq),
            &mut data,
        )
        .expect(tr("message too long"));
    encode(&[&nonce[..], &data].concat())
}

pub fn open(key: &Key, kind: &str, seq: i64, payload: &str) -> Option<String> {
    let mut data = decode(payload)?;
    let (nonce, body) = data.split_first_chunk_mut::<NONCE_LEN>()?;
    let nonce = Nonce::assume_unique_for_key(*nonce);
    let plain = cipher(key)
        .open_in_place(nonce, label(kind, seq), body)
        .ok()?;
    String::from_utf8(plain.to_vec()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn material(role: Role, device: &str, fill: u8) -> Material {
        Material {
            role,
            device: device.into(),
            nonce: vec![fill; NONCE],
            public: vec![fill + 1; 33],
        }
    }

    #[test]
    fn le_due_parti_trovano_lo_stesso_segreto() {
        let (a, b) = (Pair::new(), Pair::new());
        let (pa, pb) = (a.public.clone(), b.public.clone());
        assert_eq!(pa.len(), 91);
        assert_eq!(a.agree(&pb), b.agree(&pa));
        assert!(Pair::new().agree(&[4; 91]).is_none());
    }

    #[test]
    fn hkdf_segue_lo_standard() {
        let salt: Vec<u8> = (0..13).collect();
        let info: Vec<u8> = (0xf0..=0xf9).collect();
        let out = hmac(&hmac(&salt, &[0x0b; 22]), &[&info[..], &[1]].concat());
        let hex: String = out.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf"
        );
    }

    #[test]
    fn un_messaggio_cambiato_non_si_apre() {
        let sealed = seal(&[1; 32], "ping", 1, "segreto");
        assert_eq!(
            open(&[1; 32], "ping", 1, &sealed).as_deref(),
            Some("segreto")
        );
        assert!(open(&[2; 32], "ping", 1, &sealed).is_none());
        assert!(open(&[1; 32], "pong", 1, &sealed).is_none());
        assert!(open(&[1; 32], "ping", 2, &sealed).is_none());
        assert!(open(&[1; 32], "ping", 1, "AAAA").is_none());
    }

    #[test]
    fn base64_solo_nella_forma_giusta() {
        assert_eq!(decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(decode("").unwrap(), b"");
        for bad in ["aGV!sbG8=", "a===", "aGVsbG8", "Zh=="] {
            assert!(decode(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn l_impronta_della_chiave_lega_tutto() {
        let m = material(Role::Initiator, "uno", 1);
        let c = encode(&m.commitment());
        assert!(m.matches(&c));
        for other in [
            material(Role::Responder, "uno", 1),
            material(Role::Initiator, "due", 1),
            material(Role::Initiator, "uno", 2),
        ] {
            assert!(!other.matches(&c));
        }
        assert!(!m.matches(c.trim_end_matches('=')));
        assert!(!m.matches(&encode(&[1])));
    }

    #[test]
    fn il_riassunto_non_dipende_da_chi_lo_calcola() {
        let (a, b) = (
            material(Role::Initiator, "uno", 1),
            material(Role::Responder, "due", 3),
        );
        assert_eq!(transcript(&a, &b), transcript(&b, &a));
        assert_ne!(
            transcript(&a, &b),
            transcript(&a, &material(Role::Responder, "due", 5))
        );
    }

    #[test]
    fn l_abbinamento_lega_gli_account() {
        let hello = [1; 32];
        let local = Identity {
            fingerprint: "conto".into(),
            account_proof: "a".into(),
            resolved: true,
            supports_code_pairing: true,
            ..Default::default()
        };
        let peer = Identity {
            has_pair: true,
            ..local.clone()
        };
        let base = pairing_transcript(&hello, Role::Initiator, &local, &peer);
        assert_eq!(
            base,
            pairing_transcript(&hello, Role::Responder, &peer, &local)
        );
        let other_proof = Identity {
            account_proof: "b".into(),
            ..local.clone()
        };
        assert_eq!(
            base,
            pairing_transcript(&hello, Role::Initiator, &other_proof, &peer)
        );
        let changes: [fn(&mut Identity); 5] = [
            |i| i.fingerprint = "altro".into(),
            |i| i.anonymous = true,
            |i| i.resolved = false,
            |i| i.has_pair = false,
            |i| i.supports_code_pairing = false,
        ];
        for change in changes {
            let mut changed = peer.clone();
            change(&mut changed);
            assert_ne!(
                base,
                pairing_transcript(&hello, Role::Initiator, &local, &changed)
            );
        }
        assert_ne!(
            base,
            pairing_transcript(&[2; 32], Role::Initiator, &local, &peer)
        );
        assert_ne!(
            base,
            pairing_transcript(&hello, Role::Responder, &local, &peer)
        );
    }

    #[test]
    fn una_prova_vale_solo_nel_suo_verso() {
        let transcript = [7; 32];
        let claim = |role, to| Claim {
            phase: "pair-approve",
            role,
            from: "uno",
            to,
            transcript: &transcript,
        };
        let proof = claim(Role::Initiator, "due").prove(&[6; 32]);
        assert!(claim(Role::Initiator, "due").check(&[6; 32], &proof));
        assert!(!claim(Role::Responder, "due").check(&[6; 32], &proof));
        assert!(!claim(Role::Initiator, "tre").check(&[6; 32], &proof));
        assert!(!claim(Role::Initiator, "due").check(b"altro", &proof));
        assert_ne!(
            traffic_key(&[9; 32], &transcript, Role::Initiator),
            traffic_key(&[9; 32], &transcript, Role::Responder)
        );
    }

    #[test]
    fn il_codice_ha_sei_cifre() {
        let c = code(&[1; 32]);
        assert_eq!(c, code(&[1; 32]));
        assert!(c.len() == 6 && c.bytes().all(|b| b.is_ascii_digit()));
        assert_ne!(c, code(&[2; 32]));
    }
}
