use super::{read, Table, Value};

pub(super) const MIN_KEYS: usize = 32;

// A lossy prefilter only. Always compare the complete decoded key on a match.
#[inline]
pub(super) fn hash(key: &[u8]) -> u8 {
    const MIX: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut h = key.len() as u64;
    let mut chunks = key.chunks_exact(8);
    for chunk in &mut chunks {
        h = (h ^ u64::from_le_bytes(chunk.try_into().unwrap()))
            .wrapping_mul(MIX)
            .rotate_left(23);
    }
    h ^= read(chunks.remainder());
    ((h ^ (h >> 32)).wrapping_mul(MIX) >> 56) as u8
}

pub(super) fn lookup<'a>(t: Table<'a>, key: &[u8]) -> Option<Value<'a>> {
    const ONES: u64 = 0x0101_0101_0101_0101;
    let fp = hash(key);
    let target = ONES * fp as u64;
    let mut rest = &t.vals[t.keys.len()..];
    let check = |i: usize| {
        let (start, entry) = t.bounds(i);
        let end = read(&t.keys[i * t.w..][..t.w]) as usize;
        (&t.payload[start..end] == key).then(|| t.child(end, entry))
    };
    while let Some(bytes) = rest.first_chunk::<8>() {
        let x = u64::from_le_bytes(*bytes) ^ target;
        // Subtraction may mark an adjacent lane too. Verification handles that.
        let mut candidates = x.wrapping_sub(ONES) & !x & (ONES * 128);
        while candidates != 0 {
            let i = t.n - rest.len() + candidates.trailing_zeros() as usize / 8;
            if let Some(value) = check(i) {
                return Some(value);
            }
            candidates &= candidates - 1;
        }
        rest = &rest[8..];
    }
    for (i, &b) in rest.iter().enumerate() {
        if b == fp {
            if let Some(value) = check(t.n - rest.len() + i) {
                return Some(value);
            }
        }
    }
    None
}
