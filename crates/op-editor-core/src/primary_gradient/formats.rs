//! Format-specific projections and edits of the same canonical stop bytes.

use op_util::{
    css_color::{hsl_to_rgb, parse_css_color_rgba8},
    hex_color::{parse_hex_rgba8, HexOptions},
};

use super::{decimal, unit_byte};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StopColorFormat {
    #[default]
    Rgba,
    Hex,
    Css,
    Hsl,
}

impl StopColorFormat {
    pub const ALL: [Self; 4] = [Self::Rgba, Self::Hex, Self::Css, Self::Hsl];

    pub fn name(self) -> &'static str {
        match self {
            Self::Rgba => "RGBA",
            Self::Hex => "HEX",
            Self::Css => "CSS",
            Self::Hsl => "HSL",
        }
    }

    pub fn fields(self, row: usize) -> impl Iterator<Item = GradientField> {
        use GradientField as F;
        let (fields, count) = match self {
            Self::Rgba => ([F::Red(row), F::Green(row), F::Blue(row), F::Alpha(row)], 4),
            Self::Hex => ([F::PickerHex(row); 4], 1),
            Self::Css => ([F::Css(row); 4], 1),
            Self::Hsl => (
                [
                    F::Hue(row),
                    F::Saturation(row),
                    F::Lightness(row),
                    F::Alpha(row),
                ],
                4,
            ),
        };
        fields.into_iter().take(count)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientField {
    Position(usize),
    Hex(usize),
    Opacity(usize),
    Red(usize),
    Green(usize),
    Blue(usize),
    Alpha(usize),
    PickerHex(usize),
    Css(usize),
    Hue(usize),
    Saturation(usize),
    Lightness(usize),
}

impl GradientField {
    pub fn row(self) -> usize {
        match self {
            Self::Position(i)
            | Self::Hex(i)
            | Self::Opacity(i)
            | Self::Red(i)
            | Self::Green(i)
            | Self::Blue(i)
            | Self::Alpha(i)
            | Self::PickerHex(i)
            | Self::Css(i)
            | Self::Hue(i)
            | Self::Saturation(i)
            | Self::Lightness(i) => i,
        }
    }

    pub fn nested(self) -> bool {
        !matches!(self, Self::Position(_) | Self::Hex(_) | Self::Opacity(_))
    }
}

pub(super) fn color_value(field: GradientField, [r, g, b, a]: [u8; 4]) -> String {
    use GradientField as F;
    match field {
        F::Hex(_) | F::PickerHex(_) => format!("{r:02X}{g:02X}{b:02X}"),
        F::Opacity(_) => (f64::from(a) * 100.0 / 255.0).round().to_string(),
        F::Red(_) => r.to_string(),
        F::Green(_) => g.to_string(),
        F::Blue(_) => b.to_string(),
        F::Alpha(_) => decimal(f32::from(a) / 255.0, 2),
        F::Css(_) => format!("rgba({r}, {g}, {b}, {})", f64::from(a) / 255.0),
        F::Hue(_) | F::Saturation(_) | F::Lightness(_) => {
            let hsl = hsl([r, g, b, a]);
            let n = if matches!(field, F::Hue(_)) {
                hsl[0].round().rem_euclid(360.0)
            } else {
                (hsl[hsl_slot(field)] * 100.0).round()
            };
            n.to_string()
        }
        F::Position(_) => unreachable!(),
    }
}

fn finite(text: &str) -> Option<f64> {
    text.parse::<f64>().ok().filter(|n| n.is_finite())
}

pub(super) fn edit_color(field: GradientField, mut bytes: [u8; 4], draft: &str) -> Option<[u8; 4]> {
    use GradientField as F;
    match field {
        F::Hex(_) | F::PickerHex(_) => {
            let has_alpha = draft.strip_prefix('#').unwrap_or(draft).len() == 8;
            let next = parse_hex_rgba8(
                draft,
                HexOptions {
                    allow_rgb_shorthand: false,
                    allow_rgba_shorthand: false,
                    allow_alpha: matches!(field, F::PickerHex(_)),
                    require_hash: false,
                },
            )?;
            bytes = [
                next[0],
                next[1],
                next[2],
                if has_alpha { next[3] } else { bytes[3] },
            ];
        }
        F::Css(_) => bytes = parse_css_color_rgba8(draft, bytes[3])?,
        F::Opacity(_) => {
            bytes[3] = unit_byte((finite(draft.trim_end_matches('%'))? / 100.0) as f32)
        }
        F::Alpha(_) => bytes[3] = unit_byte(finite(draft)? as f32),
        F::Red(_) | F::Green(_) | F::Blue(_) => {
            let slot = match field {
                F::Red(_) => 0,
                F::Green(_) => 1,
                _ => 2,
            };
            bytes[slot] = finite(draft)?.clamp(0.0, 255.0).round() as u8;
        }
        F::Hue(_) | F::Saturation(_) | F::Lightness(_) => {
            let mut hsl = hsl(bytes);
            let slot = hsl_slot(field);
            let n = finite(draft.trim_end_matches('%'))?;
            // A spelling change to the rounded readout is still a no-op.
            if finite(&color_value(field, bytes)) == Some(n) {
                return Some(bytes);
            }
            hsl[slot] = if slot == 0 {
                n.rem_euclid(360.0)
            } else {
                (n / 100.0).clamp(0.0, 1.0)
            };
            // Only the edited component is rounded by the input. Reusing the
            // displayed percentages for the other two would drift the RGB.
            let (r, g, b) = hsl_to_rgb(hsl[0], hsl[1], hsl[2]);
            for (channel, source) in bytes.iter_mut().zip([r, g, b]) {
                *channel = (source.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
        F::Position(_) => return None,
    }
    Some(bytes)
}

fn hsl_slot(field: GradientField) -> usize {
    match field {
        GradientField::Hue(_) => 0,
        GradientField::Saturation(_) => 1,
        GradientField::Lightness(_) => 2,
        _ => unreachable!(),
    }
}

fn hsl(bytes: [u8; 4]) -> [f64; 3] {
    let [r, g, b, _] = bytes.map(|v| f64::from(v) / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d == 0.0 {
        return [0.0, 0.0, l];
    }
    let h = if max == r {
        (g - b) / d
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [
        (h * 60.0).rem_euclid(360.0),
        d / (1.0 - (2.0 * l - 1.0).abs()),
        l,
    ]
}
