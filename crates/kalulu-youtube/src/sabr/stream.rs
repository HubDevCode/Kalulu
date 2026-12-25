use kalulu_lang::{tr, trf};
use super::proto::{self, Buffered, Context, Initialization, MediaHeader, RequestState, Ump, part};
use super::{Bootstrap, Error, Kind};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read;
use std::time::{Duration, Instant};

/// Dove finisce l'audio e da dove si sa a che punto è l'ascolto.
pub trait Sink {
    /// Un pezzo di file a partire dal byte `start`.
    fn chunk(&mut self, start: u64, data: &[u8]);
    /// Millisecondi a cui è arrivato l'ascolto: se c'è, lo scarico non corre troppo avanti.
    fn position_ms(&self) -> Option<u64>;
    fn cancelled(&self) -> bool;
}

const TRANSIENT: [u16; 7] = [408, 425, 429, 500, 502, 503, 504];
const MAX_RETRIES: u32 = 5;
const MAX_IDLE_REQUESTS: u32 = 3;
const MAX_REDIRECTS: u32 = 5;
/// Senza token si può andare avanti per un po': oltre questo punto conviene aspettarlo.
const TOKEN_LIMIT_MS: u64 = 80_000;
const TOKEN_WAIT: Duration = Duration::from_secs(30);
const START_TOLERANCE_MS: u64 = 1;
const STARVATION_MS: u64 = 2_000;
const HEARTBEAT: Duration = Duration::from_secs(60);
const MAX_SEGMENT: u64 = 16 << 20;

mod status {
    pub const ACCEPTED: i32 = 1;
    pub const PENDING: i32 = 2;
    pub const REQUIRED: i32 = 3;
}

struct Pending {
    header: MediaHeader,
    wanted: bool,
    data: Vec<u8>,
    received: u64,
}

#[derive(Default)]
struct Response {
    redirected: bool,
    protection: Option<(i32, Option<i32>)>,
    segments: usize,
    waiting: BTreeMap<i32, (MediaHeader, Vec<u8>)>,
    open: HashMap<u8, Pending>,
}

impl Response {
    fn blocked(&self) -> bool {
        self.protection.is_some_and(|(s, _)| s >= status::REQUIRED)
    }
}

struct Session<'a, S> {
    b: &'a Bootstrap,
    sink: &'a mut S,
    url: String,
    token: Option<Vec<u8>>,
    start_ms: u64,
    player_ms: u64,
    initialization: Option<Initialization>,
    init_sent: bool,
    cookie: Option<Vec<u8>>,
    readahead_ms: u64,
    heartbeat: Duration,
    backoff: Duration,
    last_request: Instant,
    first: Option<MediaHeader>,
    last: Option<MediaHeader>,
    ended: bool,
    idle_requests: u32,
    failures: u32,
    redirects: u32,
    protected: bool,
    protection_tries: i32,
    protection_limit: Option<i32>,
    open_ended_tries: i32,
    bytes: u64,
    contexts: Vec<Context>,
    active: BTreeSet<i32>,
}

/// Manda una richiesta e restituisce il corpo della risposta UMP.
pub type Send<'a> = dyn Fn(&str, &[u8]) -> Result<Box<dyn Read>, Error> + 'a;

/// Scarica il brano dal millisecondo `start_ms` in poi e lo passa a `sink`.
pub fn run<S: Sink>(
    agent: &ureq::Agent,
    b: &Bootstrap,
    start_ms: u64,
    sink: &mut S,
) -> Result<(), Error> {
    run_with(&|url, body| post(agent, b, url, body), b, start_ms, sink)
}

fn transport(e: impl std::fmt::Display) -> Error {
    Error::new(Kind::Transport, format!("rete: {e}"))
}

fn post(
    agent: &ureq::Agent,
    b: &Bootstrap,
    url: &str,
    body: &[u8],
) -> Result<Box<dyn Read>, Error> {
    let mut request = agent
        .post(url)
        .config()
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .header("Content-Type", "application/x-protobuf")
        .header("Accept", "application/vnd.yt-ump")
        .header("Accept-Encoding", "identity")
        .header("User-Agent", b.user_agent);
    if let Some(origin) = b.origin {
        request = request
            .header("Origin", origin)
            .header("Referer", format!("{origin}/"));
    }
    let reply = request.send(body).map_err(transport)?;
    let status = reply.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(Error::new(
            Kind::Http(status),
            trf!("SABR answered {status}", status = status),
        ));
    }
    let kind = reply
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if !kind.starts_with("application/vnd.yt-ump") {
        return Err(Error::protocol(tr("unexpected SABR answer type")));
    }
    Ok(Box::new(reply.into_body().into_reader()))
}

