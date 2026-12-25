//! Messaggi di SABR (`SabrProtoCodec.kt`) e contenitore UMP (`UmpReader.kt`).

use kalulu_lang::tr;
use super::wire::{Reader, Value, Writer};
use super::{Bootstrap, Error, FormatId};
use std::collections::BTreeSet;

pub mod part {
    pub const MEDIA_HEADER: u32 = 20;
    pub const MEDIA: u32 = 21;
    pub const MEDIA_END: u32 = 22;
    pub const NEXT_REQUEST_POLICY: u32 = 35;
    pub const FORMAT_INITIALIZATION: u32 = 42;
    pub const REDIRECT: u32 = 43;
    pub const ERROR: u32 = 44;
    pub const RELOAD_PLAYER: u32 = 46;
    pub const CONTEXT_UPDATE: u32 = 57;
    pub const PROTECTION_STATUS: u32 = 58;
    pub const CONTEXT_POLICY: u32 = 59;
    pub const END_OF_TRACK: u32 = 62;
}

const MAX_PART: usize = 16 << 20;
const MAX_CONTROL_PART: usize = 128 << 10;
/// Un formato segnato come già scaricato fino in fondo: così YouTube non manda il video.
const ALL: u64 = i32::MAX as u64;

/// Separa le parti di una risposta UMP man mano che arrivano i byte.
#[derive(Default)]
pub struct Ump {
    pending: Vec<u8>,
    read: usize,
}

impl Ump {
    pub fn feed(&mut self, data: &[u8]) {
        self.pending.drain(..self.read);
        self.read = 0;
        self.pending.extend_from_slice(data);
    }

    /// La prossima parte completa.
    pub fn next(&mut self) -> Result<Option<(u32, &[u8])>, Error> {
        let data = &self.pending[self.read..];
        let Some((kind, a)) = ump_varint(data)? else {
            return Ok(None);
        };
        let Some((size, b)) = ump_varint(&data[a..])? else {
            return Ok(None);
        };
        let size = size as usize;
        let control = matches!(kind, part::CONTEXT_UPDATE | part::NEXT_REQUEST_POLICY);
        if size > if control { MAX_CONTROL_PART } else { MAX_PART } {
            return Err(Error::protocol(tr("UMP part too large")));
        }
        let start = self.read + a + b;
        if self.pending.len() < start + size {
            return Ok(None);
        }
        self.read = start + size;
        Ok(Some((kind, &self.pending[start..start + size])))
    }

    pub fn finish(&self) -> Result<(), Error> {
        if self.read == self.pending.len() {
            Ok(())
        } else {
            Err(Error::protocol(tr("truncated UMP answer")))
        }
    }
}

/// I numeri di UMP sono diversi da quelli di Protobuf: la lunghezza sta nei primi bit.
fn ump_varint(data: &[u8]) -> Result<Option<(u32, usize)>, Error> {
    let Some(&first) = data.first() else {
        return Ok(None);
    };
    let len = match first {
        0..0x80 => 1,
        0x80..0xc0 => 2,
        0xc0..0xe0 => 3,
        0xe0..0xf0 => 4,
        _ => 5,
    };
    let Some(rest) = data.get(1..len) else {
        return Ok(None);
    };
    let tail = rest.iter().rev().fold(0u64, |n, b| n << 8 | u64::from(*b));
    let value = if len == 5 {
        tail
    } else {
        let bits = 8 - len;
        (u64::from(first) & ((1 << bits) - 1)) + (tail << bits)
    };
    if value > i32::MAX as u64 {
        return Err(Error::protocol(tr("UMP number too large")));
    }
    Ok(Some((value as u32, len)))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    pub kind: i32,
    pub value: Vec<u8>,
    pub send_by_default: bool,
    pub write_policy: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Buffered {
    pub start_ms: u64,
    pub duration_ms: u64,
    pub first: i32,
    pub last: i32,
}

pub struct RequestState<'a> {
    pub player_ms: u64,
    pub initialized: bool,
    pub buffered: Option<Buffered>,
    pub cookie: Option<&'a [u8]>,
    pub contexts: &'a [Context],
    pub active_contexts: &'a BTreeSet<i32>,
    pub token: Option<&'a [u8]>,
}

