//! La ricerca dei dispositivi in rete. Su iPhone un'app può parlare da sé in multicast solo con un permesso che
//! Apple dà a mano: lì la stessa ricerca la fa il Bonjour di sistema, con gli stessi nomi di `mdns-sd`.

pub use mdns_sd::{Error, ResolvedService, ScopedIp, ServiceEvent, ServiceInfo};

#[cfg(target_os = "ios")]
mod system;
#[cfg(target_os = "ios")]
pub use system::ServiceDaemon;
#[cfg(not(target_os = "ios"))]
pub use mdns_sd::ServiceDaemon;

/// Le proprietà nel formato di DNS-SD: ognuna `chiave=valore`, con davanti quanto è lunga.
#[cfg(any(target_os = "ios", test))]
mod text {
    pub fn write<'a>(all: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<u8> {
        let mut out = Vec::new();
        for (key, value) in all {
            let one = format!("{key}={value}");
            if let Ok(length) = u8::try_from(one.len()) {
                out.push(length);
                out.extend(one.bytes());
            }
        }
        out
    }

    pub fn read(mut bytes: &[u8]) -> Vec<(String, String)> {
        let mut all = Vec::new();
        while let Some((&length, rest)) = bytes.split_first() {
            let Some((one, rest)) = rest.split_at_checked(length.into()) else { break };
            bytes = rest;
            let one = String::from_utf8_lossy(one);
            let (key, value) = one.split_once('=').unwrap_or((&one, ""));
            if !key.is_empty() {
                all.push((key.to_owned(), value.to_owned()));
            }
        }
        all
    }

    #[test]
    fn le_proprieta_vanno_e_tornano() {
        let all = [("deviceName", "Più caffè"), ("path", "/a=b")];
        let bytes = write(all.into_iter());
        assert_eq!(read(&bytes), all.map(|(k, v)| (k.to_owned(), v.to_owned())));
        // Un annuncio tagliato non fa danni.
        assert_eq!(read(&bytes[..bytes.len() - 1]).len(), 1);
        assert!(read(&[0]).is_empty());
    }
}
