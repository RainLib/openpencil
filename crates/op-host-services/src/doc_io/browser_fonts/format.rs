//! Apply the same bounded font-container preflight to capture and reopen.

const MAX_EXPANDED_BYTES: usize = 16 * 1024 * 1024;

fn read_u16(bytes: &[u8], offset: usize) -> Option<usize> {
    Some(u16::from_be_bytes(bytes.get(offset..offset + 2)?.try_into().ok()?).into())
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<usize> {
    Some(u32::from_be_bytes(bytes.get(offset..offset + 4)?.try_into().ok()?) as usize)
}

pub(super) fn font_extension(bytes: &[u8]) -> Option<&'static str> {
    match bytes.get(..4)? {
        b"\0\x01\0\0" if bounded_sfnt(bytes) => Some("ttf"),
        b"OTTO" if bounded_sfnt(bytes) => Some("otf"),
        // CoreGraphics on supported systems can parse compressed webfonts
        // directly. Skia still validates the face before either is cached.
        b"wOFF" if bounded_woff(bytes) => Some("woff"),
        b"wOF2" if bounded_woff2(bytes) => Some("woff2"),
        _ => None,
    }
}

fn bounded_sfnt(bytes: &[u8]) -> bool {
    let Some(count) = read_u16(bytes, 4).filter(|count| (1..=256).contains(count)) else {
        return false;
    };
    bytes.get(12..12 + count * 16).is_some_and(|directory| {
        directory.chunks_exact(16).all(|entry| {
            read_u32(entry, 8)
                .zip(read_u32(entry, 12))
                .and_then(|(offset, length)| offset.checked_add(length))
                .is_some_and(|end| end <= bytes.len())
        })
    })
}

fn bounded_woff(bytes: &[u8]) -> bool {
    fn checked(bytes: &[u8]) -> Option<()> {
        let count = read_u16(bytes, 12)?;
        let expanded = read_u32(bytes, 16)?;
        let directory_end = 44 + count * 20;
        if !(1..=256).contains(&count)
            || read_u32(bytes, 8)? != bytes.len()
            || read_u16(bytes, 14)? != 0
            || expanded > MAX_EXPANDED_BYTES
            || read_u32(bytes, 32)? > MAX_EXPANDED_BYTES
            || !matches!(bytes.get(4..8)?, b"\0\x01\0\0" | b"OTTO")
        {
            return None;
        }
        let mut calc = 12 + count * 16;
        for entry in bytes.get(44..directory_end)?.chunks_exact(20) {
            let offset = read_u32(entry, 4)?;
            let packed = read_u32(entry, 8)?;
            let unpacked = read_u32(entry, 12)?;
            if offset < directory_end
                || offset % 4 != 0
                || packed > unpacked
                || offset.checked_add(packed)? > bytes.len()
            {
                return None;
            }
            calc = calc.checked_add(unpacked.checked_add(3)? & !3)?;
            if calc > expanded {
                return None;
            }
        }
        (calc == expanded).then_some(())
    }
    checked(bytes).is_some()
}

fn bounded_woff2(bytes: &[u8]) -> bool {
    fn base128(tail: &mut &[u8]) -> Option<usize> {
        if tail.first() == Some(&0x80) {
            return None;
        }
        let mut value = 0_u32;
        for _ in 0..5 {
            let (&byte, remaining) = tail.split_first()?;
            *tail = remaining;
            value = value.checked_mul(128)?.checked_add(u32::from(byte & 127))?;
            if byte < 128 {
                return Some(value as usize);
            }
        }
        None
    }

    fn checked(bytes: &[u8]) -> Option<()> {
        let count = read_u16(bytes, 12)?;
        let packed = read_u32(bytes, 20)?;
        if !(1..=256).contains(&count)
            || read_u32(bytes, 8)? != bytes.len()
            || read_u16(bytes, 14)? != 0
            || read_u32(bytes, 16)? > MAX_EXPANDED_BYTES
            || read_u32(bytes, 36)? > MAX_EXPANDED_BYTES
            || !matches!(bytes.get(4..8)?, b"\0\x01\0\0" | b"OTTO")
        {
            return None;
        }
        let mut tail = bytes.get(48..)?;
        let mut sfnt_size = 12 + 16 * count;
        let mut brotli_size = 0_usize;
        for _ in 0..count {
            let (&flags, remaining) = tail.split_first()?;
            tail = remaining;
            let (tag, version) = (flags & 63, flags >> 6);
            let explicit = if tag == 63 {
                let (tag, remaining) = tail.split_at_checked(4)?;
                tail = remaining;
                tag
            } else {
                &[]
            };
            let original = base128(&mut tail)?;
            let glyf_or_loca = matches!(tag, 10 | 11) || matches!(explicit, b"glyf" | b"loca");
            let hmtx = tag == 3 || explicit == b"hmtx";
            let stream_length = match (glyf_or_loca, version) {
                (true, 0) => base128(&mut tail)?,
                (true, 3) | (false, 0) => original,
                (false, 1) if hmtx => base128(&mut tail)?,
                _ => return None,
            };
            sfnt_size = sfnt_size.checked_add(original.checked_add(3)? & !3)?;
            brotli_size = brotli_size.checked_add(stream_length)?;
            if sfnt_size > MAX_EXPANDED_BYTES || brotli_size > MAX_EXPANDED_BYTES {
                return None;
            }
        }
        (packed > 0 && packed <= tail.len()).then_some(())
    }
    checked(bytes).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_font_capture_rejects_mislabeled_or_unbounded_formats() {
        assert_eq!(font_extension(b"not a font"), None);
        assert_eq!(font_extension(b"ttcf"), None);
        assert_eq!(font_extension(b"OTTO"), None);
        let woff2 = include_bytes!("../../../../../docs/testing/r279-browser-fonts/packed.woff2");
        assert_eq!(font_extension(woff2), Some("woff2"));
        let mut oversized = woff2.to_vec();
        oversized[16..20].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(font_extension(&oversized), None);
        assert_eq!(font_extension(&woff2[..48]), None,);
        let mut woff = [0; 64];
        woff[..8].copy_from_slice(b"wOFF\0\x01\0\0");
        woff[8..12].copy_from_slice(&64_u32.to_be_bytes());
        woff[12..14].copy_from_slice(&1_u16.to_be_bytes());
        woff[16..20].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(font_extension(&woff), None);
    }
}
