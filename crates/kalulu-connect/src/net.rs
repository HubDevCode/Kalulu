//! Indirizzi, tentativi e limiti: si parla solo con la rete di casa o con una VPN.

use crate::discovery::Found;
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Indirizzi tenuti per ogni dispositivo.
const MAX_ENDPOINTS: usize = 8;
const FIRST_WAIT: i64 = 30_000;
const MAX_WAIT: i64 = 600_000;

pub fn is_device_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Un nome che arriva da fuori, senza caratteri strani e non troppo lungo.
pub fn clean_name(name: &str) -> String {
    let text: String = name.chars().filter(|c| !c.is_control()).collect();
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").chars().take(64).collect()
}

fn is_lan_v4(ip: Ipv4Addr) -> bool {
    // Oltre alle reti private vale 100.64.0.0/10, quella delle VPN come Tailscale.
    let [a, b, ..] = ip.octets();
    ip.is_private() || (a == 100 && (64..128).contains(&b))
}

fn is_lan_v6(ip: Ipv6Addr) -> bool {
    ip.is_unique_local() || ip.is_unicast_link_local()
}

pub fn is_lan(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_lan_v4(ip),
        IpAddr::V6(ip) => is_lan_v6(ip),
    }
}

/// Chi può collegarsi a noi.
pub fn is_allowed_client(ip: IpAddr) -> bool {
    let ip = ip.to_canonical();
    ip.is_loopback() || is_lan(ip) || matches!(ip, IpAddr::V4(v4) if v4.is_link_local())
}

/// `10.0.0.2`, `fe80::1%3`… `None` se non è un indirizzo a cui ci si può collegare.
pub fn host(text: &str, loopback: bool) -> Option<IpAddr> {
    let (address, zone) = match text.split_once('%') {
        Some((address, zone)) => (address, Some(zone)),
        None => (text, None),
    };
    let ip: IpAddr = address.parse().ok()?;
    let good_zone = zone.is_none_or(|z| {
        ip.is_ipv6()
            && !z.is_empty()
            && z.chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    });
    (good_zone && (is_lan(ip) || (loopback && ip.is_loopback()))).then_some(ip)
}

/// L'indirizzo scritto a mano: `192.168.1.5:4000` o `[fd00::1]:4000`.
pub fn parse_endpoint(text: &str) -> Option<(String, u16)> {
    let text = text.trim();
    let (address, port) = match text.strip_prefix('[') {
        Some(rest) => rest.split_once("]:").filter(|(a, _)| a.contains(':'))?,
        None => text.split_once(':').filter(|(_, p)| !p.contains(':'))?,
    };
    host(address, true)?;
    let digits = !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit());
    let port: u16 = port.parse().ok().filter(|p| digits && *p > 0)?;
    Some((address.into(), port))
}

/// Gli indirizzi di questo computer nella rete di casa, prima quelli IPv4.
pub fn addresses() -> Vec<IpAddr> {
    let mut list: Vec<IpAddr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback() && is_lan_interface(&i.name))
        .map(|i| i.ip())
        .filter(|ip| is_lan(*ip))
        .collect();
    list.sort();
    list.dedup();
    list
}

/// Vero se l'indirizzo è nella stessa rete di uno di questo dispositivo: gli altri difficilmente si raggiungono.
pub fn is_near(host: &str, own: &[IpAddr]) -> bool {
    let Ok(IpAddr::V4(ip)) = host.parse() else { return false };
    own.iter().any(|o| matches!(o, IpAddr::V4(o) if o.octets()[..3] == ip.octets()[..3]))
}

/// Le reti finte di macchine virtuali e VPN e quella della SIM non portano a nessun telefono.
pub fn is_lan_interface(name: &str) -> bool {
    const VIRTUAL: [&str; 15] = [
        "br-", "docker", "veth", "tun", "tap", "ppp", "vpn", "wg", "virbr",
        "ccmni", "rmnet", "v4-", "clat", "pdp", "wwan",
    ];
    let name = name.to_lowercase();
    !VIRTUAL.iter().any(|v| name.starts_with(v))
}

/// Dove si può trovare ogni dispositivo. Finché non ci si collega davvero non c'è da fidarsi.
#[derive(Default)]
pub struct Endpoints {
    known: HashMap<String, Vec<Found>>,
    /// Quelli il cui primo indirizzo ha già funzionato.
    proven: HashSet<String>,
}