fn format_id(w: &mut Writer, id: &FormatId) {
    w.uint(1, id.itag as u64);
    if id.last_modified != 0 {
        w.uint(2, id.last_modified);
    }
    if let Some(tags) = id.xtags.as_deref().filter(|t| !t.is_empty()) {
        w.bytes(3, tags.as_bytes());
    }
}

pub fn encode_request(b: &Bootstrap, state: &RequestState) -> Vec<u8> {
    let mut w = Writer::default();
    w.message(1, |m| {
        if b.video_height != 0 {
            m.uint(21, b.video_height.into());
        }
        if state.player_ms != 0 {
            m.uint(28, state.player_ms);
        }
        m.uint(34, 1);
        m.float(35, 1.0);
        m.uint(40, 1);
        if b.is_drc {
            m.uint(46, 1);
        }
        if let Some(id) = b.audio_track.as_deref().filter(|id| !id.is_empty()) {
            m.bytes(69, id.as_bytes());
        }
    });
    if state.initialized {
        w.message(2, |m| format_id(m, &b.audio));
    }
    w.message(2, |m| format_id(m, &b.video));
    if let Some(range) = &state.buffered {
        w.message(3, |m| {
            m.message(1, |m| format_id(m, &b.audio));
            if range.start_ms != 0 {
                m.uint(2, range.start_ms);
            }
            m.uint(3, range.duration_ms);
            m.uint(4, range.first as u64);
            m.uint(5, range.last as u64);
            m.message(6, |m| {
                if range.start_ms != 0 {
                    m.uint(1, range.start_ms);
                }
                m.uint(2, range.duration_ms);
                m.uint(3, 1000);
            });
        });
    }
    w.message(3, |m| {
        m.message(1, |m| format_id(m, &b.video));
        m.uint(3, ALL);
        m.uint(4, ALL);
        m.uint(5, ALL);
        m.message(6, |m| {
            m.uint(2, ALL);
            m.uint(3, 1000);
        });
    });
    w.bytes(5, &b.config);
    w.message(16, |m| format_id(m, &b.audio));
    w.message(17, |m| format_id(m, &b.video));
    w.message(19, |m| {
        m.message(1, |m| {
            m.uint(16, b.client_number.into());
            m.bytes(17, b.client_version.as_bytes());
        });
        if let Some(token) = state.token {
            m.bytes(2, token);
        }
        if let Some(cookie) = state.cookie {
            m.bytes(3, cookie);
        }
        let mut idle = Writer::default();
        for context in state.contexts {
            if state.active_contexts.contains(&context.kind) {
                m.message(5, |m| {
                    m.uint(1, context.kind as u64);
                    m.bytes(2, &context.value);
                });
            } else {
                idle.varint(context.kind as u64);
            }
        }
        if !idle.0.is_empty() {
            m.bytes(6, &idle.0);
        }
    });
    w.0
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaHeader {
    pub id: u8,
    pub video_id: Option<String>,
    pub format: FormatId,
    pub start_byte: u64,
    pub compression: i32,
    pub is_init: bool,
    pub sequence: i32,
    pub start_ms: u64,
    pub duration_ms: u64,
    pub length: u64,
}

impl MediaHeader {
    pub fn end_ms(&self) -> u64 {
        self.start_ms.saturating_add(self.duration_ms)
    }
}

fn read_format(data: &[u8], id: &mut FormatId) -> Result<(), Error> {
    let mut r = Reader::new(data);
    while let Some((field, value)) = r.next()? {
        match field {
            1 => id.itag = value.int()?,
            2 => id.last_modified = value.uint()?,
            3 => id.xtags = Some(value.text()?),
            _ => {}
        }
    }
    Ok(())
}

fn ticks_to_ms(ticks: u64, scale: u64) -> Result<u64, Error> {
    let ms = u128::from(ticks) * 1000 / u128::from(scale.max(1));
    u64::try_from(ms).map_err(|_| Error::protocol(tr("SABR duration too large")))
}

pub fn media_header(data: &[u8]) -> Result<MediaHeader, Error> {
    let mut h = MediaHeader::default();
    let mut range = None;
    let mut r = Reader::new(data);
    while let Some((field, value)) = r.next()? {
        match field {
            1 => {
                h.id = u8::try_from(value.uint()?)
                    .map_err(|_| Error::protocol(tr("invalid SABR header")))?
            }
            2 => h.video_id = Some(value.text()?),
            3 => h.format.itag = value.int()?,
            4 => h.format.last_modified = value.uint()?,
            5 => h.format.xtags = Some(value.text()?),
            6 => h.start_byte = value.uint()?,
            7 => h.compression = value.int()?,
            8 => h.is_init = value.flag()?,
            9 => h.sequence = value.int()?,
            11 => h.start_ms = value.uint()?,
            12 => h.duration_ms = value.uint()?,
            13 => read_format(value.bytes()?, &mut h.format)?,
            14 => h.length = value.uint()?,
            15 => {
                let (mut start, mut duration, mut scale) = (0, 0, 0);
                let mut r = Reader::new(value.bytes()?);
                while let Some((field, value)) = r.next()? {
                    match field {
                        1 => start = value.uint()?,
                        2 => duration = value.uint()?,
                        3 => scale = value.uint()?,
                        _ => {}
                    }
                }
                range = Some((start, duration, scale));
            }
            _ => {}
        }
    }
    if h.format.itag <= 0 {
        return Err(Error::protocol(tr("SABR header without a format")));
    }
    if let Some((start, duration, scale)) = range.filter(|r| r.2 > 0) {
        if h.start_ms == 0 {
            h.start_ms = ticks_to_ms(start, scale)?;
        }
        if h.duration_ms == 0 {
            h.duration_ms = ticks_to_ms(duration, scale)?;
        }
    }
    Ok(h)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Initialization {
    pub format: FormatId,
    pub last_segment: Option<i32>,
    pub duration_ms: Option<u64>,
}

pub fn initialization(data: &[u8]) -> Result<Option<Initialization>, Error> {
    let mut init = Initialization::default();
    let (mut found, mut units, mut scale) = (false, None, None);
    let mut r = Reader::new(data);
    while let Some((field, value)) = r.next()? {
        match field {
            2 => {
                read_format(value.bytes()?, &mut init.format)?;
                found = true;
            }
            3 => init.duration_ms = Some(value.uint()?),
            4 => init.last_segment = Some(value.int()?),
            9 => units = Some(value.uint()?),
            10 => scale = Some(value.uint()?),
            _ => {}
        }
    }
    if let (Some(units), Some(scale)) = (units, scale) {
        init.duration_ms = Some(ticks_to_ms(units, scale)?);
    }
    Ok(found.then_some(init))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Policy {
    pub readahead_ms: u64,
    pub max_interval_ms: u64,
    pub backoff_ms: u64,
    pub cookie: Option<Vec<u8>>,
}

pub fn policy(data: &[u8]) -> Result<Policy, Error> {
    let mut p = Policy::default();
    let mut r = Reader::new(data);
    while let Some((field, value)) = r.next()? {
        match field {
            1 => p.readahead_ms = value.uint()?,
            3 => p.max_interval_ms = value.uint()?,
            4 => p.backoff_ms = value.uint()?,
            7 => p.cookie = Some(limited(value)?),
            _ => {}
        }
    }
    Ok(p)
}

fn limited(value: Value) -> Result<Vec<u8>, Error> {
    let bytes = value.bytes()?;
    if bytes.len() > 64 << 10 {
        Err(Error::protocol(tr("SABR value too large")))
    } else {
        Ok(bytes.to_vec())
    }
}

pub fn redirect(data: &[u8]) -> Result<Option<String>, Error> {
    let mut url = None;
    let mut r = Reader::new(data);
    while let Some((field, value)) = r.next()? {
        if field == 1 {
            url = Some(value.text()?);
        }
    }
    Ok(url)
}

pub fn error(data: &[u8]) -> Result<(String, i32), Error> {
    let mut found = (String::new(), 0);
    let mut r = Reader::new(data);
    while let Some((field, value)) = r.next()? {
        match field {
            1 => found.0 = value.text()?,
            2 => found.1 = value.int()?,
            _ => {}
        }
    }
    Ok(found)
}

pub fn context(data: &[u8]) -> Result<Option<Context>, Error> {
    let mut c = Context {
        kind: 0,
        value: Vec::new(),
        send_by_default: false,
        write_policy: 0,
    };
    let mut found = false;
    let mut r = Reader::new(data);
    while let Some((field, value)) = r.next()? {
        match field {
            1 => c.kind = value.int()?,
            3 => {
                c.value = limited(value)?;
                found = true;
            }
            4 => c.send_by_default = value.flag()?,
            5 => c.write_policy = value.int()?,
            _ => {}
        }
    }
    Ok(found.then_some(c))
}

/// Stato dell'attestazione e tentativi concessi.
pub fn protection(data: &[u8]) -> Result<(i32, Option<i32>), Error> {
    let mut found = (0, None);
    let mut r = Reader::new(data);
    while let Some((field, value)) = r.next()? {
        match field {
            1 => found.0 = value.int()?,
            2 => found.1 = Some(value.int()?),
            _ => {}
        }
    }
    Ok(found)
}

/// Contesti da cominciare a mandare, da non mandare più e da buttare.
pub fn context_policy(data: &[u8]) -> Result<[Vec<i32>; 3], Error> {
    let mut found: [Vec<i32>; 3] = Default::default();
    let mut r = Reader::new(data);
    while let Some((field, value)) = r.next()? {
        let Some(list) = (field as usize)
            .checked_sub(1)
            .and_then(|i| found.get_mut(i))
        else {
            continue;
        };
        match value {
            Value::Bytes(packed) => {
                let mut packed = Reader::new(packed);
                while !packed.is_empty() {
                    list.push(Value::Varint(packed.varint()?).int()?);
                }
            }
            single => list.push(single.int()?),
        }
        if list.len() > 256 {
            return Err(Error::protocol(tr("too many SABR contexts")));
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeri_ump() {
        for (bytes, value) in [
            (&[0x7f][..], 0x7f),
            (&[0x80, 0x02], 128),
            (&[0xc0, 0x00, 0x02], 32 * 512),
            (&[0xe1, 0, 0, 1], 1 + 16 * 65536),
            (&[0xf0, 1, 0, 0, 1], 1 + (1 << 24)),
        ] {
            assert_eq!(ump_varint(bytes).unwrap(), Some((value, bytes.len())));
            assert_eq!(ump_varint(&bytes[..bytes.len() - 1]).unwrap(), None);
        }
        assert!(ump_varint(&[0xf0, 0, 0, 0, 0xff]).is_err());
    }

    #[test]
    fn le_parti_arrivano_a_pezzi() {
        let stream = [20, 3, 1, 2, 3, 21, 0, 22, 1, 9];
        let mut ump = Ump::default();
        let mut parts = Vec::new();
        for byte in stream {
            ump.feed(&[byte]);
            while let Some((kind, data)) = ump.next().unwrap() {
                parts.push((kind, data.to_vec()));
            }
        }
        assert_eq!(parts, [(20, vec![1, 2, 3]), (21, vec![]), (22, vec![9])]);
        assert!(ump.finish().is_ok());
        ump.feed(&[20, 5, 1]);
        assert!(ump.next().unwrap().is_none());
        assert!(ump.finish().is_err());
    }

    #[test]
    fn tempi_dall_intervallo_in_tick() {
        let mut w = Writer::default();
        w.uint(1, 3);
        w.message(13, |m| m.uint(1, 251));
        w.uint(9, 2);
        w.message(15, |m| {
            m.uint(1, 480_000);
            m.uint(2, 240_000);
            m.uint(3, 48_000);
        });
        let h = media_header(&w.0).unwrap();
        assert_eq!(
            (h.id, h.format.itag, h.sequence, h.start_ms, h.duration_ms),
            (3, 251, 2, 10_000, 5_000)
        );
        assert!(media_header(&[8, 1]).is_err());
    }

    #[test]
    fn politica_dei_contesti_in_blocco_o_singola() {
        let found = context_policy(&[0x0a, 2, 5, 6, 0x10, 7, 0x18, 8]).unwrap();
        assert_eq!(found, [vec![5, 6], vec![7], vec![8]]);
    }
}
