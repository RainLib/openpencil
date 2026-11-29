//! Pure-Rust font-family extraction for the web import path.
//!
//! The vendored CanvasKit build (`assets/canvaskit/canvaskit.js`) is a slimmed
//! build with NO family-name introspection — `Typeface` has no
//! `getFamilyName()` and `FontMgr` exposes no `countFamilies`/`getFamilyName`.
//! So a freshly imported font's family (needed to key the CanvasKit typeface
//! map, the picker entry, and the IndexedDB record) is parsed here from the
//! font's `name` table with `ttf-parser` — wasm-safe and unit-testable without
//! a browser, unlike the JS/CanvasKit round-trip.

use ttf_parser::{head, hhea, maxp, name, RawFace};

/// Extract a font's family display name from its raw `.ttf` / `.otf` bytes.
/// Prefers the Typographic Family (name id 16) over the legacy Family (id 1),
/// and a decodable Unicode/Windows record. Returns `None` when the bytes are
/// not a parseable font or carry no usable family name.
pub(crate) fn parse_family(bytes: &[u8]) -> Option<String> {
    family_from_names(naming_table(bytes)?.names)
}

fn naming_table(bytes: &[u8]) -> Option<name::Table<'_>> {
    // Face index 0 — a plain .ttf/.otf has one face; a .ttc collection's first.
    let face = RawFace::parse(bytes, 0).ok()?;
    let [mut head, mut hhea, mut maxp, mut names] = [None; 4];
    // Match Face::parse's linear walk, including unsorted or duplicate table
    // records. RawFace::table instead expects sorted records and can choose
    // a different duplicate. Only CanvasKit needs the optional glyph tables.
    for record in face.table_records {
        let slot = match &record.tag.to_bytes() {
            b"head" => &mut head,
            b"hhea" => &mut hhea,
            b"maxp" => &mut maxp,
            b"name" => &mut names,
            _ => continue,
        };
        let start = record.offset as usize;
        if let Some(end) = start.checked_add(record.length as usize) {
            *slot = face.data.get(start..end);
        }
    }
    // Preserve the full parser's required-table validation. Everything else
    // is optional to it, and we don't need to link its glyph/layout parsers.
    head::Table::parse(head?)?;
    hhea::Table::parse(hhea?)?;
    maxp::Table::parse(maxp?)?;
    name::Table::parse(names?)
}

fn family_from_names(names: name::Names<'_>) -> Option<String> {
    const FAMILY: u16 = 1;
    const TYPOGRAPHIC_FAMILY: u16 = 16;

    let mut family: Option<String> = None;
    let mut typographic: Option<String> = None;
    for name in names {
        if name.name_id != FAMILY && name.name_id != TYPOGRAPHIC_FAMILY {
            continue;
        }
        // `to_string` decodes Unicode/Windows-platform records; Mac-Roman and
        // other legacy encodings yield `None` and are skipped — every font
        // that targets browsers/OSes ships a Windows Unicode family record.
        let Some(value) = name.to_string() else {
            continue;
        };
        let trimmed = value.trim();
        if trimmed.is_empty() {
            continue;
        }
        if name.name_id == TYPOGRAPHIC_FAMILY {
            typographic.get_or_insert_with(|| trimmed.to_string());
        } else {
            family.get_or_insert_with(|| trimmed.to_string());
        }
    }
    typographic.or(family)
}

#[cfg(test)]
mod tests {
    use super::{family_from_names, parse_family};

    // A real bundled OFL font (shared with op-host-desktop). include_bytes from
    // a sibling crate's assets is a compile-time file read, not a dep edge.
    const INSTRUMENT_SERIF: &[u8] =
        include_bytes!("../../op-host-desktop/assets/fonts/InstrumentSerif-Regular.ttf");
    const OUTFIT_VF: &[u8] = include_bytes!("../../op-host-desktop/assets/fonts/Outfit-VF.ttf");

    #[test]
    fn extracts_family_from_real_fonts() {
        assert_eq!(
            parse_family(INSTRUMENT_SERIF).as_deref(),
            Some("Instrument Serif")
        );
        assert_eq!(parse_family(OUTFIT_VF).as_deref(), Some("Outfit"));
    }

    #[test]
    fn rejects_non_font_bytes() {
        assert_eq!(parse_family(b"this is not a font file"), None);
        assert_eq!(parse_family(&[]), None);
    }

    #[test]
    fn metadata_only_matches_full_face_validation() {
        let old = |bytes: &[u8]| family_from_names(ttf_parser::Face::parse(bytes, 0).ok()?.names());
        for bytes in [INSTRUMENT_SERIF, OUTFIT_VF] {
            assert_eq!(parse_family(bytes), old(bytes));
            let table_count = u16::from_be_bytes(bytes[4..6].try_into().unwrap()) as usize;
            let directory = 12..12 + 16 * table_count;

            let mut unsorted = bytes.to_vec();
            unsorted[directory.clone()].rotate_left(16);
            assert_eq!(parse_family(&unsorted), old(&unsorted));
            assert_eq!(parse_family(&unsorted), parse_family(bytes));

            for tag in [b"head", b"hhea", b"maxp", b"name"] {
                let i = bytes[directory.clone()]
                    .chunks_exact(16)
                    .position(|record| &record[..4] == tag)
                    .unwrap();
                let last = directory.end - 16;
                assert!(directory.start + i * 16 < last);
                let mut duplicate = bytes.to_vec();
                // A later invalid record masks the valid entry in Face::parse.
                duplicate[last..last + 4].copy_from_slice(tag);
                duplicate[last + 8..last + 12].copy_from_slice(&(bytes.len() as u32).to_be_bytes());
                duplicate[last + 12..last + 16].copy_from_slice(&1u32.to_be_bytes());
                assert_eq!(old(&duplicate), None);
                assert_eq!(parse_family(&duplicate), old(&duplicate));
            }
        }
    }
}