fn run_with<S: Sink>(send: &Send, b: &Bootstrap, start_ms: u64, sink: &mut S) -> Result<(), Error> {
    let start_ms = start_ms.min(b.duration_ms.saturating_sub(1));
    let mut session = Session {
        b,
        sink,
        url: checked_url(&b.url)?,
        token: None,
        start_ms,
        player_ms: start_ms,
        initialization: None,
        init_sent: false,
        cookie: None,
        readahead_ms: 0,
        heartbeat: HEARTBEAT,
        backoff: Duration::ZERO,
        last_request: Instant::now(),
        first: None,
        last: None,
        ended: false,
        idle_requests: 0,
        failures: 0,
        redirects: 0,
        protected: false,
        protection_tries: 0,
        protection_limit: None,
        open_ended_tries: 0,
        bytes: 0,
        contexts: Vec::new(),
        active: BTreeSet::new(),
    };
    session.run(send)
}

/// SABR parla solo con googlevideo.com in HTTPS.
pub fn checked_url(url: &str) -> Result<String, Error> {
    let ok = url::Url::parse(url).is_ok_and(|u| {
        let host = u.host_str().unwrap_or_default();
        u.scheme() == "https"
            && u.port().is_none()
            && (host == "googlevideo.com" || host.ends_with(".googlevideo.com"))
            && u.path() == "/videoplayback"
            && u.username().is_empty()
            && u.password().is_none()
    });
    if ok {
        Ok(url.to_owned())
    } else {
        Err(Error::protocol(tr("invalid SABR address")))
    }
}

fn with_request_number(url: &str, n: u32) -> String {
    let (base, query) = url.split_once('?').unwrap_or((url, ""));
    let query = query.split('#').next().unwrap_or_default();
    let mut parts: Vec<&str> = query
        .split('&')
        .filter(|p| !p.is_empty() && *p != "rn" && !p.starts_with("rn="))
        .collect();
    let rn = format!("rn={n}");
    parts.push(&rn);
    format!("{base}?{}", parts.join("&"))
}

