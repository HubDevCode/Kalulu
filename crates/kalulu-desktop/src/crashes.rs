//! I resoconti degli errori gravi. Restano su questo computer: li manda chi ascolta, se vuole.

use kalulu_lang::tr;
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::{fs, io};

const MAX_REPORTS: usize = 50;
const MAX_TEXT: usize = 256 * 1024;
const PENDING: &str = "da-mostrare";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub id: String,
    /// Millisecondi dal 1970.
    pub at: i64,
    pub version: String,
    /// Sistema, thread, messaggio e chiamate, già senza dati personali.
    pub text: String,
}

/// La cartella dei resoconti. Copiarlo costa poco.
#[derive(Clone)]
pub struct Crashes(Arc<PathBuf>);

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("espressione sbagliata")
}

static HEADER: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r#"(?im)\b(authorization|cookie|set-cookie|client-token|x-csrf-token)\b(["']?\s*[:=]).*$"#,
    )
});
static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r#"(?i)\b(https?|wss?)://(?:[^@/?#\s"'<>]*@)?([^/?#\s"'<>]+)([^?#\s"'<>]*)([?#][^\s"'<>]*)?"#,
    )
});
static SCHEME: LazyLock<Regex> = LazyLock::new(|| {
    regex(r#"(?i)\b(Bearer|Basic|SAPISIDHASH|SAPISID1PHASH|SAPISID3PHASH)\s+[^\s,;"']+"#)
});
static SECRET: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r#"(?i)\b(auth[_-]?token|auth|access[_-]?token|refresh[_-]?token|id[_-]?token|po[_-]?token|token|password|secret|api[_-]?key|key|session|sapisid|sid|signature|sig)\b["']?\s*[:=]\s*["']?[^\s,;"']+"#,
    )
});
static OPAQUE: LazyLock<Regex> = LazyLock::new(|| regex(r"[A-Za-z0-9_\-+=%]{40,}"));
static PIECE: LazyLock<Regex> = LazyLock::new(|| regex(r"^[A-Za-z0-9_\-+=%.]{24,}$"));
static NUMBERS: LazyLock<Regex> = LazyLock::new(|| regex(r"[0-9A-Za-z_:.]{3,}"));

/// La cartella dell'utente, che ha il suo nome.
const HOME: &str = if cfg!(windows) { "USERPROFILE" } else { "HOME" };

/// Toglie chiavi, indirizzi firmati, indirizzi di rete e il nome dell'utente dai percorsi.
pub fn redact(text: &str) -> String {
    let text = match std::env::var(HOME) {
        Ok(home) if home.len() > 1 => text.replace(&home, "~"),
        _ => text.into(),
    };
    let text = HEADER.replace_all(&text, "$1$2 <tolto>");
    let text = ADDRESS.replace_all(&text, |c: &Captures| {
        // Anche i pezzi lunghi del percorso possono essere firme.
        let pieces = c[3]
            .split('/')
            .map(|p| if PIECE.is_match(p) { "<tolto>" } else { p });
        let path = pieces.collect::<Vec<_>>().join("/");
        let query = if c.get(4).is_some() { "?<tolto>" } else { "" };
        format!("{}://{}{path}{query}", &c[1], &c[2])
    });
    let text = SCHEME.replace_all(&text, "$1 <tolto>");
    let text = SECRET.replace_all(&text, "$1=<tolto>");
    let text = OPAQUE.replace_all(&text, "<tolto>");
    let text = NUMBERS.replace_all(&text, |c: &Captures| address(&c[0]));
    text.into_owned()
}

/// Una parola intera: `::`, i nomi del codice e le ore come 12:30:00 non sono indirizzi.
fn address(text: &str) -> String {
    let core = text.trim_end_matches(['.', ':']);
    let (host, port) = match core.rsplit_once(':') {
        Some((host, port)) if host.parse::<Ipv4Addr>().is_ok() => (host, Some(port)),
        _ => (core, None),
    };
    let v6 = || host.len() > 2 && host.parse::<Ipv6Addr>().is_ok();
    if host.parse::<Ipv4Addr>().is_err() && !v6() {
        return text.into();
    }
    let port = port.map(|p| format!(":{p}")).unwrap_or_default();
    format!("<indirizzo>{port}{}", &text[core.len()..])
}

impl Crashes {
    pub fn new(folder: PathBuf) -> Self {
        Self(Arc::new(folder))
    }

    /// Da adesso ogni panico di qualunque thread lascia un resoconto. Va chiamato una volta, all'avvio.
    pub fn install(&self, version: &'static str) {
        let (this, before) = (self.clone(), std::panic::take_hook());
        std::panic::set_hook(Box::new(move |info| {
            let thread = std::thread::current();
            let text = format!(
                "{} {} / {}\n\n{info}\n\n{}",
                std::env::consts::OS,
                std::env::consts::ARCH,
                thread.name().unwrap_or(tr("unnamed")),
                std::backtrace::Backtrace::force_capture()
            );
            this.save(version, &text).ok();
            before(info);
        }));
    }

