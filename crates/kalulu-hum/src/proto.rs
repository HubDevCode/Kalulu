//! Scrittura e lettura minima di protobuf, senza file .proto.

#[derive(Default)]
pub struct Msg(pub Vec<u8>);

fn varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

impl Msg {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn int(mut self, field: u32, v: u64) -> Self {
        varint(&mut self.0, (field as u64) << 3);
        varint(&mut self.0, v);
        self
    }
    pub fn float(mut self, field: u32, v: f32) -> Self {
        varint(&mut self.0, (field as u64) << 3 | 5);
        self.0.extend(v.to_le_bytes());
        self
    }
    pub fn bytes(mut self, field: u32, v: &[u8]) -> Self {
        varint(&mut self.0, (field as u64) << 3 | 2);
        varint(&mut self.0, v.len() as u64);
        self.0.extend(v);
        self
    }
    pub fn str(self, field: u32, v: &str) -> Self {
        self.bytes(field, v.as_bytes())
    }
    pub fn msg(self, field: u32, v: Msg) -> Self {
        self.bytes(field, &v.0)
    }
}

fn read_varint(b: &mut &[u8]) -> Option<u64> {
    let mut v = 0u64;
    for i in 0..10 {
        let (&x, rest) = b.split_first()?;
        *b = rest;
        v |= ((x & 0x7f) as u64) << (7 * i);
        if x < 0x80 {
            return Some(v);
        }
    }
    None
}

fn take<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    if b.len() < n {
        return None;
    }
    let (a, rest) = b.split_at(n);
    *b = rest;
    Some(a)
}

/// Campi di tipo testo, byte o messaggio, oppure None se i byte non sono protobuf valido.
pub fn parse(mut b: &[u8]) -> Option<Vec<(u32, &[u8])>> {
    let mut out = Vec::new();
    while !b.is_empty() {
        let tag = read_varint(&mut b)?;
        let field = u32::try_from(tag >> 3).ok().filter(|f| *f > 0)?;
        match tag & 7 {
            0 => {
                read_varint(&mut b)?;
            }
            1 => {
                take(&mut b, 8)?;
            }
            2 => {
                let n = usize::try_from(read_varint(&mut b)?).ok()?;
                out.push((field, take(&mut b, n)?));
            }
            5 => {
                take(&mut b, 4)?;
            }
            _ => return None,
        }
    }
    Some(out)
}

pub fn float(b: &[u8], field: u32) -> Option<f32> {
    let mut b = b;
    while !b.is_empty() {
        let tag = read_varint(&mut b)?;
        match tag & 7 {
            0 => drop(read_varint(&mut b)?),
            1 => drop(take(&mut b, 8)?),
            2 => {
                let n = usize::try_from(read_varint(&mut b)?).ok()?;
                take(&mut b, n)?;
            }
            5 => {
                let v = take(&mut b, 4)?;
                if tag >> 3 == u64::from(field) {
                    return Some(f32::from_le_bytes(v.try_into().ok()?));
                }
            }
            _ => return None,
        }
    }
    None
}

pub fn sub(b: &[u8], field: u32) -> Option<&[u8]> {
    parse(b)?
        .into_iter()
        .find(|(f, _)| *f == field)
        .map(|(_, v)| v)
}
