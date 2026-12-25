//! DLNA e Sonos: comandi SOAP a una TV o a una cassa.

use kalulu_lang::tr;
use crate::session::{Media, Now, Session, ended_near, invalid, pause, restarted, volume_percent};
use roxmltree::{Document, Node};
use std::io::{self, Read};
use std::net::{IpAddr, ToSocketAddrs};
use std::time::{Duration, Instant};
use url::{Host, Url};

const TIMEOUT: Duration = Duration::from_secs(8);
const MAX_XML: u64 = 1 << 20;
const POLL: Duration = Duration::from_secs(1);
const IDLE_POLL: Duration = Duration::from_secs(5);
const VOLUME_POLL: Duration = Duration::from_secs(15);
const MAX_ERRORS: u32 = 5;
/// Quanto si aspetta che cominci a suonare prima di saltare al punto giusto.
const SEEK_TRIES: u32 = 20;
const SEEK_WAIT: Duration = Duration::from_millis(250);
/// Salti provati mentre suona già.
const LATE_SEEKS: u32 = 5;
pub const FEATURES: &str =
    "DLNA.ORG_OP=01;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000";
const TOPOLOGY: &str = "urn:schemas-upnp-org:service:ZoneGroupTopology:1";

// ---- XML e HTTP ----

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            // Gli altri caratteri di controllo in XML non si possono scrivere.
            c if c < ' ' || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

