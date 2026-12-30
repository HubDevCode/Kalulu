//! La ricerca di TV e casse: mDNS per Google Cast, FCast, Sonos e Sendspin, SSDP per DLNA.

use crate::dlna::{self, Description, is_local};
use crate::{Device, Protocol, sendspin};
use kalulu_bonjour::{ResolvedService, ServiceDaemon, ServiceEvent};
use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use url::Url;

const INTERVAL: Duration = Duration::from_secs(15);
const ANSWERS: Duration = Duration::from_secs(3);
const MAX_RENDERERS: usize = 32;
const SERVICES: [(&str, Protocol); 5] = [
    ("_googlecast._tcp.local.", Protocol::GoogleCast),
    ("_fcast._tcp.local.", Protocol::Fcast),
    ("_sonos._tcp.local.", Protocol::Sonos),
    ("_sendspin._tcp.local.", Protocol::Sendspin),
    ("_sendspin-server._tcp.local.", Protocol::SendspinServer),
];
const TARGETS: [&str; 2] = [
    "urn:schemas-upnp-org:device:MediaRenderer:1",
    "urn:schemas-upnp-org:device:ZonePlayer:1",
];

#[derive(Default)]
struct Seen {
    /// Trovati con mDNS, per nome del servizio.
    announced: BTreeMap<String, Device>,
    /// Trovati con SSDP o Sonos già descritte.
    renderers: Vec<Device>,
}

impl Seen {
    fn list(&self) -> Vec<Device> {
        // Le Sonos annunciate si mostrano solo dopo aver chiesto i gruppi.
        let announced = self.announced.values();
        let mut list: Vec<Device> = announced
            .filter(|d| d.protocol != Protocol::Sonos)
            .chain(&self.renderers)
            .cloned()
            .collect();
        list.sort_by_key(|d| (d.name.to_lowercase(), d.protocol));
        list
    }
}

/// Cerca finché non viene lasciata cadere.
pub struct Discovery {
    daemon: Option<ServiceDaemon>,
    stop: Arc<AtomicBool>,
}

impl Discovery {
    /// `changed` riceve ogni volta l'elenco intero.
    pub fn start(changed: impl Fn(Vec<Device>) + Send + Sync + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let seen = Arc::new(Mutex::new(Seen::default()));
        let changed = {
            let (seen, stop) = (seen.clone(), stop.clone());
            Arc::new(move |change: &dyn Fn(&mut Seen)| {
                let mut seen = seen.lock().unwrap();
                change(&mut seen);
                if !stop.load(Relaxed) {
                    changed(seen.list());
                }
            })
        };
        let daemon = ServiceDaemon::new().ok();
        for (service, protocol) in SERVICES {
            let Some(events) = daemon.as_ref().and_then(|d| d.browse(service).ok()) else {
                continue;
            };
            let changed = changed.clone();
            std::thread::spawn(move || {
                // Finisce quando il demone si spegne.
                while let Ok(event) = events.recv() {
                    match event {
                        ServiceEvent::ServiceResolved(service) => {
                            if let Some(device) = read(&service, protocol) {
                                changed(&|seen| {
                                    let key = service.get_fullname().to_owned();
                                    seen.announced.insert(key, device.clone());
                                });
                            }
                        }
                        ServiceEvent::ServiceRemoved(_, name) => {
                            changed(&|seen| drop(seen.announced.remove(&name)));
                        }
                        _ => {}
                    }
                }
            });
        }
        let stopped = stop.clone();
        std::thread::spawn(move || {
            while !stopped.load(Relaxed) {
                let speakers: Vec<String> = {
                    let seen = seen.lock().unwrap();
                    let sonos = seen.announced.values();
                    let sonos = sonos.filter(|d| d.protocol == Protocol::Sonos);
                    sonos.filter_map(|d| d.description.clone()).collect()
                };
                let found = renderers(&speakers, &search());
                changed(&|seen| seen.renderers.clone_from(&found));
                let start = Instant::now();
                while start.elapsed() < INTERVAL && !stopped.load(Relaxed) {
                    std::thread::sleep(Duration::from_millis(200));
                }
            }
        });
        Self { daemon, stop }
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(daemon) = &self.daemon {
            daemon.shutdown().ok();
        }
    }
}

