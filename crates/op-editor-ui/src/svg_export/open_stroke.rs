//! Write the same document-unit cap contour used by the live painter.

use super::{color_to_rgb, xml_escape, CanvasStrokeGeometry};
use crate::layout_scene::SceneNode;
use std::fmt::Write as _;

pub(super) fn emit(out: &mut String, node: &SceneNode, paths: &CanvasStrokeGeometry) -> bool {
    let Some(outline) = paths.open_segment(node) else {
        return false;
    };
    let Some(stroke) = node.stroke else {
        return false;
    };
    let start = node.bounds.origin + outline.start;
    let _ = write!(
        out,
        r#"<path id="{}" d="{}" transform="translate({} {})" fill="{}" fill-opacity="{}"/>"#,
        xml_escape(&node.id),
        outline.path,
        start.x,
        start.y,
        color_to_rgb(stroke.color),
        stroke.color.a,
    );
    true
}
