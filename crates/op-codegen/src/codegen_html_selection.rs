//! Static HTML for a single, already-resolved selection. Unlike document or
//! prototype codegen this target never emits scripts, URLs, or design tokens.

use std::fmt::Write as _;

use jian_scene::layout_scene::{
    Effect, NodeKind, SceneFillLayer, SceneFillType, SceneNode, SceneStrokeAlign, SceneTextAlign,
    SceneTextVerticalAlign,
};
use jian_widgets::{Color, ImageBlendMode, Rect};

use super::{positioned_box, Html, DOCUMENT_HEAD};
use crate::{fmt_num, html_escape};

/// A trusted inline SVG from the editor's static vector serializer.
pub struct ClipboardVector {
    pub bounds: Rect,
    pub svg: String,
}

impl Html {
    /// Do not offer markup that would silently lose effects or substitute
    /// missing media. The ordinary SVG and PNG actions remain available.
    pub fn supports_clipboard_layer(node: &SceneNode) -> bool {
        !node.hidden && supported(node)
    }

    pub fn generate_clipboard_layer(
        &self,
        node: &SceneNode,
        vector: impl Fn(&SceneNode) -> Option<ClipboardVector>,
    ) -> Option<String> {
        if !Self::supports_clipboard_layer(node) {
            return None;
        }
        let mut out = String::from(DOCUMENT_HEAD);
        out.push_str(
            "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
             <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'\">\n\
             <style>*,::before,::after{box-sizing:border-box}body{margin:0;min-height:100vh;display:grid;place-items:center}svg{display:block}</style>\n\
             </head><body>\n",
        );
        emit(&mut out, node, None, &vector)?;
        out.push_str("\n</body></html>\n");
        Some(out)
    }
}

fn bounds(node: &SceneNode) -> Rect {
    if node.kind == NodeKind::Group && (node.bounds.size.x <= 0.0 || node.bounds.size.y <= 0.0) {
        node.aggregate_bounds()
    } else {
        node.bounds
    }
}

fn supported(node: &SceneNode) -> bool {
    if node.hidden {
        return true;
    }
    let rect = bounds(node);
    if ![rect.origin.x, rect.origin.y, rect.size.x, rect.size.y]
        .into_iter()
        .all(f32::is_finite)
        || rect.size.x <= 0.0
        || rect.size.y <= 0.0
        || node.widget.is_some()
        || node.image_src.is_some()
        || node.video.is_some()
        || node.is_mask
        || node.mask_type.is_some()
        || node.blend_mode != ImageBlendMode::Normal
        || node.fill_type != SceneFillType::Solid
        || node.shader.is_some()
        || !matches!(
            node.fill_layers.as_slice(),
            [] | [SceneFillLayer::Solid {
                blend_mode: ImageBlendMode::Normal,
                ..
            }]
        )
        || node.stroke.is_some_and(|stroke| stroke.sides.is_some())
    {
        return false;
    }
    let kind_supported = match node.kind {
        NodeKind::Frame | NodeKind::Group | NodeKind::Rect => node
            .effects
            .iter()
            .all(|e| matches!(e, Effect::DropShadow(_))),
        NodeKind::Ellipse => {
            node.arc_start_angle.is_none()
                && node.arc_sweep_angle.is_none()
                && node.arc_inner_radius.unwrap_or(0.0) == 0.0
                && node
                    .effects
                    .iter()
                    .all(|e| matches!(e, Effect::DropShadow(_)))
        }
        NodeKind::Text => node.effects.is_empty() && node.stroke.is_none() && node.text.is_some(),
        NodeKind::Path => {
            node.effects.is_empty()
                && node.children.is_empty()
                && node.path_closed
                && (node.svg_path.as_ref().is_some_and(|d| !d.is_empty())
                    || (node.points.len() >= 3
                        && node
                            .path_anchors
                            .iter()
                            .all(|a| a.handle_in.is_none() && a.handle_out.is_none())))
        }
        _ => false,
    };
    kind_supported
        && !node.effect_stack.iter().any(|stage| {
            !matches!(
                stage,
                jian_scene::layout_scene::SceneEffectStage::Ordinary(Effect::DropShadow(_))
            )
        })
        && node.children.iter().all(supported)
}

fn layout(rect: Rect, parent: Option<Rect>) -> String {
    if let Some(parent) = parent {
        positioned_box(
            f64::from(rect.origin.x - parent.origin.x),
            f64::from(rect.origin.y - parent.origin.y),
            rect.size.x.into(),
            rect.size.y.into(),
        )
    } else {
        format!(
            "position:relative;width:{}px;height:{}px",
            rect.size.x, rect.size.y
        )
    }
}

