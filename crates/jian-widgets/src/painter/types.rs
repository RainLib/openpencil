//! Value types shared by the platform-neutral painter.

use crate::geometry::Point2D;
use jian_core::render::{TextAlign, TextRun};

/// Text layout passed through to a backend-owned text renderer.
#[derive(Debug, Clone)]
pub struct TextLayout {
    runs: Vec<TextRun>,
    italic: bool,
}

/// Inputs used to locate the first alphabetic baseline inside a text line.
///
/// `line_height` is the authored multiplier (`0` means backend default).
/// Including the actual line text lets a backend resolve the same fallback
/// face used for CJK/emoji paint instead of sampling an unrelated Latin glyph.
#[derive(Debug, Clone, Copy)]
pub struct TextBaselineRequest<'a> {
    pub text: &'a str,
    pub font_family: &'a str,
    pub font_size: f32,
    pub font_weight: u16,
    pub italic: bool,
    pub line_height: f32,
}

/// Raster image placement mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImageDrawMode {
    #[default]
    Fill,
    Fit,
    Crop,
    Tile,
    Stretch,
}

/// Compositing mode applied to an isolated paint layer or raster image.
///
/// `Normal` preserves the historical source-over behaviour. The remaining
/// variants mirror the blend modes supported by the canonical `.op` schema.
/// Linear Burn may require a custom host blender.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImageBlendMode {
    #[default]
    Normal,
    Darken,
    Multiply,
    Screen,
    Overlay,
    Lighten,
    Difference,
    Hue,
    Saturation,
    Color,
    Luminosity,
    SoftLight,
    ColorDodge,
    ColorBurn,
    HardLight,
    Exclusion,
    LinearBurn,
    LinearDodge,
}

/// Per-image adjustment values in the UI slider range `[-100, 100]`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ImageAdjustments {
    pub exposure: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub temperature: f32,
    pub tint: f32,
    pub highlights: f32,
    pub shadows: f32,
}

impl ImageAdjustments {
    pub fn is_neutral(self) -> bool {
        self.exposure == 0.0
            && self.contrast == 0.0
            && self.saturation == 0.0
            && self.temperature == 0.0
            && self.tint == 0.0
            && self.highlights == 0.0
            && self.shadows == 0.0
    }
}

impl TextLayout {
    pub fn single_run(
        content: &str,
        font_family: &str,
        font_size: f32,
        color: jian_core::scene::Color,
        origin: Point2D,
    ) -> Self {
        let run = TextRun {
            content: content.to_string(),
            font_family: font_family.to_string(),
            font_size,
            font_weight: 400,
            color,
            origin: jian_core::geometry::Point::new(origin.x, origin.y),
            max_width: 0.0,
            align: TextAlign::Start,
            line_height: 0.0,
        };
        Self {
            runs: vec![run],
            italic: false,
        }
    }

    pub fn runs(&self) -> &[TextRun] {
        &self.runs
    }

    pub fn with_font_weight(mut self, weight: u16) -> Self {
        for r in &mut self.runs {
            r.font_weight = weight;
        }
        self
    }

    pub fn with_italic(mut self, italic: bool) -> Self {
        self.italic = italic;
        self
    }

    pub fn italic(&self) -> bool {
        self.italic
    }

    pub fn translated(&self, offset: Point2D) -> Self {
        let runs = self
            .runs
            .iter()
            .map(|r| {
                let mut r2 = r.clone();
                r2.origin =
                    jian_core::geometry::Point::new(r.origin.x + offset.x, r.origin.y + offset.y);
                r2
            })
            .collect();
        Self {
            runs,
            italic: self.italic,
        }
    }
}
