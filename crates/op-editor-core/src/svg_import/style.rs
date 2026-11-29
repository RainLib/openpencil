//! SVG presentation attributes: style-context inheritance, fill /
//! stroke resolution and authored colour parsing.

use super::*;

/// Merge inherited SVG paint with the element's own presentation.
pub(super) fn merge_style_ctx(parent: &StyleCtx, attrs: &[(String, String)]) -> StyleCtx {
    StyleCtx {
        fill: extract_style_or_attr(attrs, "fill").or_else(|| parent.fill.clone()),
        stroke: parent.stroke.merge(attrs),
        fill_rule: extract_style_or_attr(attrs, "fill-rule")
            .as_deref()
            .and_then(parse_svg_fill_rule)
            .or(parent.fill_rule),
        fill_opacity: opacity(attrs, "fill-opacity").or(parent.fill_opacity),
    }
}

pub(super) fn parse_svg_fill_rule(raw: &str) -> Option<PathFillRule> {
    match raw.trim() {
        value if value.eq_ignore_ascii_case("evenodd") => Some(PathFillRule::Evenodd),
        value if value.eq_ignore_ascii_case("nonzero") => Some(PathFillRule::Nonzero),
        _ => None,
    }
}

/// Look up `name` in an inline `style="..."` first, then fall back
/// to the named attribute. Mirrors `extractStyleOrAttr` from the TS
/// regex parser.
pub(super) fn extract_style_or_attr(attrs: &[(String, String)], name: &str) -> Option<String> {
    if let Some(style) = attrs.iter().find(|(k, _)| k == "style").map(|(_, v)| v) {
        // Naive CSS-ish split — values can't contain `;` because
        // SVG inline styles forbid it.
        for pair in style.split(';') {
            let trimmed = pair.trim();
            if let Some((k, v)) = trimmed.split_once(':') {
                if k.trim().eq_ignore_ascii_case(name) {
                    return Some(v.trim().to_string());
                }
            }
        }
    }
    attrs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.to_string())
}

pub(super) fn resolve_svg_fill_hex(ctx: &StyleCtx) -> Option<String> {
    match ctx.fill.as_deref().map(str::trim) {
        None => Some("#000000".to_string()),
        Some(v) if v.eq_ignore_ascii_case("none") || v.eq_ignore_ascii_case("transparent") => None,
        Some(v) if v.starts_with("url(") => v
            .split_once(')')
            .and_then(|(_, fallback)| parse_svg_color(fallback)),
        Some(v) => parse_svg_color(v),
    }
}

pub(super) fn solid_fill(hex: &str) -> PenFill {
    PenFill::Solid(SolidFillBody {
        color: hex.to_string(),
        explain: None,
        opacity: None,
        blend_mode: None,
    })
}

pub(super) fn set_node_stroke(node: &mut PenNode, stroke: PenStroke) {
    if let Some(current) = crate::fills::node_stroke_mut(node) {
        *current = Some(stroke);
    }
}

pub(super) fn clear_node_fill(node: &mut PenNode) {
    match node {
        PenNode::Rectangle(n) => n.container.fill = None,
        PenNode::Ellipse(n) => n.fill = None,
        PenNode::Path(n) => n.fill = None,
        _ => {}
    }
}

/// Parse an SVG colour into a canonical hex string. `none` /
/// `transparent` and unparseable values return `None` (no fill).
pub(super) fn parse_svg_color(raw: &str) -> Option<String> {
    let v = raw.trim();
    if v.is_empty() || v.eq_ignore_ascii_case("none") || v.eq_ignore_ascii_case("transparent") {
        return None;
    }
    if v.starts_with('#') {
        return op_util::hex_color::parse_hex_rgba8(v, op_util::hex_color::HexOptions::LENIENT)
            .map(super::gradients::hex);
    }
    // The vector exporter emits rgb(...), not just hex. Use the shared
    // color parser for CSS functions and names without evaluating styles.
    op_util::css_color::parse_css_color_rgba8(v, 255).map(super::gradients::hex)
}