fn read(service: &ResolvedService, protocol: Protocol) -> Option<Device> {
    let property = |key| service.get_property_val_str(key).map(String::from);
    let mut addresses: Vec<IpAddr> = service
        .get_addresses()
        .iter()
        .map(|a| a.to_ip_addr())
        .collect();
    addresses.sort();
    let full = service.get_fullname();
    let name = full.split_once("._").map_or(full, |(name, _)| name);
    let (friendly, location) = if protocol.is_sendspin() { ("name", "path") } else { ("fn", "location") };
    let (friendly, location) = (property(friendly), property(location));
    describe(
        name,
        protocol,
        &addresses,
        service.get_port(),
        friendly,
        location,
    )
}

fn describe(
    name: &str,
    protocol: Protocol,
    addresses: &[IpAddr],
    port: u16,
    friendly: Option<String>,
    location: Option<String>,
) -> Option<Device> {
    let v4 = addresses.iter().filter(|a| a.is_ipv4());
    let device = |host: IpAddr, port, description| Device {
        id: format!("{}:{name}", protocol.name()),
        name: friendly
            .clone()
            .filter(|f| !f.trim().is_empty())
            .unwrap_or_else(|| name.to_owned()),
        protocol,
        host,
        port,
        description,
    };
    if protocol != Protocol::Sonos {
        let host = v4.chain(addresses).copied().find(|a| is_local(*a))?;
        // Per Sendspin è il percorso del collegamento, e deve esserci.
        let path = location.filter(|_| protocol.is_sendspin());
        if protocol.is_sendspin() && !path.as_deref().is_some_and(sendspin::is_path) {
            return None;
        }
        return Some(device(host, port, path));
    }
    let hosts: Vec<IpAddr> = v4.copied().filter(|a| is_local(*a)).collect();
    let location = match location.filter(|l| !l.trim().is_empty()) {
        Some(location) => location.trim().to_owned(),
        None => format!("http://{}:1400/xml/device_description.xml", hosts.first()?),
    };
    // L'annuncio non può mandarci a un altro indirizzo.
    let url = dlna::local_url(&location).ok()?;
    let host: IpAddr = url.host_str()?.parse().ok()?;
    let port = url.port_or_known_default()?;
    hosts
        .contains(&host)
        .then(|| device(host, port, Some(location)))
}

/// Chiede a tutta la rete chi suona musica e raccoglie gli indirizzi delle descrizioni.
fn search() -> Vec<String> {
    let mut interfaces: Vec<Ipv4Addr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .iter()
        .filter(|i| !i.is_loopback())
        .filter_map(|i| match i.ip() {
            IpAddr::V4(ip) if is_local(ip.into()) => Some(ip),
            _ => None,
        })
        .collect();
    interfaces.dedup();
    let searches: Vec<_> = interfaces
        .into_iter()
        .map(|ip| std::thread::spawn(move || search_from(ip).unwrap_or_default()))
        .collect();
    let mut found: Vec<String> = Vec::new();
    for location in searches
        .into_iter()
        .flat_map(|s| s.join().unwrap_or_default())
    {
        if !found.contains(&location) && found.len() < MAX_RENDERERS {
            found.push(location);
        }
    }
    found
}

fn search_from(ip: Ipv4Addr) -> std::io::Result<Vec<String>> {
    let socket = UdpSocket::bind((ip, 0))?;
    for target in TARGETS.iter().chain(&TARGETS) {
        let request = format!(
            "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {target}\r\n\r\n"
        );
        socket.send_to(request.as_bytes(), "239.255.255.250:1900")?;
    }
    let start = Instant::now();
    let mut found = Vec::new();
    let mut buffer = vec![0; 65_507];
    while let Some(left) = ANSWERS
        .checked_sub(start.elapsed())
        .filter(|l| !l.is_zero())
    {
        socket.set_read_timeout(Some(left))?;
        let Ok((len, from)) = socket.recv_from(&mut buffer) else {
            break;
        };
        let answer = String::from_utf8_lossy(&buffer[..len]);
        if is_local(from.ip())
            && let Some(location) = location(&answer)
        {
            found.push(location);
        }
    }
    Ok(found)
}

