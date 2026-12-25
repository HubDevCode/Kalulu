//! Il poco di Protocol Buffers che serve alle stanze.

use kalulu_lang::tr;
const MAX_FIELDS: usize = 16_384;

#[derive(Debug, Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    fn varint(&mut self, mut value: u64) {
        while value > 127 {
            self.0.push(value as u8 & 127 | 128);
            value >>= 7;
        }
        self.0.push(value as u8);
    }

    pub fn long(mut self, field: u64, value: i64) -> Self {
        if value != 0 {
            self.varint(field << 3);
            self.varint(value as u64);
        }
        self
    }

    pub fn bool(self, field: u64, value: bool) -> Self {
        self.long(field, value.into())
    }

    pub fn float(mut self, field: u64, value: f32) -> Self {
        if value.to_bits() != 0 {
            self.varint(field << 3 | 5);
            self.0.extend(value.to_bits().to_le_bytes());
        }
        self
    }

    pub fn bytes(mut self, field: u64, value: &[u8]) -> Self {
        self.varint(field << 3 | 2);
        self.varint(value.len() as u64);
        self.0.extend(value);
        self
    }

    pub fn string(self, field: u64, value: &str) -> Self {
        if value.is_empty() {
            self
        } else {
            self.bytes(field, value.as_bytes())
        }
    }

    pub fn optional(self, field: u64, value: &Option<String>) -> Self {
        self.string(field, value.as_deref().unwrap_or_default())
    }

    pub fn each<T>(self, items: &[T], write: impl Fn(Self, &T) -> Self) -> Self {
        items.iter().fold(self, write)
    }
}

enum Value {
    Number(u64),
    Bytes(Vec<u8>),
}

/// I campi di un messaggio. Il server può sbagliare o cambiare: quello che non torna è un errore.
#[derive(Default)]
pub struct Fields(Vec<(u64, u8, Value)>);

type Read<T> = Result<T, &'static str>;

fn varint(data: &mut &[u8]) -> Read<u64> {
    let mut value = 0;
    for index in 0..10 {
        let (byte, rest) = data.split_first().ok_or("numero tronco")?;
        *data = rest;
        if index == 9 && *byte > 1 {
            return Err(tr("number too large"));
        }
        value |= u64::from(byte & 127) << (index * 7);
        if byte & 128 == 0 {
            return Ok(value);
        }
    }
    Err(tr("invalid number"))
}

fn take<'a>(data: &mut &'a [u8], len: u64) -> Read<&'a [u8]> {
    let (taken, rest) = usize::try_from(len)
        .ok()
        .and_then(|len| data.split_at_checked(len))
        .ok_or("campo tronco")?;
    *data = rest;
    Ok(taken)
}

impl Fields {
    pub fn read(mut data: &[u8]) -> Read<Self> {
        let mut fields = Vec::new();
        while !data.is_empty() {
            if fields.len() >= MAX_FIELDS {
                return Err(tr("too many fields"));
            }
            let tag = varint(&mut data)?;
            if tag >> 3 == 0 || tag > u32::MAX.into() {
                return Err(tr("invalid field"));
            }
            let kind = tag as u8 & 7;
            let value = match kind {
                0 => Value::Number(varint(&mut data)?),
                1 => Value::Number(u64::from_le_bytes(take(&mut data, 8)?.try_into().unwrap())),
                2 => {
                    let len = varint(&mut data)?;
                    Value::Bytes(take(&mut data, len)?.to_vec())
                }
                5 => Value::Number(
                    u32::from_le_bytes(take(&mut data, 4)?.try_into().unwrap()).into(),
                ),
                _ => return Err(tr("unknown field type")),
            };
            fields.push((tag >> 3, kind, value));
        }
        Ok(Self(fields))
    }

    fn number(&self, field: u64, kind: u8) -> Read<u64> {
        match self.0.iter().rfind(|f| f.0 == field) {
            Some((_, k, Value::Number(n))) if *k == kind => Ok(*n),
            Some(_) => Err(tr("wrong field type")),
            None => Ok(0),
        }
    }

    pub fn long(&self, field: u64) -> Read<i64> {
        Ok(self.number(field, 0)? as i64)
    }

    pub fn bool(&self, field: u64) -> Read<bool> {
        Ok(self.long(field)? != 0)
    }

    pub fn float(&self, field: u64) -> Read<f32> {
        Ok(f32::from_bits(self.number(field, 5)? as u32))
    }

    fn all(&self, field: u64) -> Read<Vec<&[u8]>> {
        let found = self.0.iter().filter(|f| f.0 == field);
        found
            .map(|f| match &f.2 {
                Value::Bytes(bytes) => Ok(&bytes[..]),
                Value::Number(_) => Err(tr("wrong field type")),
            })
            .collect()
    }

    pub fn bytes(&self, field: u64) -> Read<&[u8]> {
        Ok(self.all(field)?.pop().unwrap_or_default())
    }

    pub fn string(&self, field: u64) -> Read<String> {
        std::str::from_utf8(self.bytes(field)?)
            .map(String::from)
            .map_err(|_| tr("invalid text"))
    }

    pub fn optional(&self, field: u64) -> Read<Option<String>> {
        Ok(Some(self.string(field)?).filter(|s| !s.is_empty()))
    }

    pub fn strings(&self, field: u64) -> Read<Vec<String>> {
        let text = |b: &[u8]| {
            std::str::from_utf8(b)
                .map(String::from)
                .map_err(|_| tr("invalid text"))
        };
        self.all(field)?.into_iter().map(text).collect()
    }

    pub fn repeated(&self, field: u64) -> Read<Vec<Self>> {
        self.all(field)?.into_iter().map(Self::read).collect()
    }

    /// Un messaggio ripetuto si somma, come vuole il formato.
    pub fn nested(&self, field: u64) -> Read<Option<Self>> {
        let parts = self.all(field)?;
        if parts.is_empty() {
            Ok(None)
        } else {
            Self::read(&parts.concat()).map(Some)
        }
    }
}
