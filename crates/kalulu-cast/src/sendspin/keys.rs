//! Le chiavi di questo dispositivo e gli abbinamenti. Sono segreti: il file lo legge solo l'utente, e non va nei
//! backup, perché due dispositivi non devono avere la stessa identità.
//! Portato da Meld 1.1.0, `cast/sendspin/SendspinCredentials.kt` (GPL-3.0).

use super::noise::{Key, sha256};
use super::wire::{decode, encode};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

const MAX_RECORDS: usize = 32;

/// Che cosa dimostra una chiave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    LongTerm,
    Pairing,
    /// Una costante pubblica: cifra, ma non dice chi c'è dall'altra parte.
    Sentinel,
}

impl Category {
    pub fn code(self) -> &'static str {
        match self {
            Self::LongTerm => "lt",
            Self::Pairing => "pr",
            Self::Sentinel => "sn",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Psk {
    pub key: Key,
    pub category: Category,
}

impl Psk {
    pub fn new(key: Key, category: Category) -> Self {
        Self { key, category }
    }

    pub fn sentinel() -> Self {
        Self::new(sha256(&[b"sendspin-sentinel-psk-v1"]), Category::Sentinel)
    }

    pub fn id(&self) -> String {
        encode(&sha256(&[b"sendspin-psk-id-v1", &self.key]))
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Record {
    id: String,
    psk: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct Saved {
    server: String,
    client: String,
    pairing: String,
    /// Le casse e i server abbinati, dal più recente.
    #[serde(default)]
    speakers: Vec<Record>,
    #[serde(default)]
    servers: Vec<Record>,
}

impl Saved {
    fn new() -> Self {
        let key = || encode(&crate::random::<32>());
        Self { server: key(), client: key(), pairing: key(), speakers: vec![], servers: vec![] }
    }

    fn is_sound(&self) -> bool {
        [&self.server, &self.client, &self.pairing].into_iter().all(|k| decode::<32>(k).is_some())
    }
}

pub struct Keys {
    /// `None`: solo in memoria.
    path: Option<PathBuf>,
    saved: Mutex<Saved>,
}

impl Keys {
    pub fn open(path: Option<PathBuf>) -> Self {
        let read = path.as_ref().and_then(|p| kalulu_connect::read_secret(p).ok());
        let known = read.and_then(|b| serde_json::from_slice(&b).ok()).filter(Saved::is_sound);
        let is_new = known.is_none();
        let keys = Self { path, saved: Mutex::new(known.unwrap_or_else(Saved::new)) };
        if is_new {
            keys.change(|_| {});
        }
        keys
    }

    fn change(&self, change: impl FnOnce(&mut Saved)) {
        let mut saved = self.saved.lock().unwrap();
        change(&mut saved);
        if let (Some(path), Ok(data)) = (&self.path, serde_json::to_vec(&*saved)) {
            // Se non si riesce a scrivere vale fino alla chiusura.
            kalulu_connect::write_secret(path, &data).ok();
        }
    }

    fn key(&self, which: fn(&Saved) -> &String) -> Key {
        decode(which(&self.saved.lock().unwrap())).expect("controllata all'apertura")
    }

    /// La chiave segreta di quando Kalulu fa il server di una cassa.
    pub fn server(&self) -> Key {
        self.key(|s| &s.server)
    }

    /// La chiave segreta di quando Kalulu è l'ingresso di un server.
    pub fn client(&self) -> Key {
        self.key(|s| &s.client)
    }

    pub fn pairing(&self) -> Psk {
        Psk::new(self.key(|s| &s.pairing), Category::Pairing)
    }

    pub fn speaker(&self, id: &str) -> Option<Psk> {
        find(&self.saved.lock().unwrap().speakers, id)
    }

    pub fn known_server(&self, id: &str) -> Option<Psk> {
        find(&self.saved.lock().unwrap().servers, id)
    }

    pub fn pair_speaker(&self, id: &str, psk: &Psk) {
        self.change(|s| keep(&mut s.speakers, id, psk));
    }

    pub fn pair_server(&self, id: &str, psk: &Psk) {
        self.change(|s| keep(&mut s.servers, id, psk));
    }

    pub fn forget_server(&self, id: &str) {
        self.change(|s| s.servers.retain(|r| r.id != id));
    }
}

fn find(records: &[Record], id: &str) -> Option<Psk> {
    let record = records.iter().find(|r| r.id == id)?;
    Some(Psk::new(decode(&record.psk)?, Category::LongTerm))
}

fn keep(records: &mut Vec<Record>, id: &str, psk: &Psk) {
    records.retain(|r| r.id != id);
    records.insert(0, Record { id: id.into(), psk: encode(&psk.key) });
    records.truncate(MAX_RECORDS);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ricorda_gli_abbinamenti() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sendspin.json");
        let keys = Keys::open(Some(path.clone()));
        let psk = |n: u8| Psk::new([n; 32], Category::LongTerm);
        for n in 0..40 {
            keys.pair_speaker(&format!("cassa {n}"), &psk(n));
        }
        keys.pair_server("casa", &psk(1));
        keys.pair_server("casa", &psk(2));
        let again = Keys::open(Some(path.clone()));
        assert!(again.server() == keys.server() && again.pairing() == keys.pairing());
        assert!(again.speaker("cassa 39") == Some(psk(39)) && again.speaker("cassa 3").is_none());
        assert!(again.known_server("casa") == Some(psk(2)));
        again.forget_server("casa");
        assert!(Keys::open(Some(path.clone())).known_server("casa").is_none());
        // Un file rovinato si rifà.
        std::fs::write(&path, r#"{"server":"x","client":"y","pairing":"z"}"#).unwrap();
        assert!(Keys::open(Some(path)).server() != keys.server());
        assert_eq!(Psk::sentinel().id(), "GFsV9tLaSQm9HcFWpKsgYQOr7wFTvNUtkmFwuVz3zoo");
    }
}
