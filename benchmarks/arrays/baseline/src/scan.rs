// Find the first quote, backslash or unescaped control character.
// Little endian puts the earliest byte in the least significant lane.
#[inline]
pub(super) fn string_run(bytes: &[u8]) -> usize {
    const ONES: u64 = 0x0101_0101_0101_0101;
    const HIGH: u64 = ONES * 0x80;
    let mut rest = bytes;
    while let Some(chunk) = rest.first_chunk::<8>() {
        let word = u64::from_le_bytes(*chunk);
        let quotes = word ^ (ONES * b'"' as u64);
        let escapes = word ^ (ONES * b'\\' as u64);
        // A borrow may mark later lanes too, but never changes the first hit.
        let hits = HIGH
            & ((word.wrapping_sub(ONES * 32) & !word)
                | (quotes.wrapping_sub(ONES) & !quotes)
                | (escapes.wrapping_sub(ONES) & !escapes));
        if hits != 0 {
            return bytes.len() - rest.len() + hits.trailing_zeros() as usize / 8;
        }
        rest = &rest[8..];
    }
    bytes.len() - rest.len()
        + rest
            .iter()
            .position(|&b| matches!(b, 0..=31 | b'"' | b'\\'))
            .unwrap_or(rest.len())
}

#[cfg(test)]
mod tests {
    use super::string_run;

    #[test]
    fn matches_scalar_for_all_adjacent_byte_pairs() {
        // Exercise cross-lane borrows, chunk boundaries and the scalar tail.
        let mut input = [b'a'; 23];
        for i in 0..input.len() - 1 {
            for pair in 0..=u16::MAX {
                input[i..i + 2].copy_from_slice(&pair.to_le_bytes());
                let expected = input
                    .iter()
                    .position(|&b| matches!(b, 0..=31 | b'"' | b'\\'))
                    .unwrap_or(input.len());
                assert_eq!(string_run(&input), expected, "index {i}, pair {pair:x}");
            }
            input[i..i + 2].fill(b'a');
        }
    }
}
