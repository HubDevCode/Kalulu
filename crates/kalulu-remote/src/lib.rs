//! Kalulu comandato da altri programmi: script, assistenti e altri dispositivi della rete di casa.
//! Ogni operazione è una richiesta JSON su HTTP, e a scelta anche uno strumento MCP.

mod api;
mod clients;
mod http;
mod mcp;
mod service;
#[cfg(test)]
mod tests;

pub use api::{Action, Deck, Now};
pub use clients::{Client, ClientError, MAX_CLIENTS};
pub use kalulu_home::filter::Options as FilterOptions;
pub use service::{Fault, Operation, Operations, Permits};

use api::Api;
use clients::Clients;
use http::Server;
use kalulu_core::{Playlists, Votes};
use kalulu_data::Data;
use kalulu_files::LocalFiles;
use kalulu_import::{Finder, Importer};
use kalulu_youtube::YouTube;
use serde::{Deserialize, Serialize};
use service::{Access, Joined};
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub const DEFAULT_PORT: u16 = 8765;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub port: u16,
    /// Risponde anche agli altri dispositivi della rete. Le chiavi viaggiano senza cifratura.
    pub network: bool,
    /// Offre le operazioni anche come strumenti MCP.
    pub mcp: bool,
    /// Chi comanda può anche cancellare: playlist, cronologia, scarichi, profili.
    pub delete: bool,
    /// Chi comanda può far ascoltare il microfono, o ciò che suona il computer.
    pub microphone: bool,
}

