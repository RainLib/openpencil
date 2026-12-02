//! Resolved simple-script runs shared by native measurement and paint.
//! Tracking and justification can request the same character thousands of
//! times per frame. Cache the actual fallback segments and their advances.

use jian_skia::FontResolver;
use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

const SLOTS: u64 = 4096;
const MAX_KEY_BYTES: usize = 2048;
const MAX_SEGMENTS: usize = 16;

#[cfg(test)]
#[path = "text_run_tests.rs"]
mod tests;

#[path = "tracked_glyphs.rs"]
mod tracked_glyphs;

#[derive(Hash, PartialEq, Eq)]
pub(super) struct RunKey<'a> {
    text: Cow<'a, str>,
    family: Cow<'a, str>,
    size_bits: u32,
    weight: u16,
    italic: bool,
}

impl<'a> RunKey<'a> {
    pub(super) fn new(
        text: &'a str,
        family: &'a str,
        size: f32,
        weight: u16,
        italic: bool,
    ) -> Self {
        Self {
            text: Cow::Borrowed(text),
            family: Cow::Borrowed(family),
            size_bits: size.to_bits(),
            weight,
            italic,
        }
    }

    fn into_owned(self) -> RunKey<'static> {
        RunKey {
            text: Cow::Owned(self.text.into_owned()),
            family: Cow::Owned(self.family.into_owned()),
            size_bits: self.size_bits,
            weight: self.weight,
            italic: self.italic,
        }
    }
}

pub(super) struct Segment {
    pub text: String,
    pub font: skia_safe::Font,
    pub advance: f32,
    pub synthetic_bold: bool,
    glyphs: OnceCell<GlyphAdvances>,
}

struct GlyphAdvances {
    ids: Vec<skia_safe::GlyphId>,
    widths: Vec<f32>,
}

impl Segment {
    fn glyphs(&self) -> &GlyphAdvances {
        self.glyphs.get_or_init(|| {
            let ids = self.font.str_to_glyphs_vec(&self.text);
            let mut widths = vec![0.0; ids.len()];
            self.font.get_widths(&ids, &mut widths);
            if self.synthetic_bold {
                for width in &mut widths {
                    *width *= jian_skia::SYNTHETIC_BOLD_WIDTH_FACTOR;
                }
            }
            GlyphAdvances { ids, widths }
        })
    }
}

pub(super) struct PreparedRun {
    pub segments: Vec<Segment>,
    pub width: f32,
}

impl PreparedRun {
    fn resolve(key: &RunKey<'_>, resolver: &FontResolver) -> Self {
        let segments = resolver.segment_text(&key.text, Some(&key.family), key.weight, key.italic);
        let mut width = 0.0;
        let segments = segments
            .into_iter()
            .map(|part| {
                let mut font = skia_safe::Font::new(&part.typeface, f32::from_bits(key.size_bits));
                if part.synthetic_italic {
                    font.set_skew_x(jian_skia::SYNTHETIC_ITALIC_SKEW);
                }
                let (mut advance, _) = font.measure_str(&part.text, None);
                if part.synthetic_bold {
                    advance *= jian_skia::SYNTHETIC_BOLD_WIDTH_FACTOR;
                }
                width += advance;
                Segment {
                    text: part.text,
                    font,
                    advance,
                    synthetic_bold: part.synthetic_bold,
                    glyphs: OnceCell::new(),
                }
            })
            .collect();
        Self { segments, width }
    }
}

#[derive(Default)]
pub(super) struct TextRuns {
    generation: u64,
    // Direct-mapped and sparse. Small measurement-only backends allocate
    // only their working set. The full key protects against slot collisions.
    slots: HashMap<u16, (RunKey<'static>, PreparedRun)>,
}

impl TextRuns {
    pub(super) fn with_run<R>(
        &mut self,
        key: RunKey<'_>,
        resolver: &FontResolver,
        visit: impl FnOnce(&PreparedRun) -> R,
    ) -> R {
        let generation = jian_skia::font_generation();
        if self.generation != generation {
            self.slots.clear();
            self.generation = generation;
        }
        if key.text.len() + key.family.len() > MAX_KEY_BYTES {
            return visit(&PreparedRun::resolve(&key, resolver));
        }
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        let slot = (hasher.finish() % SLOTS) as u16;
        if let Some((_, run)) = self.slots.get(&slot).filter(|(cached, _)| cached == &key) {
            return visit(run);
        }
        let run = PreparedRun::resolve(&key, resolver);
        let result = visit(&run);
        if run.segments.len() <= MAX_SEGMENTS {
            self.slots.insert(slot, (key.into_owned(), run));
        }
        result
    }
}
