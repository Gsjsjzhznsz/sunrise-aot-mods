//! Java's binary NBT (`CompressedStreamTools` without the gzip): a named root compound, big-endian, strings in
//! modified UTF-8. SaveFileHandler keeps each backpack and each player in a file of its own; this reads and writes
//! them.

use mod_api::*;

const MAX_DEPTH: usize = 512;

fn put_str(out: &mut Vec<u8>, s: &JavaString) {
    let mut bytes = Vec::with_capacity(s.0.len());
    for &u in &s.0 {
        match u {
            0x0001..=0x007F => bytes.push(u as u8),
            0x0000 | 0x0080..=0x07FF => {
                bytes.push(0xC0 | ((u >> 6) & 0x1F) as u8);
                bytes.push(0x80 | (u & 0x3F) as u8);
            }
            _ => {
                bytes.push(0xE0 | ((u >> 12) & 0x0F) as u8);
                bytes.push(0x80 | ((u >> 6) & 0x3F) as u8);
                bytes.push(0x80 | (u & 0x3F) as u8);
            }
        }
    }
    let len = bytes.len().min(u16::MAX as usize);
    out.extend_from_slice(&(len as u16).to_be_bytes());
    out.extend_from_slice(&bytes[..len]);
}

fn put_payload(out: &mut Vec<u8>, tag: &Tag, depth: usize) -> Result<(), &'static str> {
    if depth > MAX_DEPTH {
        return Err("too deep");
    }
    match tag {
        Tag::End => {}
        Tag::Byte(v) => out.push(*v as u8),
        Tag::Short(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Long(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Float(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Double(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::ByteArray(v) => {
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            out.extend_from_slice(v);
        }
        Tag::String(s) => put_str(out, s),
        Tag::List(items) => {
            let id = items.first().map_or(0, Tag::id);
            out.push(id);
            out.extend_from_slice(&(items.len() as i32).to_be_bytes());
            for t in items {
                if t.id() != id {
                    return Err("mixed list");
                }
                put_payload(out, t, depth + 1)?;
            }
        }
        Tag::Compound(c) => {
            for (k, v) in c.iter() {
                out.push(v.id());
                put_str(out, k);
                put_payload(out, v, depth + 1)?;
            }
            out.push(0);
        }
        Tag::IntArray(v) => {
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            for x in v {
                out.extend_from_slice(&x.to_be_bytes());
            }
        }
        Tag::LongArray(v) => {
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            for x in v {
                out.extend_from_slice(&x.to_be_bytes());
            }
        }
    }
    Ok(())
}

/// The file bytes of `root` (a compound named "").
pub fn write(root: &Compound) -> Result<Vec<u8>, &'static str> {
    let mut out = vec![10];
    put_str(&mut out, &JavaString::from(""));
    put_payload(&mut out, &Tag::Compound(root.clone()), 0)?;
    Ok(out)
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], &'static str> {
        let end = self.at.checked_add(n).ok_or("overflow")?;
        let s = self.b.get(self.at..end).ok_or("truncated")?;
        self.at = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, &'static str> {
        Ok(self.take(1)?[0])
    }
    fn arr<const N: usize>(&mut self) -> Result<[u8; N], &'static str> {
        let mut a = [0; N];
        a.copy_from_slice(self.take(N)?);
        Ok(a)
    }
    fn len(&mut self) -> Result<usize, &'static str> {
        let n = i32::from_be_bytes(self.arr()?);
        usize::try_from(n).map_err(|_| "negative length")
    }
    fn string(&mut self) -> Result<JavaString, &'static str> {
        let n = u16::from_be_bytes(self.arr()?) as usize;
        let bytes = self.take(n)?;
        let mut units = Vec::with_capacity(n);
        let mut i = 0;
        while i < bytes.len() {
            let a = bytes[i];
            if a & 0x80 == 0 {
                units.push(u16::from(a));
                i += 1;
            } else if a & 0xE0 == 0xC0 {
                let b = *bytes.get(i + 1).ok_or("bad utf")?;
                units.push((u16::from(a & 0x1F) << 6) | u16::from(b & 0x3F));
                i += 2;
            } else {
                let b = *bytes.get(i + 1).ok_or("bad utf")?;
                let c = *bytes.get(i + 2).ok_or("bad utf")?;
                units.push((u16::from(a & 0x0F) << 12) | (u16::from(b & 0x3F) << 6) | u16::from(c & 0x3F));
                i += 3;
            }
        }
        Ok(JavaString(units))
    }
    fn payload(&mut self, id: u8, depth: usize) -> Result<Tag, &'static str> {
        if depth > MAX_DEPTH {
            return Err("too deep");
        }
        Ok(match id {
            1 => Tag::Byte(self.u8()? as i8),
            2 => Tag::Short(i16::from_be_bytes(self.arr()?)),
            3 => Tag::Int(i32::from_be_bytes(self.arr()?)),
            4 => Tag::Long(i64::from_be_bytes(self.arr()?)),
            5 => Tag::Float(u32::from_be_bytes(self.arr()?)),
            6 => Tag::Double(u64::from_be_bytes(self.arr()?)),
            7 => {
                let n = self.len()?;
                Tag::ByteArray(self.take(n)?.to_vec())
            }
            8 => Tag::String(self.string()?),
            9 => {
                let item = self.u8()?;
                let n = self.len()?;
                if n > self.b.len() {
                    return Err("list too long");
                }
                let mut v = Vec::with_capacity(n);
                for _ in 0..n {
                    v.push(self.payload(item, depth + 1)?);
                }
                Tag::List(v)
            }
            10 => {
                let mut c = Compound::new();
                loop {
                    let t = self.u8()?;
                    if t == 0 {
                        break;
                    }
                    let k = self.string()?;
                    let v = self.payload(t, depth + 1)?;
                    c.insert(k, v);
                }
                Tag::Compound(c)
            }
            11 => {
                let n = self.len()?;
                let mut v = Vec::with_capacity(n.min(self.b.len()));
                for _ in 0..n {
                    v.push(i32::from_be_bytes(self.arr()?));
                }
                Tag::IntArray(v)
            }
            12 => {
                let n = self.len()?;
                let mut v = Vec::with_capacity(n.min(self.b.len()));
                for _ in 0..n {
                    v.push(i64::from_be_bytes(self.arr()?));
                }
                Tag::LongArray(v)
            }
            0 => Tag::End,
            _ => return Err("bad tag id"),
        })
    }
}

