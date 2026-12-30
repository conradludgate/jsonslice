#![forbid(unsafe_code)]
#![no_std]
#![doc = include_str!("../README.md")]
extern crate alloc;
use alloc::vec::Vec;
use core::str;
mod array;
pub use array::Array;
mod fingerprint;
mod parse;
mod scan;
mod sorted;
pub use parse::{parse, parse_with_stats, Error, Stats};

const NULL: u8 = 0;
const FALSE: u8 = 1;
const TRUE: u8 = 2;
const NUM: u8 = 3;
const STR: u8 = 4;
const ARR: u8 = 5;
const OBJ: u8 = 6;
const INT: u8 = 7;

#[derive(Clone)]
pub struct Document(Vec<u8>);
impl Document {
    pub fn root(&self) -> Value<'_> {
        let (&tag, data) = self.0.split_last().unwrap();
        Value { tag, data }
    }
    pub fn encoded_len(&self) -> usize {
        self.0.len()
    }
    pub fn capacity(&self) -> usize {
        self.0.capacity()
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Value<'a> {
    tag: u8,
    data: &'a [u8],
}
#[derive(Clone, Copy, Debug)]
pub enum Kind<'a> {
    Null,
    Bool(bool),
    Number(Number<'a>),
    String(&'a str),
    Array(Array<'a>),
    Object(Object<'a>),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number<'a> {
    Unsigned(u64),
    Decimal(&'a str),
}
impl<'a> Value<'a> {
    #[inline]
    pub fn is_null(self) -> bool {
        matches!(self.tag, NULL)
    }
    #[inline]
    pub fn is_boolean(self) -> bool {
        matches!(self.tag, FALSE | TRUE)
    }
    #[inline]
    pub fn is_number(self) -> bool {
        matches!(self.tag, INT | NUM)
    }
    #[inline]
    pub fn is_string(self) -> bool {
        matches!(self.tag, STR)
    }
    #[inline]
    pub fn is_array(self) -> bool {
        matches!(self.tag, ARR)
    }
    #[inline]
    pub fn is_object(self) -> bool {
        matches!(self.tag, OBJ)
    }
    pub fn kind(self) -> Kind<'a> {
        match self.tag {
            NULL => Kind::Null,
            FALSE | TRUE => Kind::Bool(self.tag == TRUE),
            INT => Kind::Number(Number::Unsigned(read(self.data))),
            NUM => Kind::Number(Number::Decimal(utf8(self.data))),
            STR => Kind::String(utf8(self.data)),
            ARR => Kind::Array(Array::new(self.data)),
            OBJ => Kind::Object(Object(Table::new(self.data))),
            _ => unreachable!(),
        }
    }
    pub fn as_array(self) -> Option<Array<'a>> {
        if self.tag == ARR {
            Some(Array::new(self.data))
        } else {
            None
        }
    }
    pub fn as_object(self) -> Option<Object<'a>> {
        if self.tag == OBJ {
            Some(Object(Table::new(self.data)))
        } else {
            None
        }
    }
    pub fn as_str(self) -> Option<&'a str> {
        (self.tag == STR).then(|| utf8(self.data))
    }
    /// First matching value in input order, or None for non-objects.
    pub fn get(self, key: &str) -> Option<Self> {
        self.as_object()?.get(key)
    }
    /// Last matching value in input order, or None for non-objects.
    pub fn get_last(self, key: &str) -> Option<Self> {
        self.as_object()?.get_last(key)
    }
    /// All values for the decoded key in input order. Empty for non-objects.
    pub fn get_all<'k>(self, key: &'k str) -> impl DoubleEndedIterator<Item = Self> + 'k
    where
        'a: 'k,
    {
        self.as_object()
            .into_iter()
            .flat_map(move |o| o.get_all(key))
    }
    pub fn at(self, index: usize) -> Option<Self> {
        self.as_array()?.get(index)
    }
    pub fn to_document(self) -> Document {
        let mut bytes = Vec::with_capacity(self.data.len() + 1);
        bytes.extend_from_slice(self.data);
        bytes.push(self.tag);
        Document(bytes)
    }
}
fn utf8(b: &[u8]) -> &str {
    str::from_utf8(b).unwrap()
}
// Each call below has a fixed copy size, including the uncommon 5–7 byte widths.
#[inline]
fn read(b: &[u8]) -> u64 {
    match b.len() {
        0 => 0,
        1 => b[0] as u64,
        2 => u16::from_le_bytes(b.try_into().unwrap()) as u64,
        3 => u32::from_le_bytes([b[0], b[1], b[2], 0]) as u64,
        4 => u32::from_le_bytes(b.try_into().unwrap()) as u64,
        5 => padded::<5>(b),
        6 => padded::<6>(b),
        7 => padded::<7>(b),
        8 => u64::from_le_bytes(b.try_into().unwrap()),
        _ => unreachable!(),
    }
}
#[inline]
fn padded<const N: usize>(b: &[u8]) -> u64 {
    let mut buf = [0; 8];
    buf[..N].copy_from_slice(b);
    u64::from_le_bytes(buf)
}
#[derive(Clone, Copy, Debug, Default)]
struct Table<'a> {
    payload: &'a [u8],
    keys: &'a [u8],
    vals: &'a [u8],
    n: usize,
    w: usize,
}
impl<'a> Table<'a> {
    fn new(data: &'a [u8]) -> Self {
        let Some((&d, body)) = data.split_last() else {
            return Self::default();
        };
        let w = (d & 7) as usize + 1;
        let cw = ((d & 63) >> 3) as usize + 1;
        let (body, count) = body.split_at(body.len() - cw);
        let n = read(count) as usize;
        // Keep the optional index at the end of vals to avoid growing the view.
        let extra = if d & 128 == 0 {
            0
        } else if n >= sorted::MIN_KEYS {
            sorted::byte_len(n)
        } else {
            n
        };
        let (body, vals) = body.split_at(body.len() - n * w - extra);
        let (payload, keys) = body.split_at(body.len() - n * w);
        Self {
            payload,
            keys,
            vals,
            n,
            w,
        }
    }
    #[inline]
    fn key(self, i: usize) -> &'a [u8] {
        let at = i * self.w;
        let start = if i == 0 {
            0
        } else {
            (read(&self.vals[at - self.w..at]) >> 3) as usize
        };
        &self.payload[start..read(&self.keys[at..at + self.w]) as usize]
    }
    #[inline]
    fn value(self, i: usize) -> Value<'a> {
        let at = i * self.w;
        let end = read(&self.keys[at..at + self.w]) as usize;
        self.child(end, read(&self.vals[at..at + self.w]))
    }
    #[inline]
    fn match_key(self, i: usize, key: &[u8]) -> Option<Value<'a>> {
        (self.key(i) == key).then(|| self.value(i))
    }
    #[inline]
    fn child(self, start: usize, e: u64) -> Value<'a> {
        Value {
            tag: e as u8 & 7,
            data: &self.payload[start..(e >> 3) as usize],
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Object<'a>(Table<'a>);
impl<'a> Object<'a> {
    pub fn len(self) -> usize {
        self.0.n
    }
    pub fn is_empty(self) -> bool {
        self.len() == 0
    }
    /// First matching key in input order. Iteration retains duplicates.
    pub fn get(self, key: &str) -> Option<Value<'a>> {
        let t = self.0;
        if t.n >= sorted::MIN_KEYS {
            let pos = t.partition_point(|k| k < key.as_bytes());
            if pos == t.n {
                return None;
            }
            return t.match_key(t.ordinal(pos), key.as_bytes());
        }
        if t.vals.len() > t.keys.len() {
            return fingerprint::lookup(t, key.as_bytes());
        }
        // Dispatch once per lookup, outside the key scan.
        match self.0.w {
            0 => None,
            1 => self.find::<1>(key.as_bytes()),
            2 => self.find::<2>(key.as_bytes()),
            3 => self.find::<3>(key.as_bytes()),
            4 => self.find::<4>(key.as_bytes()),
            5 => self.find::<5>(key.as_bytes()),
            6 => self.find::<6>(key.as_bytes()),
            7 => self.find::<7>(key.as_bytes()),
            8 => self.find::<8>(key.as_bytes()),
            _ => unreachable!(),
        }
    }
    /// Last matching value in input order.
    pub fn get_last(self, key: &str) -> Option<Value<'a>> {
        let t = self.0;
        if t.n >= sorted::MIN_KEYS {
            let pos = t.partition_point(|k| k <= key.as_bytes()).checked_sub(1)?;
            return t.match_key(t.ordinal(pos), key.as_bytes());
        }
        self.get_all(key).next_back()
    }
    /// All values for the decoded key in input order, without allocating.
    pub fn get_all<'k>(self, key: &'k str) -> impl DoubleEndedIterator<Item = Value<'a>> + 'k
    where
        'a: 'k,
    {
        let t = self.0;
        let key = key.as_bytes();
        // Only one of the three ranges is populated. Keep the choice of
        // index outside the iteration loop, including for reverse iteration.
        let mut plain = 0..0;
        let mut fingerprints: &[u8] = &[];
        let mut matches = 0..0;
        let mut fp = 0;
        if t.n >= sorted::MIN_KEYS {
            matches = t.partition_point(|k| k < key)..t.partition_point(|k| k <= key);
        } else if t.vals.len() > t.keys.len() {
            fingerprints = &t.vals[t.keys.len()..];
            fp = fingerprint::hash(key);
        } else {
            plain = 0..t.n;
        }
        let candidates = fingerprints
            .iter()
            .enumerate()
            .filter_map(move |(i, &b)| (b == fp).then_some(i));
        plain
            .chain(candidates)
            .filter_map(move |i| t.match_key(i, key))
            .chain(matches.map(move |i| t.value(t.ordinal(i))))
    }
    fn find<const W: usize>(self, key: &[u8]) -> Option<Value<'a>> {
        let t = self.0;
        let mut start = 0;
        for (k, v) in t
            .keys
            .as_chunks::<W>()
            .0
            .iter()
            .zip(t.vals.as_chunks::<W>().0)
        {
            let end = read(k) as usize;
            let entry = read(v);
            if &t.payload[start..end] == key {
                return Some(t.child(end, entry));
            }
            start = (entry >> 3) as usize;
        }
        None
    }
    pub fn iter(
        self,
    ) -> impl DoubleEndedIterator<Item = (&'a str, Value<'a>)> + ExactSizeIterator + 'a {
        (0..self.len()).map(move |i| {
            let t = self.0;
            (utf8(t.key(i)), t.value(i))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn little_endian_integers() {
        for width in 0..=8 {
            for byte in 0..width {
                for value in 0..=255u8 {
                    let mut bytes = [0; 8];
                    bytes[byte] = value;
                    assert_eq!(read(&bytes[..width]), (value as u64) << (8 * byte));
                }
            }
        }
    }

    #[test]
    fn lookup_with_padded_offsets() {
        // Force wide tables without needing gigabytes of payload.
        for width in 1..=8 {
            let mut data = b"axbc".to_vec();
            for entry in [
                1u64,
                3,
                4,
                2 << 3 | STR as u64,
                3 << 3 | NULL as u64,
                4 << 3 | TRUE as u64,
            ] {
                data.extend_from_slice(&entry.to_le_bytes()[..width]);
            }
            data.extend_from_slice(&[3, width as u8 - 1]);
            let object = Object(Table::new(&data));
            assert_eq!(object.get("a").unwrap().as_str(), Some("x"));
            assert!(matches!(object.get("b").unwrap().kind(), Kind::Null));
            assert!(matches!(object.get("c").unwrap().kind(), Kind::Bool(true)));
            assert!(object.get("d").is_none());
            assert!(object.iter().rev().map(|(k, _)| k).eq(["c", "b", "a"]));

            let mut array = b"xy".to_vec();
            for entry in [
                1u64 << 3 | STR as u64,
                1 << 3 | FALSE as u64,
                2 << 3 | STR as u64,
            ] {
                array.extend_from_slice(&entry.to_le_bytes()[..width]);
            }
            array.extend_from_slice(&[3, width as u8 - 1]);
            let a = Array::new(&array);
            assert_eq!(a.get(0).unwrap().as_str(), Some("x"));
            assert!(matches!(a.get(1).unwrap().kind(), Kind::Bool(false)));
            assert_eq!(a.get(2).unwrap().as_str(), Some("y"));
            assert!(a.get(3).is_none());
        }
    }
}
