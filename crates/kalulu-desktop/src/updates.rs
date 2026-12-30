//! Le versioni su GitHub: controlla se ce n'è una nuova, la scarica e la verifica. Installarla tocca a chi chiama.

use kalulu_lang::{tr, trf};
use kalulu_data::Data;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

const SPACE: &str = "aggiornamenti";
const NIGHTLY: &str = "nightly";
const HOUR: i64 = 60 * 60 * 1000;
const MAX_REPLY: u64 = 8 * 1024 * 1024;

/// `1.2.3`, `v1.2.3-beta.2`, `1.2.3+a0d7aaf`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    numbers: [u32; 3],
    prerelease: Vec<String>,
}

fn number(text: &str) -> Option<u32> {
    let digits = text.bytes().all(|b| b.is_ascii_digit());
    let zero = text.len() > 1 && text.starts_with('0');
    text.parse().ok().filter(|_| digits && !zero)
}

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let allowed = |t: &str| {
            !t.is_empty()
                && t.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        };
        let text = text.strip_prefix('v').unwrap_or(text);
        let (text, build) = text.split_once('+').unwrap_or((text, "0"));
        let (text, prerelease) = match text.split_once('-') {
            Some((text, prerelease)) => (text, Some(prerelease)),
            None => (text, None),
        };
        if !allowed(build) || !prerelease.is_none_or(allowed) {
            return None;
        }
        let numbers: Vec<u32> = text.split('.').map(number).collect::<Option<_>>()?;
        // "beta2" vale come "beta.2".
        let mut parts: Vec<String> = Vec::new();
        for part in prerelease.into_iter().flat_map(|p| p.split('.')) {
            let split = part.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
            let (name, count) = part.split_at(split);
            let known = ["alpha", "beta", "rc"]
                .iter()
                .any(|k| k.eq_ignore_ascii_case(name));
            let count_only = count.bytes().all(|b| b.is_ascii_digit());
            if parts.is_empty() && known && count_only {
                parts.extend([name.into(), count.into()]);
            } else {
                parts.push(part.into());
            }
        }
        Some(Self {
            numbers: numbers.try_into().ok()?,
            prerelease: parts,
        })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        let part = |a: &String, b: &String| match (a.parse::<u32>(), b.parse::<u32>()) {
            (Ok(a), Ok(b)) => a.cmp(&b),
            (Ok(_), _) => Ordering::Less,
            (_, Ok(_)) => Ordering::Greater,
            _ => a.cmp(b),
        };
        let (a, b) = (&self.prerelease, &other.prerelease);
        self.numbers
            .cmp(&other.numbers)
            // Una versione finita viene dopo le sue prove.
            .then_with(|| a.is_empty().cmp(&b.is_empty()))
            .then_with(|| {
                let different = a.iter().zip(b).map(|(a, b)| part(a, b));
                different
                    .into_iter()
                    .find(|o| o.is_ne())
                    .unwrap_or(a.len().cmp(&b.len()))
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Channel {
    /// Segue il tipo di versione che è in uso.
    #[default]
    Automatic,
    Stable,
    /// Anche quelle fatte ogni notte.
    Nightly,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Asset {
    name: String,
    state: String,
    digest: Option<String>,
    #[serde(default)]
    size: u64,
    browser_download_url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Published {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    body: Option<String>,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
    target_commitish: Option<String>,
    #[serde(default)]
    html_url: String,
}

/// Una versione pubblicata.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Release {
    /// `1.2.3`, o `nightly`.
    pub version: String,
    pub nightly: bool,
    pub prerelease: bool,
    /// Le novità, in Markdown.
    pub notes: String,
    /// Come la scrive GitHub: `2026-12-24T10:00:00Z`.
    pub published_at: Option<String>,
    pub page: String,
    /// Il pacchetto per questo computer, se c'è.
    pub download: Option<String>,
    /// Quanto pesa, e la sua impronta SHA-256 in esadecimale.
    pub size: u64,
    pub digest: Option<String>,
    /// Distingue due versioni notturne, per non riproporre quella già rifiutata.
    pub key: String,
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("{}", trf!("GitHub isn't responding: {}", _0))]
    Network(String),
    #[error("{}", tr("GitHub's answer makes no sense"))]
    Reply,
    #[error("{}", tr("The update could not be downloaded."))]
    Download,
    #[error("{}", tr("The downloaded update did not match GitHub's checksum."))]
    Digest,
    #[error("{}", tr("Not enough storage space to install the update."))]
    Space,
    #[error("{}", tr("This release does not include a package for your device."))]
    Package,
    #[error("{}", tr("Canceled"))]
    Canceled,
}

/// Quello che si ricorda tra un avvio e l'altro.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Memory {
    tried_at: i64,
    checked_at: Option<i64>,
    releases: Vec<Published>,
    /// L'impronta del pacchetto notturno già installato.
    installed: Option<String>,
    /// La versione aperta l'ultima volta.
    ran: String,
    /// La versione già proposta e quante volte si è aperto Kalulu da allora.
    offered: String,
    opened: u32,
    /// L'ultima di cui si è mandata la notifica.
    told: String,
}

#[derive(Clone)]
pub struct Updates {
    /// Da dove si chiede; cambia solo nelle prove.
    api: String,
    /// `proprietario/progetto` su GitHub.
    repository: String,
    current: String,
    data: Data,
}

/// Il commit di una versione notturna come `14.0.0+a0d7aaf`.
fn commit(version: &str) -> Option<&str> {
    let (_, commit) = version.split_once('+')?;
    let hex = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
    (commit.len() >= 7 && commit.bytes().all(hex)).then_some(commit)
}

impl Published {
    fn is_nightly(&self) -> bool {
        self.tag_name == NIGHTLY
    }

    fn version(&self) -> &str {
        self.tag_name.strip_prefix('v').unwrap_or(&self.tag_name)
    }

    fn package(&self) -> Option<&Asset> {
        let ready = |end: &&str| self.assets.iter().find(|a| a.state == "uploaded" && a.name.ends_with(*end));
        PACKAGES.iter().find_map(ready)
    }

    fn release(&self) -> Release {
        let package = self.package();
        let digest = package
            .and_then(|p| p.digest.as_deref())
            .unwrap_or_default();
        Release {
            version: self.version().into(),
            nightly: self.is_nightly(),
            prerelease: self.prerelease,
            notes: self.body.clone().unwrap_or_default(),
            published_at: self.published_at.clone(),
            page: self.html_url.clone(),
            download: package.map(|p| p.browser_download_url.clone()),
            size: package.map_or(0, |p| p.size),
            digest: digest.strip_prefix("sha256:").map(str::to_ascii_lowercase),
            key: if self.is_nightly() {
                format!("{NIGHTLY}:{digest}")
            } else {
                self.version().into()
            },
        }
    }
}

/// Come finisce il nome del pacchetto per questo dispositivo, dal più adatto.
#[cfg(target_os = "ios")]
const PACKAGES: &[&str] = &["-ios.ipa"];
#[cfg(not(target_os = "ios"))]
const PACKAGES: &[&str] = match (cfg!(target_os = "android"), cfg!(windows), cfg!(target_arch = "aarch64")) {
    (true, _, true) => &["-android-arm64-v8a.apk", "-android-universal.apk"],
    (true, ..) => &["-android-x86_64.apk", "-android-universal.apk"],
    (_, true, true) => &["-windows-arm64-setup.exe"],
    (_, true, _) => &["-windows-x64-setup.exe"],
    (.., true) => &["-linux-aarch64.AppImage"],
    _ => &["-linux-x86_64.AppImage"],
};

/// Toglie le bozze e mette davanti le più nuove, con la notturna in fondo.
fn sorted(mut releases: Vec<Published>) -> Vec<Published> {
    releases.retain(|r| !r.draft && (r.is_nightly() || Version::parse(r.version()).is_some()));
    releases.sort_by_key(|r| std::cmp::Reverse(Version::parse(r.version())));
    releases
}

#[cfg(windows)]
use kalulu_windows::free_space;

#[cfg(unix)]
fn free_space(folder: &Path) -> Option<u64> {
    let stat = rustix::fs::statvfs(folder).ok()?;
    Some(stat.f_bavail * stat.f_frsize)
}

fn now() -> i64 {
    let time = std::time::UNIX_EPOCH.elapsed();
    time.map_or(0, |t| t.as_millis() as i64)
}

impl Updates {
    /// `current` è la versione in uso, quella di `CARGO_PKG_VERSION`.
    pub fn new(repository: &str, current: &str, data: Data) -> Self {
        Self {
            api: "https://api.github.com".into(),
            repository: repository.into(),
            current: current.into(),
            data,
        }
    }

    fn memory(&self) -> Memory {
        let found = self.data.get(SPACE, &self.repository);
        found.ok().flatten().unwrap_or_default()
    }

    fn remember(&self, memory: &Memory) {
        self.data.put(SPACE, &self.repository, memory).ok();
    }

    /// Da solo si controlla al massimo una volta all'ora, anche quando non è riuscito.
    pub fn is_due(&self) -> bool {
        let (now, last) = (now(), self.memory().tried_at);
        !(1..=now).contains(&last) || now - last >= HOUR
    }

    /// Quando è riuscito l'ultimo controllo, in millisecondi dal 1970.
    pub fn checked_at(&self) -> Option<i64> {
        self.memory().checked_at
    }

    /// Chiede a GitHub. Aspetta la rete.
    pub fn check(&self, channel: Channel) -> Result<Option<Release>, UpdateError> {
        let mut memory = self.memory();
        memory.tried_at = now();
        self.remember(&memory);
        let url = format!(
            "{}/repos/{}/releases?per_page=50",
            self.api, self.repository
        );
        let network = |e: ureq::Error| UpdateError::Network(e.to_string());
        let mut reply = ureq::get(&url)
            .config()
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", "Kalulu")
            .call()
            .map_err(network)?;
        let body = reply.body_mut().with_config().limit(MAX_REPLY);
        let body = body.read_to_string().map_err(network)?;
        memory.releases = sorted(serde_json::from_str(&body).map_err(|_| UpdateError::Reply)?);
        memory.checked_at = Some(now());
        let found = self.newer(&mut memory, channel);
        self.remember(&memory);
        Ok(found)
    }

    /// Quello che si sapeva dall'ultimo controllo, senza rete.
    pub fn known(&self, channel: Channel) -> Option<Release> {
        self.newer(&mut self.memory(), channel)
    }

    /// Tutte quelle pubblicate che si conoscono, dalla più nuova. Senza le notturne.
    pub fn all(&self) -> Vec<Release> {
        self.memory().releases.iter().filter(|r| !r.is_nightly()).map(Published::release).collect()
    }

    /// La versione in uso, se è tra quelle pubblicate.
    pub fn installed(&self) -> Option<Release> {
        let current = Version::parse(&self.current)?;
        self.all().into_iter().find(|r| Version::parse(&r.version).as_ref() == Some(&current))
    }

    /// Vero se dall'ultima volta la versione è cambiata: le novità vanno ancora mostrate.
    /// Alla prima apertura in assoluto non c'è niente da raccontare.
    pub fn just_updated(&self) -> bool {
        let mut memory = self.memory();
        if memory.ran.is_empty() {
            memory.ran = self.current.clone();
            self.remember(&memory);
        }
        memory.ran != self.current
    }

    /// Le novità di questa versione sono state mostrate.
    pub fn told_news(&self) {
        let mut memory = self.memory();
        memory.ran = self.current.clone();
        self.remember(&memory);
    }

    /// Se proporre una versione appena aperto Kalulu: la prima volta sì, poi un'apertura sì e una no.
    pub fn should_offer(&self, key: &str) -> bool {
        let mut memory = self.memory();
        if memory.offered == key {
            memory.opened += 1;
        } else {
            memory.offered = key.into();
            memory.opened = 0;
        }
        self.remember(&memory);
        memory.opened.is_multiple_of(2)
    }

    /// Vero una volta sola per ogni versione.
    pub fn should_notify(&self, key: &str) -> bool {
        let mut memory = self.memory();
        let new = memory.told != key;
        memory.told = key.into();
        self.remember(&memory);
        new
    }

    /// Scarica il pacchetto in `folder`, dove non resta nient'altro, e lo dà solo se è quello che dice GitHub.
    /// `progress` riceve da 0 a 1 e se risponde `false` si smette.
    pub fn download(&self, release: &Release, folder: &Path, progress: impl Fn(f32) -> bool) -> Result<PathBuf, UpdateError> {
        let address = release.download.as_deref().ok_or(UpdateError::Package)?;
        let digest = release.digest.as_deref().ok_or(UpdateError::Digest)?;
        let name = address.rsplit('/').next().filter(|n| !n.is_empty() && !n.contains(['\\', ':'])).ok_or(UpdateError::Package)?;
        std::fs::remove_dir_all(folder).ok();
        std::fs::create_dir_all(folder).map_err(|_| UpdateError::Space)?;
        // Serve posto per il pacchetto e per ciò che ne esce.
        if free_space(folder).is_some_and(|free| free < release.size * 2 + (32 << 20)) {
            return Err(UpdateError::Space);
        }
        let lost = |_: ureq::Error| UpdateError::Download;
        let limits = ureq::get(address).config().timeout_connect(Some(Duration::from_secs(20))).timeout_recv_body(Some(Duration::from_secs(1800))).build();
        let mut reply = limits.header("User-Agent", "Kalulu").call().map_err(lost)?;
        let mut from = reply.body_mut().as_reader();
        let part = folder.join("scarico.part");
        let mut file = std::fs::File::create(&part).map_err(|_| UpdateError::Space)?;
        let (mut hash, mut done, mut buffer) = (Sha256::new(), 0, vec![0; 128 << 10]);
        loop {
            let read = from.read(&mut buffer).map_err(|_| UpdateError::Download)?;
            if read == 0 {
                break;
            }
            done += read as u64;
            if done > release.size {
                break;
            }
            hash.update(&buffer[..read]);
            file.write_all(&buffer[..read]).map_err(|_| UpdateError::Space)?;
            if !progress(done as f32 / release.size as f32) {
                drop(file);
                std::fs::remove_file(&part).ok();
                return Err(UpdateError::Canceled);
            }
        }
        file.sync_all().map_err(|_| UpdateError::Space)?;
        drop(file);
        let found: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if done != release.size || found != digest {
            std::fs::remove_file(&part).ok();
            return Err(if done < release.size { UpdateError::Download } else { UpdateError::Digest });
        }
        let whole = folder.join(name);
        std::fs::rename(&part, &whole).map_err(|_| UpdateError::Space)?;
        Ok(whole)
    }

    fn newer(&self, memory: &mut Memory, channel: Channel) -> Option<Release> {
        let current = Version::parse(&self.current)?;
        let newer = |r: &&Published| Version::parse(r.version()).is_some_and(|v| v > current);
        if let Some(found) = memory.releases.iter().find(newer) {
            return Some(found.release());
        }
        let nightly = memory.releases.iter().find(|r| r.is_nightly())?;
        // L'etichetta è sempre la stessa: solo l'impronta del pacchetto dice se è cambiato qualcosa.
        let digest = nightly.package()?.digest.clone()?;
        let commit = commit(&self.current);
        let target = nightly.target_commitish.as_deref().unwrap_or_default();
        if commit.is_some_and(|c| target.starts_with(c)) {
            memory.installed = Some(digest);
            return None;
        }
        let follows = match channel {
            Channel::Automatic => commit.is_some(),
            Channel::Stable => false,
            Channel::Nightly => true,
        };
        let same = memory.installed.as_ref() == Some(&digest);
        (follows && !same).then(|| nightly.release())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap_or_else(|| panic!("{text}"))
    }

    #[test]
    fn ordine_delle_versioni() {
        let order = [
            "0.9.10",
            "v1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta2",
            "1.0.0-beta.10",
            "1.0.0-rc.1",
            "1.0.0",
            "1.0.1",
            "1.10.0",
            "2.0.0",
        ];
        for pair in order.windows(2) {
            assert!(version(pair[0]) < version(pair[1]), "{pair:?}");
        }
        assert_eq!(version("1.0.0-beta2"), version("1.0.0-beta.2"));
        assert_eq!(version("1.0.0+a0d7aaf"), version("v1.0.0"));
        for bad in [
            "", "1.0", "1.0.0.0", "01.0.0", "1.0.0-", "1.0.x", "nightly", "1.-2.0",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
    }

    fn release(tag: &str, digest: &str, target: &str) -> serde_json::Value {
        json!({
            "tag_name": tag, "draft": false, "prerelease": tag == NIGHTLY, "body": "Novità",
            "published_at": "2026-12-24T10:00:00Z", "target_commitish": target,
            "html_url": format!("https://github.com/x/y/releases/tag/{tag}"),
            "assets": [
                { "name": "Kalulu-windows.zip", "state": "uploaded", "digest": null, "browser_download_url": "no" },
                { "name": format!("Kalulu{}", PACKAGES[0]), "state": "uploaded",
                  "digest": digest, "browser_download_url": "https://pacchetto" },
            ],
        })
    }

    fn updates(current: &str, releases: serde_json::Value) -> Updates {
        let updates = Updates::new("x/y", current, Data::in_memory().unwrap());
        let releases = sorted(serde_json::from_value(releases).unwrap());
        updates.remember(&Memory {
            releases,
            ..Default::default()
        });
        updates
    }

    #[test]
    fn propone_la_piu_nuova() {
        let mut draft = release("v9.0.0", "a", "");
        draft["draft"] = json!(true);
        let list = json!([
            release("v1.1.0", "a", ""),
            draft,
            release("v1.2.0", "b", ""),
            release("prova", "c", "")
        ]);
        let found = updates("1.0.0", list.clone())
            .known(Channel::Stable)
            .unwrap();
        assert_eq!(
            (found.version.as_str(), found.key.as_str()),
            ("1.2.0", "1.2.0")
        );
        assert_eq!(found.download.as_deref(), Some("https://pacchetto"));
        assert_eq!(updates("1.2.0", list).known(Channel::Nightly), None);
    }

    #[test]
    fn versioni_notturne() {
        let list = json!([
            release("v1.0.0", "a", ""),
            release(NIGHTLY, "sha256:1", "a0d7aaf999")
        ]);
        assert_eq!(
            updates("1.0.0", list.clone()).known(Channel::Automatic),
            None
        );
        let found = updates("1.0.0", list.clone())
            .known(Channel::Nightly)
            .unwrap();
        assert!(found.nightly && found.key == "nightly:sha256:1");
        // Una versione notturna segue le altre, ma non sé stessa.
        let old = updates("1.0.0+bbbbbbb", list.clone());
        assert!(old.known(Channel::Automatic).is_some());
        assert!(old.known(Channel::Stable).is_none());
        let same = updates("1.0.0+a0d7aaf", list);
        let mut memory = same.memory();
        assert_eq!(same.newer(&mut memory, Channel::Automatic), None);
        assert_eq!(memory.installed.as_deref(), Some("sha256:1"));
    }

    #[test]
    fn una_volta_all_ora() {
        let updates = updates("1.0.0", json!([]));
        assert!(updates.is_due());
        for (ago, due) in [(HOUR / 2, false), (HOUR, true), (-HOUR, true)] {
            updates.remember(&Memory {
                tried_at: now() - ago,
                ..Default::default()
            });
            assert_eq!(updates.is_due(), due, "{ago}");
        }
    }

    #[test]
    fn dopo_un_aggiornamento_e_quando_proporre() {
        let data = Data::in_memory().unwrap();
        let old = Updates::new("x/y", "1.0.0", data.clone());
        assert!(!old.just_updated() && !old.just_updated());
        let new = Updates::new("x/y", "1.1.0", data);
        // Finché non le ha viste, le novità restano da mostrare.
        assert!(new.just_updated() && new.just_updated());
        new.told_news();
        assert!(!new.just_updated());
        let offers: Vec<_> = ["1.2.0", "1.2.0", "1.2.0", "1.3.0", "1.3.0"].iter().map(|k| new.should_offer(k)).collect();
        assert_eq!(offers, [true, false, true, true, false]);
        assert!(new.should_notify("1.2.0") && !new.should_notify("1.2.0") && new.should_notify("1.3.0"));
        assert_eq!(new.installed(), None);
        let list = updates("1.1.0", json!([release("v1.1.0", "a", ""), release("v1.2.0", "b", ""), release(NIGHTLY, "c", "")]));
        assert_eq!(list.installed().unwrap().version, "1.1.0");
        assert_eq!(list.all().iter().map(|r| r.version.as_str()).collect::<Vec<_>>(), ["1.2.0", "1.1.0"]);
    }

    /// Un server che dà a ogni richiesta la risposta giusta, una volta sola.
    fn server(answers: Vec<Vec<u8>>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for body in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0; 4096];
                stream.read(&mut request).unwrap();
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
                stream.write_all(&body).ok();
            }
        });
        address
    }

    #[test]
    fn controlla_scarica_e_verifica() {
        let package = vec![7u8; 300_000];
        let digest: String = Sha256::digest(&package).iter().map(|b| format!("{b:02x}")).collect();
        let files = server(vec![package.clone(), package.clone(), package.clone(), package[..1000].to_vec()]);
        let mut found = release("v2.0.0", &format!("sha256:{digest}"), "");
        found["assets"][1]["size"] = json!(package.len());
        found["assets"][1]["browser_download_url"] = json!(format!("{files}/Kalulu-2.0.0.pacchetto"));
        let mut updates = Updates::new("x/y", "1.0.0", Data::in_memory().unwrap());
        updates.api = server(vec![json!([found]).to_string().into_bytes()]);
        let found = updates.check(Channel::Stable).unwrap().unwrap();
        assert_eq!((found.size, found.digest.as_deref()), (300_000, Some(digest.as_str())));
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path().join("aggiornamenti");
        let last = std::cell::Cell::new(0.0);
        let get = |release: &Release, go: bool| updates.download(release, &folder, |p| { last.set(p); go });
        let file = get(&found, true).unwrap();
        assert_eq!((std::fs::read(&file).unwrap(), last.get()), (package, 1.0));
        assert_eq!(file.file_name().unwrap(), "Kalulu-2.0.0.pacchetto");
        // Quello che non torna non resta sul disco.
        let empty = || std::fs::read_dir(&folder).unwrap().next().is_none();
        let changed = Release { digest: Some("0".repeat(64)), ..found.clone() };
        assert!(matches!(get(&changed, true), Err(UpdateError::Digest)) && empty());
        assert!(matches!(get(&found, false), Err(UpdateError::Canceled)) && empty());
        assert!(matches!(get(&found, true), Err(UpdateError::Download)) && empty());
        let unsigned = Release { digest: None, ..found.clone() };
        assert!(matches!(get(&unsigned, true), Err(UpdateError::Digest)));
        assert!(matches!(get(&Release { download: None, ..found }, true), Err(UpdateError::Package)));
    }

    #[test]
    #[ignore = "usa la rete"]
    fn github_dal_vivo() {
        let data = Data::in_memory().unwrap();
        let updates = Updates::new("FrancescoGrazioso/Meld", "0.0.1", data);
        let found = updates.check(Channel::Stable).unwrap().unwrap();
        println!("{} {:?} {}", found.version, found.download, found.page);
        assert!(updates.checked_at().is_some() && !updates.is_due());
        assert_eq!(updates.known(Channel::Stable), Some(found));
    }
}