impl Endpoints {
    pub fn found(&mut self, device: Found) {
        let list = self.known.entry(device.device_id.clone()).or_default();
        let same = |d: &Found| d.host == device.host && d.port == device.port;
        if let Some(old) = list.iter_mut().find(|d| same(d)) {
            *old = device;
        } else if list.len() < MAX_ENDPOINTS {
            // Meglio IPv4: gli indirizzi locali IPv6 a volte non si raggiungono.
            let first_v6 = list.iter().position(|d| d.host.contains(':'));
            let at = match first_v6 {
                Some(i) if !device.host.contains(':') => {
                    i.max(usize::from(self.proven.contains(&device.device_id)))
                }
                _ => list.len(),
            };
            list.insert(at.min(list.len()), device);
        }
    }

    pub fn proven(&mut self, device: Found) {
        if device.service.is_empty() || device.port == 0 {
            return;
        }
        let list = self.known.entry(device.device_id.clone()).or_default();
        list.retain(|d| (&d.host, d.port) != (&device.host, device.port));
        self.proven.insert(device.device_id.clone());
        list.insert(0, device);
        list.truncate(MAX_ENDPOINTS);
    }

    pub fn first(&self, id: &str) -> Option<&Found> {
        self.known.get(id)?.first()
    }

    /// Non risponde: la prossima volta si prova un altro indirizzo.
    pub fn failed(&mut self, id: &str, host: &str, port: u16) {
        let Some(list) = self.known.get_mut(id) else {
            return;
        };
        if let Some(i) = list.iter().position(|d| d.host == host && d.port == port) {
            let device = list.remove(i);
            list.push(device);
        }
    }

