use super::{read, Table};

pub(super) const MIN_KEYS: usize = 4096;

pub(super) fn byte_len(n: usize) -> usize {
    n * width(n)
}

// The last valid ordinal is n - 1, including when n is a power of 256.
fn width(n: usize) -> usize {
    (usize::BITS - (n - 1).leading_zeros()).div_ceil(8) as usize
}

pub(super) fn build(t: Table<'_>, bytes: &mut [u8]) {
    fn sort<const W: usize>(t: Table<'_>, bytes: &mut [u8]) {
        let (entries, rest) = bytes.as_chunks_mut::<W>();
        debug_assert!(rest.is_empty());
        for (i, entry) in entries.iter_mut().enumerate() {
            entry.copy_from_slice(&(i as u64).to_le_bytes()[..W]);
        }
        // Break ties by source position so equal keys stay in input order
        // without a stable sort's temporary allocation.
        entries.sort_unstable_by_key(|entry| {
            let i = read(entry) as usize;
            (t.key(i), i)
        });
    }
    match width(t.n) {
        2 => sort::<2>(t, bytes),
        3 => sort::<3>(t, bytes),
        4 => sort::<4>(t, bytes),
        5 => sort::<5>(t, bytes),
        6 => sort::<6>(t, bytes),
        7 => sort::<7>(t, bytes),
        8 => sort::<8>(t, bytes),
        _ => unreachable!(),
    }
}

impl<'a> Table<'a> {
    #[inline]
    pub(super) fn ordinal(self, pos: usize) -> usize {
        let w = width(self.n);
        read(&self.vals[self.keys.len() + pos * w..][..w]) as usize
    }

    pub(super) fn partition_point(self, before: impl Fn(&[u8]) -> bool) -> usize {
        let (mut lo, mut hi) = (0, self.n);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let k = self.key(self.ordinal(mid));
            if before(k) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }
}
