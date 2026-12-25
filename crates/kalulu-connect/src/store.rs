//! Il file con il nome di questo dispositivo e quelli abbinati. Contiene segreti: lo legge solo l'utente.

use crate::crypto::{self, Key};
use crate::discovery::DeviceKind;
use crate::link::Account;
use crate::net;
use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub enabled: bool,
    /// 0 per una porta qualsiasi.
    pub port: u16,
    pub id: String,
    pub name: String,
    pub default: Option<String>,
    pairs: Vec<Paired>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Paired {
    pub id: String,
    pub name: String,
    pub model: String,
    kind: String,
    account: String,
    anonymous: bool,
    secret: String,
    uses: u64,
}

impl std::fmt::Debug for Paired {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Paired({})", self.id)
    }
}

impl Paired {
    pub fn kind(&self) -> DeviceKind {
        DeviceKind::from_name(&self.kind)
    }

    fn belongs(&self, id: &str, account: &Account) -> bool {
        self.id == id && self.is_of(account)
    }

    fn is_of(&self, account: &Account) -> bool {
        *account != Account::Unresolved
            && self.anonymous == (*account == Account::Anonymous)
            && self.account == account.fingerprint()
    }

    fn key(&self) -> Option<Key> {
        crypto::decode(&self.secret)?.try_into().ok()
    }
}

#[cfg(windows)]
use kalulu_windows::secret::{read as read_secret, write as write_secret};

#[cfg(unix)]
fn read_secret(path: &Path) -> std::io::Result<Vec<u8>> {
    std::fs::read(path)
}

#[cfg(unix)]
fn write_secret(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let new = path.with_extension("nuovo");
    std::fs::remove_file(&new).ok();
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)?;
    file.write_all(data)?;
    file.sync_all()?;
    std::fs::rename(&new, path)
}

pub struct Store {
    path: PathBuf,
    pub saved: Saved,
}

impl Store {
    pub fn open(path: PathBuf) -> Self {
        let read = read_secret(&path).ok();
        let mut saved: Saved = read
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if !net::is_device_id(&saved.id) {
            let id = crypto::encode(&crypto::random::<9>());
            saved.id = id.replace('/', "-").replace('+', "_");
        }
        Self { path, saved }
    }

    pub fn write(&self) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        write_secret(&self.path, &serde_json::to_vec(&self.saved)?)
    }

    pub fn secret(&self, id: &str, account: &Account) -> Option<Key> {
        let pair = self.saved.pairs.iter().find(|p| p.belongs(id, account))?;
        pair.key()
    }

    /// I dispositivi abbinati con questo account, da quello più usato.
    pub fn paired(&self, account: &Account) -> Vec<&Paired> {
        let mut list: Vec<&Paired> = self
            .saved
            .pairs
            .iter()
            .filter(|p| p.is_of(account))
            .collect();
        list.sort_by_key(|p| std::cmp::Reverse(p.uses));
        list
    }

    pub fn pair(
        &mut self,
        id: &str,
        name: &str,
        account: &Account,
        secret: &Key,
    ) -> std::io::Result<()> {
        let old = self.saved.pairs.clone();
        let known = old.iter().find(|p| p.belongs(id, account)).cloned();
        self.saved.pairs.retain(|p| !p.belongs(id, account));
        self.saved.pairs.push(Paired {
            id: id.into(),
            name: name.into(),
            account: account.fingerprint(),
            anonymous: *account == Account::Anonymous,
            secret: crypto::encode(secret),
            ..known.unwrap_or_default()
        });
        self.write().inspect_err(|_| self.saved.pairs = old)
    }

    /// Dimentica un dispositivo; con `secret` solo se è ancora quello.
    pub fn forget(&mut self, id: &str, account: &Account, secret: Option<&Key>) {
        self.saved.pairs.retain(|p| {
            !p.belongs(id, account) || secret.is_some_and(|s| p.key().as_ref() != Some(s))
        });
        self.write().ok();
    }

    /// Nome, modello e tipo che il dispositivo ha detto una volta riconosciuto.
    pub fn describe(
        &mut self,
        id: &str,
        account: &Account,
        name: &str,
        model: &str,
        kind: DeviceKind,
    ) {
        let Some(pair) = self.saved.pairs.iter_mut().find(|p| p.belongs(id, account)) else {
            return;
        };
        let kind = kind.or(pair.kind()).name();
        if (pair.name.as_str(), pair.model.as_str(), pair.kind.as_str()) != (name, model, kind) {
            (pair.name, pair.model, pair.kind) = (name.into(), model.into(), kind.into());
            self.write().ok();
        }
    }

    pub fn used(&mut self, id: &str, account: &Account) {
        if let Some(pair) = self.saved.pairs.iter_mut().find(|p| p.belongs(id, account)) {
            pair.uses += 1;
            self.write().ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ricorda_i_dispositivi_di_ogni_account() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dentro/connect.json");
        let mut s = Store::open(path.clone());
        let (nobody, anna) = (Account::Anonymous, Account::Known("anna".into()));
        s.pair("uno", "Telefono", &nobody, &[1; 32]).unwrap();
        s.pair("uno", "Telefono", &anna, &[2; 32]).unwrap();
        s.pair("due", "Tablet", &anna, &[3; 32]).unwrap();
        s.used("due", &anna);
        let id = s.saved.id.clone();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        #[cfg(windows)]
        assert!(!String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains("Telefono"));

        let mut s = Store::open(path);
        assert_eq!(s.saved.id, id);
        assert_eq!(s.secret("uno", &nobody), Some([1; 32]));
        assert_eq!(s.secret("uno", &anna), Some([2; 32]));
        assert_eq!(s.secret("uno", &Account::Unresolved), None);
        let names = |s: &Store| {
            s.paired(&anna)
                .iter()
                .map(|p| p.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&s), ["Tablet", "Telefono"]);
        s.describe("uno", &anna, "Pixel", "P9", DeviceKind::Phone);
        s.forget("uno", &anna, Some(&[9; 32]));
        assert_eq!(names(&s), ["Tablet", "Pixel"]);
        s.forget("uno", &anna, None);
        assert_eq!(names(&s), ["Tablet"]);
        assert!(s.secret("uno", &nobody).is_some());
    }
}
