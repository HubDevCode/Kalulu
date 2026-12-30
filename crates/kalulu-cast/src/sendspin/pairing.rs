//! L'abbinamento: CPace col codice a cifre, il codice lungo «SP:», e la parte del server con una cassa.
//! Portato da Meld 1.1.0, `SendspinPairingCrypto.kt` e `SendspinSpeakerPairing.kt` (GPL-3.0).

use super::curve;
use super::keys::{Category, Psk};
use super::noise::{Key, sha256};
use super::wire::{Channel, Fields, Message, activation, encode};
use super::{Asker, Fault, Problem, Prompt, clip, wrong};
use ring::{digest, hmac};
use serde_json::{Value, json};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

const BLOCK: usize = 128;
const ANSWER: Duration = Duration::from_secs(30);
pub const MAX_ROUNDS: u32 = 20;
pub const DYNAMIC_DIGITS: usize = 6;
const STATIC_DIGITS: usize = 8;
/// Una chiave cifrata pesa 16 byte in più.
const WRAPPED: usize = 48;

fn sha512(parts: &[&[u8]]) -> [u8; 64] {
    let mut context = digest::Context::new(&digest::SHA512);
    parts.iter().for_each(|p| context.update(p));
    context.finish().as_ref().try_into().expect("64 byte")
}

/// Ogni pezzo con davanti la sua lunghezza (LEB128).
fn prefixed(parts: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for part in parts {
        let mut len = part.len();
        while len > 0x7F {
            out.push(len as u8 | 0x80);
            len >>= 7;
        }
        out.push(len as u8);
        out.extend(*part);
    }
    out
}

/// Il punto da cui si parte, che dipende dal codice.
fn generator(password: &[u8], sid: &[u8], channel: &[u8]) -> Key {
    let domain = b"CPace255";
    let used = prefixed(&[password]).len() + prefixed(&[domain]).len();
    let padding = vec![0; (BLOCK - 1).saturating_sub(used)];
    let hash = sha512(&[&prefixed(&[domain, password, &padding, channel, sid])]);
    curve::elligator2(hash.first_chunk().expect("64 byte"))
}

/// CPACE-X25519-SHA512 (draft-irtf-cfrg-cpace-21): le due parti dimostrano di sapere lo stesso codice.
pub struct Cpace {
    is_server: bool,
    sid: Vec<u8>,
    scalar: Key,
    pub share: Key,
    /// Di chi è cosa: server, client.
    data: [&'static [u8]; 2],
}

/// Dopo aver ricevuto la parte dell'altro.
pub struct Agreed {
    is_server: bool,
    session: [u8; 64],
    mac: hmac::Key,
    shares: [Key; 2],
    data: [&'static [u8]; 2],
}

impl Cpace {
    pub fn new(is_server: bool, sid: Vec<u8>, code: &str) -> Result<Self, Fault> {
        let from = generator(code.as_bytes(), &sid, &[]);
        Self::with(is_server, sid, &from, crate::random(), [b"server", b"client"])
    }

    fn with(is_server: bool, sid: Vec<u8>, generator: &Key, scalar: Key, data: [&'static [u8]; 2]) -> Result<Self, Fault> {
        let share = curve::agree(&scalar, generator).ok_or_else(wrong)?;
        Ok(Self { is_server, sid, scalar, share, data })
    }

    pub fn agree(&self, theirs: Key) -> Result<Agreed, Fault> {
        let secret = curve::agree(&self.scalar, &theirs).ok_or_else(wrong)?;
        let shares = if self.is_server { [self.share, theirs] } else { [theirs, self.share] };
        let session = sha512(&[&prefixed(&[
            b"CPace255_ISK",
            &self.sid,
            &secret,
            &shares[0],
            self.data[0],
            &shares[1],
            self.data[1],
        ])]);
        let mac = hmac::Key::new(hmac::HMAC_SHA512, &sha512(&[b"CPaceMac", &self.sid, &session]));
        Ok(Agreed { is_server: self.is_server, session, mac, shares, data: self.data })
    }
}

impl Agreed {
    fn said_by(&self, server: bool) -> Vec<u8> {
        let who = usize::from(!server);
        prefixed(&[&self.shares[who], self.data[who]])
    }

    pub fn tag(&self) -> Vec<u8> {
        hmac::sign(&self.mac, &self.said_by(self.is_server)).as_ref().to_vec()
    }

    /// Rimandata indietro, la nostra parte farebbe sembrare buona la nostra firma.
    pub fn verify(&self, tag: &[u8]) -> bool {
        self.shares[0] != self.shares[1] && hmac::verify(&self.mac, &self.said_by(!self.is_server), tag).is_ok()
    }

