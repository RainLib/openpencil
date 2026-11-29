//! Shared build-time and Wasm addressing for the composable Hangul rows.

const START: u32 = 0xAC00;
const MEDIALS: u32 = 21;
const TAILS: u32 = 28;
const COUNT: u32 = 19 * MEDIALS * TAILS;
const END: u32 = START + COUNT;

/// Standard Unicode syllable decomposition. The generator checks that the
/// locked transliteration data agrees with this decomposition for every row.
pub(super) fn jamo(ch: char) -> Option<(char, char, Option<char>)> {
    let offset = u32::from(ch).checked_sub(START)?;
    if offset >= COUNT {
        return None;
    }
    let lead = char::from_u32(0x1100 + offset / (MEDIALS * TAILS))?;
    let medial = char::from_u32(0x1161 + offset / TAILS % MEDIALS)?;
    let tail_index = offset % TAILS;
    let tail = if tail_index == 0 {
        None
    } else {
        Some(char::from_u32(0x11A7 + tail_index)?)
    };
    Some((lead, medial, tail))
}

/// A non-syllable's row in the table with the Hangul interval removed.
pub(super) fn row(ch: char) -> usize {
    let scalar = u32::from(ch);
    debug_assert!(!(START..END).contains(&scalar));
    (if scalar < START {
        scalar
    } else {
        scalar - COUNT
    }) as usize
}
