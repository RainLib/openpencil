//! Static HTML for a single, already-resolved selection. Unlike document or
//! prototype codegen this target never emits scripts, URLs, or design tokens.

use std::fmt::Write as _;

use jian_scene::layout_scene::{
    Effect, NodeKind, SceneFillLayer, SceneFillType, SceneNode, SceneStrokeAlign, SceneTextAlign,
    SceneTextVerticalAlign,
};
use jian_widgets::{Color, ImageBlendMode, Rect};

use super::{Html, DOCUMENT_HEAD};
use crate::codegen_tailwind::clipboard::UtilitySheet;
use crate::{fmt_num, html_escape, ReactTailwind};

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
        generate(node, vector, Styling::Inline)
    }
}

impl ReactTailwind {
    /// Static HTML, not React. Produces real utility classes with embedded
    /// rules for this selection, so a saved copy can be opened offline.
    pub fn generate_clipboard_layer(
        &self,
        node: &SceneNode,
        vector: impl Fn(&SceneNode) -> Option<ClipboardVector>,
    ) -> Option<String> {
        generate(node, vector, Styling::Tailwind(UtilitySheet::default()))
    }
}

#[derive(Default)]
struct Declarations(Vec<(&'static str, String)>);

impl Declarations {
    fn set(&mut self, name: &'static str, value: impl Into<String>) {
        self.0.push((name, value.into()));
    }
}

enum Styling {
    Inline,
    Tailwind(UtilitySheet),
}

impl Styling {
    fn attribute(&mut self, out: &mut String, styles: Declarations) -> Option<()> {
        match self {
            Self::Inline => {
                let mut css = String::new();
                for (index, (property, value)) in styles.0.into_iter().enumerate() {
                    if index != 0 {
                        css.push(';');
                    }
                    let _ = write!(css, "{property}:{value}");
                }
                let _ = write!(out, " style=\"{}\"", html_escape(&css));
                Some(())
            }
            Self::Tailwind(sheet) => sheet.write_attribute(out, &styles.0),
        }
    }
}

fn generate(
    node: &SceneNode,
    vector: impl Fn(&SceneNode) -> Option<ClipboardVector>,
    mut styling: Styling,
) -> Option<String> {
    if !Html::supports_clipboard_layer(node) {
        return None;
    }
    let mut body = String::new();
    emit(&mut body, node, None, &vector, &mut styling)?;
    let mut out = String::from(DOCUMENT_HEAD);
    out.push_str(
        "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'\">\n\
         <style>*,::before,::after{box-sizing:border-box}body{margin:0;min-height:100vh;display:grid;place-items:center}svg{display:block}</style>\n",
    );
    if let Styling::Tailwind(sheet) = styling {
        sheet.write_stylesheet(&mut out);
    }
    out.push_str("</head><body>\n");
    out.push_str(&body);
    out.push_str("\n</body></html>\n");
    Some(out)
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

fn layout(rect: Rect, parent: Option<Rect>) -> Declarations {
    let mut styles = Declarations::default();
    if let Some(parent) = parent {
        let px = |value: f32| format!("{}px", fmt_num(value.into()));
        styles.set("position", "absolute");
        styles.set("left", px(rect.origin.x - parent.origin.x));
        styles.set("top", px(rect.origin.y - parent.origin.y));
        styles.set("width", px(rect.size.x));
        styles.set("height", px(rect.size.y));
    } else {
        styles.set("position", "relative");
        styles.set("width", format!("{}px", rect.size.x));
        styles.set("height", format!("{}px", rect.size.y));
    }
    styles
}

fn emit(
    out: &mut String,
    node: &SceneNode,
    parent: Option<Rect>,
    vector: &impl Fn(&SceneNode) -> Option<ClipboardVector>,
    styling: &mut Styling,
) -> Option<()> {
    if node.hidden {
        return Some(());
    }
    if node.kind == NodeKind::Path {
        let fragment = vector(node)?;
        let _ = write!(out, "<div data-op-layer=\"{}\"", html_escape(&node.id));
        styling.attribute(out, layout(fragment.bounds, parent))?;
        let _ = write!(out, ">{}</div>", fragment.svg);
        return Some(());
    }
    let rect = bounds(node);
    let mut style = layout(rect, parent);
    if node.rotation != 0.0 || node.flip_x || node.flip_y {
        style.set(
            "transform",
            format!(
                "rotate({}rad) scale({},{})",
                node.rotation,
                if node.flip_x { -1 } else { 1 },
                if node.flip_y { -1 } else { 1 }
            ),
        );
    }
    if node.composite_opacity != 1.0 {
        style.set(
            "opacity",
            node.composite_opacity.clamp(0.0, 1.0).to_string(),
        );
    }
    if node.kind == NodeKind::Text {
        text_style(&mut style, node);
    } else {
        box_style(&mut style, node);
    }
    let _ = write!(out, "<div data-op-layer=\"{}\"", html_escape(&node.id));
    styling.attribute(out, style)?;
    out.push('>');
    if node.kind == NodeKind::Text {
        emit_text(out, node, styling)?;
    }
    // Scene siblings are stored topmost first, while CSS paints the last
    // positioned sibling on top.
    for child in node.children.iter().rev() {
        emit(out, child, Some(rect), vector, styling)?;
    }
    out.push_str("</div>");
    Some(())
}

fn box_style(style: &mut Declarations, node: &SceneNode) {
    if let Some(color) = node.fill {
        style.set("background-color", css_color(color));
    }
    if node.kind == NodeKind::Ellipse {
        style.set("border-radius", "50%");
    } else if let Some(radii) = node.corner_radii {
        let [tl, tr, br, bl] = radii;
        style.set("border-radius", format!("{tl}px {tr}px {br}px {bl}px"));
    } else if node.corner_radius > 0.0 {
        style.set("border-radius", format!("{}px", node.corner_radius));
    }
    if node.clip_content {
        style.set("overflow", "hidden");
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
        style.set("box-shadow", shadows.join(","));
    }
}

fn text_style(style: &mut Declarations, node: &SceneNode) {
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
    style.set("color", color);
    style.set("font-family", font);
    style.set("font-size", format!("{font_size}px"));
    style.set("font-weight", weight.to_string());
    style.set("font-style", if node.italic { "italic" } else { "normal" });
    style.set("line-height", line_height.to_string());
    style.set("letter-spacing", format!("{}px", node.letter_spacing));
    style.set("text-align", align);
    style.set(
        "white-space",
        if node.text_wrap { "pre-wrap" } else { "pre" },
    );
    let align = match node.text_vertical_align {
        SceneTextVerticalAlign::Top => "start",
        SceneTextVerticalAlign::Middle => "center",
        SceneTextVerticalAlign::Bottom => "end",
    };
    if align != "start" {
        style.set("display", "grid");
        style.set("align-content", align);
    }
    if node.text_runs.is_empty() {
        decoration(style, node.underline, node.strikethrough);
    }
}

fn emit_text(out: &mut String, node: &SceneNode, styling: &mut Styling) -> Option<()> {
    let text = node.text.as_deref()?;
    // Grid vertical alignment needs a single item even for styled runs.
    out.push_str("<span>");
    let mut end = 0;
    for run in &node.text_runs {
        out.push_str(&html_escape(text.get(end..run.start)?));
        let mut style = Declarations::default();
        style.set("font-style", if run.italic { "italic" } else { "normal" });
        if run.font_size > 0.0 {
            style.set("font-size", format!("{}px", run.font_size));
        }
        if run.font_weight > 0 {
            style.set("font-weight", run.font_weight.to_string());
        }
        if let Some(color) = run.fill {
            style.set("color", css_color(color));
        }
        decoration(&mut style, run.underline, run.strikethrough);
        out.push_str("<span");
        styling.attribute(out, style)?;
        let _ = write!(
            out,
            ">{}</span>",
            html_escape(text.get(run.start..run.end)?)
        );
        end = run.end;
    }
    out.push_str(&html_escape(text.get(end..)?));
    out.push_str("</span>");
    Some(())
}

fn decoration(style: &mut Declarations, underline: bool, strike: bool) {
    match (underline, strike) {
        (true, true) => style.set("text-decoration", "underline line-through"),
        (true, false) => style.set("text-decoration", "underline"),
        (false, true) => style.set("text-decoration", "line-through"),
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

        let tailwind = ReactTailwind
            .generate_clipboard_layer(&frame, |_| panic!("not a vector"))
            .unwrap();
        assert!(tailwind.contains("box-border relative w-[291px] h-[230px] overflow-hidden"));
        assert!(tailwind.contains("left-[10px] top-[12px] w-[100px] h-[80px]"));
        assert!(tailwind.contains("bg-[rgba(10,20,30,1)] rounded-[6px_4px_3px_2px]"));
        assert!(tailwind.contains("text-[14px] font-semibold"));
        assert!(tailwind.contains("font-[family-name:Arial,sans-serif,system-ui,sans-serif]"));
        assert!(tailwind.contains(r".w-\[291px\]{width:291px}"));
        assert!(tailwind.contains(".font-semibold{font-weight:600}"));
        assert!(tailwind.contains("Literal &lt;x&gt; &amp; style"));
        assert!(
            tailwind.find("data-op-layer=\"box\"").unwrap()
                < tailwind.find("data-op-layer=\"caption\"").unwrap()
        );
        for denied in [
            " style=",
            "do-not-copy",
            "example.invalid",
            "<script",
            "<link",
        ] {
            assert!(!tailwind.contains(denied));
        }

        frame.children[2].hidden = false;
        assert!(!Html::supports_clipboard_layer(&frame));
        assert!(Html
            .generate_clipboard_layer(&frame, |_| panic!("not a vector"))
            .is_none());
        assert!(ReactTailwind
            .generate_clipboard_layer(&frame, |_| panic!("not a vector"))
            .is_none());
    }

    #[test]
    fn utility_font_family_is_local_and_cannot_open_a_resource() {
        let mut text = leaf("caption", NodeKind::Text, Rect::xywh(0., 0., 100., 50.));
        text.text = Some("plain <text> & no link".into());
        text.font_family = "Example Sans, Unusual <name> [local], Local_Font".into();
        let html = ReactTailwind
            .generate_clipboard_layer(&text, |_| panic!("not a vector"))
            .unwrap();
        assert!(html.contains(r"font-[family-name:Example_Sans,Local\_Font,system-ui,sans-serif]"));
        assert!(html.contains("font-family:Example Sans,Local_Font,system-ui,sans-serif"));
        assert!(!html.contains("Unusual"));
        assert!(html.contains("plain &lt;text&gt; &amp; no link"));
    }
}
