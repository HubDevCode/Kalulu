//! `dns_sd.h`, che su iPhone fa parte del sistema.

use crate::text;
use mdns_sd::{Error, ServiceEvent, ServiceInfo};
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString, c_char, c_void};
use std::net::ToSocketAddrs;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Ref = *mut c_void;
type Browsed = extern "C" fn(Ref, u32, u32, i32, *const c_char, *const c_char, *const c_char, *mut c_void);
type Resolved = extern "C" fn(Ref, u32, u32, i32, *const c_char, *const c_char, u16, u16, *const u8, *mut c_void);
type Registered = extern "C" fn(Ref, u32, i32, *const c_char, *const c_char, *const c_char, *mut c_void);

unsafe extern "C" {
    fn DNSServiceBrowse(to: *mut Ref, flags: u32, interface: u32, kind: *const c_char, domain: *const c_char, told: Browsed, context: *mut c_void) -> i32;
    fn DNSServiceResolve(to: *mut Ref, flags: u32, interface: u32, name: *const c_char, kind: *const c_char, domain: *const c_char, told: Resolved, context: *mut c_void) -> i32;
    fn DNSServiceRegister(
        to: *mut Ref, flags: u32, interface: u32, name: *const c_char, kind: *const c_char, domain: *const c_char, host: *const c_char,
        port: u16, length: u16, text: *const c_void, told: Registered, context: *mut c_void,
    ) -> i32;
    fn DNSServiceRefSockFD(of: Ref) -> i32;
    fn DNSServiceProcessResult(of: Ref) -> i32;
    fn DNSServiceRefDeallocate(of: Ref);
}

const ADDED: u32 = 2;
/// Il nome del nostro servizio supera i 15 caratteri della norma: il sistema lo accetta solo nella rete locale.
const LOCAL: &CStr = c"local.";
const RESOLVING: Duration = Duration::from_secs(8);

/// Una domanda aperta al sistema.
struct Asked(Ref);

impl Asked {
    fn new(ask: impl FnOnce(*mut Ref) -> i32) -> Option<Self> {
        let mut to = null_mut();
        (ask(&mut to) == 0 && !to.is_null()).then_some(Self(to))
    }

    /// Aspetta un po' le risposte, che arrivano alla funzione data con la domanda. `false`: il filo si è rotto.
    fn wait(&self) -> bool {
        // SAFETY: la domanda è aperta finché esiste `self`.
        unsafe {
            let mut one = libc::pollfd { fd: DNSServiceRefSockFD(self.0), events: libc::POLLIN, revents: 0 };
            libc::poll(&mut one, 1, 300) <= 0 || DNSServiceProcessResult(self.0) == 0
        }
    }
}

impl Drop for Asked {
    fn drop(&mut self) {
        // SAFETY: si chiude una volta sola.
        unsafe { DNSServiceRefDeallocate(self.0) }
    }
}

/// Lo stesso di `mdns_sd`, per ciò che ne usa Kalulu.
#[derive(Clone)]
pub struct ServiceDaemon {
    stop: Arc<AtomicBool>,
}

impl ServiceDaemon {
    pub fn new() -> Result<Self, Error> {
        Ok(Self { stop: Arc::default() })
    }

    pub fn set_service_name_len_max(&self, _: u8) -> Result<(), Error> {
        Ok(())
    }

    /// Le reti adatte le sceglie il sistema.
    pub fn disable_interface(&self, _: &str) -> Result<(), Error> {
        Ok(())
    }

    pub fn shutdown(&self) -> Result<(), Error> {
        self.stop.store(true, Relaxed);
        Ok(())
    }