fn emit(
    out: &mut String,
    node: &SceneNode,
    parent: Option<Rect>,
    vector: &impl Fn(&SceneNode) -> Option<ClipboardVector>,
) -> Option<()> {
    if node.hidden {
        return Some(());
    }
    if node.kind == NodeKind::Path {
        let fragment = vector(node)?;
        let style = layout(fragment.bounds, parent);
        let _ = write!(
            out,
            "<div data-op-layer=\"{}\" style=\"{style}\">{}</div>",
            html_escape(&node.id),
            fragment.svg
        );
        return Some(());
    }
    let rect = bounds(node);
    let mut style = layout(rect, parent);
    if node.rotation != 0.0 || node.flip_x || node.flip_y {
        let _ = write!(
            style,
            ";transform:rotate({}rad) scale({},{})",
            node.rotation,
            if node.flip_x { -1 } else { 1 },
            if node.flip_y { -1 } else { 1 }
        );
    }
    if node.composite_opacity != 1.0 {
        let _ = write!(style, ";opacity:{}", node.composite_opacity.clamp(0.0, 1.0));
    }
    if node.kind == NodeKind::Text {
        text_style(&mut style, node);
    } else {
        box_style(&mut style, node);
    }
    let _ = write!(
        out,
        "<div data-op-layer=\"{}\" style=\"{}\">",
        html_escape(&node.id),
        html_escape(&style)
    );
    if node.kind == NodeKind::Text {
        emit_text(out, node)?;
    }
    // Scene siblings are stored topmost first, while CSS paints the last
    // positioned sibling on top.
    for child in node.children.iter().rev() {
        emit(out, child, Some(rect), vector)?;
    }
    out.push_str("</div>");
    Some(())
}

fn box_style(style: &mut String, node: &SceneNode) {
    if let Some(color) = node.fill {
        let _ = write!(style, ";background-color:{}", css_color(color));
    }
    if node.kind == NodeKind::Ellipse {
        style.push_str(";border-radius:50%");
    } else if let Some(radii) = node.corner_radii {
        let [tl, tr, br, bl] = radii;
        let _ = write!(style, ";border-radius:{tl}px {tr}px {br}px {bl}px");
    } else if node.corner_radius > 0.0 {
        let _ = write!(style, ";border-radius:{}px", node.corner_radius);
    }
    if node.clip_content {
        style.push_str(";overflow:hidden");
    }
    let mut shadows = Vec::new();
    if let Some(stroke) = node.stroke.filter(|stroke| stroke.width > 0.0) {
        let color = css_color(stroke.color);
        let in_width = match stroke.align {
            SceneStrokeAlign::Inside => stroke.width,
            SceneStrokeAlign::Center => stroke.width * 0.5,
            SceneStrokeAlign::Outside => 0.0,
        };
        if in_width > 0.0 {
            shadows.push(format!("inset 0 0 0 {in_width}px {color}"));
        }
        let out_width = stroke.width - in_width;
        if out_width > 0.0 {
            shadows.push(format!("0 0 0 {out_width}px {color}"));
        }
    }
    for effect in &node.effects {
        if let Effect::DropShadow(shadow) = effect {
            shadows.push(format!(
                "{}{}px {}px {}px {}",
                if shadow.inner { "inset " } else { "" },
                shadow.offset_x,
                shadow.offset_y,
                shadow.blur,
                css_color(shadow.color)
            ));
        }
    }
    if !shadows.is_empty() {
        let _ = write!(style, ";box-shadow:{}", shadows.join(","));
    }
}

fn text_style(style: &mut String, node: &SceneNode) {
    let color = css_color(node.fill.unwrap_or(Color::rgb_u8(20, 20, 20)));
    let font = font_stack(&node.font_family);
    let font_size = if node.font_size > 0.0 {
        node.font_size
    } else {
        13.0
    };
    let weight = if node.font_weight > 0 {
        node.font_weight
    } else {
        400
    };
    let align = match node.text_align {
        SceneTextAlign::Left => "left",
        SceneTextAlign::Center => "center",
        SceneTextAlign::Right => "right",
        SceneTextAlign::Justify => "justify",
    };
    let line_height = if node.line_height > 0.0 {
        node.line_height
    } else {
        1.2
    };
    let _ = write!(
        style,
        ";color:{color};font-family:{font};font-size:{font_size}px;font-weight:{weight};font-style:{};line-height:{line_height};letter-spacing:{}px;text-align:{align};white-space:{}",
        if node.italic { "italic" } else { "normal" }, node.letter_spacing,
        if node.text_wrap { "pre-wrap" } else { "pre" }
    );
    let align = match node.text_vertical_align {
        SceneTextVerticalAlign::Top => "start",
        SceneTextVerticalAlign::Middle => "center",
        SceneTextVerticalAlign::Bottom => "end",
    };
    if align != "start" {
        let _ = write!(style, ";display:grid;align-content:{align}");
    }
    if node.text_runs.is_empty() {
        decoration(style, node.underline, node.strikethrough);
    }
}

