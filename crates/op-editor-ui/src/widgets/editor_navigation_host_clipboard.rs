//! Capture Paste here geometry from the same resolved scene the user copied.

use super::NavigationHost;
use crate::layout_scene::{LayoutScene, NodeKind, SceneNode};
use crate::scene_bounds::{node_transform, BoundsAcc};
use crate::{Point2D, Rect};
use jian_ops_schema::node::PenNode;
use op_editor_core::{DocRect, EditorState, NodeId, PenNodeExt};

pub fn copy_document_selection(host: &mut (impl NavigationHost + ?Sized)) -> bool {
    if host.navigation_state().selection.is_empty() {
        return false;
    }
    let (state, scene) = host.navigation_scene();
    copy_in_scene(state, scene)
}

pub fn copy_context_layer(host: &mut (impl NavigationHost + ?Sized), id: &NodeId) -> bool {
    super::super::layer_context_flow::can_copy_layer(host.navigation_state(), id)
        && copy_document_selection(host)
}

fn copy_in_scene(state: &mut EditorState, scene: &LayoutScene) -> bool {
    let roots = scene.active_page().map(|page| page.children.as_slice());
    state.copy_selected_with_canvas_bounds(|authored| {
        let node = roots?.iter().find(|node| node.id == authored.id_str())?;
        let bounds = match (authored, &node.kind) {
            // Text uses its typographic layout box, not the glyph pixels.
            // Frames use their own box and carry the subtree separately.
            (PenNode::Text(_), NodeKind::Text) | (PenNode::Frame(_), NodeKind::Frame) => {
                node.bounds
            }
            (PenNode::Rectangle(_), NodeKind::Rect) => rotated_layout_box(node)?,
            _ => return None,
        };
        Some(DocRect {
            x: bounds.origin.x.into(),
            y: bounds.origin.y.into(),
            w: bounds.size.x.into(),
            h: bounds.size.y.into(),
        })
    })
}

fn rotated_layout_box(node: &SceneNode) -> Option<Rect> {
    let rect = node.bounds;
    if !(rect.size.x > 0.0 && rect.size.y > 0.0 && node.rotation.is_finite()) {
        return None;
    }
    let xform = node_transform(node);
    let tip = rect.origin + rect.size;
    let mut bounds = BoundsAcc::new();
    for corner in [
        rect.origin,
        Point2D::new(tip.x, rect.origin.y),
        Point2D::new(rect.origin.x, tip.y),
        tip,
    ] {
        let p = xform.transform_point2(corner);
        if !p.is_finite() {
            return None;
        }
        bounds.add(p.x, p.y, p.x, p.y);
    }
    bounds.into_rect()
}