    /// Tiene viva una domanda: dopo un sonno dell'app il sistema la chiude, e va rifatta.
    fn keep(&self, mut ask: impl FnMut() -> Option<Asked> + Send + 'static) {
        let stop = self.stop.clone();
        std::thread::spawn(move || {
            while !stop.load(Relaxed) {
                if let Some(asked) = ask() {
                    while !stop.load(Relaxed) && asked.wait() {}
                }
                if !stop.load(Relaxed) {
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        });
    }

    pub fn register(&self, service: ServiceInfo) -> Result<(), Error> {
        let name = c_text(name_of(service.get_fullname(), service.get_type()))?;
        let kind = c_text(short(service.get_type()))?;
        let words = text::write(service.get_properties().iter().map(|p| (p.key(), p.val_str())));
        let port = service.get_port().to_be();
        self.keep(move || {
            // SAFETY: il sistema copia testi e proprietà.
            Asked::new(|to| unsafe {
                DNSServiceRegister(to, 0, 0, name.as_ptr(), kind.as_ptr(), LOCAL.as_ptr(), null(), port, words.len() as u16, words.as_ptr().cast(), registered, null_mut())
            })
        });
        Ok(())
    }

    pub fn browse(&self, service: &str) -> Result<Receiver<ServiceEvent>, Error> {
        let (tell, events) = channel();
        let kind = c_text(short(service))?;
        let search = Box::new(Search { kind: service.to_owned(), tell: Mutex::new(tell), here: Mutex::default(), stop: self.stop.clone() });
        self.keep(move || {
            // Una ricerca nuova ridice tutto da capo.
            search.here.lock().unwrap().clear();
            let context = (&raw const *search).cast_mut().cast();
            // SAFETY: `search` vive quanto il thread che fa le domande e ne ascolta le risposte.
            Asked::new(|to| unsafe { DNSServiceBrowse(to, 0, 0, kind.as_ptr(), LOCAL.as_ptr(), browsed, context) })
        });
        Ok(events)
    }
}

struct Search {
    kind: String,
    tell: Mutex<Sender<ServiceEvent>>,
    /// Su quali reti si vede ognuno: è sparito quando non si vede più su nessuna.
    here: Mutex<HashMap<String, HashSet<u32>>>,
    stop: Arc<AtomicBool>,
}

extern "C" fn registered(_: Ref, _: u32, _: i32, _: *const c_char, _: *const c_char, _: *const c_char, _: *mut c_void) {}

extern "C" fn browsed(_: Ref, flags: u32, interface: u32, error: i32, name: *const c_char, _: *const c_char, _: *const c_char, context: *mut c_void) {
    if error != 0 {
        return;
    }
    // SAFETY: il contesto è la ricerca data a `DNSServiceBrowse`, il nome un testo C.
    let (search, name) = unsafe { (&*context.cast::<Search>(), CStr::from_ptr(name).to_string_lossy().into_owned()) };
    let mut here = search.here.lock().unwrap();
    let tell = search.tell.lock().unwrap().clone();
    if flags & ADDED != 0 {
        here.entry(name.clone()).or_default().insert(interface);
        let (kind, stop) = (search.kind.clone(), search.stop.clone());
        std::thread::spawn(move || {
            if let Some(found) = resolve(&name, &kind, interface, &stop) {
                tell.send(ServiceEvent::ServiceResolved(Box::new(found.as_resolved_service()))).ok();
            }
        });
    } else if let Some(on) = here.get_mut(&name) {
        on.remove(&interface);
        if on.is_empty() {
            here.remove(&name);
            tell.send(ServiceEvent::ServiceRemoved(search.kind.clone(), format!("{name}.{}", search.kind))).ok();
        }
    }
}

type Answer = Option<(String, u16, Vec<(String, String)>)>;

extern "C" fn resolved(_: Ref, _: u32, _: u32, error: i32, _: *const c_char, host: *const c_char, port: u16, length: u16, words: *const u8, context: *mut c_void) {
    if error != 0 {
        return;
    }
    // SAFETY: il contesto è la risposta di `resolve`, che aspetta; testo e proprietà valgono per questa chiamata.
    unsafe {
        let words = if words.is_null() { &[] } else { std::slice::from_raw_parts(words, length.into()) };
        *context.cast::<Answer>() = Some((CStr::from_ptr(host).to_string_lossy().into_owned(), u16::from_be(port), text::read(words)));
    }
}

fn resolve(name: &str, kind: &str, interface: u32, stop: &AtomicBool) -> Option<ServiceInfo> {
    let (c_name, c_kind) = (c_text(name).ok()?, c_text(short(kind)).ok()?);
    let mut answer: Answer = None;
    let context = (&raw mut answer).cast();
    // SAFETY: `answer` vive più della domanda, chiusa prima di leggerla.
    let asked = Asked::new(|to| unsafe { DNSServiceResolve(to, 0, interface, c_name.as_ptr(), c_kind.as_ptr(), LOCAL.as_ptr(), resolved, context) })?;
    let from = Instant::now();
    // SAFETY: la scrive solo `resolved`, chiamata da `wait` in questo thread.
    while unsafe { (*context.cast::<Answer>()).is_none() } {
        if stop.load(Relaxed) || from.elapsed() > RESOLVING || !asked.wait() {
            return None;
        }
    }
    drop(asked);
    let (host, port, words) = answer?;
    // I nomi `.local` li conosce anche il sistema. Gli indirizzi che valgono su una rete sola non servono: c'è l'altro.
    let addresses: Vec<String> = (host.trim_end_matches('.'), port)
        .to_socket_addrs()
        .ok()?
        .map(|a| a.ip())
        .filter(|a| !matches!(a, std::net::IpAddr::V6(v6) if v6.is_unicast_link_local()))
        .map(|a| a.to_string())
        .collect();
    let words: HashMap<String, String> = words.into_iter().collect();
    ServiceInfo::new(kind, name, &host, addresses.join(",").as_str(), port, words).ok()
}

/// `_nome._tcp`, senza il dominio.
fn short(kind: &str) -> &str {
    kind.trim_end_matches("local.").trim_end_matches('.')
}

fn name_of<'a>(full: &'a str, kind: &str) -> &'a str {
    full.strip_suffix(kind).unwrap_or(full).trim_end_matches('.')
}

fn c_text(text: &str) -> Result<CString, Error> {
    CString::new(text).map_err(|e| Error::Msg(e.to_string()))
}