    /// La chiave con cui si passano i segreti.
    pub fn wrap_key(&self, label: &str, sid: &[u8]) -> Key {
        sha256(&[label.as_bytes(), sid, &self.session])
    }
}

pub const PSK_LABEL: &str = "sendspin-pair-psk-wrap-v1";
pub const NONCE_LABEL: &str = "sendspin-pair-nonce-wrap-v1";

pub fn commitment(nonce: &Key) -> Key {
    sha256(&[b"sendspin-pair-commit-v1", nonce])
}

/// Il codice a sei cifre, legato a questo collegamento.
pub fn digits(hash: &Key, server_nonce: &Key, client_nonce: &Key) -> String {
    let hash = sha256(&[b"sendspin-pairing-code-derive-v1", hash, server_nonce, client_nonce]);
    let number = hash.iter().fold(0u64, |n, b| (n * 256 + u64::from(*b)) % 1_000_000);
    format!("{number:06}")
}

pub fn session_id(hash: &Key, index: u32, round: u32) -> Vec<u8> {
    [b"sendspin-pair-pake-v1".as_slice(), hash, &index.to_be_bytes(), &round.to_be_bytes()].concat()
}

/// Il codice lungo: la chiave pubblica del client e quella per abbinarsi, da copiare nel server.
pub mod token {
    use super::Key;

    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ934567";

    pub fn write(client: &Key, psk: &Key) -> String {
        let mut out = String::from("SP:0");
        let (mut buffer, mut bits) = (0u32, 0);
        let mut put = |value: u32| out.push(ALPHABET[(value & 31) as usize].into());
        for byte in client.iter().chain(psk) {
            buffer = buffer << 8 | u32::from(*byte);
            bits += 8;
            while bits >= 5 {
                bits -= 5;
                put(buffer >> bits);
            }
        }
        if bits > 0 {
            put(buffer << (5 - bits));
        }
        out
    }

    /// `None` se non è un codice di questo tipo.
    pub fn read(text: &str) -> Option<(Key, Key)> {
        let text = text.trim().to_uppercase();
        let body = text.strip_prefix("SP:").unwrap_or(&text).strip_prefix('0')?;
        let mut out = Vec::new();
        let (mut buffer, mut bits) = (0u32, 0);
        for letter in body.bytes() {
            let letter = if letter == b'2' { b'9' } else { letter };
            let value = ALPHABET.iter().position(|a| *a == letter)?;
            buffer = buffer << 5 | value as u32;
            bits += 5;
            if bits >= 8 {
                bits -= 8;
                out.push((buffer >> bits) as u8);
            }
        }
        Some((*out.first_chunk()?, *out.get(32..)?.first_chunk()?))
    }
}

/// Perché un tentativo non è riuscito.
enum Stop {
    /// Il codice era sbagliato: se ne chiede un altro.
    Rejected,
    Aborted(String),
    Fault(Fault),
}

impl<E: Into<Fault>> From<E> for Stop {
    fn from(e: E) -> Self {
        Self::Fault(e.into())
    }
}

/// Abbina una cassa, facendo il server. Sezione 11 del protocollo.
pub struct Pairing<'a> {
    pub channel: &'a Channel,
    pub messages: &'a Receiver<Message>,
    pub asker: &'a Asker,
    /// I modi che la cassa conosce.
    pub methods: &'a Value,
    pub index: u32,
    pub since: Instant,
    pub alive: &'a dyn Fn() -> Result<(), Fault>,
}

impl Pairing<'_> {
    /// La chiave che la cassa ha dato, da ricordare e da usare subito.
    pub fn run(&mut self) -> Result<Psk, Fault> {
        let result = self.choose();
        if result == Err(Fault::Cancelled) {
            self.abort("user_cancelled").ok();
        }
        self.asker.clear();
        result.map(|key| Psk::new(key, Category::LongTerm))
    }

    fn choose(&mut self) -> Result<Key, Fault> {
        let offers = |list: Result<Vec<&str>, Fault>, any: &[&str]| list.is_ok_and(|l| l.iter().any(|v| any.contains(v)));
        let dynamic = &self.methods["dynamic_pairing_code"];
        if offers(dynamic.texts("formats"), &["digits"]) && offers(dynamic.texts("out_channels"), &["display", "speaker"]) {
            self.with_code(true)
        } else if self.methods["static_pairing_code"].is_object() {
            self.with_code(false)
        } else {
            self.with_token()
        }
    }

    fn abort(&self, reason: &str) -> Result<(), Fault> {
        self.channel.say("pair/abort", json!({"reason": reason}))
    }