fn emit_text(out: &mut String, node: &SceneNode) -> Option<()> {
    let text = node.text.as_deref()?;
    // Grid vertical alignment needs a single item even for styled runs.
    out.push_str("<span>");
    let mut end = 0;
    for run in &node.text_runs {
        out.push_str(&html_escape(text.get(end..run.start)?));
        let mut style = format!(
            "font-style:{}",
            if run.italic { "italic" } else { "normal" }
        );
        if run.font_size > 0.0 {
            let _ = write!(style, ";font-size:{}px", run.font_size);
        }
        if run.font_weight > 0 {
            let _ = write!(style, ";font-weight:{}", run.font_weight);
        }
        if let Some(color) = run.fill {
            let _ = write!(style, ";color:{}", css_color(color));
        }
        decoration(&mut style, run.underline, run.strikethrough);
        let _ = write!(
            out,
            "<span style=\"{style}\">{}</span>",
            html_escape(text.get(run.start..run.end)?)
        );
        end = run.end;
    }
    out.push_str(&html_escape(text.get(end..)?));
    out.push_str("</span>");
    Some(())
}

fn decoration(style: &mut String, underline: bool, strike: bool) {
    match (underline, strike) {
        (true, true) => style.push_str(";text-decoration:underline line-through"),
        (true, false) => style.push_str(";text-decoration:underline"),
        (false, true) => style.push_str(";text-decoration:line-through"),
        (false, false) => {}
    }
}

fn css_color(color: Color) -> String {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "rgba({},{},{},{})",
        byte(color.r),
        byte(color.g),
        byte(color.b),
        fmt_num(color.a.clamp(0.0, 1.0).into())
    )
}

fn font_stack(value: &str) -> String {
    let mut fonts = String::new();
    for family in value
        .split(',')
        .map(|s| s.trim().trim_matches(['\'', '"']))
        .filter(|s| !s.is_empty())
    {
        if matches!(
            family,
            "sans-serif" | "serif" | "system-ui" | "monospace" | "cursive" | "fantasy"
        ) {
            fonts.push_str(family);
        } else {
            fonts.push('\'');
            for ch in family.chars() {
                if matches!(ch, '\'' | '\\') || ch.is_control() {
                    let _ = write!(fonts, "\\{:x} ", u32::from(ch));
                } else {
                    fonts.push(ch);
                }
            }
            fonts.push('\'');
        }
        fonts.push(',');
    }
    fonts.push_str("system-ui,sans-serif");
    fonts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(id: &str, kind: NodeKind, rect: Rect) -> SceneNode {
        let mut node = SceneNode::leaf(id, kind);
        node.bounds = rect;
        node
    }

    #[test]
    fn selection_html_keeps_real_order_layout_and_styles_without_document_markup() {
        let mut frame = leaf(
            "selected",
            NodeKind::Frame,
            Rect::xywh(120.0, 52.0, 291.0, 230.0),
        );
        frame.clip_content = true;
        let mut rect = leaf("box", NodeKind::Rect, Rect::xywh(130.0, 64.0, 100.0, 80.0));
        rect.fill = Some(Color::rgb_u8(10, 20, 30));
        rect.corner_radii = Some([6.0, 4.0, 3.0, 2.0]);
        let mut caption = leaf(
            "caption",
            NodeKind::Text,
            Rect::xywh(141.0, 70.0, 98.0, 28.0),
        );
        caption.font_family = "Arial, sans-serif".into();
        caption.font_size = 14.0;
        caption.font_weight = 600;
        caption.text = Some("Literal <x> & style".into());
        let mut hidden = SceneNode::leaf("do-not-copy", NodeKind::Other("image".into()));
        hidden.hidden = true;
        hidden.image_src = Some("https://example.invalid/no-fetch.png".into());
        frame.children = vec![caption, rect, hidden];

        let html = Html
            .generate_clipboard_layer(&frame, |_| panic!("not a vector"))
            .unwrap();
        assert!(html.starts_with("<!DOCTYPE html>"));
        assert!(
            html.contains("default-src 'none'") && html.contains("position:relative;width:291px")
        );
        assert!(html.contains("left:10px;top:12px;width:100px;height:80px"));
        assert!(html.contains("background-color:rgba(10,20,30,1)"));
        assert!(html.contains("border-radius:6px 4px 3px 2px") && html.contains("overflow:hidden"));
        assert!(html.contains("font-size:14px;font-weight:600"));
        assert!(html.contains("Literal &lt;x&gt; &amp; style"));
        assert!(
            html.find("data-op-layer=\"box\"").unwrap()
                < html.find("data-op-layer=\"caption\"").unwrap()
        );
        assert!(
            !html.contains("do-not-copy")
                && !html.contains("example.invalid")
                && !html.contains("<script")
        );
        frame.children[2].hidden = false;
        assert!(!Html::supports_clipboard_layer(&frame));
        assert!(Html
            .generate_clipboard_layer(&frame, |_| panic!("not a vector"))
            .is_none());
    }
}
