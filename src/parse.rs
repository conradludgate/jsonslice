use super::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error {
    pub offset: usize,
}
impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "invalid JSON or unsupported size at byte {}",
            self.offset
        )
    }
}
impl core::error::Error for Error {}
type Result<T> = core::result::Result<T, Error>;
#[derive(Debug, Clone, Copy)]
pub struct Stats {
    pub scratch_capacity: usize,
    /// Output capacity before the final shrink. Document::capacity reports retained capacity.
    pub output_capacity: usize,
}
pub fn parse(input: &str) -> Result<Document> {
    parse_with_stats(input).map(|p| p.0)
}
pub fn parse_with_stats(input: &str) -> Result<(Document, Stats)> {
    let mut p = Parser {
        src: input.as_bytes(),
        pos: 0,
        out: Vec::with_capacity(input.len()),
        tmp: Vec::new(),
    };
    p.run()?;
    let output_capacity = p.out.capacity();
    p.out.shrink_to_fit();
    Ok((
        Document(p.out),
        Stats {
            scratch_capacity: p.tmp.capacity(),
            output_capacity,
        },
    ))
}
struct Parser<'a> {
    src: &'a [u8],
    pos: usize,
    out: Vec<u8>,
    tmp: Vec<u8>,
}
#[derive(Default, Copy, Clone)]
struct Frame {
    kind: u8,
    base: usize,
    mark: usize,
}
fn width(x: u64) -> usize {
    ((64 - x.leading_zeros() as usize).div_ceil(8)).max(1)
}
fn put(buf: &mut Vec<u8>, mut x: u64) {
    while x >= 128 {
        buf.push(x as u8 | 128);
        x >>= 7
    }
    buf.push(x as u8)
}
pub(super) fn take(it: &mut impl Iterator<Item = u8>) -> u64 {
    let mut x = 0;
    for shift in (0..64).step_by(7) {
        let b = it.next().unwrap();
        x |= ((b & 127) as u64) << shift;
        if b < 128 {
            return x;
        }
    }
    unreachable!()
}
// Unsigned lengths and tags fit in one scratch byte, even for u64::MAX.
// Expand backwards so each unread source stays below its destination.
fn pad_integers(out: &mut Vec<u8>, base: usize, scratch: &[u8], indexed: u64) -> bool {
    let mut stride = 0;
    for &entry in scratch {
        if entry & 7 != INT {
            return false;
        }
        stride = stride.max(usize::from(entry >> 3));
    }
    let Some(len) = stride.checked_mul(scratch.len()) else {
        return false;
    };
    if len as u64 >= indexed {
        return false;
    }
    let mut end = out.len();
    out.resize(base + len, 0);
    if stride == 1 {
        for (i, &entry) in scratch.iter().enumerate().rev() {
            let size = usize::from(entry >> 3);
            end -= size;
            out[base + i] = if size == 0 { 0 } else { out[end] };
        }
    } else {
        for (i, &entry) in scratch.iter().enumerate().rev() {
            let size = usize::from(entry >> 3);
            let dst = base + i * stride;
            end -= size;
            if end == dst && size == stride {
                break;
            }
            let value = read(&out[end..end + size]);
            out[dst..dst + stride].copy_from_slice(&value.to_le_bytes()[..stride]);
        }
    }
    out.push(if stride == 8 {
        array::FULL_UINT
    } else {
        64 | (stride as u8) << 3 | INT
    });
    true
}
// Parent links are read from the back after removing a container's temporary entries.
fn put_reversed(buf: &mut Vec<u8>, x: u64) {
    let i = buf.len();
    put(buf, x);
    buf[i..].reverse()
}
fn pop_link(buf: &mut Vec<u8>) -> usize {
    take(&mut core::iter::from_fn(|| buf.pop())) as usize
}
impl Parser<'_> {
    fn err(&self) -> Error {
        Error { offset: self.pos }
    }
    fn peek(&self) -> u8 {
        self.src.get(self.pos).copied().unwrap_or(0)
    }
    fn eat(&mut self, b: u8) -> bool {
        if self.peek() == b {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn ws(&mut self) {
        while matches!(self.peek(), b' ' | b'\t' | b'\n' | b'\r') {
            self.pos += 1
        }
    }
    fn run(&mut self) -> Result<()> {
        let mut f = Frame::default();
        loop {
            self.ws();
            if f.kind == OBJ {
                let k = self.out.len();
                self.string()?;
                put(&mut self.tmp, (self.out.len() - k) as u64);
                self.ws();
                if !self.eat(b':') {
                    return Err(self.err());
                }
                self.ws();
            }
            let mut start = self.out.len();
            let mut tag = match self.peek() {
                b'[' | b'{' => {
                    let (kind, end) = if self.eat(b'[') {
                        (ARR, b']')
                    } else {
                        self.pos += 1;
                        (OBJ, b'}')
                    };
                    self.ws();
                    if !self.eat(end) {
                        let prev = self.tmp.len() - f.mark;
                        put_reversed(&mut self.tmp, prev as u64);
                        put_reversed(&mut self.tmp, (start - f.base) as u64);
                        self.tmp.push(f.kind);
                        f = Frame {
                            kind,
                            base: start,
                            mark: self.tmp.len(),
                        };
                        continue;
                    }
                    kind
                }
                b'"' => {
                    self.string()?;
                    STR
                }
                b't' => self.literal(b"true", TRUE)?,
                b'f' => self.literal(b"false", FALSE)?,
                b'n' => self.literal(b"null", NULL)?,
                b'-' | b'0'..=b'9' => self.number()?,
                _ => return Err(self.err()),
            };
            // A closing delimiter completes one child in the enclosing container.
            loop {
                self.ws();
                if f.kind == 0 {
                    if self.pos != self.src.len() {
                        return Err(self.err());
                    }
                    self.out.push(tag);
                    return Ok(());
                }
                let size = (self.out.len() - f.base) as u64;
                if size > u64::MAX >> 3 {
                    return Err(self.err());
                }
                put(
                    &mut self.tmp,
                    (((self.out.len() - start) as u64) << 3) | tag as u64,
                );
                if self.eat(b',') {
                    break;
                }
                if !self.eat(if f.kind == ARR { b']' } else { b'}' }) {
                    return Err(self.err());
                }
                self.finish(f, size, self.tmp[f.mark - 1] == 0);
                tag = f.kind;
                start = f.base;
                self.tmp.truncate(f.mark);
                let kind = self.tmp.pop().unwrap();
                let base = start - pop_link(&mut self.tmp);
                let delta = pop_link(&mut self.tmp);
                f = Frame {
                    kind,
                    base,
                    mark: self.tmp.len() - delta,
                };
            }
        }
    }
    fn finish(&mut self, f: Frame, size: u64, root: bool) {
        let scratch = &self.tmp[f.mark..];
        let object = f.kind == OBJ;
        let n = scratch.iter().filter(|&&b| b < 128).count() / (1 + object as usize);
        let w = width(size << 3);
        let cw = width(n as u64);
        if !object {
            if n == 1 {
                self.out.push(128 | (scratch[0] & 7));
                return;
            }
            // Equal one-byte deltas imply equal tags and payload sizes.
            if (scratch[0] < 64 || scratch[0] == (8 << 3 | INT))
                && scratch.iter().all(|&b| b == scratch[0])
            {
                if size == 0 {
                    self.out.extend_from_slice(&(n as u64).to_le_bytes()[..cw]);
                }
                self.out.push(if scratch[0] < 64 {
                    64 | scratch[0]
                } else {
                    array::FULL_UINT
                });
                return;
            }
            if n == 2 {
                let mut it = scratch.iter().copied();
                let first = take(&mut it);
                let second = it.next().unwrap();
                let left = first >> 3;
                let right = size - left;
                // A reversed varint locates the split from the nearer end.
                put_reversed(
                    &mut self.out,
                    left.min(right) << 1 | u64::from(right < left),
                );
                self.out
                    .push(array::PAIR | ((first as u8 & 7) << 3) | (second & 7));
                return;
            }
            // Only all-integer arrays can benefit. Reject multi-byte lengths
            // and non-integer endpoints before scanning the interior.
            if scratch.len() == n
                && scratch[0] & 7 == INT
                && scratch[n - 1] & 7 == INT
                && pad_integers(
                    &mut self.out,
                    f.base,
                    scratch,
                    size + n as u64 * w as u64 + cw as u64,
                )
            {
                return;
            }
        }
        // Only the root knows that no more siblings will follow. Reserve
        // its tables, footer and final tag together to avoid a late doubling.
        let sorted = object && n >= sorted::MIN_KEYS;
        let fingerprints = object && !sorted && n >= fingerprint::MIN_KEYS;
        let extra = if sorted {
            sorted::byte_len(n)
        } else if fingerprints {
            n
        } else {
            0
        };
        if root {
            self.out
                .reserve_exact(n * w * (1 + object as usize) + extra + cw + 2);
        }
        let index = self.out.len();
        let values = index + if object { n * w } else { 0 };
        let tags = values + n * w;
        self.out.resize(tags + extra, 0);
        let mut it = scratch.iter().copied();
        let mut end = 0;
        for i in 0..n {
            if object {
                let start = end as usize;
                end += take(&mut it);
                if fingerprints {
                    let hash = fingerprint::hash(&self.out[f.base + start..f.base + end as usize]);
                    self.out[tags + i] = hash;
                }
                self.out[index + i * w..][..w].copy_from_slice(&end.to_le_bytes()[..w]);
            }
            let entry = take(&mut it);
            end += entry >> 3;
            let tagged = (end << 3) | (entry & 7);
            self.out[values + i * w..][..w].copy_from_slice(&tagged.to_le_bytes()[..w]);
        }
        debug_assert_eq!(end, size);
        if sorted {
            let (body, order) = self.out.split_at_mut(tags);
            let table = Table {
                payload: &body[f.base..index],
                keys: &body[index..values],
                vals: &body[values..],
                n,
                w,
            };
            sorted::build(table, order, &mut self.tmp[f.mark..]);
        }
        self.out.extend_from_slice(&(n as u64).to_le_bytes()[..cw]);
        let descriptor = ((cw - 1) << 3 | (w - 1)) as u8;
        self.out.push(if extra == 0 {
            descriptor
        } else {
            descriptor | 128
        });
    }
    fn literal(&mut self, s: &[u8], tag: u8) -> Result<u8> {
        if !self.src[self.pos..].starts_with(s) {
            return Err(self.err());
        }
        self.pos += s.len();
        Ok(tag)
    }
    fn digits(&mut self) -> Result<()> {
        let i = self.pos;
        while self.peek().is_ascii_digit() {
            self.pos += 1
        }
        if i == self.pos {
            return Err(self.err());
        }
        Ok(())
    }
    fn number(&mut self) -> Result<u8> {
        let i = self.pos;
        let mut decimal = self.eat(b'-');
        if !self.eat(b'0') {
            self.digits()?
        }
        if self.eat(b'.') {
            decimal = true;
            self.digits()?
        }
        if self.eat(b'e') || self.eat(b'E') {
            decimal = true;
            if !self.eat(b'+') {
                self.eat(b'-');
            }
            self.digits()?
        }
        let text = &self.src[i..self.pos];
        if !decimal {
            if let Ok(x) = utf8(text).parse::<u64>() {
                if x != 0 {
                    self.out.extend_from_slice(&x.to_le_bytes()[..width(x)])
                }
                return Ok(INT);
            }
        }
        self.out.extend_from_slice(text);
        Ok(NUM)
    }
    fn hex(&mut self) -> Result<u32> {
        let mut x = 0;
        for _ in 0..4 {
            x = x * 16
                + (self.peek() as char)
                    .to_digit(16)
                    .ok_or_else(|| self.err())?;
            self.pos += 1
        }
        Ok(x)
    }
    fn string(&mut self) -> Result<()> {
        if !self.eat(b'"') {
            return Err(self.err());
        }
        loop {
            let i = self.pos;
            self.pos += scan::string_run(&self.src[i..]);
            self.out.extend_from_slice(&self.src[i..self.pos]);
            if self.eat(b'"') {
                return Ok(());
            }
            if !self.eat(b'\\') {
                return Err(self.err());
            }
            let b = self.peek();
            if b == 0 {
                return Err(self.err());
            }
            self.pos += 1;
            if b == b'u' {
                let mut x = self.hex()?;
                if (0xd800..=0xdbff).contains(&x) {
                    if !self.eat(b'\\') || !self.eat(b'u') {
                        return Err(self.err());
                    }
                    let y = self.hex()?;
                    if !(0xdc00..=0xdfff).contains(&y) {
                        return Err(self.err());
                    }
                    x = 65536 + (x - 0xd800) * 1024 + (y - 0xdc00);
                }
                let ch = char::from_u32(x).ok_or_else(|| self.err())?;
                self.out
                    .extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
            } else {
                self.out.push(match b {
                    b'"' | b'\\' | b'/' => b,
                    b'b' => 8,
                    b'f' => 12,
                    b'n' => 10,
                    b'r' => 13,
                    b't' => 9,
                    _ => return Err(self.err()),
                });
            }
        }
    }
}