    fn with_code(&mut self, dynamic: bool) -> Result<Key, Fault> {
        let mut rejected = false;
        loop {
            match self.attempt(dynamic, rejected) {
                Ok(key) => return Ok(key),
                Err(Stop::Rejected) => rejected = true,
                // La cassa dà un tempo a ogni tentativo; il resto vuol dire che non vuole.
                Err(Stop::Aborted(reason)) if reason == "attempt_timeout" => rejected = false,
                Err(Stop::Aborted(reason)) if reason == "pairing_code_mismatch" => rejected = true,
                Err(Stop::Aborted(_)) => return Err(wrong()),
                Err(Stop::Fault(fault)) => return Err(fault),
            }
        }
    }

    fn attempt(&mut self, dynamic: bool, mut rejected: bool) -> Result<Key, Stop> {
        let method = if dynamic {
            json!({"method": "dynamic_pairing_code", "format": "digits"})
        } else {
            json!({"method": "static_pairing_code"})
        };
        self.asker.show(Prompt::Wait(None));
        self.index += 1;
        self.channel.say("server/activate", activation(&["pairing"], Some(&[]), Some(method)))?;
        let started = self.started()?.payload;
        let commit: Option<Key> = if dynamic { Some(started.bytes("commit_B")?) } else { None };
        let nonce: Key = crate::random();
        let mut round = 1;
        loop {
            if dynamic {
                let first = if round == 1 { json!({"nonce_A": encode(&nonce)}) } else { json!({}) };
                self.channel.say("server/pair-init", first)?;
            }
            let digits_wanted = if dynamic { DYNAMIC_DIGITS } else { STATIC_DIGITS };
            let prompt = Prompt::Code { digits: digits_wanted, printed: !dynamic, rejected };
            let code = self.asker.ask(prompt, self.alive)?;
            // I codici stampati sono a gruppi: spazi e trattini non contano.
            let code: String = code.chars().filter(char::is_ascii_digit).collect();
            let hash = self.channel.hash();
            let sid = session_id(&hash, self.index, round);
            let pace = Cpace::new(true, sid.clone(), &code)?;
            self.channel.say("server/pair-auth", json!({"pake_msg_1": encode(&pace.share)}))?;
            let agreed = pace.agree(self.expect("client/pair-auth")?.payload.bytes("pake_msg_2")?)?;
            self.channel.say("server/pair-confirm", json!({"server_kc": encode(&agreed.tag())}))?;
            let answer = self.next(ANSWER)?;
            if dynamic && answer.kind == "client/pair-retry" {
                if round == MAX_ROUNDS {
                    self.abort("pairing_code_mismatch")?;
                    return Err(Stop::Rejected);
                }
                (round, rejected) = (round + 1, true);
                continue;
            }
            if answer.kind != "client/pair-confirm" {
                return Err(wrong().into());
            }
            if !agreed.verify(&answer.payload.bytes::<64>("client_kc")?) {
                self.abort("pairing_code_mismatch")?;
                return Err(Stop::Rejected);
            }
            let unwrap = |label, sealed: [u8; WRAPPED]| self.channel.open(&agreed.wrap_key(label, &sid), &sealed);
            if let Some(commit) = commit {
                // Il codice deve venire da questo collegamento, non da uno in mezzo.
                let theirs = unwrap(NONCE_LABEL, answer.payload.bytes("wrapped_nonce_B")?)?;
                if commitment(&theirs) != commit || digits(&hash, &nonce, &theirs) != code {
                    return Err(wrong().into());
                }
            }
            let sealed = self.expect("client/pair-finalize")?.payload.bytes("wrapped_psk")?;
            return Ok(self.finish(unwrap(PSK_LABEL, sealed)?)?);
        }
    }

    fn with_token(&mut self) -> Result<Key, Fault> {
        // La cassa chiude un collegamento senza attivazione, o che cambia chiave prima della prima.
        self.channel.say("server/activate", activation(&[], Some(&[]), None))?;
        let mut rejected = false;
        loop {
            let text = self.asker.ask(Prompt::Token { rejected }, self.alive)?;
            let Some((_, psk)) = token::read(&text).filter(|(client, _)| *client == self.channel.peer_key) else {
                rejected = true;
                continue;
            };
            // È la prima attivazione dopo una stretta di mano: si riparte da uno.
            self.index = 1;
            let start = activation(&["pairing"], Some(&[]), Some(json!({"method": "pairing_psk"})));
            self.channel.rekey(Psk::new(psk, Category::Pairing), &start)?;
            let key = self.started().and_then(|_| Ok(self.expect("client/pair-finalize")?.payload.bytes("long_term_psk")?));
            return match key {
                Ok(key) => self.finish(key),
                Err(Stop::Fault(fault)) => Err(fault),
                Err(_) => Err(wrong()),
            };
        }
    }

