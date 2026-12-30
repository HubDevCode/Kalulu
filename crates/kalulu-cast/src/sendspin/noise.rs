//! Noise `KKpsk2`: chi è il server comincia, il client risponde. Dopo i due messaggi restano due chiavi, una per verso.
//! Portato da Meld 1.1.0, `cast/sendspin/SendspinNoise.kt` (GPL-3.0).

use super::curve;
use ring::{aead, digest, hmac};
use std::io;

pub type Key = [u8; 32];

fn broken() -> io::Error {
    crate::session::invalid("cifratura sbagliata")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suite {
    ChaCha,
    Aes,
}

impl Suite {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "25519_ChaChaPoly_SHA256" => Some(Self::ChaCha),
            "25519_AESGCM_SHA256" => Some(Self::Aes),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::ChaCha => "25519_ChaChaPoly_SHA256",
            Self::Aes => "25519_AESGCM_SHA256",
        }
    }

    fn protocol(self) -> &'static [u8] {
        match self {
            Self::ChaCha => b"Noise_KKpsk2_25519_ChaChaPoly_SHA256",
            Self::Aes => b"Noise_KKpsk2_25519_AESGCM_SHA256",
        }
    }

    fn key(self, key: &Key) -> aead::LessSafeKey {
        let algorithm = match self {
            Self::ChaCha => &aead::CHACHA20_POLY1305,
            Self::Aes => &aead::AES_256_GCM,
        };
        aead::LessSafeKey::new(aead::UnboundKey::new(algorithm, key).expect("chiave di 32 byte"))
    }

    fn nonce(self, count: u64) -> aead::Nonce {
        let mut nonce = [0; 12];
        nonce[4..].copy_from_slice(&match self {
            Self::ChaCha => count.to_le_bytes(),
            Self::Aes => count.to_be_bytes(),
        });
        aead::Nonce::assume_unique_for_key(nonce)
    }

    pub fn seal(self, key: &Key, count: u64, about: &[u8], text: &[u8]) -> Vec<u8> {
        let mut out = text.to_vec();
        let sealed = self.key(key).seal_in_place_append_tag(self.nonce(count), aead::Aad::from(about), &mut out);
        sealed.expect("messaggio troppo lungo");
        out
    }

    pub fn open(self, key: &Key, count: u64, about: &[u8], sealed: &[u8]) -> io::Result<Vec<u8>> {
        let mut out = sealed.to_vec();
        let opened = self.key(key).open_in_place(self.nonce(count), aead::Aad::from(about), &mut out);
        let len = opened.map_err(|_| broken())?.len();
        out.truncate(len);
        Ok(out)
    }
}

pub fn sha256(parts: &[&[u8]]) -> Key {
    let mut context = digest::Context::new(&digest::SHA256);
    parts.iter().for_each(|p| context.update(p));
    context.finish().as_ref().try_into().expect("32 byte")
}

/// Lo stato della stretta di mano, uguale dalle due parti.
#[derive(Clone)]
struct Symmetric {
    suite: Suite,
    hash: Key,
    chain: Key,
    key: Key,
    count: u64,
}

impl Symmetric {
    fn new(suite: Suite, prologue: &[u8], server: &Key, client: &Key) -> Self {
        let name = suite.protocol();
        let mut hash = [0; 32];
        if name.len() <= 32 {
            hash[..name.len()].copy_from_slice(name);
        } else {
            hash = sha256(&[name]);
        }
        let mut new = Self { suite, hash, chain: hash, key: [0; 32], count: 0 };
        new.mix_hash(prologue);
        new.mix_hash(server);
        new.mix_hash(client);
        new
    }

    fn mix_hash(&mut self, data: &[u8]) {
        self.hash = sha256(&[&self.hash, data]);
    }

    fn derive<const N: usize>(&self, input: &[u8]) -> [Key; N] {
        let sign = |key: &[u8], parts: &[&[u8]]| -> Key {
            let mut context = hmac::Context::with_key(&hmac::Key::new(hmac::HMAC_SHA256, key));
            parts.iter().for_each(|p| context.update(p));
            context.sign().as_ref().try_into().expect("32 byte")
        };
        let temp = sign(&self.chain, &[input]);
        let mut out = [[0; 32]; N];
        for i in 0..N {
            out[i] = if i == 0 { sign(&temp, &[&[1]]) } else { sign(&temp, &[&out[i - 1], &[i as u8 + 1]]) };
        }
        out
    }

    fn mix_key(&mut self, input: &[u8]) {
        [self.chain, self.key] = self.derive(input);
        self.count = 0;
    }

    fn mix_key_and_hash(&mut self, psk: &Key) {
        let [chain, hash, key] = self.derive(psk);
        self.mix_hash(&hash);
        (self.chain, self.key, self.count) = (chain, key, 0);
    }

    fn seal(&mut self, text: &[u8]) -> Vec<u8> {
        let sealed = self.suite.seal(&self.key, self.count, &self.hash, text);
        self.count += 1;
        self.mix_hash(&sealed);
        sealed
    }

