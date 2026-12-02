//! Inherited SVG stroke presentation projected onto editable PenStroke.

use jian_ops_schema::style::{StrokeCap, StrokeJoin};

use super::affine::length;
use super::*;

#[derive(Clone, Copy, Debug)]
struct Measure {
    value: f64,
    relative: bool,
}

impl Measure {
    fn parse(raw: &str) -> Option<Self> {
        Some(Self {
            relative: raw.trim().ends_with('%'),
            value: length(raw, 1.0)?,
        })
    }

    fn pixels(self, diagonal: f64, scale: f64) -> Option<f32> {
        let base = if self.relative { diagonal } else { 1.0 };
        let pixels = (self.value * base * scale) as f32;
        pixels.is_finite().then_some(pixels)
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct SvgStroke {
    paint: Option<String>,
    width: Option<Measure>,
    opacity: Option<f32>,
    cap: Option<StrokeCap>,
    join: Option<StrokeJoin>,
    intervals: Vec<Measure>,
    phase: Option<Measure>,
}

impl SvgStroke {
    pub fn merge(&self, attrs: &[(String, String)]) -> Self {
        let value = |key| extract_style_or_attr(attrs, key);
        let measure = |key| value(key).as_deref().and_then(Measure::parse);
        Self {
            paint: value("stroke").or_else(|| self.paint.clone()),
            width: measure("stroke-width")
                .filter(|m| m.value >= 0.0)
                .or(self.width),
            opacity: opacity(attrs, "stroke-opacity").or(self.opacity),
            cap: value("stroke-linecap")
                .as_deref()
                .and_then(parse_cap)
                .or_else(|| self.cap.clone()),
            join: value("stroke-linejoin")
                .as_deref()
                .and_then(parse_join)
                .or_else(|| self.join.clone()),
            intervals: value("stroke-dasharray")
                .as_deref()
                .and_then(parse_intervals)
                .unwrap_or_else(|| self.intervals.clone()),
            phase: measure("stroke-dashoffset").or(self.phase),
        }
    }

    pub fn resolve(
        &self,
        diagonal: f64,
        scale: f64,
        placement: SvgLinearPlacement,
    ) -> Option<PenStroke> {
        let raw = self.paint.as_deref()?.trim();
        if raw.eq_ignore_ascii_case("none")
            || raw.eq_ignore_ascii_case("transparent")
            || raw.to_ascii_lowercase().starts_with("url(")
        {
            return None;
        }
        let hex = parse_svg_color(raw).unwrap_or_else(|| "#000000".to_string());
        let width = self
            .width
            .unwrap_or(Measure {
                value: 1.0,
                relative: false,
            })
            .pixels(diagonal, scale)?;
        if width <= 0.0 {
            return None;
        }
        let dash_pattern = self
            .intervals
            .iter()
            .map(|entry| entry.pixels(diagonal, scale))
            .collect::<Option<Vec<f32>>>()
            .filter(|values| values.iter().any(|value| *value > 0.0));
        let dash_offset =
            if dash_pattern.is_some() && placement == SvgLinearPlacement::SvgAppearance {
                self.phase.and_then(|entry| entry.pixels(diagonal, scale))
            } else {
                None
            };
        let mut fill = solid_fill(&hex);
        if let PenFill::Solid(body) = &mut fill {
            body.opacity = self.opacity;
        }
        Some(PenStroke {
            thickness: StrokeThickness::Uniform(width),
            align: None,
            join: Some(self.join.clone().unwrap_or(StrokeJoin::Miter)),
            cap: Some(self.cap.clone().unwrap_or(StrokeCap::None)),
            dash_pattern,
            dash_offset,
            dash_placement: None,
            fill: Some(vec![fill]),
        })
    }
}

fn parse_cap(raw: &str) -> Option<StrokeCap> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "butt" => Some(StrokeCap::None),
        "round" => Some(StrokeCap::Round),
        "square" => Some(StrokeCap::Square),
        _ => None,
    }
}

fn parse_join(raw: &str) -> Option<StrokeJoin> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "miter" => Some(StrokeJoin::Miter),
        "round" => Some(StrokeJoin::Round),
        "bevel" => Some(StrokeJoin::Bevel),
        _ => None,
    }
}

fn parse_intervals(raw: &str) -> Option<Vec<Measure>> {
    if raw.trim().eq_ignore_ascii_case("none") {
        return Some(Vec::new());
    }
    let mut entries = Vec::new();
    for part in raw.split(',') {
        if part.trim().is_empty() {
            return None;
        }
        for token in part.split_ascii_whitespace() {
            entries.push(Measure::parse(token).filter(|entry| entry.value >= 0.0)?);
        }
    }
    Some(entries)
}

/// Validate before CSS cascade ranking so an invalid declaration leaves the
/// previous winner intact. Keep units until the effective viewport is known.
pub(super) fn css_value(key: &str, raw: &str) -> Option<String> {
    let value = raw.to_ascii_lowercase();
    let valid = match key {
        "stroke-width" => Measure::parse(&value).is_some_and(|m| m.value >= 0.0),
        "stroke-linecap" => parse_cap(&value).is_some(),
        "stroke-linejoin" => parse_join(&value).is_some(),
        "stroke-dasharray" => parse_intervals(&value).is_some(),
        "stroke-dashoffset" => Measure::parse(&value).is_some(),
        _ => false,
    };
    valid.then_some(value)
}
