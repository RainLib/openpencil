//! Packed, lossless transliterations for Wasm action-name normalization.

#[path = "slug_table/hangul.rs"]
mod hangul;

const INDEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/action-slug-index.bin"));
const POOL: &str = include_str!(concat!(env!("OUT_DIR"), "/action-slug-pool.txt"));

struct Table<'a> {
    rows: Planes<'a>,
    ends: Planes<'a>,
    pool: &'a str,
}

struct Planes<'a> {
    low: &'a [u8],
    high: &'a [u8],
}

impl Planes<'_> {
    fn at(&self, i: usize) -> usize {
        usize::from(u16::from_le_bytes([self.low[i], self.high[i]]))
    }
}

impl Table<'static> {
    fn embedded() -> Self {
        let rows = u32::from_le_bytes(INDEX[..4].try_into().unwrap()) as usize;
        let ends = u16::from_le_bytes(INDEX[4..6].try_into().unwrap()) as usize;
        let (rows_low, rest) = INDEX[6..].split_at(rows);
        let (rows_high, rest) = rest.split_at(rows);
        let (ends_low, ends_high) = rest.split_at(ends);
        Self {
            rows: Planes {
                low: rows_low,
                high: rows_high,
            },
            ends: Planes {
                low: ends_low,
                high: ends_high,
            },
            pool: POOL,
        }
    }
}

impl Table<'_> {
    fn lookup(&self, ch: char) -> Option<&str> {
        let row = hangul::row(ch);
        if row >= self.rows.low.len() {
            return None;
        }
        let id = self.rows.at(row);
        (id != 0).then(|| &self.pool[self.ends.at(id - 1)..self.ends.at(id)])
    }

    fn visit(&self, ch: char, mut emit: impl FnMut(&str)) -> bool {
        if let Some((lead, medial, tail)) = hangul::jamo(ch) {
            for part in [Some(lead), Some(medial), tail].into_iter().flatten() {
                emit(self.lookup(part).expect("generated Hangul Jamo mapping"));
            }
            return true;
        }
        if let Some(mapping) = self.lookup(ch) {
            emit(mapping);
            return true;
        }
        false
    }
}

pub(super) fn ascii_for_slug(raw: &str) -> String {
    let table = Table::embedded();
    // Match the upstream verbatim prefix, including controls. After this
    // prefix, the mapped controls and DEL are empty rather than separators.
    let prefix = raw.bytes().take_while(|&byte| byte < 0x7f).count();
    let (ascii, rest) = raw.split_at(prefix);
    let mut out = String::with_capacity(raw.len());
    out.push_str(ascii);
    for ch in rest.chars() {
        if !table.visit(ch, |part| out.push_str(part)) {
            out.push_str("[?]");
        }
    }
    // The upstream iterator may elide a trailing space at end of input or
    // before another space. Slug normalization already trims at the ends
    // and coalesces separator runs, so this does not change the slug.
    out
}

#[cfg(test)]
#[path = "slug_table/tests.rs"]
mod tests;
