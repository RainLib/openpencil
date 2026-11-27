//! Feed measured paint line counts to the professional canvas's freeform layout.

use std::collections::BTreeMap;

use jian_ops_schema::{
    node::{
        container::LayoutMode, text::FontStyleKind, FontWeight, FrameNode, PenNode, TextContent,
        TextGrowth,
    },
    sizing::{SizeLimits, SizingBehavior},
};
use op_editor_core::canvas_line_box::{is_plain_latin_canvas_text, CanvasLineBox};

/// Measure a single plain 400/upright run with Auto leading (text, family,
/// size, authored width). Hosts use their own paint font resolution.
pub type CanvasTextHeight = dyn Fn(&str, &str, f32, f32) -> Option<CanvasTextMeasurement>;

#[derive(Clone, Copy)]
pub struct CanvasTextMeasurement {
    pub height: f32,
    pub line_box: Option<CanvasLineBox>,
}

pub(super) type CanvasTextHeights<'a> = BTreeMap<&'a str, CanvasTextMeasurement>;

pub(super) fn collect<'a>(
    roots: &'a [PenNode],
    measure: &CanvasTextHeight,
) -> CanvasTextHeights<'a> {
    let mut heights = BTreeMap::new();
    for root in roots {
        collect_node(root, measure, &mut heights);
    }
    heights
}

fn collect_node<'a>(
    node: &'a PenNode,
    measure: &CanvasTextHeight,
    heights: &mut CanvasTextHeights<'a>,
) {
    match node {
        PenNode::Frame(frame) if freeform(frame) => {
            for child in frame.children.iter().flatten() {
                collect_node(child, measure, heights);
            }
        }
        PenNode::Text(text)
            if text.text_growth == Some(TextGrowth::FixedWidth)
                && text.height.is_none()
                && text.line_height.is_none()
                && text.limits == SizeLimits::default()
                && text.bindings.is_none()
                && text.letter_spacing.unwrap_or_default() == 0.0
                && matches!(text.font_style, None | Some(FontStyleKind::Normal))
                && regular(text.font_weight.as_ref()) =>
        {
            let TextContent::Plain(content) = &text.content else {
                return;
            };
            // Complex scripts, rich text and runtime bindings have other
            // layout contracts. Do not opt them into the plain-run path.
            let family = text.font_family.as_deref().unwrap_or_default();
            if !is_plain_latin_canvas_text(content) || family.starts_with('$') {
                return;
            }
            let (Some(size), Some(width)) = (text.font_size_px(), literal_size(&text.width)) else {
                return;
            };
            // Taffy rounds the live box. Use the new path only when the
            // measured width equals the width the painter will receive.
            if width.fract() != 0.0 {
                return;
            }
            if let Some(measured) = measure(content, family, size as f32, width)
                .filter(|m| m.height.is_finite() && m.height > 0.0)
            {
                heights.insert(&text.base.id, measured);
            }
        }
        _ => {}
    }
}

/// Work on the adapter's existing per-root clone, not the document. A later
/// switch to Fixed Size can capture the scene height as a real undoable edit.
pub(super) fn apply(node: &mut PenNode, heights: &CanvasTextHeights<'_>) {
    match node {
        PenNode::Frame(frame) if freeform(frame) => {
            for child in frame.children.iter_mut().flatten() {
                apply(child, heights);
            }
        }
        PenNode::Text(text) => {
            if let Some(measured) = heights.get(text.base.id.as_str()) {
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

fn literal_size(behavior: &Option<SizingBehavior>) -> Option<f32> {
    let Some(SizingBehavior::Number(n)) = behavior else {
        return None;
    };
    let n = *n as f32;
    (n.is_finite() && n > 0.0).then_some(n)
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