impl<S: Sink> Session<'_, S> {
    fn duration_ms(&self) -> u64 {
        self.initialization
            .as_ref()
            .and_then(|i| i.duration_ms)
            .filter(|d| *d > 0)
            .unwrap_or(self.b.duration_ms)
    }

    fn finished(&self) -> bool {
        if self.ended {
            return true;
        }
        match self.initialization.as_ref().and_then(|i| i.last_segment) {
            Some(end) => self.last.as_ref().is_some_and(|l| l.sequence >= end),
            None => self.player_ms >= self.duration_ms(),
        }
    }

    fn run(&mut self, send: &Send) -> Result<(), Error> {
        let mut number = 0;
        let mut retry_with_token = false;
        while retry_with_token || !self.finished() {
            if self.sink.cancelled() {
                return Err(Error::new(Kind::Cancelled, "scarico annullato"));
            }
            retry_with_token = false;
            let far = number > 0 && self.player_ms - self.start_ms >= TOKEN_LIMIT_MS;
            self.take_token(far);
            self.wait_for_playback();
            let mut response = Response::default();
            let outcome = self.request(send, number, &mut response);
            number += 1;
            if number > 10_000 {
                return Err(Error::protocol("troppe richieste SABR"));
            }
            self.update_protection(&response);
            let stuck =
                response.segments == 0 && !self.ended && !response.redirected && outcome.is_ok();
            if self.token.is_none()
                && (stuck || self.protection_stops(&response))
                && self.take_token(true)
            {
                self.protection_tries = 0;
                self.protection_limit = None;
                self.open_ended_tries = 0;
                self.ended = false;
                retry_with_token = true;
                continue;
            }
            if self.protection_stops(&response) {
                return Err(Error::new(
                    Kind::Attestation,
                    tr("YouTube asks for an attestation"),
                ));
            }
            match outcome {
                Ok(()) => self.failures = 0,
                Err(e) => {
                    self.retry_later(e)?;
                    continue;
                }
            }
            if !response.redirected {
                self.redirects = 0;
            }
            if response.segments > 0 {
                self.idle_requests = 0;
            } else if !self.ended {
                self.no_progress(&response)?;
            }
        }
        if self.protected {
            return Err(Error::new(
                Kind::Attestation,
                tr("the attestation is still pending"),
            ));
        }
        self.check_complete()
    }

    /// Prende il token se è pronto, o lo aspetta se `wait`. Dice se adesso c'è.
    fn take_token(&mut self, wait: bool) -> bool {
        if self.token.is_none()
            && let Some(pending) = &self.b.token
            && (wait || pending.is_ready())
        {
            self.token = pending.wait(TOKEN_WAIT);
        }
        self.token.is_some()
    }

    /// Non scarica troppo oltre l'ascolto e rispetta le pause chieste da YouTube.
    fn wait_for_playback(&mut self) {
        let deadline = self.last_request + self.heartbeat;
        if self.readahead_ms > 0 && self.player_ms > 0 {
            while let Some(position) = self.sink.position_ms() {
                let excess = self.player_ms.saturating_sub(position + self.readahead_ms);
                let left = deadline.saturating_duration_since(Instant::now());
                if excess == 0 || left.is_zero() || self.sink.cancelled() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(excess.clamp(50, 250)).min(left));
            }
        }
        let pause = std::mem::take(&mut self.backoff).min(Duration::from_secs(30));
        let until = (Instant::now() + pause).min(deadline.max(Instant::now()));
        while !self.sink.cancelled() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            std::thread::sleep(left.min(Duration::from_millis(100)));
        }
    }

    fn request(&mut self, send: &Send, number: u32, response: &mut Response) -> Result<(), Error> {
        let buffered = self
            .first
            .as_ref()
            .zip(self.last.as_ref())
            .map(|(first, last)| Buffered {
                start_ms: first.start_ms,
                duration_ms: last.end_ms().saturating_sub(first.start_ms),
                first: first.sequence,
                last: last.sequence,
            });
        let body = proto::encode_request(
            self.b,
            &RequestState {
                player_ms: self.player_ms,
                initialized: self.initialization.is_some(),
                buffered,
                cookie: self.cookie.as_deref(),
                contexts: &self.contexts,
                active_contexts: &self.active,
                token: self.token.as_deref(),
            },
        );
        self.last_request = Instant::now();
        let mut reader = send(&with_request_number(&self.url, number), &body)?;
        let mut ump = Ump::default();
        let mut buffer = vec![0; 64 << 10];
        loop {
            let n = reader.read(&mut buffer).map_err(transport)?;
            if n == 0 {
                break;
            }
            ump.feed(&buffer[..n]);
            while let Some((kind, data)) = ump.next()? {
                self.part(kind, data, response)?;
                if response.blocked() {
                    return Ok(());
                }
            }
            if self.sink.cancelled() {
                return Err(Error::new(Kind::Cancelled, "scarico annullato"));
            }
            if self.ended || (response.segments > 0 && self.finished()) {
                return Ok(());
            }
        }
        ump.finish()?;
        if !response.open.is_empty() {
            return Err(Error::protocol("segmento SABR incompleto"));
        }
        self.emit(response, true)?;
        if !response.waiting.is_empty() {
            return Err(Error::protocol(tr("a SABR segment is missing")));
        }
        Ok(())
    }

    fn part(&mut self, kind: u32, data: &[u8], response: &mut Response) -> Result<(), Error> {
        match kind {
            part::MEDIA_HEADER => {
                let header = proto::media_header(data)?;
                let wanted = header.format.matches(&self.b.audio)
                    && header
                        .video_id
                        .as_ref()
                        .is_none_or(|id| *id == self.b.video_id);
                if wanted && header.compression != 0 {
                    return Err(Error::protocol("segmento SABR compresso"));
                }
                if wanted && header.length > MAX_SEGMENT {
                    return Err(Error::protocol(tr("SABR segment too large")));
                }
                let capacity = if wanted { header.length as usize } else { 0 };
                let id = header.id;
                let pending = Pending {
                    header,
                    wanted,
                    data: Vec::with_capacity(capacity),
                    received: 0,
                };
                if response.open.insert(id, pending).is_some() {
                    return Err(Error::protocol("intestazione SABR doppia"));
                }
            }
            part::MEDIA => {
                let (id, media) = data
                    .split_first()
                    .ok_or_else(|| Error::protocol("parte SABR vuota"))?;
                let segment = response
                    .open
                    .get_mut(id)
                    .ok_or_else(|| Error::protocol("segmento SABR sconosciuto"))?;
                segment.received += media.len() as u64;
                if segment.received
                    > if segment.header.length > 0 {
                        segment.header.length
                    } else {
                        MAX_SEGMENT
                    }
                {
                    return Err(Error::protocol(tr("SABR segment longer than expected")));
                }
                if segment.wanted {
                    segment.data.extend_from_slice(media);
                }
            }
            part::MEDIA_END => {
                let id = data
                    .first()
                    .ok_or_else(|| Error::protocol("parte SABR vuota"))?;
                let done = response
                    .open
                    .remove(id)
                    .ok_or_else(|| Error::protocol("segmento SABR sconosciuto"))?;
                if done.header.length > 0 && done.received != done.header.length {
                    return Err(Error::protocol(tr("SABR segment shorter than expected")));
                }
                if done.wanted {
                    self.segment(done.header, done.data, response)?;
                }
            }
            part::FORMAT_INITIALIZATION => {
                if let Some(init) =
                    proto::initialization(data)?.filter(|i| i.format.matches(&self.b.audio))
                {
                    self.initialization = Some(init);
                }
            }
            part::NEXT_REQUEST_POLICY => {
                let policy = proto::policy(data)?;
                self.readahead_ms = policy.readahead_ms;
                self.heartbeat = match policy.max_interval_ms {
                    0 => HEARTBEAT,
                    ms => Duration::from_millis(ms).min(HEARTBEAT),
                };
                self.backoff = Duration::from_millis(policy.backoff_ms);
                self.cookie = policy.cookie;
            }
            part::REDIRECT => {
                if let Some(url) = proto::redirect(data)? {
                    let url = checked_url(&url)?;
                    response.redirected |= url != self.url;
                    self.url = url;
                }
            }
            part::ERROR => {
                let (kind, code) = proto::error(data)?;
                return Err(Error::protocol(trf!("SABR error {kind} ({code})", kind = kind, code = code)));
            }
            part::RELOAD_PLAYER => {
                return Err(Error::new(
                    Kind::Reload,
                    tr("YouTube wants a new player answer"),
                ));
            }
            part::CONTEXT_UPDATE => {
                if let Some(context) = proto::context(data)? {
                    let kind = context.kind;
                    if context.send_by_default {
                        self.active.insert(kind);
                    }
                    match self.contexts.iter().position(|c| c.kind == kind) {
                        // Politica 2: tenere il valore che c'è già.
                        Some(_) if context.write_policy == 2 => {}
                        Some(old) => self.contexts[old] = context,
                        None if self.contexts.len() >= 64 => {
                            return Err(Error::protocol(tr("too many SABR contexts")));
                        }
                        None => self.contexts.push(context),
                    }
                }
            }
            part::CONTEXT_POLICY => {
                let [start, stop, discard] = proto::context_policy(data)?;
                self.active.extend(start);
                self.active
                    .retain(|kind| !stop.contains(kind) && !discard.contains(kind));
                self.contexts.retain(|c| !discard.contains(&c.kind));
            }
            part::PROTECTION_STATUS => response.protection = Some(proto::protection(data)?),
            part::END_OF_TRACK => self.ended = true,
            _ => {}
        }
        Ok(())
    }

    fn segment(
        &mut self,
        header: MediaHeader,
        data: Vec<u8>,
        response: &mut Response,
    ) -> Result<(), Error> {
        if data.is_empty() {
            return Err(Error::protocol("segmento SABR vuoto"));
        }
        if header.is_init {
            if !self.init_sent {
                self.sink.chunk(header.start_byte, &data);
                self.init_sent = true;
                self.bytes += data.len() as u64;
            }
        } else if !self.already_sent(header.sequence)
            && response
                .waiting
                .insert(header.sequence, (header, data))
                .is_some()
        {
            return Err(Error::protocol("segmento SABR doppio"));
        }
        if self.init_sent {
            self.emit(response, false)
        } else {
            Ok(())
        }
    }

    fn already_sent(&self, sequence: i32) -> bool {
        self.first.as_ref().is_some_and(|f| sequence < f.sequence)
            || self.last.as_ref().is_some_and(|l| sequence <= l.sequence)
    }

    /// Consegna i segmenti in ordine. Il primo deve contenere il punto chiesto.
    fn emit(&mut self, response: &mut Response, end: bool) -> Result<(), Error> {
        if !self.init_sent && !response.waiting.is_empty() {
            return Err(Error::protocol(tr("SABR audio without initialization")));
        }
        if self.last.is_none() {
            let start = self.start_ms;
            response
                .waiting
                .retain(|_, (h, _)| start == 0 || h.end_ms() > start);
            let covers =
                |h: &MediaHeader| h.start_ms <= start + START_TOLERANCE_MS && start < h.end_ms();
            let first = response
                .waiting
                .iter()
                .find(|(_, (h, _))| covers(h))
                .map(|(n, _)| *n);
            match first {
                Some(n) => response.waiting.retain(|k, _| *k >= n),
                None if end && !response.waiting.is_empty() => {
                    return Err(Error::protocol(
                        tr("the first SABR segment doesn't cover the requested point"),
                    ));
                }
                None => return Ok(()),
            }
        }
        while let Some(entry) = response.waiting.first_entry() {
            if self
                .last
                .as_ref()
                .is_some_and(|l| *entry.key() != l.sequence + 1)
            {
                break;
            }
            let (header, data) = entry.remove();
            self.sink.chunk(header.start_byte, &data);
            self.bytes += data.len() as u64;
            self.player_ms = self.player_ms.max(header.end_ms());
            response.segments += 1;
            self.first.get_or_insert_with(|| header.clone());
            self.last = Some(header);
        }
        Ok(())
    }

    fn update_protection(&mut self, response: &Response) {
        match response.protection {
            Some((s, _)) if s >= status::REQUIRED => {
                self.protected = true;
                return;
            }
            Some((status::PENDING, limit)) => {
                self.protected = true;
                self.protection_limit = limit.or(self.protection_limit);
                if limit.is_none() {
                    self.open_ended_tries += 1;
                }
            }
            Some((status::ACCEPTED, _)) => {
                self.protected = false;
                self.protection_tries = 0;
                self.protection_limit = None;
                self.open_ended_tries = 0;
            }
            _ => {}
        }
        if self.protected {
            self.protection_tries += 1;
        }
    }

    fn protection_stops(&self, response: &Response) -> bool {
        let exhausted = self
            .protection_limit
            .is_some_and(|limit| self.protection_tries > limit)
            || self.open_ended_tries > 5;
        self.protected && (response.blocked() || response.segments == 0 || exhausted)
    }

    fn retry_later(&mut self, error: Error) -> Result<(), Error> {
        let transient = match error.kind {
            Kind::Transport => true,
            Kind::Http(code) => TRANSIENT.contains(&code),
            _ => false,
        };
        if !transient || self.failures >= MAX_RETRIES {
            return Err(error);
        }
        self.backoff = Duration::from_millis(250 << self.failures).min(Duration::from_secs(5));
        self.failures += 1;
        Ok(())
    }

    fn no_progress(&mut self, response: &Response) -> Result<(), Error> {
        if response.redirected {
            self.redirects += 1;
            if self.redirects > MAX_REDIRECTS {
                return Err(Error::protocol(tr("too many SABR redirects")));
            }
            return Ok(());
        }
        let position = self.sink.position_ms();
        if let Some(position) = position.filter(|p| self.player_ms > p + STARVATION_MS) {
            // C'è ancora audio da sentire: si aspetta che l'ascolto vada avanti.
            self.idle_requests = 0;
            let deadline = self.last_request + self.heartbeat;
            while self.sink.position_ms() == Some(position)
                && Instant::now() < deadline
                && !self.sink.cancelled()
            {
                std::thread::sleep(Duration::from_millis(100));
            }
            return Ok(());
        }
        self.idle_requests += 1;
        if self.idle_requests >= MAX_IDLE_REQUESTS {
            return Err(Error::protocol(trf!("SABR sends no more audio after {} ms", self.player_ms)));
        }
        Ok(())
    }

    fn check_complete(&self) -> Result<(), Error> {
        let last = self
            .last
            .as_ref()
            .ok_or_else(|| Error::protocol(tr("no SABR segment")))?;
        if let Some(end) = self.initialization.as_ref().and_then(|i| i.last_segment)
            && last.sequence != end
        {
            return Err(Error::protocol(trf!("SABR song stuck at segment {} of {end}", last.sequence, end = end)));
        }
        let expected = self.duration_ms();
        if self.player_ms.abs_diff(expected) > (expected / 100).max(2_000) {
            return Err(Error::protocol(tr("SABR duration differs from the expected one")));
        }
        if self.start_ms == 0 && self.b.length.is_some_and(|l| l > 0 && l != self.bytes) {
            return Err(Error::protocol(tr("SABR length differs from the expected one")));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::wire::Writer;
    use super::super::{FormatId, PendingToken};
    use super::*;
    use std::cell::RefCell;
    use std::sync::Arc;

    #[derive(Default)]
    struct Memory(Vec<(u64, Vec<u8>)>);

    impl Sink for Memory {
        fn chunk(&mut self, start: u64, data: &[u8]) {
            self.0.push((start, data.to_vec()));
        }
        fn position_ms(&self) -> Option<u64> {
            None
        }
        fn cancelled(&self) -> bool {
            false
        }
    }

    fn bootstrap() -> Bootstrap {
        Bootstrap {
            video_id: "video".into(),
            url: "https://r1.googlevideo.com/videoplayback?a=1".into(),
            config: vec![1],
            client_number: 101,
            client_version: "1".into(),
            audio: FormatId {
                itag: 251,
                last_modified: 9,
                xtags: None,
            },
            video: FormatId {
                itag: 160,
                last_modified: 9,
                xtags: None,
            },
            video_height: 144,
            duration_ms: 30_000,
            length: Some(2 + 3 * 4),
            audio_track: None,
            is_drc: false,
            user_agent: "prova",
            origin: None,
            token: None,
        }
    }

    /// Risposta con parti corte (meno di 128 byte).
    #[derive(Default)]
    struct Body(Vec<u8>);

    impl Body {
        fn part(mut self, kind: u32, data: &[u8]) -> Self {
            self.0.extend([kind as u8, data.len() as u8]);
            self.0.extend(data);
            self
        }

        fn init(self) -> Self {
            let mut w = Writer::default();
            w.message(2, |m| {
                m.uint(1, 251);
                m.uint(2, 9);
            });
            w.uint(3, 30_000);
            w.uint(4, 3);
            self.part(part::FORMAT_INITIALIZATION, &w.0)
                .media(7, 0, b"ii", 251)
        }

        fn segment(self, n: i32) -> Self {
            self.media(n as u8, n, &[n as u8; 4], 251)
        }

        fn media(self, id: u8, n: i32, data: &[u8], itag: u64) -> Self {
            let mut w = Writer::default();
            w.uint(1, id.into());
            w.uint(3, itag);
            w.uint(4, 9);
            w.uint(6, if n == 0 { 0 } else { 2 + (n as u64 - 1) * 4 });
            w.uint(8, u64::from(n == 0));
            w.uint(9, n as u64);
            w.uint(11, (n.max(1) as u64 - 1) * 10_000);
            w.uint(12, 10_000);
            w.uint(14, data.len() as u64);
            let mut media = vec![id];
            media.extend(data);
            self.part(part::MEDIA_HEADER, &w.0)
                .part(part::MEDIA, &media)
                .part(part::MEDIA_END, &[id])
        }

        fn protection(self, status: u8) -> Self {
            self.part(part::PROTECTION_STATUS, &[8, status])
        }
    }

    type Reply = Result<Body, Error>;
    type Asked = Vec<(String, Vec<u8>)>;

    /// Dà le risposte in ordine e tiene le richieste.
    fn play(
        b: &Bootstrap,
        start_ms: u64,
        replies: Vec<Reply>,
    ) -> (Result<(), Error>, Memory, Asked) {
        let replies = RefCell::new(replies.into_iter());
        let asked = RefCell::new(Vec::new());
        let mut memory = Memory::default();
        let send = |url: &str, body: &[u8]| -> Result<Box<dyn Read>, Error> {
            asked.borrow_mut().push((url.to_owned(), body.to_vec()));
            let body = replies.borrow_mut().next().unwrap_or(Ok(Body::default()))?;
            Ok(Box::new(std::io::Cursor::new(body.0)))
        };
        let result = run_with(&send, b, start_ms, &mut memory);
        (result, memory, asked.into_inner())
    }

    #[test]
    fn scarica_un_brano_in_piu_risposte() {
        let policy = Body::default()
            .init()
            .segment(2)
            .segment(1)
            .part(part::NEXT_REQUEST_POLICY, &[0x3a, 2, 5, 6]);
        let (result, memory, asked) = play(
            &bootstrap(),
            0,
            vec![Ok(policy), Ok(Body::default().segment(3))],
        );
        result.unwrap();
        let starts: Vec<u64> = memory.0.iter().map(|c| c.0).collect();
        assert_eq!(starts, [0, 2, 6, 10]);
        assert!(asked[1].0.ends_with("?a=1&rn=1"));
        // La seconda richiesta riporta il cookie {3: [5,6]} e il punto raggiunto (20 s = 0xa09c01).
        assert!(asked[1].1.windows(4).any(|w| w == [0x1a, 2, 5, 6]));
        assert!(asked[1].1.windows(5).any(|w| w == [0xe0, 1, 0xa0, 0x9c, 1]));
    }

    #[test]
    fn i_segmenti_gia_avuti_e_di_altri_formati_si_ignorano() {
        let one = Body::default().init().media(9, 1, b"video", 160).segment(1);
        let two = Body::default().segment(1).segment(2).segment(3);
        let (result, memory, _) = play(&bootstrap(), 0, vec![Ok(one), Ok(two)]);
        result.unwrap();
        assert_eq!(memory.0.len(), 4);
    }

    #[test]
    fn si_puo_partire_da_meta() {
        let body = Body::default().init().segment(1).segment(2).segment(3);
        let (result, memory, _) = play(&bootstrap(), 15_000, vec![Ok(body)]);
        result.unwrap();
        assert_eq!(memory.0.iter().map(|c| c.0).collect::<Vec<_>>(), [0, 6, 10]);
    }

    #[test]
    fn un_buco_tra_i_segmenti_e_un_errore() {
        let (result, ..) = play(
            &bootstrap(),
            0,
            vec![Ok(Body::default().init().segment(1).segment(3))],
        );
        assert_eq!(result.unwrap_err().kind, Kind::Protocol);
    }

    #[test]
    fn riprova_gli_errori_passeggeri_ma_non_il_403() {
        let all = Body::default().init().segment(1).segment(2).segment(3);
        let busy = Error::new(Kind::Http(503), "");
        play(&bootstrap(), 0, vec![Err(busy), Ok(all)]).0.unwrap();
        let (result, _, asked) = play(&bootstrap(), 0, vec![Err(Error::new(Kind::Http(403), ""))]);
        assert_eq!(
            (result.unwrap_err().kind, asked.len()),
            (Kind::Http(403), 1)
        );
    }

    #[test]
    fn si_arrende_se_non_arriva_niente() {
        let (result, _, asked) = play(&bootstrap(), 0, vec![Ok(Body::default().init().segment(1))]);
        assert_eq!((result.unwrap_err().kind, asked.len()), (Kind::Protocol, 4));
    }

    #[test]
    fn l_attestazione_usa_il_token_appena_arriva() {
        let denied = || Ok(Body::default().protection(3));
        let (result, ..) = play(&bootstrap(), 0, vec![denied()]);
        assert_eq!(result.unwrap_err().kind, Kind::Attestation);

        let token = Arc::new(PendingToken::default());
        let late = token.clone();
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            late.set(Some(vec![0xaa, 0xbb]));
        });
        let b = Bootstrap {
            token: Some(token),
            ..bootstrap()
        };
        let all = Body::default()
            .init()
            .segment(1)
            .segment(2)
            .segment(3)
            .protection(1);
        let (result, _, asked) = play(&b, 0, vec![denied(), Ok(all)]);
        thread.join().unwrap();
        result.unwrap();
        assert!(!asked[0].1.windows(4).any(|w| w == [0x12, 2, 0xaa, 0xbb]));
        assert!(asked[1].1.windows(4).any(|w| w == [0x12, 2, 0xaa, 0xbb]));
    }

    #[test]
    fn segue_solo_i_rinvii_a_googlevideo() {
        let redirect = |url: &str| {
            let mut w = Writer::default();
            w.bytes(1, url.as_bytes());
            Body::default().part(part::REDIRECT, &w.0)
        };
        let all = Body::default().init().segment(1).segment(2).segment(3);
        let good = redirect("https://r2.googlevideo.com/videoplayback");
        let (result, _, asked) = play(&bootstrap(), 0, vec![Ok(good), Ok(all)]);
        result.unwrap();
        assert_eq!(asked[1].0, "https://r2.googlevideo.com/videoplayback?rn=1");
        let (result, ..) = play(
            &bootstrap(),
            0,
            vec![Ok(redirect("https://example.com/videoplayback"))],
        );
        assert_eq!(result.unwrap_err().kind, Kind::Protocol);
    }
}
