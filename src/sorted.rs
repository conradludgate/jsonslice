use super::{read, Table};

pub(super) const MIN_KEYS: usize = 4096;

pub(super) fn byte_len(n: usize) -> usize {
    n * width(n)
}

// The last valid ordinal is n - 1, including when n is a power of 256.
fn width(n: usize) -> usize {
    (usize::BITS - (n - 1).leading_zeros()).div_ceil(8) as usize
}

pub(super) fn build(t: Table<'_>, bytes: &mut [u8], scratch: &mut [u8]) {
    fn sort<const W: usize>(t: Table<'_>, bytes: &mut [u8], scratch: &mut [u8]) {
        let (entries, rest) = bytes.as_chunks_mut::<W>();
        debug_assert!(rest.is_empty());
        for (i, entry) in entries.iter_mut().enumerate() {
            entry.copy_from_slice(&(i as u64).to_le_bytes()[..W]);
        }
        radix(t, entries, scratch);
    }
    match width(t.n) {
        2 => sort::<2>(t, bytes, scratch),
        3 => sort::<3>(t, bytes, scratch),
        4 => sort::<4>(t, bytes, scratch),
        5 => sort::<5>(t, bytes, scratch),
        6 => sort::<6>(t, bytes, scratch),
        7 => sort::<7>(t, bytes, scratch),
        8 => sort::<8>(t, bytes, scratch),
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

// Each member contributes at least two bytes of scratch (key and value
// lengths). Use one byte per digit and the rest for disjoint pending ranges.
fn radix<const W: usize>(t: Table<'_>, entries: &mut [[u8; W]], scratch: &mut [u8]) {
    const SMALL: usize = 48;
    let key = |e: &[u8; W]| t.key(read(e) as usize);
    if entries.is_sorted_by(|a, b| key(a) <= key(b)) {
        return;
    }
    let (digits, stack) = scratch.split_at_mut(entries.len());
    let (words, _) = stack.as_chunks_mut::<{ size_of::<usize>() }>();
    let (frames, _) = words.as_chunks_mut::<3>();
    let mut pending = 0;
    let (mut lo, mut hi, mut depth) = (0, entries.len(), 0);
    loop {
        let slice = &mut entries[lo..hi];
        // Skip shared bytes before partitioning. Most ranges differ immediately.
        let mut prefix = &key(&slice[0])[depth..];
        for e in &slice[1..] {
            if prefix.is_empty() {
                break;
            }
            let tail = &key(e)[depth..];
            if !tail.starts_with(prefix) {
                let n = prefix.iter().zip(tail).take_while(|(a, b)| a == b).count();
                prefix = &prefix[..n];
            }
        }
        depth += prefix.len();
        let mut ends = [0usize; 256];
        let mut next = [0usize; 256];
        for (e, d) in slice.iter().zip(digits.iter_mut()) {
            // 0 is end of key. UTF-8 never contains 0xff, leaving room for NUL.
            *d = key(e).get(depth).map_or(0, |&b| b + 1);
            ends[*d as usize] += 1;
        }
        let mut sum = 0;
        for (count, start) in ends.iter_mut().zip(&mut next) {
            *start = sum;
            sum += *count;
            *count = sum;
        }
        let mut start = 0;
        for (bucket, end) in ends.into_iter().enumerate() {
            // Permute in place, moving the cached byte with each entry.
            while next[bucket] < end {
                let i = next[bucket];
                let dest = digits[i] as usize;
                if dest != bucket {
                    slice.swap(i, next[dest]);
                    digits.swap(i, next[dest]);
                }
                next[dest] += 1;
            }
            let part = &mut slice[start..end];
            if part.len() > 1 {
                if bucket == 0 {
                    // Swaps can reorder duplicates. Restore their input order.
                    part.sort_unstable_by_key(|e| read(e));
                } else if part.len() <= SMALL {
                    part.sort_unstable_by_key(|e| (&key(e)[depth + 1..], read(e)));
                } else {
                    // Pending ranges never overlap and each has > SMALL members.
                    frames[pending] = [lo + start, lo + end, depth + 1].map(usize::to_ne_bytes);
                    pending += 1;
                }
            }
            start = end;
        }
        if pending == 0 {
            break;
        }
        pending -= 1;
        [lo, hi, depth] = frames[pending].map(usize::from_ne_bytes);
    }
}
