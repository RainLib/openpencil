//! Synchronous English fallback for the slim Web bundle. No initial fetch,
//! parse, allocation or locale-state dependency is needed on first paint.
//!
//! The index stores a little-endian count, `count + 1` u32 offsets into a
//! sorted pool of `key || value` UTF-8 pairs, and `count` one-byte key lengths.
//! Offsets include an end sentinel so values may be empty.

use std::cmp::Ordering;

const INDEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/en-US.idx"));
const TEXT: &str = include_str!(concat!(env!("OUT_DIR"), "/en-US.txt"));

fn integer(at: usize) -> usize {
    u32::from_le_bytes(INDEX[at..at + 4].try_into().expect("built catalogue index")) as usize
}

fn entry(index: usize, count: usize) -> (usize, usize, usize) {
    let offset = 4 + 4 * index;
    let start = integer(offset);
    let key_end = start + usize::from(INDEX[8 + 4 * count + index]);
    (start, key_end, offset + 4)
}

// Keep one lookup body for the editor's labels and locale-key validation.
#[inline(never)]
pub(super) fn lookup(key: &str) -> Option<&'static str> {
    let count = integer(0);
    let (mut low, mut high) = (0, count);
    while low < high {
        let index = low + (high - low) / 2;
        let (start, key_end, next_offset) = entry(index, count);
        match TEXT.as_bytes()[start..key_end].cmp(key.as_bytes()) {
            Ordering::Less => low = index + 1,
            Ordering::Greater => high = index,
            Ordering::Equal => {
                return TEXT.get(key_end..integer(next_offset));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_english_matches_every_canonical_value() {
        let count = integer(0);
        assert_eq!(count, super::super::runtime::CANONICAL_KEY_COUNT);
        let mut previous = "";
        for index in 0..count {
            let (start, key_end, _) = entry(index, count);
            let key = &TEXT[start..key_end];
            assert!(previous < key, "keys must be sorted and distinct: {key}");
            let original = super::super::en::lookup(key).expect("canonical English key");
            assert_eq!(lookup(key), Some(original), "packed copy changed for {key}");
            previous = key;
        }
    }

    #[test]
    fn packed_english_rejects_non_keys_instead_of_matching_a_prefix() {
        for miss in ["", "Common.save", "common.sav", "common.save\0", "🖊"] {
            assert_eq!(lookup(miss), None, "unexpected translation for {miss:?}");
        }
    }
}
