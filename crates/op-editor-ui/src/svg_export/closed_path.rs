//! Preserve closed-path alignment in SVG without flattening its stem.

use std::fmt::Write as _;

use super::{append_stroke_pattern, color_to_rgb, fill_attrs, svg_id, xml_escape};
use crate::closed_path_stroke::{paint_padding, AlignedPathStroke};
use crate::layout_scene::{SceneNode, SceneStroke};
use crate::Rect;

pub(super) fn emit(
    out: &mut String,
    node: &SceneNode,
    stroke: SceneStroke,
    d: &str,
    fill_transform: &str,
    rect: Rect,
) -> bool {
    let Some(plan) = AlignedPathStroke::new(node, stroke, d, rect.size) else {
        return false;
    };
    let Some(fitted) = op_editor_core::svg_fit_path_data(d, rect.size.to_array()) else {
        return false;
    };
    let d = xml_escape(d);
    let fitted = xml_escape(&fitted);
    let id = svg_id(&node.id);
    let rule = if node.even_odd_fill {
        "evenodd"
    } else {
        "nonzero"
    };
    let color = color_to_rgb(stroke.color);
    let _ = write!(
        out,
        r#"<g id="{}"><path d="{d}"{fill_transform} fill-rule="{rule}"{}/><g transform="translate({} {})">"#,
        xml_escape(&node.id),
        fill_attrs(node),
        rect.origin.x,
        rect.origin.y,
    );
    let attr = if plan.outside {
        let pad = paint_padding(plan.width, plan.stem.join);
        let (w, h) = (rect.size.x + 2.0 * pad, rect.size.y + 2.0 * pad);
        let _ = write!(
            out,
            r#"<defs><mask id="stroke-out-{id}" maskUnits="userSpaceOnUse" maskContentUnits="userSpaceOnUse" x="{}" y="{}" width="{w}" height="{h}" style="mask-type:luminance"><rect x="{}" y="{}" width="{w}" height="{h}" fill="white"/><path d="{fitted}" fill="black" fill-rule="{rule}"/></mask></defs>"#,
            -pad, -pad, -pad, -pad,
        );
        format!(r#"mask="url(#stroke-out-{id})""#)
    } else {
        let _ = write!(
            out,
            r#"<defs><clipPath id="stroke-in-{id}" clipPathUnits="userSpaceOnUse"><path d="{fitted}" clip-rule="{rule}"/></clipPath></defs>"#,
        );
        format!(r#"clip-path="url(#stroke-in-{id})""#)
    };
    let opacity = stroke.color.a;
    let _ = write!(
        out,
        r#"<g {attr} opacity="{opacity}"><path d="{fitted}" fill="none" stroke="{color}" stroke-width="{}""#,
        plan.width * 2.0,
    );
    append_stroke_pattern(out, &plan.stem, 1.0);
    out.push_str("/>");
    if let Some(caps) = &plan.caps {
        let _ = write!(out, r#"<path d="{}" fill="{color}"/>"#, xml_escape(&caps.d));
    }
    out.push_str("</g></g></g>");
    true
}
