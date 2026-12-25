//! I programmi autorizzati. Ognuno ha la sua chiave, così se ne può togliere uno senza toccare gli altri.

use kalulu_lang::{tr, trf};
use kalulu_data::SettingsFile;
use ring::digest::{SHA256, digest};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_CLIENTS: usize = 20;
const MAX_NAME: usize = 40;
/// L'ultimo uso si scrive al massimo una volta al minuto.
const USE_EVERY_MS: i64 = 60_000;

/// Della chiave si tiene solo l'impronta: non si può più rileggere.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Client {
    pub id: String,
    pub name: String,
    token_hash: String,
    /// Millisecondi dal 1970.
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("{}", tr("a name is needed"))]
    NoName,
    #[error("{}", trf!("there are already {MAX_CLIENTS} programs", MAX_CLIENTS = MAX_CLIENTS))]
    TooMany,
    #[error("{}", trf!("couldn't save: {}", _0))]
    Save(#[from] io::Error),
}

pub(crate) struct Clients {
    file: SettingsFile<Vec<Client>>,
    list: Mutex<Vec<Client>>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn random_hex<const N: usize>() -> String {
    let mut bytes = [0; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .expect("niente numeri casuali dal sistema");
    hex(&bytes)
}

fn hash(token: &str) -> String {
    hex(digest(&SHA256, token.as_bytes()).as_ref())
}

/// Ci mette lo stesso tempo qualunque sia la prima lettera sbagliata.
fn same(a: &str, b: &str) -> bool {
    let pairs = a.bytes().zip(b.bytes());
    a.len() == b.len() && pairs.fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

fn now() -> i64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    time.map_or(0, |t| t.as_millis() as i64)
}

impl Clients {
    pub fn new(path: PathBuf) -> Self {
        let file = SettingsFile::new(path);
        let list = Mutex::new(file.load());
        Self { file, list }
    }

    pub fn all(&self) -> Vec<Client> {
        self.list.lock().unwrap().clone()
    }

    /// Il programma e la sua chiave, che si vede solo adesso.
    pub fn add(&self, name: &str) -> Result<(Client, String), ClientError> {
        let name: String = name.trim().chars().take(MAX_NAME).collect();
        if name.is_empty() {
            return Err(ClientError::NoName);
        }
        let mut list = self.list.lock().unwrap();
        if list.len() >= MAX_CLIENTS {
            return Err(ClientError::TooMany);
        }
        let token = random_hex::<32>();
        let client = Client {
            id: random_hex::<8>(),
            name,
            token_hash: hash(&token),
            created_at: now(),
            last_used_at: None,
        };
        let mut new = list.clone();
        new.push(client.clone());
        self.file.save(&new)?;
        *list = new;
        Ok((client, token))
    }

    /// Vale dalla prossima richiesta, anche se il file non si riesce a scrivere.
    pub fn revoke(&self, id: &str) -> Result<(), ClientError> {
        let mut list = self.list.lock().unwrap();
        list.retain(|c| c.id != id);
        Ok(self.file.save(&list)?)
    }

    /// Di chi è la chiave scritta nell'intestazione `Authorization`.
    pub fn authenticate(&self, header: Option<&str>) -> Option<Client> {
        let token = header?.strip_prefix("Bearer ").filter(|t| !t.is_empty())?;
        let shown = hash(token);
        let mut list = self.list.lock().unwrap();
        // Si guardano tutti, per non dire col tempo quale somiglia di più.
        let found = list.iter().enumerate().fold(None, |found, (i, c)| {
            if same(&c.token_hash, &shown) {
                Some(i)
            } else {
                found
            }
        })?;
        let time = now();
        if list[found]
            .last_used_at
            .is_none_or(|t| time - t >= USE_EVERY_MS)
        {
            list[found].last_used_at = Some(time);
            self.file.save(&list).ok();
        }
        Some(list[found].clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_chiavi_restano_solo_come_impronta() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("programmi.json");
        let clients = Clients::new(path.clone());
        let (client, token) = clients.add(" Script ").unwrap();
        assert_eq!((client.name.as_str(), token.len()), ("Script", 64));
        assert!(!std::fs::read_to_string(&path).unwrap().contains(&token));
        let ask = |c: &Clients, t: &str| c.authenticate(Some(t)).map(|c| c.id);
        let good = format!("Bearer {token}");
        assert_eq!(ask(&clients, &good), Some(client.id.clone()));
        assert_eq!(ask(&clients, &format!("{good}x")), None);
        assert_eq!(ask(&clients, &token), None);
        assert_eq!(ask(&clients, "Bearer "), None);
        assert!(clients.all()[0].last_used_at.is_some());
        // Dopo il riavvio la chiave vale ancora, finché non la si toglie.
        let again = Clients::new(path.clone());
        assert!(ask(&again, &good).is_some());
        again.revoke(&client.id).unwrap();
        assert!(again.all().is_empty() && ask(&again, &good).is_none());
        assert!(Clients::new(path).all().is_empty());
    }

    #[test]
    fn nomi_e_limite() {
        let dir = tempfile::tempdir().unwrap();
        let clients = Clients::new(dir.path().join("programmi.json"));
        assert!(matches!(clients.add("  "), Err(ClientError::NoName)));
        for i in 0..MAX_CLIENTS {
            clients.add(&format!("{i}{}", "è".repeat(60))).unwrap();
        }
        assert_eq!(clients.all()[0].name.chars().count(), MAX_NAME);
        assert!(matches!(clients.add("uno"), Err(ClientError::TooMany)));
    }
}
