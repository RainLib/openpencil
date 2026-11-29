//! Pack the existing data rather than embedding deunicode's dense pointers.

use std::collections::HashMap;
use std::io;
use std::path::Path;

#[path = "../src/action_surface/slug_table/hangul.rs"]
mod hangul;

pub(super) fn write(out_dir: &Path) -> io::Result<()> {
    let (index, pool) = pack();
    std::fs::write(out_dir.join("action-slug-index.bin"), index)?;
    std::fs::write(out_dir.join("action-slug-pool.txt"), pool)
}

fn pack() -> (Vec<u8>, String) {
    let mut ids = HashMap::new();
    let mut rows = Vec::new();
    let mut pool = String::new();
    let mut ends = vec![0u16];
    let mut composed = String::new();

    for ch in (0..=u32::from(char::MAX)).filter_map(char::from_u32) {
        let mapping = deunicode::deunicode_char(ch);
        if let Some((lead, medial, tail)) = hangul::jamo(ch) {
            // Do not silently approximate an upstream change. Only omit
            // syllables that the upstream Jamo fragments reconstruct exactly.
            composed.clear();
            for part in [Some(lead), Some(medial), tail].into_iter().flatten() {
                composed.push_str(
                    deunicode::deunicode_char(part)
                        .expect("Hangul Jamo must have an ASCII mapping"),
                );
            }
            assert_eq!(mapping, Some(composed.as_str()), "Hangul mapping for {ch}");
        } else if let Some(mapping) = mapping {
            assert!(mapping.is_ascii(), "non-ASCII transliteration for {ch}");
            let id = *ids.entry(mapping).or_insert_with(|| {
                // Assign stable ids in first-scalar order. This also keeps the
                // index's high bytes locally repetitive for bundle gzip.
                let id = u16::try_from(ends.len()).expect("too many distinct slug mappings");
                pool.push_str(mapping);
                ends.push(u16::try_from(pool.len()).expect("slug string pool exceeds u16"));
                id
            });
            let row = hangul::row(ch);
            rows.resize(row + 1, 0);
            rows[row] = id;
        }
    }

    // [row count, end count, row lo, row hi, end lo, end hi]. A row's zero
    // id means unknown. A mapped empty string has a nonzero id. Separating
    // high and low bytes improves gzip while retaining direct lookup.
    let mut index = Vec::new();
    index.extend(u32::try_from(rows.len()).unwrap().to_le_bytes());
    index.extend(
        u16::try_from(ends.len())
            .expect("too many slug end offsets")
            .to_le_bytes(),
    );
    write_planes(&mut index, &rows);
    write_planes(&mut index, &ends);
    (index, pool)
}

fn write_planes(index: &mut Vec<u8>, values: &[u16]) {
    index.extend(values.iter().map(|value| value.to_le_bytes()[0]));
    index.extend(values.iter().map(|value| value.to_le_bytes()[1]));
}