    /// Salva un resoconto e lo segna da mostrare al prossimo avvio.
    pub fn save(&self, version: &str, text: &str) -> io::Result<Report> {
        fs::create_dir_all(&*self.0)?;
        let time = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
        let mut text = redact(text);
        text.truncate(text.floor_char_boundary(MAX_TEXT));
        let report = Report {
            id: format!("{:020}", time.as_nanos()),
            at: time.as_millis() as i64,
            version: version.into(),
            text,
        };
        self.write(
            &format!("{}.json", report.id),
            &serde_json::to_vec(&report)?,
        )?;
        self.write(PENDING, report.id.as_bytes())?;
        for old in self.all().into_iter().skip(MAX_REPORTS) {
            fs::remove_file(self.0.join(format!("{}.json", old.id))).ok();
        }
        Ok(report)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(&*self.0)?;
        io::Write::write_all(&mut file, bytes)?;
        file.persist(self.0.join(name))?;
        Ok(())
    }

    /// Dal più nuovo.
    pub fn all(&self) -> Vec<Report> {
        let files = fs::read_dir(&*self.0).into_iter().flatten().flatten();
        let mut all: Vec<Report> = files
            .filter(|f| f.path().extension().is_some_and(|e| e == "json"))
            .filter_map(|f| serde_json::from_slice(&fs::read(f.path()).ok()?).ok())
            .collect();
        all.sort_by(|a, b| b.id.cmp(&a.id));
        all
    }

    /// L'ultimo resoconto che chi ascolta non ha ancora visto.
    pub fn pending(&self) -> Option<Report> {
        let id = fs::read_to_string(self.0.join(PENDING)).ok()?;
        self.all().into_iter().find(|r| r.id == id)
    }

    /// Il resoconto è stato visto; resta nell'elenco.
    pub fn dismiss(&self) {
        fs::remove_file(self.0.join(PENDING)).ok();
    }

    pub fn clear(&self) {
        self.dismiss();
        for report in self.all() {
            fs::remove_file(self.0.join(format!("{}.json", report.id))).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toglie_i_segreti() {
        let long = "a".repeat(45);
        let home = std::env::var(HOME).unwrap_or_default();
        for (before, after) in [
            ("Cookie: SID=abc; HSID=def", "Cookie: <tolto>".to_string()),
            (
                "{\"authorization\": \"Bearer x\"}",
                "{\"authorization\": <tolto>".into(),
            ),
            ("usa Bearer abc123, poi", "usa Bearer <tolto>, poi".into()),
            ("access_token=abc&x", "access_token=<tolto>".into()),
            (&long, "<tolto>".into()),
            (
                "https://io:pw@x.googlevideo.com/videoplayback/abcdefghijklmnopqrstuvwxyz/a?sig=1&n=2 fine",
                "https://x.googlevideo.com/videoplayback/<tolto>/a?<tolto> fine".into(),
            ),
            ("da 192.168.1.5:4000.", "da <indirizzo>:4000.".into()),
            (
                "da fe80::1 a 2001:db8::5",
                "da <indirizzo> a <indirizzo>".into(),
            ),
        ] {
            assert_eq!(redact(before), after);
        }
        for same in [
            "alle 12:30:00 di oggi",
            "kalulu_player::queue::Queue::set, riga 1.2.3",
            "crates/kalulu-app/src/main.rs:10:5",
            "<core::ops::function::FnOnce<()>>::call_once",
        ] {
            assert_eq!(redact(same), same);
        }
        if home.len() > 1 {
            assert_eq!(redact(&format!("{home}/x.rs:1")), "~/x.rs:1");
        }
    }

    #[test]
    fn resoconti() {
        let dir = tempfile::tempdir().unwrap();
        let crashes = Crashes::new(dir.path().join("errori"));
        assert!(crashes.all().is_empty() && crashes.pending().is_none());
        for i in 0..MAX_REPORTS + 3 {
            crashes.save("1.0.0", &format!("numero {i}")).unwrap();
        }
        let all = crashes.all();
        assert_eq!(all.len(), MAX_REPORTS);
        assert_eq!(all[0].text, format!("numero {}", MAX_REPORTS + 2));
        assert_eq!(crashes.pending().as_ref(), Some(&all[0]));
        crashes.dismiss();
        assert!(crashes.pending().is_none() && crashes.all().len() == MAX_REPORTS);
        crashes.clear();
        assert!(crashes.all().is_empty());
    }

    #[test]
    fn un_panico_lascia_un_resoconto() {
        let dir = tempfile::tempdir().unwrap();
        let crashes = Crashes::new(dir.path().into());
        crashes.install("1.2.3");
        let thread = std::thread::Builder::new().name("prova".into());
        let ended = thread.spawn(|| panic!("di prova, token=abc")).unwrap();
        assert!(ended.join().is_err());
        drop(std::panic::take_hook());
        let found = crashes.pending().unwrap();
        assert_eq!(found.version, "1.2.3");
        let text = found.text;
        assert!(
            text.contains("/ prova") && text.contains("di prova, token=<tolto>"),
            "{text}"
        );
    }
}