fn location(answer: &str) -> Option<String> {
    let mut lines = answer.lines();
    if lines.next()?.split(' ').nth(1) != Some("200") {
        return None;
    }
    lines
        .filter_map(|l| l.split_once(':'))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case("location"))
        .map(|(_, value)| value.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn renderer(location: &str) -> Option<Device> {
    let description = Description::fetch(location).ok()?;
    let url = Url::parse(location).ok()?;
    Some(Device {
        id: format!("dlna:{}", description.id),
        name: description.name,
        protocol: if description.sonos {
            Protocol::Sonos
        } else {
            Protocol::Dlna
        },
        host: url.host_str()?.parse().ok()?,
        port: url.port_or_known_default()?,
        description: Some(location.into()),
    })
}

/// Chiede a ognuno come si chiama e raggruppa le Sonos.
fn renderers(speakers: &[String], answers: &[String]) -> Vec<Device> {
    let mut locations: Vec<&String> = speakers.iter().chain(answers).collect();
    locations.sort();
    locations.dedup();
    let asked: Vec<_> = locations
        .into_iter()
        .take(MAX_RENDERERS)
        .cloned()
        .map(|l| std::thread::spawn(move || renderer(&l)))
        .collect();
    let found = asked.into_iter().filter_map(|t| t.join().ok()?);
    let found: HashMap<String, Device> = found.map(|d| (d.id.clone(), d)).collect();
    let (sonos, mut list): (Vec<Device>, Vec<Device>) = found
        .into_values()
        .partition(|d| d.protocol == Protocol::Sonos);
    let zones = sonos
        .iter()
        .find_map(|s| dlna::zones(s.description.as_deref()?).ok());
    let Some(zones) = zones else {
        list.extend(sonos);
        return list;
    };
    for zone in zones {
        let id = format!("dlna:{}", zone.id);
        let known = sonos.iter().find(|s| s.id == id).cloned();
        let device = known.or_else(|| {
            let url = dlna::local_url(&zone.location).ok()?;
            Some(Device {
                id,
                name: String::new(),
                protocol: Protocol::Sonos,
                host: url.host_str()?.parse().ok()?,
                port: url.port_or_known_default()?,
                description: Some(zone.location),
            })
        });
        list.extend(device.map(|d| Device {
            name: zone.name,
            ..d
        }));
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legge_le_risposte_ssdp() {
        let answer =
            "HTTP/1.1 200 OK\r\nCACHE-CONTROL: x\r\nLoCaTiOn : http://10.0.0.4:80/d.xml \r\n\r\n";
        assert_eq!(location(answer).unwrap(), "http://10.0.0.4:80/d.xml");
        assert_eq!(
            location("NOTIFY * HTTP/1.1\r\nLOCATION: http://a\r\n"),
            None
        );
        assert_eq!(location("HTTP/1.1 200 OK\r\nLOCATION:\r\n"), None);
    }

    #[test]
    fn descrive_chi_si_annuncia() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        let all = [ip("fe80::1"), ip("192.168.1.9")];
        let tv = describe(
            "Chromecast-1",
            Protocol::GoogleCast,
            &all,
            8009,
            Some("Living room".into()),
            None,
        );
        let tv = tv.unwrap();
        assert_eq!((&*tv.name, tv.host, tv.port), ("Living room", all[1], 8009));
        let speaker = |path: Option<&str>| describe("Cucina", Protocol::Sendspin, &all, 8928, None, path.map(String::from));
        assert_eq!(speaker(Some("/sendspin")).unwrap().description.unwrap(), "/sendspin");
        for path in [None, Some(""), Some("sendspin"), Some("//altrove/x"), Some("/a?b"), Some("/a b"), Some("/%2")] {
            assert!(speaker(path).is_none(), "{path:?}");
        }
        let sonos = |location: Option<&str>| {
            let location = location.map(String::from);
            describe("RINCON", Protocol::Sonos, &all, 1443, None, location)
        };
        let found = sonos(None).unwrap();
        assert_eq!(found.port, 1400);
        assert!(
            found
                .description
                .unwrap()
                .starts_with("http://192.168.1.9:1400/")
        );
        assert!(sonos(Some("http://192.168.1.9:1400/x.xml")).is_some());
        assert!(sonos(Some("http://192.168.1.10:1400/x.xml")).is_none());
        assert!(sonos(Some("https://192.168.1.9/x.xml")).is_none());
    }
}
