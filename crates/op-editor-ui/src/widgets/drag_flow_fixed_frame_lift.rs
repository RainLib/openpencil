//! Keep a resolved, fixed-size frame when an ordinary free drag lifts it
//! out of an equally fixed parent. Flex, effects, transforms and unknown
//! sizing still use the normal scene rebuild and reflow transition.

use super::{auto_layout_direction, plan_drag_commit_indexed, CanvasDropIndex, DragDropTarget};
use crate::layout_scene::{LayoutScene, SceneNode};
use crate::{ImageBlendMode, Rect};
use jian_ops_schema::node::PenNode;
use op_editor_core::{EditorState, NodeId, PenNodeExt};

/// The original stacking position of the settled, still-fixed parent.
pub struct FixedFrameLift {
    pub parent_id: NodeId,
    pub child_slot: usize,
    pub parent_bounds: Rect,
}

pub fn try_lift_fixed_frame_to_root(
    state: &mut EditorState,
    scene: &mut LayoutScene,
    index: &mut CanvasDropIndex,
    travel: (f64, f64),
) -> Option<FixedFrameLift> {
    let parent_id = index.current_parent().cloned()?;
    let plan = plan_drag_commit_indexed(scene, index, travel.0, travel.1)?;
    let indicator = match plan.target {
        Some(DragDropTarget::PageRoot { index: 0 }) => None,
        Some(DragDropTarget::Container {
            parent_id: target, ..
        }) if target != parent_id => plan.indicator,
        _ => return None,
    };
    let id = state.selection.anchor.clone();
    let page = scene.pages.get_mut(scene.active_page_index)?;
    let parent_slot = page
        .children
        .iter()
        .position(|n| n.id == parent_id.as_str())?;
    let parent = &page.children[parent_slot];
    let child_slot = parent.children.iter().position(|n| n.id == id.as_str())?;
    let child = &parent.children[child_slot];
    let authored_parent = state
        .active_children()
        .iter()
        .find(|n| n.id_str() == parent_id.as_str())?;
    let Some(authored_child @ PenNode::Frame(frame)) = authored_parent
        .children()
        .and_then(|nodes| nodes.iter().find(|n| n.id_str() == id.as_str()))
    else {
        return None;
    };
    if !fixed_and_plain(authored_parent, parent)
        || !fixed_and_plain(authored_child, child)
        || child.bounds != plan.dropped_bounds
    {
        return None;
    }
    let root_clip = frame.container.clip_content.unwrap_or(true);
    let parent_bounds = parent.bounds;
    let Rect { origin, size } = plan.dropped_bounds;
    if !state.move_node_to_drop_target(
        &id,
        DragDropTarget::PageRoot { index: 0 },
        f64::from(origin.x),
        f64::from(origin.y),
        f64::from(size.x),
        f64::from(size.y),
    ) {
        return None;
    }
    // No other node participates in reflow. Both the old parenting and
    // the destination use these resolved absolute coordinates already.
    let mut moving = page.children[parent_slot].children.remove(child_slot);
    moving.clip_content = root_clip;
    page.children.insert(0, moving);
    index.record_fixed_frame_lift();
    state.editor_ui.canvas_drop_indicator = indicator;
    Some(FixedFrameLift {
        parent_id,
        child_slot,
        parent_bounds,
    })
}

fn fixed_and_plain(authored: &PenNode, scene: &SceneNode) -> bool {
    let size = scene.bounds.size;
    matches!(authored, PenNode::Frame(_))
        && auto_layout_direction(authored).is_none()
        && authored
            .width_px()
            .is_some_and(|w| w.round() == f64::from(size.x))
        && authored
            .height_px()
            .is_some_and(|h| h.round() == f64::from(size.y))
        && size.min_element() > 0.0
        && scene.rotation == 0.0
        && !scene.flip_x
        && !scene.flip_y
        && !scene.is_mask
        && scene.mask_type.is_none()
        && scene.stroke.is_none()
        && scene.effects.is_empty()
        && scene.effect_stack.is_empty()
        && scene.shader.is_none()
        && !scene.uses_shader_textures
        && !scene.needs_shader_backdrop
        && scene.blend_mode == ImageBlendMode::Normal
        && scene.composite_opacity == 1.0
        && scene.corner_radius == 0.0
        && scene.corner_radii.is_none()
        && scene.widget.is_none()
}