    fn open(&mut self, sealed: &[u8]) -> io::Result<Vec<u8>> {
        let text = self.suite.open(&self.key, self.count, &self.hash, sealed)?;
        self.count += 1;
        self.mix_hash(sealed);
        Ok(text)
    }

    fn agree(&mut self, secret: &Key, public: &Key) -> io::Result<()> {
        let shared = curve::agree(secret, public).ok_or_else(broken)?;
        self.mix_key(&shared);
        Ok(())
    }

    /// Le due chiavi: da chi comincia a chi risponde, e il contrario.
    fn split(&self) -> [Key; 2] {
        self.derive(&[])
    }
}

/// Chi comincia, dopo il suo messaggio.
pub struct Initiator {
    state: Symmetric,
    secret: Key,
    ephemeral: Key,
}

impl Initiator {
    /// Il primo messaggio, con `payload` già cifrato dentro.
    pub fn start(suite: Suite, prologue: &[u8], secret: &Key, client: &Key, payload: &[u8]) -> io::Result<(Self, Vec<u8>)> {
        Self::with(suite, prologue, secret, client, payload, crate::random())
    }

    fn with(suite: Suite, prologue: &[u8], secret: &Key, client: &Key, payload: &[u8], ephemeral: Key) -> io::Result<(Self, Vec<u8>)> {
        let mut state = Symmetric::new(suite, prologue, &curve::public(secret), client);
        let mine = curve::public(&ephemeral);
        state.mix_hash(&mine);
        state.mix_key(&mine);
        state.agree(&ephemeral, client)?;
        state.agree(secret, client)?;
        let mut message = mine.to_vec();
        message.extend(state.seal(payload));
        Ok((Self { state, secret: *secret, ephemeral }, message))
    }

    /// Legge la risposta. Si può riprovare con un'altra chiave.
    pub fn finish(&self, message: &[u8], psk: &Key) -> io::Result<Transport> {
        let mut state = self.state.clone();
        let (theirs, sealed) = message.split_first_chunk::<32>().ok_or_else(broken)?;
        state.mix_hash(theirs);
        state.mix_key(theirs);
        state.agree(&self.ephemeral, theirs)?;
        state.agree(&self.secret, theirs)?;
        state.mix_key_and_hash(psk);
        if state.open(sealed)? != b"{}" {
            return Err(broken());
        }
        let [send, receive] = state.split();
        Ok(Transport::new(state.suite, state.hash, send, receive))
    }
}

/// Chi risponde: legge il primo messaggio, sceglie la chiave e prepara il secondo.
pub fn respond(
    suite: Suite,
    prologue: &[u8],
    secret: &Key,
    server: &Key,
    message: &[u8],
    psk: impl FnOnce(&[u8]) -> io::Result<Key>,
) -> io::Result<(Transport, Vec<u8>)> {
    let mut state = Symmetric::new(suite, prologue, server, &curve::public(secret));
    let (theirs, sealed) = message.split_first_chunk::<32>().ok_or_else(broken)?;
    state.mix_hash(theirs);
    state.mix_key(theirs);
    state.agree(secret, theirs)?;
    state.agree(secret, server)?;
    let psk = psk(&state.open(sealed)?)?;
    let ephemeral: Key = crate::random();
    let mine = curve::public(&ephemeral);
    state.mix_hash(&mine);
    state.mix_key(&mine);
    state.agree(&ephemeral, theirs)?;
    state.agree(&ephemeral, server)?;
    state.mix_key_and_hash(&psk);
    let mut answer = mine.to_vec();
    answer.extend(state.seal(b"{}"));
    let [receive, send] = state.split();
    Ok((Transport::new(suite, state.hash, send, receive), answer))
}

/// Un verso del canale cifrato.
pub struct Half {
    suite: Suite,
    key: aead::LessSafeKey,
    count: u64,
}

impl Half {
    pub fn seal(&mut self, mut text: Vec<u8>) -> io::Result<Vec<u8>> {
        let nonce = self.suite.nonce(self.count);
        self.key.seal_in_place_append_tag(nonce, aead::Aad::empty(), &mut text).map_err(|_| broken())?;
        self.count += 1;
        Ok(text)
    }

    pub fn open(&mut self, mut sealed: Vec<u8>) -> io::Result<Vec<u8>> {
        let nonce = self.suite.nonce(self.count);
        let len = self.key.open_in_place(nonce, aead::Aad::empty(), &mut sealed).map_err(|_| broken())?.len();
        self.count += 1;
        sealed.truncate(len);
        Ok(sealed)
    }
}

/// Quello che resta dopo la stretta di mano.
pub struct Transport {
    /// L'impronta della stretta di mano, uguale dalle due parti.
    pub hash: Key,
    pub send: Half,
    pub receive: Half,
}