fn named<'a, 'i>(
    node: Node<'a, 'i>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'i>> + 'a {
    node.descendants()
        .filter(move |n| n.is_element() && n.tag_name().name() == name)
}

fn text(node: Node, name: &'static str) -> Option<String> {
    let text = named(node, name).next()?.text().unwrap_or_default().trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Anche i tag con un prefisso non dichiarato: certe TV scrivono XML così.
fn parse(xml: &str) -> io::Result<Document<'_>> {
    Document::parse(xml.trim_start_matches('\u{feff}').trim()).map_err(|e| invalid(e.to_string()))
}

pub fn is_local(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

/// Un indirizzo `http` che porta a un apparecchio in casa e da nessun'altra parte.
pub fn local_url(text: &str) -> io::Result<Url> {
    let url = Url::parse(text).map_err(|e| invalid(e.to_string()))?;
    let local = match url.host() {
        Some(Host::Ipv4(ip)) => is_local(ip.into()),
        Some(Host::Ipv6(ip)) => is_local(ip.into()),
        Some(Host::Domain(name)) => {
            let mut found = (name, url.port().unwrap_or(80))
                .to_socket_addrs()?
                .peekable();
            found.peek().is_some() && found.all(|a| is_local(a.ip()))
        }
        None => false,
    };
    if url.scheme() == "http" && url.username().is_empty() && url.password().is_none() && local {
        Ok(url)
    } else {
        Err(invalid(tr("address outside the home network")))
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false)
        .max_redirects(0)
        .proxy(None)
        .build()
        .into()
}

fn body(response: ureq::http::Response<ureq::Body>) -> io::Result<(u16, String)> {
    let status = response.status().as_u16();
    let mut bytes = Vec::new();
    let reader = response.into_body().into_reader();
    reader.take(MAX_XML).read_to_end(&mut bytes)?;
    Ok((status, String::from_utf8_lossy(&bytes).into_owned()))
}

fn soap(
    agent: &ureq::Agent,
    url: &Url,
    service: &str,
    action: &str,
    arguments: &str,
) -> io::Result<String> {
    let envelope = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body><u:{action} xmlns:u="{}">{arguments}</u:{action}></s:Body></s:Envelope>"#,
        escape(service)
    );
    let response = agent
        .post(url.as_str())
        .header("Content-Type", "text/xml; charset=utf-8")
        .header("SOAPACTION", format!("\"{service}#{action}\""))
        .send(envelope)
        .map_err(io::Error::other)?;
    let (status, answer) = body(response)?;
    if (200..300).contains(&status) {
        return Ok(answer);
    }
    // Il motivo sta nel testo, per esempio 701 «Transition not available».
    let reason = parse(&answer).ok().and_then(|xml| {
        let code = text(xml.root(), "errorCode")?;
        let why = text(xml.root(), "errorDescription").unwrap_or_default();
        Some(format!(" (UPnP {code} {why})"))
    });
    let reason = reason.unwrap_or_default();
    Err(io::Error::other(format!("{action}: HTTP {status}{reason}")))
}

// ---- Descrizione ----

#[derive(Debug, Clone, PartialEq)]
pub struct Service {
    kind: String,
    url: Url,
}

/// Quello che un apparecchio dice di sé.
#[derive(Debug, Clone, PartialEq)]
pub struct Description {
    pub id: String,
    pub name: String,
    pub sonos: bool,
    transport: Service,
    volume: Option<Service>,
}

impl Description {
    pub fn fetch(location: &str) -> io::Result<Self> {
        let url = local_url(location)?;
        let response = agent().get(url.as_str()).call().map_err(io::Error::other)?;
        let (status, xml) = body(response)?;
        if !(200..300).contains(&status) {
            return Err(io::Error::other(format!("HTTP {status}")));
        }
        Self::read(&xml, &url)
    }

    fn read(xml: &str, base: &Url) -> io::Result<Self> {
        let xml = parse(xml)?;
        let device = named(xml.root(), "device")
            .next()
            .ok_or_else(|| invalid(tr("no device")))?;
        let maker = text(device, "manufacturer").unwrap_or_default();
        let sonos = maker.to_lowercase().contains("sonos");
        // Il nome di una Sonos è fatto di codici: chi l'ha comprata conosce quello della stanza.
        let name = text(device, "roomName")
            .filter(|_| sonos)
            .or_else(|| text(device, "friendlyName"))
            .ok_or_else(|| invalid(tr("unnamed device")))?;
        let service = |kind: &str| -> io::Result<Option<Service>> {
            let found = named(xml.root(), "service").find_map(|s| {
                let full = text(s, "serviceType").filter(|t| t.contains(kind))?;
                Some((full, text(s, "controlURL")?))
            });
            let Some((kind, path)) = found else {
                return Ok(None);
            };
            let url = base.join(&path).map_err(|e| invalid(e.to_string()))?;
            let url = local_url(url.as_str())?;
            Ok(Some(Service { kind, url }))
        };
        Ok(Self {
            id: text(device, "UDN").unwrap_or_else(|| base.to_string()),
            name,
            sonos,
            transport: service(":AVTransport:")?.ok_or_else(|| invalid(tr("it doesn't play music")))?,
            volume: service(":RenderingControl:")?,
        })
    }
}

/// Un gruppo di Sonos che suonano insieme.
#[derive(Debug, PartialEq)]
pub struct Zone {
    pub id: String,
    pub name: String,
    pub location: String,
}

/// Solo la cassa che guida ogni gruppo accetta comandi: si mostra quella, con i nomi di tutte.
pub fn read_zones(xml: &str) -> io::Result<Vec<Zone>> {
    let xml = parse(xml)?;
    let zone = |group: Node| {
        let leader_id = group.attribute("Coordinator").filter(|c| !c.is_empty())?;
        let members: Vec<Node> = named(group, "ZoneGroupMember").collect();
        let visible = |m: &Node| m.attribute("Invisible") != Some("1");
        let leader = members
            .iter()
            .find(|m| m.attribute("UUID") == Some(leader_id))
            .filter(|m| visible(m))?;
        let mut names: Vec<&str> = Vec::new();
        for member in members.iter().filter(|m| visible(m)) {
            let name = member.attribute("ZoneName").unwrap_or_default().trim();
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
        Some(Zone {
            id: format!("uuid:{leader_id}"),
            name: if names.is_empty() {
                leader_id.into()
            } else {
                names.join(" + ")
            },
            location: leader.attribute("Location").unwrap_or_default().into(),
        })
    };
    Ok(named(xml.root(), "ZoneGroup").filter_map(zone).collect())
}

pub fn zones(speaker: &str) -> io::Result<Vec<Zone>> {
    let url = local_url(speaker)?
        .join("/ZoneGroupTopology/Control")
        .map_err(|e| invalid(e.to_string()))?;
    let answer = soap(&agent(), &url, TOPOLOGY, "GetZoneGroupState", "")?;
    let state = text(parse(&answer)?.root(), "ZoneGroupState");
    read_zones(&state.ok_or_else(|| invalid("gruppi mancanti"))?)
}

// ---- Tempi e descrizione del brano ----

fn time(ms: u64) -> String {
    let s = ms / 1000;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

fn parse_time(text: &str) -> Option<u64> {
    let mut parts = text.trim().split(':');
    let hours: u64 = parts.next()?.parse().ok()?;
    let minutes: u64 = parts.next()?.parse().ok().filter(|m| *m < 60)?;
    let seconds = parts.next()?.split('.').next()?;
    let seconds: u64 = seconds.parse().ok().filter(|s| *s < 60)?;
    let total = hours
        .checked_mul(3600)?
        .checked_add(minutes * 60 + seconds)?;
    parts.next().is_none().then_some(total * 1000)
}

/// La descrizione DIDL-Lite. `minimal` per gli apparecchi che rifiutano quella completa.
fn didl(media: &Media, minimal: bool) -> String {
    let optional = |tag: &str, value: &Option<String>| match value {
        Some(value) if !minimal && !value.trim().is_empty() => {
            format!("<upnp:{tag}>{}</upnp:{tag}>", escape(value))
        }
        _ => String::new(),
    };
    // Con una durata scritta a zero una Sonos non finisce mai il brano.
    let duration = if media.duration_ms > 0 && !minimal {
        format!(" duration=\"{}\"", time(media.duration_ms))
    } else {
        String::new()
    };
    let size = if media.len > 0 && !minimal {
        format!(" size=\"{}\"", media.len)
    } else {
        String::new()
    };
    [
        r#"<DIDL-Lite xmlns="urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:upnp="urn:schemas-upnp-org:metadata-1-0/upnp/"><item id="0" parentID="0" restricted="1">"#,
        &format!("<dc:title>{}</dc:title>", escape(&media.title)),
        "<upnp:class>object.item.audioItem.musicTrack</upnp:class>",
        &optional("artist", &media.artist),
        &optional("album", &media.album),
        &optional("albumArtURI", &media.cover),
        &format!(
            r#"<res protocolInfo="http-get:*:{}:{}"{size}{duration}>{}</res></item></DIDL-Lite>"#,
            escape(&media.mime),
            if minimal { "*" } else { FEATURES },
            escape(&media.url)
        ),
    ]
    .concat()
}

// ---- Ascolto ----

pub struct Dlna {
    agent: ureq::Agent,
    device: Description,
    now: Now,
    loaded: bool,
    stopped: bool,
    /// Salto da fare appena suona davvero, e quante volte si è già provato.
    late_seek: Option<(u64, u32)>,
    /// Ultimo punto visto mentre suonava, e il suo indirizzo.
    last: Option<(u64, Option<String>)>,
    last_poll: Instant,
    last_volume: Instant,
    errors: u32,
}

impl Dlna {
    pub fn connect(location: &str) -> io::Result<Self> {
        let mut dlna = Self {
            agent: agent(),
            device: Description::fetch(location)?,
            now: Now::default(),
            loaded: false,
            stopped: true,
            late_seek: None,
            last: None,
            last_poll: Instant::now(),
            last_volume: Instant::now(),
            errors: 0,
        };
        dlna.read_volume();
        Ok(dlna)
    }

    fn transport(&self, action: &str, arguments: &str) -> io::Result<String> {
        let Service { kind, url } = &self.device.transport;
        let arguments = format!("<InstanceID>0</InstanceID>{arguments}");
        soap(&self.agent, url, kind, action, &arguments)
    }

    fn read_volume(&mut self) {
        self.last_volume = Instant::now();
        let Some(Service { kind, url }) = &self.device.volume else {
            return;
        };
        let arguments = "<InstanceID>0</InstanceID><Channel>Master</Channel>";
        let answer = soap(&self.agent, url, kind, "GetVolume", arguments);
        let volume = answer.ok().and_then(|xml| {
            let level = text(parse(&xml).ok()?.root(), "CurrentVolume")?;
            level.parse::<f32>().ok()
        });
        if let Some(volume) = volume {
            self.now.volume = (volume / 100.0).clamp(0.0, 1.0);
        }
    }

    fn state(&self) -> io::Result<(String, bool)> {
        let xml = self.transport("GetTransportInfo", "")?;
        let xml = parse(&xml)?;
        let state = text(xml.root(), "CurrentTransportState").unwrap_or_default();
        let status = text(xml.root(), "CurrentTransportStatus").unwrap_or_default();
        Ok((state, status.eq_ignore_ascii_case("ok")))
    }

    fn send_seek(&self, ms: u64) -> io::Result<()> {
        let target = format!("<Unit>REL_TIME</Unit><Target>{}</Target>", time(ms));
        self.transport("Seek", &target).map(drop)
    }

    /// Una Sonos in "ripeti" ricomincerebbe lo stesso brano.
    fn normal_mode(&self) {
        if !self.device.sonos {
            return;
        }
        let mode = self.transport("GetTransportSettings", "").ok();
        let mode = mode.and_then(|xml| text(parse(&xml).ok()?.root(), "PlayMode"));
        if mode.is_some_and(|m| m != "NORMAL") {
            self.transport("SetPlayMode", "<NewPlayMode>NORMAL</NewPlayMode>")
                .ok();
        }
    }

    /// Samsung e altri da fermi non saltano (errore 701): si aspetta che comincino.
    fn seek_once_playing(&mut self, ms: u64, stop: &dyn Fn() -> bool) -> io::Result<()> {
        for _ in 0..SEEK_TRIES {
            let state = self.state().map(|s| s.0).unwrap_or_default();
            if matches!(state.as_str(), "PLAYING" | "PAUSED_PLAYBACK") {
                break;
            }
            pause(SEEK_WAIT, stop)?;
        }
        if self.send_seek(ms).is_err() {
            // Meglio dall'inizio che niente.
            self.now.set_position(0);
        }
        Ok(())
    }

    fn update(&mut self) -> io::Result<()> {
        let interval = self.last_poll.elapsed().max(POLL).as_millis() as u64;
        self.last_poll = Instant::now();
        let place = self.transport("GetPositionInfo", "")?;
        let place = parse(&place)?;
        let place = |name| text(place.root(), name);
        let (state, healthy) = self.state()?;
        let is = |s: &str| state == s;
        let reported = place("RelTime").and_then(|t| parse_time(&t));
        let duration = place("TrackDuration")
            .and_then(|t| parse_time(&t))
            .filter(|d| *d > 0)
            .unwrap_or(self.now.duration_ms);
        let uri = place("TrackURI");
        self.normal_mode();

        if let Some((ms, tries)) = self.late_seek.filter(|_| is("PLAYING")) {
            let done = self.send_seek(ms).is_ok() || tries + 1 >= LATE_SEEKS;
            self.late_seek = (!done).then_some((ms, tries + 1));
            self.now.set_position(ms);
            (self.now.playing, self.now.buffering) = (true, false);
            self.last = None;
            return Ok(());
        }
        if let Some((_, old)) = &self.last
            && uri.is_some()
            && old.is_some()
            && uri != *old
        {
            self.last = None;
        }
        let seen = self.last.as_ref().map(|l| l.0);
        let position = reported.or(seen).unwrap_or(0);
        let was_playing = self.now.playing && seen.is_some();
        let again = self.device.sonos
            && was_playing
            && is("PLAYING")
            && uri.is_some()
            && self.last.as_ref().is_some_and(|l| l.1 == uri)
            && restarted(seen.unwrap_or(0), position, duration, interval);
        if again {
            self.transport("Stop", "")?;
            self.last = None;
        } else if is("PLAYING") {
            self.last = Some((position, uri));
        }
        let still = is("STOPPED") || is("NO_MEDIA_PRESENT");
        let furthest = position.max(seen.unwrap_or(0));
        let near = ended_near(furthest, duration, interval);
        let unknown = duration == 0 && was_playing && seen > Some(0) && healthy;
        let finished = still && (self.now.ended || self.now.playing && (near || unknown));
        self.now.ended = !self.stopped && (again || finished);
        self.now.playing = !again && (is("PLAYING") || is("TRANSITIONING"));
        self.now.buffering = is("TRANSITIONING");
        self.now.duration_ms = duration;
        if let Some(ms) = reported.filter(|_| self.late_seek.is_none()) {
            self.now.set_position(ms);
        }
        if self.last_volume.elapsed() >= VOLUME_POLL {
            self.read_volume();
        }
        Ok(())
    }
}

impl Session for Dlna {
    fn load(
        &mut self,
        media: &Media,
        position_ms: u64,
        playing: bool,
        stop: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        if self.loaded {
            self.transport("Stop", "").ok();
        }
        self.now = Now::starting(media, position_ms, playing, self.now.volume);
        (self.late_seek, self.last, self.errors) = (None, None, 0);
        // Chi rifiuta la descrizione completa di solito accetta quella corta, o nessuna.
        let mut result = Ok(());
        for details in [didl(media, false), didl(media, true), String::new()] {
            let arguments = format!(
                "<CurrentURI>{}</CurrentURI><CurrentURIMetaData>{}</CurrentURIMetaData>",
                escape(&media.url),
                escape(&details)
            );
            result = self.transport("SetAVTransportURI", &arguments).map(drop);
            if result.is_ok() || stop() {
                break;
            }
        }
        result?;
        (self.loaded, self.stopped) = (true, false);
        self.normal_mode();
        let placed = position_ms == 0 || self.send_seek(position_ms).is_ok();
        if playing {
            self.transport("Play", "<Speed>1</Speed>")?;
            if !placed {
                self.seek_once_playing(position_ms, stop)?;
            }
        } else if !placed {
            self.late_seek = Some((position_ms, 0));
        }
        self.last_poll = Instant::now();
        Ok(())
    }

    fn set_playing(&mut self, playing: bool) -> io::Result<()> {
        if !self.loaded || self.now.ended {
            return Ok(());
        }
        if playing {
            self.stopped = false;
            self.transport("Play", "<Speed>1</Speed>").map(drop)
        } else {
            self.transport("Pause", "").map(drop)
        }
    }

    fn seek(&mut self, ms: u64) -> io::Result<()> {
        if !self.loaded {
            return Ok(());
        }
        (self.last, self.late_seek) = (None, None);
        if self.send_seek(ms).is_err() {
            // Da fermo può non volere: ci si riprova appena suona.
            self.late_seek = Some((ms, 0));
        }
        self.now.set_position(ms);
        Ok(())
    }

    fn set_volume(&mut self, volume: f32) -> io::Result<()> {
        let Some(Service { kind, url }) = &self.device.volume else {
            return Ok(());
        };
        let wanted = volume_percent(volume);
        let arguments = format!(
            "<InstanceID>0</InstanceID><Channel>Master</Channel><DesiredVolume>{wanted}</DesiredVolume>"
        );
        // Se rifiuta, la musica va avanti lo stesso.
        if soap(&self.agent, url, kind, "SetVolume", &arguments).is_ok() {
            self.now.volume = wanted as f32 / 100.0;
            self.read_volume();
        }
        Ok(())
    }

    fn stop(&mut self) -> io::Result<()> {
        self.stopped = true;
        self.late_seek = None;
        if self.loaded {
            self.transport("Stop", "")?;
        }
        (self.now.playing, self.now.buffering) = (false, false);
        Ok(())
    }

    fn poll(&mut self) -> io::Result<()> {
        let wait = if self.now.playing { POLL } else { IDLE_POLL };
        if !self.loaded || self.last_poll.elapsed() < wait {
            return Ok(());
        }
        match self.update() {
            Ok(()) => self.errors = 0,
            Err(e) => {
                self.errors += 1;
                if self.errors >= MAX_ERRORS {
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    fn now(&self) -> &Now {
        &self.now
    }

    fn is_alive(&self) -> bool {
        self.errors < MAX_ERRORS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i_tempi_tornano_uguali() {
        assert_eq!(time(3_723_999), "01:02:03");
        assert_eq!(parse_time("1:02:03.500"), Some(3_723_000));
        for bad in [
            "NOT_IMPLEMENTED",
            "",
            "1:2",
            "0:60:00",
            "0:00:61",
            "1:1:1:1",
        ] {
            assert_eq!(parse_time(bad), None, "{bad}");
        }
    }

    #[test]
    fn descrive_il_brano() {
        let mut media = Media {
            url: "http://10.0.0.2:1/media/a?x=1&y=2".into(),
            mime: "audio/mp4".into(),
            title: "Rock & <Roll>\u{1}".into(),
            artist: Some("L'artista".into()),
            album: Some("Album".into()),
            cover: Some("https://i/x?a&b".into()),
            len: 42,
            duration_ms: 61_000,
        };
        let full = didl(&media, false);
        for part in [
            "<dc:title>Rock &amp; &lt;Roll&gt;</dc:title>",
            "<upnp:artist>L&apos;artista</upnp:artist>",
            "<upnp:album>Album</upnp:album>",
            "<upnp:albumArtURI>https://i/x?a&amp;b</upnp:albumArtURI>",
            r#" size="42" duration="00:01:01">http://10.0.0.2:1/media/a?x=1&amp;y=2</res>"#,
        ] {
            assert!(full.contains(part), "{part}\n{full}");
        }
        assert!(parse(&full).is_ok());
        let short = didl(&media, true);
        assert!(!short.contains("artist") && short.contains(r#"audio/mp4:*">"#));
        (media.duration_ms, media.album) = (0, None);
        let full = didl(&media, false);
        assert!(!full.contains("duration=") && !full.contains("<upnp:album>"));
    }

    #[test]
    fn legge_una_sonos() {
        let xml = r#"<root xmlns="urn:schemas-upnp-org:device-1-0"><device>
            <friendlyName>10.0.0.5 - Sonos One - RINCON_1</friendlyName><manufacturer>Sonos, Inc.</manufacturer>
            <roomName>Cucina</roomName><UDN>uuid:RINCON_1</UDN><deviceList><device><serviceList>
            <service><serviceType>urn:schemas-upnp-org:service:AVTransport:1</serviceType><controlURL>/MediaRenderer/AVTransport/Control</controlURL></service>
            <service><serviceType>urn:schemas-upnp-org:service:RenderingControl:1</serviceType><controlURL>/MediaRenderer/RenderingControl/Control</controlURL></service>
            </serviceList></device></deviceList></device></root>"#;
        let base = Url::parse("http://10.0.0.5:1400/xml/device_description.xml").unwrap();
        let d = Description::read(xml, &base).unwrap();
        assert_eq!(
            (&*d.name, &*d.id, d.sonos),
            ("Cucina", "uuid:RINCON_1", true)
        );
        assert_eq!(
            d.transport.url.as_str(),
            "http://10.0.0.5:1400/MediaRenderer/AVTransport/Control"
        );
        assert!(d.volume.is_some());
        // Un apparecchio non può mandare i comandi fuori casa.
        let evil = xml.replace("/MediaRenderer/AV", "http://8.8.8.8/AV");
        assert!(Description::read(&evil, &base).is_err());
    }

    #[test]
    fn dei_gruppi_sonos_si_mostra_chi_guida() {
        let xml = r#"<ZoneGroupState><ZoneGroups>
            <ZoneGroup Coordinator="A"><ZoneGroupMember UUID="A" ZoneName="Cucina" Location="http://10.0.0.5:1400/x"/>
              <ZoneGroupMember UUID="B" ZoneName="Salotto"/><ZoneGroupMember UUID="C" ZoneName="Sub" Invisible="1"/></ZoneGroup>
            <ZoneGroup Coordinator="D"><ZoneGroupMember UUID="D" ZoneName="Boost" Invisible="1"/></ZoneGroup>
            </ZoneGroups></ZoneGroupState>"#;
        let zone = Zone {
            id: "uuid:A".into(),
            name: "Cucina + Salotto".into(),
            location: "http://10.0.0.5:1400/x".into(),
        };
        assert_eq!(read_zones(xml).unwrap(), [zone]);
    }

    #[test]
    fn solo_indirizzi_di_casa_e_niente_doctype() {
        for good in [
            "http://192.168.1.4:80/a",
            "http://[fe80::1]/a",
            "http://127.0.0.1/",
        ] {
            assert!(local_url(good).is_ok(), "{good}");
        }
        for bad in [
            "https://192.168.1.4/",
            "http://1.1.1.1/",
            "http://a@10.0.0.1/",
            "file:///x",
        ] {
            assert!(local_url(bad).is_err(), "{bad}");
        }
        assert!(parse("<!DOCTYPE a [<!ENTITY x \"y\">]><a>&x;</a>").is_err());
    }
}