/// The root compound of a file `write` made (`CompressedStreamTools.read`).
pub fn read(bytes: &[u8]) -> Result<Compound, &'static str> {
    let mut r = Reader { b: bytes, at: 0 };
    if r.u8()? != 10 {
        return Err("root is not a compound");
    }
    let _ = r.string()?;
    match r.payload(10, 0)? {
        Tag::Compound(c) => Ok(c),
        _ => Err("root is not a compound"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let mut inner = Compound::new();
        inner.insert(JavaString::from("id"), Tag::String(JavaString::from("minecraft:stone ä \u{0}")));
        inner.insert(JavaString::from("count"), Tag::Int(64));
        let mut root = Compound::new();
        root.insert(JavaString::from("list"), Tag::List(vec![Tag::Compound(inner.clone()), Tag::Compound(inner)]));
        root.insert(JavaString::from("size"), Tag::Int(27));
        root.insert(JavaString::from("type"), Tag::Byte(1));
        root.insert(JavaString::from("empty"), Tag::List(Vec::new()));
        root.insert(JavaString::from("longs"), Tag::LongArray(vec![1, -2]));
        let bytes = write(&root).unwrap();
        let back = read(&bytes).unwrap();
        assert_eq!(write(&back).unwrap(), bytes);
        assert!(read(&bytes[..bytes.len() - 2]).is_err());
    }
}