impl Transport {
    fn new(suite: Suite, hash: Key, send: Key, receive: Key) -> Self {
        let half = |key: Key| Half { suite, key: suite.key(&key), count: 0 };
        Self { hash, send: half(send), receive: half(receive) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_due_parti_si_capiscono() {
        for suite in [Suite::ChaCha, Suite::Aes] {
            let (server, client, psk): (Key, Key, Key) = (crate::random(), crate::random(), crate::random());
            let (start, first) = Initiator::start(suite, b"prima", &server, &curve::public(&client), b"ciao").unwrap();
            let pick = |payload: &[u8]| {
                assert_eq!(payload, b"ciao");
                Ok(psk)
            };
            let (mut there, second) = respond(suite, b"prima", &client, &curve::public(&server), &first, pick).unwrap();
            // Con la chiave sbagliata non si apre, e si può riprovare con quella giusta.
            assert!(start.finish(&second, &[7; 32]).is_err());
            let mut here = start.finish(&second, &psk).unwrap();
            assert_eq!(here.hash, there.hash);
            for text in [&b"uno"[..], b"due", b""] {
                let sealed = here.send.seal(text.to_vec()).unwrap();
                assert_eq!(there.receive.open(sealed).unwrap(), text);
                let sealed = there.send.seal(text.to_vec()).unwrap();
                assert_eq!(here.receive.open(sealed.clone()).unwrap(), text);
                assert!(here.receive.open(sealed).is_err());
            }
            // Un prologo toccato per strada si vede.
            assert!(respond(suite, b"altro", &client, &curve::public(&server), &first, |_| Ok(psk)).is_err());
        }
    }

    /// Gli stessi numeri delle prove di Meld, che vengono dalla libreria di riferimento.
    #[test]
    fn come_la_libreria_di_riferimento() {
        let bytes = |text: &str| -> Vec<u8> { (0..text.len() / 2).map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).unwrap()).collect() };
        let up = |from: u8| -> Key { std::array::from_fn(|i| from + i as u8) };
        let sentinel = sha256(&[b"sendspin-sentinel-psk-v1"]);
        let payload = br#"{"psk_id":"GFsV9tLaSQm9HcFWpKsgYQOr7wFTvNUtkmFwuVz3zoo","psk_category":"sn"}"#;
        let vectors = [
            (
                Suite::ChaCha,
                "79a631eede1bf9c98f12032cdeadd0e7a079398fc786b88cc846ec89af85a51a29745dec00fc92d610f74ede3b303cead9c3fed1271214c3f97c9f632ef2ff6db6c67e873149918adac627b1082a0d9d76fb1a554f00e3afb7a3cfeda895162a8e57cbb314dae65780c9a994c2be7605be3e0ccb8923b7218c2c81e2",
                "675dd574ed7789310b3d2e7681f3790b466c773b1521fecf36577958371ea52f56b9f11dc36c2151d58b02ffeffcbe80d41e",
                "a370b94e8723d84b91c0c0c4ca3808c36ca1aa740bd26791598e308b5cc93bcf",
                "9a6e88d778e190f516c6b82d596651e8488d89481520d23fba62ddf96df123aae96220b0fe4ef2f1bf9ed68de0d7c8e31e0e7bd75cce87c2787365c827af2d0efc6f",
                "815b13b98ad625d97aee37345c544fde05ab707c28c63b380eb9e38ff4dc3802b76b8bea1e27d63265e84395bbc6f4fa6ccfadce0e",
            ),
            (
                Suite::Aes,
                "79a631eede1bf9c98f12032cdeadd0e7a079398fc786b88cc846ec89af85a51a03d850b20dd9947dac6ff9ade2250c718109aa3468a3d808a31ec448be41a4dfbc43f58971f69a7f754d75b46b31f7eb344b57acee7cdf7abab65077ca11bf8b75d1f1d54e86383d48f0936558310e6d4a9ce5570637db924f7f300b",
                "675dd574ed7789310b3d2e7681f3790b466c773b1521fecf36577958371ea52f78af43e41a141e0eb397a5194d0233dd874e",
                "79222c51d48a776da09b34dcaf1439e95817c423b5f1312e8251066958366898",
                "8f92dcb2e5ee8949c484faab64059e16e5e738d3e15f9e631f2b2fff61e7c0b9bcc1432c796ddd99022a4fb2852fd72481d2c7db726c6885efc520721e9d66db2f8a",
                "9ee35d78813792a5d5cef01eb5c05e2ba4cc2685e7fab170dea172781116265a2dd1b94e626665b666c2a74e37567c0491f3f82ec5",
            ),
        ];
        for (suite, one, two, hash, from_server, from_client) in vectors {
            let prologue = br#"{"type":"client/init"}{"type":"server/init"}"#;
            let client = curve::public(&up(0x20));
            let (start, first) = Initiator::with(suite, prologue, &up(0), &client, payload, up(0x40)).unwrap();
            assert_eq!(first, bytes(one));
            let mut open = start.finish(&bytes(two), &sentinel).unwrap();
            assert_eq!(open.hash.to_vec(), bytes(hash));
            let hello = b"\0{\"type\":\"server/hello\",\"payload\":{\"name\":\"Test\"}}";
            assert_eq!(open.send.seal(hello.to_vec()).unwrap(), bytes(from_server));
            assert_eq!(open.receive.open(bytes(from_client)).unwrap(), b"\0{\"type\":\"client/hello\",\"payload\":{}}");
        }
    }
}
