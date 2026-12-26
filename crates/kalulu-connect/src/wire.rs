//! I messaggi tra due dispositivi, scritti come li scrive Meld.

use crate::playback::SyncMessage;
use serde::{Deserialize, Serialize};

pub const VERSION: i32 = 2;
/// Versione dell'ascolto condiviso: con una diversa si resta abbinati ma non ci si passa la musica.
pub const PLAYBACK_VERSION: i32 = 5;
pub const MAX_FRAME: usize = 64 * 1024;
pub const MAX_PLAYBACK: usize = 8 * 1024 * 1024;
const CHUNK: usize = 24 * 1024;

pub mod kind {
    pub const COMMIT: &str = "hello_commit";
    pub const HELLO: &str = "hello";
    pub const IDENTITY: &str = "identity";
    pub const PROOF: &str = "pair_proof";
    pub const REQUEST: &str = "pair_request";
    pub const APPROVE: &str = "pair_approve";
    pub const PAIRED: &str = "pair_commit";
    pub const RESULT: &str = "auth_result";
    pub const INFO: &str = "device_info";
    pub const PLAYBACK: &str = "playback";
    pub const PING: &str = "ping";
    pub const PONG: &str = "pong";
    pub const BYE: &str = "bye";
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Envelope {
    #[serde(rename = "type")]
    pub kind: String,
    pub payload: String,
    pub version: i32,
    pub encrypted: bool,
    pub seq: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub version: i32,
    pub role: String,
    pub device_id: String,
    pub commitment: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hello {
    pub version: i32,
    pub role: String,
    pub device_id: String,
    pub nonce: String,
    pub public_key: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub fingerprint: String,
    #[serde(default)]
    pub account_proof: String,
    pub anonymous: bool,
    pub resolved: bool,
    pub has_pair: bool,
    #[serde(default)]
    pub supports_code_pairing: bool,
    /// Accetta anche chi usa un altro account: a garantire è il codice confrontato sui due schermi.
    #[serde(default)]
    pub any_account: bool,
}

/// Richiesta, conferma, salvataggio e ritorno hanno tutti la stessa forma.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Proof {
    pub device_id: String,
    pub proof: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthResult {
    pub accepted: bool,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DeviceInfo {
    pub device_id: String,
    pub device_name: String,
    pub model: String,
    pub playback_version: i32,
    pub supports_playback_clock: bool,
    pub supports_playback_pitch: bool,
    pub device_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chunk {
    pub message_id: String,
    pub index: usize,
    pub count: usize,
    pub total_bytes: usize,
    pub data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ping {
    pub t: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bye {
    pub reason: String,
}

/// Divide un messaggio lungo in pezzi che stanno in un frame.
pub fn split(bytes: &[u8]) -> Vec<Chunk> {
    let message_id = crate::crypto::encode(&crate::crypto::random::<16>());
    let count = bytes.len().div_ceil(CHUNK);
    let make = |(index, part): (usize, &[u8])| Chunk {
        message_id: message_id.clone(),
        index,
        count,
        total_bytes: bytes.len(),
        data: crate::crypto::encode(part),
    };
    bytes.chunks(CHUNK).enumerate().map(make).collect()
}

/// Rimette insieme i pezzi, che devono arrivare in ordine e uno di seguito all'altro.
#[derive(Default)]
pub struct Assembler {
    head: Option<(String, usize)>,
    bytes: Vec<u8>,
    next: usize,
}

impl Assembler {
    pub fn is_pending(&self) -> bool {
        self.head.is_some()
    }

    /// `Err` se i pezzi non tornano, `Ok(None)` se ne mancano.
    pub fn accept(&mut self, chunk: &Chunk) -> Result<Option<SyncMessage>, ()> {
        let bytes = self.join(chunk).ok_or(())?;
        let Some(bytes) = bytes else { return Ok(None) };
        serde_json::from_slice(&bytes).map(Some).map_err(drop)
    }

    fn join(&mut self, chunk: &Chunk) -> Option<Option<Vec<u8>>> {
        let total = chunk.total_bytes;
        let id = crate::crypto::decode(&chunk.message_id)?;
        let valid = (1..=MAX_PLAYBACK).contains(&total)
            && chunk.count == total.div_ceil(CHUNK)
            && chunk.index < chunk.count
            && id.len() == 16;
        let part = crate::crypto::decode(&chunk.data)?;
        if !valid || part.len() != CHUNK.min(total - chunk.index * CHUNK) {
            return None;
        }
        let head = (chunk.message_id.clone(), total);
        if *self.head.get_or_insert_with(|| head.clone()) != head || chunk.index != self.next {
            return None;
        }
        self.bytes.extend(part);
        self.next += 1;
        if self.next < chunk.count {
            return Some(None);
        }
        Some(Some(std::mem::take(self).bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_messaggio_lungo_arriva_intero() {
        let bytes: Vec<u8> = (0..60_000).map(|i| (i % 251) as u8).collect();
        let chunks = split(&bytes);
        assert_eq!(chunks.len(), 3);
        let mut a = Assembler::default();
        assert_eq!(a.join(&chunks[0]), Some(None));
        assert!(a.is_pending());
        assert_eq!(a.join(&chunks[1]), Some(None));
        assert_eq!(a.join(&chunks[2]), Some(Some(bytes.clone())));
        assert!(!a.is_pending());
    }

    #[test]
    fn rifiuta_i_pezzi_che_non_tornano() {
        let chunks = split(&[7; 60_000]);
        assert!(Assembler::default().join(&chunks[1]).is_none());
        let mut a = Assembler::default();
        a.join(&chunks[0]);
        assert!(a.join(&split(&[7; 60_000])[1]).is_none());
        let long = Chunk {
            total_bytes: MAX_PLAYBACK + 1,
            ..chunks[0].clone()
        };
        assert!(Assembler::default().join(&long).is_none());
        let short = Chunk {
            data: "AAAA".into(),
            ..chunks[0].clone()
        };
        assert!(Assembler::default().join(&short).is_none());
    }

    #[test]
    fn legge_un_identita_vecchia() {
        let old: Identity = serde_json::from_str(
            r#"{"fingerprint":"a","accountProof":"p","anonymous":false,"resolved":true,"hasPair":true,"altro":1}"#,
        )
        .unwrap();
        assert!(!old.supports_code_pairing && old.has_pair);
    }
}
