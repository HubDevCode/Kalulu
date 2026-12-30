//! La ricerca degli altri dispositivi in rete con mDNS.

use crate::net;
use kalulu_bonjour::{ResolvedService, ScopedIp, ServiceDaemon, ServiceEvent, ServiceInfo};
use std::net::IpAddr;

const SERVICE: &str = "_metrolist-connect._tcp.local.";
const MAX_NAME: usize = 48;
/// `metrolist-connect` supera i 15 caratteri della norma: senza dirlo la libreria non annuncia niente.
const MAX_SERVICE: u8 = 30;

/// Un dispositivo visto in rete: quello che dice di sé non è ancora verificato.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    /// Il nome con cui si annuncia; vuoto se non l'abbiamo trovato con la ricerca.
    pub service: String,
    pub device_id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub kind: DeviceKind,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DeviceKind {
    Phone,
    Desktop,
    Car,
    Watch,
    Ios,
    #[default]
    Unknown,
}

impl DeviceKind {
    /// L'apparecchio su cui gira Kalulu.
    pub const HERE: Self = if cfg!(target_os = "ios") { Self::Ios } else if cfg!(target_os = "android") { Self::Phone } else { Self::Desktop };

    pub fn name(self) -> &'static str {
        match self {
            Self::Phone => "android_phone",
            Self::Desktop => "desktop",
            Self::Car => "android_auto",
            Self::Watch => "wear_os",
            Self::Ios => "ios",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_name(name: &str) -> Self {
        [
            Self::Phone,
            Self::Desktop,
            Self::Car,
            Self::Watch,
            Self::Ios,
        ]
        .into_iter()
        .find(|k| k.name() == name)
        .unwrap_or_default()
    }

    /// Il primo che si conosce.
    pub fn or(self, other: Self) -> Self {
        if self == Self::Unknown { other } else { self }
    }
}

pub enum Sighting {
    Found(Vec<Found>),
    Lost(String),
}

/// Si annuncia e cerca gli altri finché non viene lasciato cadere.
pub struct Discovery {
    daemon: ServiceDaemon,
}

impl Discovery {
    pub fn start(
        id: &str,
        name: &str,
        port: u16,
        mut seen: impl FnMut(Sighting) + Send + 'static,
    ) -> Result<Self, String> {
        let text = |e: kalulu_bonjour::Error| e.to_string();
        let daemon = ServiceDaemon::new().map_err(text)?;
        daemon.set_service_name_len_max(MAX_SERVICE).map_err(text)?;
        let found = Self {
            daemon: daemon.clone(),
        };
        for interface in if_addrs::get_if_addrs().unwrap_or_default() {
            if !net::is_lan_interface(&interface.name) {
                daemon
                    .disable_interface(interface.name.as_str())
                    .map_err(text)?;
            }
        }
        let instance = format!("metrolist-{id}-{:08x}", fastrand::u32(..));
        let short: String = net::clean_name(name).chars().take(MAX_NAME).collect();
        let properties = [
            ("deviceId", id),
            ("deviceName", &short),
            ("deviceType", DeviceKind::HERE.name()),
        ];
        let host = format!("{instance}.local.");
        let service = ServiceInfo::new(SERVICE, &instance, &host, "", port, &properties[..])
            .map_err(text)?
            .enable_addr_auto();
        daemon.register(service).map_err(text)?;
        let events = daemon.browse(SERVICE).map_err(text)?;
        let own = id.to_owned();
        std::thread::Builder::new()
            .name("kalulu-ricerca".into())
            .spawn(move || {
                // Finisce quando il demone si spegne.
                while let Ok(event) = events.recv() {
                    match event {
                        ServiceEvent::ServiceResolved(service) => {
                            let list = read(&service);
                            if list.iter().any(|d| d.device_id != own) {
                                seen(Sighting::Found(list));
                            }
                        }
                        ServiceEvent::ServiceRemoved(_, name) => seen(Sighting::Lost(name)),
                        _ => {}
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(found)
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        self.daemon.shutdown().ok();
    }
}

fn read(service: &ResolvedService) -> Vec<Found> {
    let property = |key| service.get_property_val_str(key).unwrap_or_default();
    let address = |ip: &ScopedIp| {
        let link_local = matches!(ip.to_ip_addr(), IpAddr::V6(v6) if v6.is_unicast_link_local());
        match ip {
            ScopedIp::V6(v6) if link_local => format!("{}%{}", v6.addr(), v6.scope_id().index),
            other => other.to_ip_addr().to_string(),
        }
    };
    let id = property("deviceId");
    let mut hosts: Vec<String> = service
        .get_addresses()
        .iter()
        .map(address)
        .filter(|h| net::host(h, false).is_some())
        .collect();
    let own = net::addresses();
    hosts.sort_by_key(|h| (h.contains(':'), !net::is_near(h, &own)));
    if !net::is_device_id(id) || service.get_port() == 0 {
        return Vec::new();
    }
    let make = |host| Found {
        service: service.get_fullname().into(),
        device_id: id.into(),
        name: net::clean_name(property("deviceName")),
        host,
        port: service.get_port(),
        kind: DeviceKind::from_name(property("deviceType")),
    };
    hosts.into_iter().map(make).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Due dispositivi sulla stessa rete si vedono davvero.
    #[test]
    #[ignore = "usa la rete di casa"]
    fn due_dispositivi_si_trovano() {
        let (tell, heard) = std::sync::mpsc::channel();
        let _one = Discovery::start("prova-uno", "Uno", 4001, |_| {}).unwrap();
        let look = move |s| {
            if let Sighting::Found(list) = s {
                tell.send(list).ok();
            }
        };
        let _two = Discovery::start("prova-due", "Due", 4002, look).unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(15);
        let mut seen = Vec::new();
        while let Ok(list) = heard.recv_timeout(end.saturating_duration_since(std::time::Instant::now())) {
            seen.extend(list.into_iter().map(|d| (d.device_id, d.port)));
            if seen.contains(&("prova-uno".into(), 4001)) {
                return;
            }
        }
        panic!("visti solo {seen:?}");
    }

    #[test]
    fn legge_quello_che_annuncia_un_dispositivo() {
        let make = |id: &str| {
            let properties = [
                ("deviceId", id),
                ("deviceName", "Telefono"),
                ("deviceType", "android_phone"),
            ];
            let addresses = "8.8.8.8,192.168.1.7,fd00::7";
            ServiceInfo::new(SERVICE, "x", "x.local.", addresses, 4000, &properties[..])
                .unwrap()
                .as_resolved_service()
        };
        let list = read(&make("abc"));
        let hosts: Vec<_> = list.iter().map(|d| d.host.as_str()).collect();
        assert_eq!(hosts, ["192.168.1.7", "fd00::7"]);
        assert_eq!(
            (list[0].name.as_str(), list[0].kind, list[0].port),
            ("Telefono", DeviceKind::Phone, 4000)
        );
        assert!(read(&make("a/b")).is_empty());
    }
}
