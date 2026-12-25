//! Il minimo di Protobuf che serve a SABR.

use kalulu_lang::tr;
use super::Error;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Fixed,
}

impl<'a> Value<'a> {
    pub fn uint(self) -> Result<u64, Error> {
        match self {
            Value::Varint(n) if n <= i64::MAX as u64 => Ok(n),
            Value::Varint(_) => Err(Error::protocol(tr("Protobuf number too large"))),
            _ => Err(Error::protocol("tipo Protobuf inatteso")),
        }
    }

    pub fn int(self) -> Result<i32, Error> {
        i32::try_from(self.uint()?).map_err(|_| Error::protocol(tr("Protobuf number too large")))
    }

    pub fn flag(self) -> Result<bool, Error> {
        Ok(self.uint()? != 0)
    }

    pub fn bytes(self) -> Result<&'a [u8], Error> {
        match self {
            Value::Bytes(b) => Ok(b),
            _ => Err(Error::protocol("tipo Protobuf inatteso")),
        }
    }

    pub fn text(self) -> Result<String, Error> {
        String::from_utf8(self.bytes()?.to_vec())
            .map_err(|_| Error::protocol(tr("invalid Protobuf text")))
    }
}

pub struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    pub fn varint(&mut self) -> Result<u64, Error> {
        let mut value = 0u64;
        for shift in (0..70).step_by(7) {
            let (&byte, rest) = self
                .data
                .split_first()
                .ok_or_else(|| Error::protocol("Protobuf troncato"))?;
            self.data = rest;
            if shift == 63 && byte > 1 {
                break;
            }
            value |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Ok(value);
            }
        }
        Err(Error::protocol(tr("Protobuf number too long")))
    }

    fn take(&mut self, n: u64) -> Result<&'a [u8], Error> {
        let n = usize::try_from(n).ok().filter(|n| *n <= self.data.len());
        let (head, rest) = self
            .data
            .split_at(n.ok_or_else(|| Error::protocol("Protobuf troncato"))?);
        self.data = rest;
        Ok(head)
    }

    /// Il prossimo campo, `None` alla fine.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Result<Option<(u32, Value<'a>)>, Error> {
        if self.data.is_empty() {
            return Ok(None);
        }
        let tag = self.varint()?;
        let field = u32::try_from(tag >> 3)
            .ok()
            .filter(|f| (1..1 << 29).contains(f));
        let field = field.ok_or_else(|| Error::protocol(tr("invalid Protobuf field")))?;
        let value = match tag & 7 {
            0 => Value::Varint(self.varint()?),
            1 => self.take(8).map(|_| Value::Fixed)?,
            2 => {
                let len = self.varint()?;
                Value::Bytes(self.take(len)?)
            }
            5 => self.take(4).map(|_| Value::Fixed)?,
            _ => return Err(Error::protocol("tipo Protobuf sconosciuto")),
        };
        Ok(Some((field, value)))
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}

#[derive(Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    pub fn varint(&mut self, mut n: u64) {
        while n >= 0x80 {
            self.0.push(n as u8 | 0x80);
            n >>= 7;
        }
        self.0.push(n as u8);
    }

    pub fn uint(&mut self, field: u32, n: u64) {
        self.varint(u64::from(field) << 3);
        self.varint(n);
    }

    pub fn float(&mut self, field: u32, n: f32) {
        self.varint(u64::from(field) << 3 | 5);
        self.0.extend(n.to_le_bytes());
    }

    pub fn bytes(&mut self, field: u32, data: &[u8]) {
        self.varint(u64::from(field) << 3 | 2);
        self.varint(data.len() as u64);
        self.0.extend(data);
    }

    pub fn message(&mut self, field: u32, fill: impl FnOnce(&mut Writer)) {
        let mut inner = Writer::default();
        fill(&mut inner);
        self.bytes(field, &inner.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legge_quello_che_scrive() {
        let mut w = Writer::default();
        w.uint(1, 300);
        w.float(35, 1.0);
        w.message(2, |m| m.bytes(3, b"ciao"));
        let mut r = Reader::new(&w.0);
        assert_eq!(r.next().unwrap(), Some((1, Value::Varint(300))));
        assert_eq!(r.next().unwrap(), Some((35, Value::Fixed)));
        let (field, inner) = r.next().unwrap().unwrap();
        assert_eq!(
            (field, inner.bytes().unwrap()),
            (2, &[0x1a, 4, b'c', b'i', b'a', b'o'][..])
        );
        assert_eq!(r.next().unwrap(), None);
    }

    #[test]
    fn rifiuta_i_dati_rotti() {
        assert!(Reader::new(&[0x0a, 5, 1]).next().is_err());
        assert!(Reader::new(&[0x08]).next().is_err());
        assert!(Reader::new(&[0xff; 11]).next().is_err());
        assert!(
            Reader::new(&[
                0x08, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 1
            ])
            .next()
            .unwrap()
            .unwrap()
            .1
            .uint()
            .is_err()
        );
    }
}