    fn finish(&self, key: Key) -> Result<Key, Fault> {
        if key == Psk::sentinel().key || key == self.channel.psk().key {
            return Err(wrong());
        }
        self.channel.say("server/pair-finalize", json!({}))?;
        Ok(key)
    }

    /// Aspetta che qualcuno dia il via dalla cassa.
    fn started(&self) -> Result<Message, Stop> {
        loop {
            let message = self.next(super::PATIENCE)?;
            match message.kind.as_str() {
                "client/pair-init" => return Ok(message),
                "client/pair-pending" => {
                    let said = message.payload["message"].as_str().map(|m| clip(m, 200).to_owned());
                    self.asker.show(Prompt::Wait(said));
                }
                // Il tentativo di prima può avere ancora messaggi per strada.
                _ => {}
            }
        }
    }

    fn expect(&self, kind: &str) -> Result<Message, Stop> {
        let message = self.next(ANSWER)?;
        if message.kind == kind { Ok(message) } else { Err(wrong().into()) }
    }

    fn next(&self, time: Duration) -> Result<Message, Stop> {
        let start = Instant::now();
        loop {
            self.asker.check(self.since)?;
            (self.alive)()?;
            let message = match self.messages.recv_timeout(Duration::from_millis(50)) {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) if start.elapsed() < time => continue,
                Err(_) => return Err(Fault::from(Problem::ConnectionFailed).into()),
            };
            if message.payload.has("pairing_index") {
                let index = message.payload.number("pairing_index")?;
                if index > self.index.into() {
                    return Err(wrong().into());
                }
                if index < self.index.into() {
                    continue;
                }
            }
            if message.kind == "pair/abort" {
                return Err(Stop::Aborted(message.payload.text("reason")?.into()));
            }
            return Ok(message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex<const N: usize>(text: &str) -> [u8; N] {
        std::array::from_fn(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).unwrap())
    }

    /// I numeri del documento di CPace.
    #[test]
    fn cpace_come_nel_documento() {
        let sid: [u8; 16] = hex("7e4b4791d6a8ef019b936c79fb7f2c57");
        let channel: [u8; 24] = hex("0b415f696e69746961746f720b425f726573706f6e646572");
        let from = generator(b"Password", &sid, &channel);
        assert_eq!(from, hex("d04bf6d41f6a289632a2e929fa29bebd51092512a7829fdde7d314b62f05a73f"));
        let side = |server, scalar| Cpace::with(server, sid.to_vec(), &from, hex(scalar), [b"ADa", b"ADb"]).unwrap();
        let server = side(true, "21b4f4bd9e64ed355c3eb676a28ebedaf6d8f17bdc365995b319097153044080");
        let client = side(false, "848b0779ff415f0af4ea14df9dd1d3c29ac41d836c7808896c4eba19c51ac40a");
        assert_eq!(server.share, hex("1d13c89278cdadd826f6d8d7f887701430f8380ddc17611cdd6dc989ce0c9f32"));
        assert_eq!(client.share, hex("248cccf6d5cdc3646f0ad593f9e6cef4e69d4945f8372e623512ecea32185623"));
        let (here, there) = (server.agree(client.share).unwrap(), client.agree(server.share).unwrap());
        let session = hex("6e19b875f7a561d6b3ca3dbb9ef42ac55de3e717881018204b8922b4d5e53bb2aa82c300bea7b65d2b671da71922ddf6472301b79bc270adfa8bf413285f2263");
        assert!(here.session == session && there.session == session);
        assert!(there.verify(&here.tag()) && here.verify(&there.tag()) && !there.verify(&there.tag()));
    }

    #[test]
    fn il_codice_lungo_come_nel_protocollo() {
        let (client, psk): (Key, Key) = (std::array::from_fn(|i| i as u8), std::array::from_fn(|i| 0xE0 + i as u8));
        let text = "SP:0AAAQEAYEAUDAOCAJBIFQYDIOB4IBCEQTCQKRMFYYDENBWHA5DYP6BYPC4PSOLZXH5DU6V97M5XXO74HR6LZ7J5PW674PT6X37T6757Y";
        assert_eq!(token::write(&client, &psk), text);
        assert_eq!(token::read(&format!(" {}\n", text[3..].to_lowercase())), Some((client, psk)));
        assert_eq!(token::read(&text[..text.len() - 8]), None);
        assert_eq!(token::read("SP:0ààà"), None);
    }
}