impl Settings {
    fn access(&self) -> Access {
        Access {
            network: self.network,
            mcp: self.mcp,
            permits: Permits {
                delete: self.delete,
                microphone: self.microphone,
            },
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            port: DEFAULT_PORT,
            network: false,
            mcp: false,
            delete: false,
            microphone: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum State {
    #[default]
    Stopped,
    Running {
        port: u16,
        network: bool,
    },
    /// Di solito la porta è già usata.
    Failed(String),
}

/// Copiarlo costa poco: le copie sono lo stesso server.
#[derive(Clone)]
pub struct Remote(Arc<Inner>);

struct Inner {
    operations: Arc<dyn Operations>,
    api: Option<Arc<Api>>,
    clients: Arc<Clients>,
    access: Arc<Mutex<Access>>,
    running: Mutex<Running>,
}

#[derive(Default)]
struct Running {
    settings: Settings,
    server: Option<Server>,
    state: State,
}

/// Le parti di Kalulu che si possono comandare.
pub struct Parts {
    pub youtube: YouTube,
    pub data: Data,
    pub files: LocalFiles,
    pub playlists: Playlists,
    pub votes: Votes,
    pub deck: Box<dyn Deck>,
}

impl Remote {
    /// Resta fermo finché le impostazioni non lo accendono. `clients` è il file dei programmi autorizzati.
    pub fn new(parts: Parts, clients: PathBuf) -> Self {
        let finder = Box::new(parts.youtube.clone());
        Self::build(parts, finder, clients, None)
    }

    /// Come [`Self::new`], con in più le operazioni di chi apre: stanno nello stesso elenco.
    pub fn with_desk(parts: Parts, clients: PathBuf, desk: Arc<dyn Operations>) -> Self {
        let finder = Box::new(parts.youtube.clone());
        Self::build(parts, finder, clients, Some(desk))
    }

    #[cfg(test)]
    fn with_finder(parts: Parts, finder: Box<dyn Finder>, clients: PathBuf) -> Self {
        Self::build(parts, finder, clients, None)
    }

    fn build(
        parts: Parts,
        finder: Box<dyn Finder>,
        clients: PathBuf,
        desk: Option<Arc<dyn Operations>>,
    ) -> Self {
        let finder: Arc<dyn Finder> = finder.into();
        let importer = Importer::with_finder(
            Box::new(finder.clone()),
            parts.data.clone(),
            parts.files,
            parts.playlists.clone(),
            parts.votes,
        );
        let api = Arc::new(Api::new(
            parts.data,
            Box::new(finder),
            importer,
            parts.playlists,
            parts.deck,
            FilterOptions::default(),
        ));
        let operations: Arc<dyn Operations> = match desk {
            Some(desk) => Arc::new(Joined::new(vec![api.clone(), desk])),
            None => api.clone(),
        };
        Self::with(operations, Some(api), clients)
    }

    fn with(operations: Arc<dyn Operations>, api: Option<Arc<Api>>, clients: PathBuf) -> Self {
        Self(Arc::new(Inner {
            operations,
            api,
            clients: Arc::new(Clients::new(clients)),
            access: Arc::default(),
            running: Mutex::default(),
        }))
    }

    pub fn state(&self) -> State {
        self.0.running.lock().unwrap().state.clone()
    }

    /// Accende, spegne o sposta il server. Se non era partito ci riprova.
    pub fn set_settings(&self, new: Settings) -> State {
        let mut running = self.0.running.lock().unwrap();
        *self.0.access.lock().unwrap() = new.access();
        let old = std::mem::replace(&mut running.settings, new.clone());
        let same = (old.port, old.network) == (new.port, new.network);
        if new.enabled && same && running.server.is_some() {
            return running.state.clone();
        }
        let moved = running.server.take().is_some();
        running.state = State::Stopped;
        if new.enabled {
            match self.listen_again(&new, moved) {
                Ok(server) => {
                    running.state = State::Running {
                        port: server.port,
                        network: new.network,
                    };
                    running.server = Some(server);
                }
                Err(e) => running.state = State::Failed(e.to_string()),
            }
        }
        running.state.clone()
    }

    /// Se la porta era nostra fino a un attimo fa, il sistema può metterci un momento a ridarla.
    fn listen_again(&self, settings: &Settings, moved: bool) -> std::io::Result<Server> {
        const TRIES: u32 = 10;
        let mut left = if moved { TRIES } else { 0 };
        loop {
            match self.listen(settings) {
                Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && left > 0 => {
                    left -= 1;
                    std::thread::sleep(std::time::Duration::from_millis(30));
                }
                result => return result,
            }
        }
    }

    fn listen(&self, settings: &Settings) -> std::io::Result<Server> {
        let inner = &self.0;
        let (operations, clients, access) = (
            inner.operations.clone(),
            inner.clients.clone(),
            inner.access.clone(),
        );
        let handler = move |request: &mut http::Request| {
            let access = *access.lock().unwrap();
            service::handle(&*operations, &clients, access, request)
        };
        Server::start(settings.port, settings.network, Arc::new(handler))
    }

    /// Le stesse scelte su cosa nascondere che valgono nel resto di Kalulu.
    pub fn set_filter(&self, options: FilterOptions) {
        if let Some(api) = &self.0.api {
            *api.filter.lock().unwrap() = options;
        }
    }

    pub fn clients(&self) -> Vec<Client> {
        self.0.clients.all()
    }

    /// Autorizza un programma. La chiave si vede solo adesso: va mostrata per copiarla e poi dimenticata.
    pub fn add_client(&self, name: &str) -> Result<(Client, String), ClientError> {
        self.0.clients.add(name)
    }

    pub fn revoke_client(&self, id: &str) -> Result<(), ClientError> {
        self.0.clients.revoke(id)
    }
}

/// Gli indirizzi IPv4 con cui gli altri dispositivi possono raggiungere questo computer.
pub fn network_addresses() -> Vec<Ipv4Addr> {
    let mut all: Vec<Ipv4Addr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.ip() {
            std::net::IpAddr::V4(ip) => Some(ip),
            _ => None,
        })
        .filter(|ip| !ip.is_loopback() && !ip.is_link_local())
        .collect();
    all.sort();
    all.dedup();
    all
}
