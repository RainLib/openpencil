//! Feed the professional canvas's paint metrics to its freeform layout.

use std::collections::BTreeMap;

use jian_ops_schema::{
    node::{
        base::NumberOrExpression, container::LayoutMode, text::FontStyleKind, FontWeight,
        FrameNode, PenNode, TextAlign, TextContent, TextGrowth, TextNode,
    },
    sizing::{SizeLimits, SizingBehavior},
};
use op_editor_core::canvas_line_box::{
    canvas_line_box_candidate, is_emergency_wrap_candidate, is_plain_latin_canvas_text,
    CanvasLineBox,
};
use op_editor_core::variables_resolve::is_variable_ref;

/// Measure a single plain style using the host's paint font resolution.
pub type CanvasTextMeasure =
    dyn for<'a> Fn(CanvasTextMeasureRequest<'a>) -> Option<CanvasTextMeasurement>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CanvasTextWidth {
    Intrinsic,
    /// Authored width, before the scene narrows it to f32.
    Wrap(f64),
}

#[derive(Clone, Copy)]
pub struct CanvasTextMeasureRequest<'a> {
    pub text: &'a str,
    pub family: &'a str,
    /// Zero means the canvas painter's default.
    pub size: f32,
    pub weight: u16,
    pub italic: bool,
    /// Zero means Auto leading, otherwise a unitless multiplier.
    pub line_height: f32,
    pub width: CanvasTextWidth,
    /// An exact regular face may supply shaped soft-break ranges.
    pub emergency_wrap: bool,
}

#[derive(Clone)]
pub struct CanvasTextMeasurement {
    /// Only intrinsic width replaces the box's horizontal axis.
    pub width: Option<f32>,
    pub height: f32,
    pub line_box: Option<CanvasLineBox>,
}

pub(super) type CanvasTextMeasurements<'a> = BTreeMap<&'a str, CanvasTextMeasurement>;

pub(super) fn collect<'a>(
    roots: &'a [PenNode],
    measure: &CanvasTextMeasure,
) -> CanvasTextMeasurements<'a> {
    let mut measurements = BTreeMap::new();
    for root in roots {
        collect_node(root, measure, &mut measurements);
    }
    measurements
}

fn collect_node<'a>(
    node: &'a PenNode,
    measure: &CanvasTextMeasure,
    measurements: &mut CanvasTextMeasurements<'a>,
) {
    match node {
        PenNode::Frame(frame) if freeform(frame) => {
            for child in frame.children.iter().flatten() {
                collect_node(child, measure, measurements);
            }
        }
        PenNode::Text(text) => {
            let Some(request) = request(text) else {
                return;
            };
            let usable = |m: &CanvasTextMeasurement| {
                m.height.is_finite()
                    && m.height > 0.0
                    && match request.width {
                        CanvasTextWidth::Intrinsic => {
                            m.width.is_some_and(|w| w.is_finite() && w > 0.0)
                        }
                        CanvasTextWidth::Wrap(_) => m.width.is_none(),
                    }
            };
            if let Some(measured) = measure(request).filter(usable) {
                measurements.insert(&text.base.id, measured);
            }
        }
        _ => {}
    }
}

