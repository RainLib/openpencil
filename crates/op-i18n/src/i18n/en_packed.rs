//! Synchronous English fallback for the slim Web bundle. No initial fetch,
//! parse, allocation or locale-state dependency is needed on first paint.
//!
//! Keys and values are separate NUL-terminated UTF-8 pools, in sorted key
//! order. Each index record stores the two little-endian u32 offsets for
//! a block of up to sixteen pairs. Search only the block-leading keys,
//! then scan the matched block without allocating or decoding the values.

const INDEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/en-US.idx"));
const KEYS: &str = include_str!(concat!(env!("OUT_DIR"), "/en-US.keys"));
const VALUES: &str = include_str!(concat!(env!("OUT_DIR"), "/en-US.values"));
const RECORD_BYTES: usize = 8;
const BLOCKS: usize = INDEX.len() / RECORD_BYTES;

fn integer(at: usize) -> usize {
    u32::from_le_bytes(INDEX[at..at + 4].try_into().expect("built catalogue index")) as usize
}

fn block_text(pool: &'static str, index: usize, field: usize) -> &'static str {
    let at = RECORD_BYTES * index + field;
    let end = if index + 1 == BLOCKS {
        pool.len()
    } else {
        integer(at + RECORD_BYTES)
    };
    &pool[integer(at)..end]
}

// Keep one lookup body for the editor's labels and locale-key validation.
#[inline(never)]
pub(super) fn lookup(key: &str) -> Option<&'static str> {
    let (mut low, mut high) = (0, BLOCKS);
    while low < high {
        let index = low + (high - low) / 2;
        let first = block_text(KEYS, index, 0).split('\0').next()?;
        if first > key {
            high = index;
        } else {
            low = index + 1;
        }
    }
    let block = low.checked_sub(1)?;
    let position = block_text(KEYS, block, 0)
        .split_terminator('\0')
        .position(|candidate| candidate == key)?;
    block_text(VALUES, block, 4)
        .split_terminator('\0')
        .nth(position)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_english_matches_every_canonical_value() {
        let mut count = 0;
        let mut previous = "";
        for index in 0..BLOCKS {
            let keys = block_text(KEYS, index, 0).split_terminator('\0');
            let values = block_text(VALUES, index, 4).split_terminator('\0');
            assert_eq!(keys.clone().count(), values.clone().count());
            for (key, value) in keys.zip(values) {
                assert!(previous < key, "keys must be sorted and distinct: {key}");
                let original = super::super::en::lookup(key).expect("canonical English key");
                assert_eq!(value, original);
                assert_eq!(lookup(key), Some(original), "packed copy changed for {key}");
                previous = key;
                count += 1;
            }
        }
        assert_eq!(count, super::super::runtime::CANONICAL_KEY_COUNT);
    }

    #[test]
    fn packed_english_rejects_non_keys_instead_of_matching_a_prefix() {
        for miss in ["", "Common.save", "common.sav", "common.save\0", "🖊"] {
            assert_eq!(lookup(miss), None, "unexpected translation for {miss:?}");
        }
    }
}