    pub fn lost(&mut self, service: &str) {
        for list in self.known.values_mut() {
            list.retain(|d| d.service != service);
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// Un'attesa che raddoppia a ogni tentativo.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Wait {
    interval: i64,
    until: i64,
    trying: bool,
}

/// Quando riprovare a collegarsi da soli a un dispositivo abbinato.
#[derive(Default)]
pub struct Retry(HashMap<String, Wait>);

impl Retry {
    pub fn is_due(&self, id: &str, now: i64) -> bool {
        self.0.get(id).is_none_or(|w| !w.trying && now >= w.until)
    }

    pub fn begin(&mut self, id: &str, now: i64) -> bool {
        let due = self.is_due(id, now);
        if due {
            self.0.entry(id.into()).or_default().trying = true;
        }
        due
    }

    pub fn failed(&mut self, id: &str, now: i64) {
        let wait = self.0.entry(id.into()).or_default();
        let interval = if wait.interval == 0 {
            FIRST_WAIT
        } else {
            (wait.interval * 2).min(MAX_WAIT)
        };
        *wait = Wait {
            interval,
            until: now + interval,
            trying: false,
        };
    }

    pub fn cancel(&mut self, id: &str) {
        if let Some(wait) = self.0.get_mut(id) {
            wait.trying = false;
        }
    }

    pub fn reset(&mut self, id: &str) {
        self.0.remove(id);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// Quando ricominciare la ricerca in rete perché manca un dispositivo abbinato.
#[derive(Default)]
pub struct Rescan {
    missing: HashSet<String>,
    interval: i64,
    last: i64,
}

impl Rescan {
    pub fn reset(&mut self, now: i64) {
        (self.interval, self.last) = (FIRST_WAIT, now);
    }

    pub fn is_due(&mut self, now: i64, missing: HashSet<String>, failed: bool) -> bool {
        if missing != self.missing {
            self.missing = missing;
            self.reset(now);
        }
        if (self.missing.is_empty() && !failed) || now - self.last < self.interval {
            return false;
        }
        self.last = now;
        self.interval = (self.interval * 2).min(MAX_WAIT);
        true
    }
}

/// Chi non si è ancora fatto riconoscere non può occupare tutti i posti.
#[derive(Default)]
pub struct Admission(HashMap<IpAddr, usize>);

impl Admission {
    pub fn enter(&mut self, ip: IpAddr) -> bool {
        let here = self.0.get(&ip).copied().unwrap_or(0);
        let free = here < 2 && self.0.values().sum::<usize>() < 4;
        if free {
            self.0.insert(ip, here + 1);
        }
        free
    }

    pub fn leave(&mut self, ip: IpAddr) {
        if let Some(count) = self.0.get_mut(&ip) {
            *count -= 1;
            if *count == 0 {
                self.0.remove(&ip);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(host: &str, port: u16) -> Found {
        Found {
            service: format!("s-{host}"),
            device_id: "d".into(),
            host: host.into(),
            port,
            ..Default::default()
        }
    }

    #[test]
    fn codici_e_nomi() {
        assert!(is_device_id("abc-DEF_123"));
        assert!(!is_device_id("") && !is_device_id("a/b") && !is_device_id("dé"));
        assert_eq!(
            clean_name("  Telefono \n di\u{7}  Anna "),
            "Telefono di Anna"
        );
        assert_eq!(clean_name(&"x".repeat(100)).len(), 64);
    }

    #[test]
    fn solo_reti_di_casa() {
        for good in [
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "100.100.1.1",
            "fd00::1",
            "fe80::1%3",
        ] {
            assert!(host(good, false).is_some(), "{good}");
        }
        for bad in [
            "8.8.8.8",
            "172.32.0.1",
            "127.0.0.1",
            "192.168.01.1",
            "2001:db8::1",
            "10.0.0.1%3",
            "fe80::1%",
            "casa.local",
        ] {
            assert!(host(bad, false).is_none(), "{bad}");
        }
        assert!(is_allowed_client("::ffff:192.168.1.2".parse().unwrap()));
        assert!(!is_allowed_client("::ffff:8.8.8.8".parse().unwrap()));
        assert!(!is_lan_interface("docker0") && is_lan_interface("wlan0"));
        assert!(!is_lan_interface("ccmni0") && !is_lan_interface("rmnet_data2"));
        let own = ["192.168.1.11".parse().unwrap()];
        assert!(is_near("192.168.1.3", &own) && !is_near("10.126.29.105", &own) && !is_near("fe80::1%2", &own));
    }

    #[test]
    fn indirizzi_scritti_a_mano() {
        assert_eq!(
            parse_endpoint(" 192.168.1.5:4000 "),
            Some(("192.168.1.5".into(), 4000))
        );
        assert_eq!(parse_endpoint("[fd00::1]:80"), Some(("fd00::1".into(), 80)));
        assert_eq!(parse_endpoint("127.0.0.1:1"), Some(("127.0.0.1".into(), 1)));
        for bad in [
            "192.168.1.5",
            "8.8.8.8:80",
            "fd00::1:80",
            "[10.0.0.1]:80",
            "10.0.0.1:0",
            "10.0.0.1:+80",
            "10.0.0.1:70000",
        ] {
            assert!(parse_endpoint(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn preferisce_ipv4_e_quello_che_ha_funzionato() {
        let mut e = Endpoints::default();
        e.found(found("fe80::1%2", 1));
        e.found(found("192.168.1.2", 1));
        assert_eq!(e.first("d").unwrap().host, "192.168.1.2");
        e.proven(found("fe80::1%2", 1));
        e.found(found("192.168.1.3", 1));
        assert_eq!(e.first("d").unwrap().host, "fe80::1%2");
        e.failed("d", "fe80::1%2", 1);
        assert_ne!(e.first("d").unwrap().host, "fe80::1%2");
        e.lost("s-192.168.1.3");
        e.lost("s-192.168.1.2");
        assert_eq!(e.first("d").unwrap().host, "fe80::1%2");
    }

    #[test]
    fn i_tentativi_si_diradano() {
        let mut r = Retry::default();
        assert!(r.begin("d", 0) && !r.begin("d", 0));
        r.failed("d", 0);
        assert!(!r.is_due("d", 29_999) && r.is_due("d", 30_000));
        r.failed("d", 30_000);
        assert!(!r.is_due("d", 89_999) && r.is_due("d", 90_000));
        r.reset("d");
        assert!(r.is_due("d", 0));

        let mut s = Rescan::default();
        let missing = || HashSet::from(["d".to_owned()]);
        assert!(!s.is_due(0, missing(), false));
        assert!(s.is_due(30_000, missing(), false) && !s.is_due(60_000, missing(), false));
        assert!(!s.is_due(900_000, HashSet::new(), false));
    }

    #[test]
    fn pochi_posti_per_gli_sconosciuti() {
        let mut a = Admission::default();
        let ip = |n: u8| IpAddr::from([10, 0, 0, n]);
        assert!(a.enter(ip(1)) && a.enter(ip(1)) && !a.enter(ip(1)));
        assert!(a.enter(ip(2)) && a.enter(ip(3)) && !a.enter(ip(4)));
        a.leave(ip(1));
        assert!(a.enter(ip(4)));
    }
}