fn request(text: &TextNode) -> Option<CanvasTextMeasureRequest<'_>> {
    let TextContent::Plain(content) = &text.content else {
        return None;
    };
    let family = text.font_family.as_deref().unwrap_or_default();
    // Rich text, shaping/fallback outside the tested plain ASCII route,
    // tracking (per-glyph paint) and runtime bindings have other contracts.
    if !is_plain_latin_canvas_text(content)
        || family.trim_start().starts_with('$')
        || text.height.is_some()
        || text.limits != SizeLimits::default()
        || text.bindings.is_some()
        || text.letter_spacing.unwrap_or_default() != 0.0
    {
        return None;
    }
    let italic = text.font_style == Some(FontStyleKind::Italic);
    let emergency_wrap = text.base.constraints.is_none()
        && matches!(text.text_align, None | Some(TextAlign::Left))
        && canvas_line_box_candidate(family)
        && !is_variable_ref(content)
        && is_emergency_wrap_candidate(content);
    let width = match text.text_growth {
        Some(TextGrowth::Auto) if text.width.is_none() && text.base.constraints.is_none() => {
            // This pass runs on authored nodes. A token's expansion can
            // change the actual string or text style that reaches paint.
            if is_variable_ref(content)
                || matches!(&text.font_weight, Some(FontWeight::Keyword(weight)) if is_variable_ref(weight))
            {
                return None;
            }
            // Justification can switch earlier lines to per-glyph paint.
            if text.text_align == Some(TextAlign::Justify)
                && content
                    .rsplit_once('\n')
                    .is_some_and(|(before, _)| before.contains(' '))
            {
                return None;
            }
            CanvasTextWidth::Intrinsic
        }
        Some(TextGrowth::FixedWidth)
            if text.line_height.is_none() && !italic && regular(text.font_weight.as_ref()) =>
        {
            let width = literal_size(&text.width)?;
            // Fractional widths can use the new shaped emergency path only.
            // They still bypass the R25/R29 override if no word was split.
            if width.fract() != 0.0 && !emergency_wrap {
                return None;
            }
            CanvasTextWidth::Wrap(width)
        }
        _ => return None,
    };
    let size = match text.font_size.as_ref() {
        Some(NumberOrExpression::Number(size)) => {
            let size = *size as f32;
            if !size.is_finite() || size <= 0.0 {
                return None;
            }
            size
        }
        None if width == CanvasTextWidth::Intrinsic => 0.0,
        _ => return None,
    };
    Some(CanvasTextMeasureRequest {
        text: content,
        family,
        size,
        weight: crate::adapter::resolve_font_weight(text.font_weight.as_ref()),
        italic,
        line_height: text.layout_line_height_multiplier().unwrap_or_default() as f32,
        width,
        emergency_wrap: matches!(width, CanvasTextWidth::Wrap(_)) && emergency_wrap,
    })
}

/// Work on the adapter's existing per-root clone, not the document. A later
/// switch to Fixed Size can capture the scene dimensions in one undoable edit.
pub(super) fn apply(node: &mut PenNode, measurements: &CanvasTextMeasurements<'_>) {
    match node {
        PenNode::Frame(frame) if freeform(frame) => {
            for child in frame.children.iter_mut().flatten() {
                apply(child, measurements);
            }
        }
        PenNode::Text(text) => {
            if let Some(measured) = measurements.get(text.base.id.as_str()) {
                if let Some(width) = measured.width {
                    text.width = Some(SizingBehavior::Number(f64::from(width)));
                }
                text.height = Some(SizingBehavior::Number(f64::from(measured.height)));
            }
        }
        _ => {}
    }
}

fn freeform(frame: &FrameNode) -> bool {
    frame.container.layout == Some(LayoutMode::None)
        && frame.container.limits == SizeLimits::default()
        && literal_size(&frame.container.width).is_some()
        && literal_size(&frame.container.height).is_some()
        && frame.bindings.is_none()
        && !frame.reusable.unwrap_or_default()
        && frame.breakpoint.is_none()
}

fn literal_size(behavior: &Option<SizingBehavior>) -> Option<f64> {
    let Some(SizingBehavior::Number(n)) = behavior else {
        return None;
    };
    let scene_size = *n as f32;
    (scene_size.is_finite() && scene_size > 0.0).then_some(*n)
}

fn regular(weight: Option<&FontWeight>) -> bool {
    match weight {
        None | Some(FontWeight::Number(400)) => true,
        Some(FontWeight::Keyword(keyword)) => {
            matches!(keyword.as_str(), "400" | "regular" | "normal")
        }
        Some(FontWeight::Number(_)) => false,
    }
}
