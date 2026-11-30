//! Synchronous English fallback for wasm. The full editor takes it from its
//! existing static text-module import, with no extra request or locale state.
//!
//! Keys and values are separate NUL-terminated UTF-8 pools, in sorted key
//! order. Each index record stores the two little-endian u32 offsets for
//! a block of up to sixteen pairs. Search only the block-leading keys,
//! then scan the matched block without allocating or decoding the values.

const RECORD_BYTES: usize = 8;

struct Catalog {
    index: &'static [u8],
    keys: &'static str,
    values: &'static str,
}

#[cfg(any(
    not(all(target_arch = "wasm32", feature = "browser-text-assets")),
    test
))]
static CATALOG: Catalog = Catalog {
    index: include_bytes!(concat!(env!("OUT_DIR"), "/en-US.idx")),
    keys: include_str!(concat!(env!("OUT_DIR"), "/en-US.keys")),
    values: include_str!(concat!(env!("OUT_DIR"), "/en-US.values")),
};

#[cfg(all(target_arch = "wasm32", feature = "browser-text-assets", not(test)))]
use {std::sync::LazyLock, wasm_bindgen::prelude::wasm_bindgen};

#[cfg(all(target_arch = "wasm32", feature = "browser-text-assets", not(test)))]
#[wasm_bindgen(raw_module = "./assets/editor-text-assets.js")]
extern "C" {
    #[wasm_bindgen(js_name = englishFallbackV1)]
    fn english_fallback_v1() -> Vec<u8>;
}

#[cfg(all(target_arch = "wasm32", feature = "browser-text-assets", not(test)))]
static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    // Keep the buffer alive for the borrowed pools and cross the JS boundary
    // only once, even when the host validates every key of a lazy locale.
    static BYTES: LazyLock<Vec<u8>> = LazyLock::new(english_fallback_v1);
    Catalog::from_asset(&BYTES).expect("invalid staged English fallback")
});

fn integer(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("built catalogue index")) as usize
}

impl Catalog {
    #[cfg(any(all(target_arch = "wasm32", feature = "browser-text-assets"), test))]
    fn from_asset(bytes: &'static [u8]) -> Option<Self> {
        // Two little-endian byte lengths precede the index, keys and values.
        let (header, body) = bytes.split_at_checked(8)?;
        let (index, text) = body.split_at_checked(integer(header, 0))?;
        let (keys, values) = text.split_at_checked(integer(header, 4))?;
        if index.len() != super::runtime::CANONICAL_KEY_COUNT.div_ceil(16) * RECORD_BYTES {
            return None;
        }
        Some(Self {
            index,
            keys: std::str::from_utf8(keys).ok()?,
            values: std::str::from_utf8(values).ok()?,
        })
    }

    fn blocks(&self) -> usize {
        self.index.len() / RECORD_BYTES
    }

    fn block_text(&self, pool: &'static str, index: usize, field: usize) -> &'static str {
        let at = RECORD_BYTES * index + field;
        let end = if index + 1 == self.blocks() {
            pool.len()
        } else {
            integer(self.index, at + RECORD_BYTES)
        };
        &pool[integer(self.index, at)..end]
    }
}

// Keep one lookup body for the editor's labels and locale-key validation.
#[inline(never)]
pub(super) fn lookup(key: &str) -> Option<&'static str> {
    let catalog: &Catalog = &CATALOG;
    let (mut low, mut high) = (0, catalog.blocks());
    while low < high {
        let index = low + (high - low) / 2;
        let first = catalog
            .block_text(catalog.keys, index, 0)
            .split('\0')
            .next()?;
        if first > key {
            high = index;
        } else {
            low = index + 1;
        }
    }
    let block = low.checked_sub(1)?;
    let position = catalog
        .block_text(catalog.keys, block, 0)
        .split_terminator('\0')
        .position(|candidate| candidate == key)?;
    catalog
        .block_text(catalog.values, block, 4)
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
        for index in 0..CATALOG.blocks() {
            let keys = CATALOG
                .block_text(CATALOG.keys, index, 0)
                .split_terminator('\0');
            let values = CATALOG
                .block_text(CATALOG.values, index, 4)
                .split_terminator('\0');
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

    #[test]
    fn staged_envelope_reads_the_same_index_and_text_pools() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(CATALOG.index.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&(CATALOG.keys.len() as u32).to_le_bytes());
        bytes.extend_from_slice(CATALOG.index);
        bytes.extend_from_slice(CATALOG.keys.as_bytes());
        bytes.extend_from_slice(CATALOG.values.as_bytes());
        let staged = Catalog::from_asset(bytes.leak()).expect("staged English layout");
        assert_eq!(staged.index, CATALOG.index);
        assert_eq!(staged.keys, CATALOG.keys);
        assert_eq!(staged.values, CATALOG.values);
        assert!(Catalog::from_asset(&[]).is_none());
    }
}
