//! Shared Move and resize snapping. Guides never change the pointer anchor.

use crate::layout_scene::{LayoutScene, SceneNode};
use crate::util::resize_bounds;
use crate::widgets::SelectionHandle;
use crate::Rect;
use jian_ops_schema::node::PenNode;
use op_editor_core::align_guides::{align_moving_lines, axis_lines, Aabb, AlignmentGuide};
use op_editor_core::drag_mutators::ResizeAxes;
use op_editor_core::{DocRect, EditorState, NodeId, PenNodeExt};
use std::collections::HashMap;

const MAX_GUIDE_ROOTS: usize = 1_000;
// Pen's measured window passes 4.75 CSS px but not 5 at 100%.
// Keep the window screen-relative, with a subpixel allowance for the
// f32 conversion of pointer coordinates and resolved layout geometry.
const GUIDE_RADIUS: f64 = 5.0 - 0.0001;

/// Geometry captured once before a gesture writes any node positions.
#[derive(Debug)]
pub struct CanvasSnap {
    target: NodeId,
    origin: (f64, f64),
    fixed_size: (Option<f64>, Option<f64>),
    rect: Aabb,
    others: Vec<Aabb>,
}

fn eligible(node: &PenNode) -> bool {
    let base = node.base();
    base.locked != Some(true)
        && base.visible != Some(false)
        && base.enabled.is_none()
        && base.pin != Some(true)
        && base.mask_type.is_none()
        && base.rotation.unwrap_or(0.0).rem_euclid(360.0) == 0.0
        && base.flip_x != Some(true)
        && base.flip_y != Some(true)
}

fn scene_box(node: &SceneNode) -> Option<Aabb> {
    let r = node.bounds;
    (!node.hidden
        && node.opacity > 0.0
        && node.composite_opacity > 0.0
        && r.origin.is_finite()
        && r.size.is_finite()
        && r.size.x > 0.0
        && r.size.y > 0.0)
        .then_some((
            r.origin.x.into(),
            r.origin.y.into(),
            r.size.x.into(),
            r.size.y.into(),
        ))
}

fn precise_origin(node: &PenNode, mut rect: Aabb) -> Aabb {
    // Keep the resolved placement, but don't throw away authored f64
    // precision where the scene origin is the same numeric coordinate.
    if let Some(x) = node.base().x.filter(|x| *x as f32 == rect.0 as f32) {
        rect.0 = x;
    }
    if let Some(y) = node.base().y.filter(|y| *y as f32 == rect.1 as f32) {
        rect.1 = y;
    }
    rect
}

impl CanvasSnap {
    pub fn capture(state: &EditorState, scene: &LayoutScene) -> Option<Self> {
        if state.selection_count() != 1 || !state.editor_ui.professional_canvas_visible() {
            return None;
        }
        let target = state.selection.anchor.clone();
        let roots = state.active_children();
        let moving = roots.iter().find(|root| root.id_str() == target.as_str())?;
        if !eligible(moving) {
            return None;
        }
        let scene = scene.active_page()?;
        let rect = precise_origin(moving, scene_box(scene.find(target.as_str())?)?);
        let others =
            if state.editor_ui.agent_settings.snap_to_objects && roots.len() <= MAX_GUIDE_ROOTS {
                let boxes: HashMap<_, _> = scene
                    .children
                    .iter()
                    .filter_map(|node| scene_box(node).map(|b| (node.id.as_str(), b)))
                    .collect();
                roots
                    .iter()
                    .filter(|node| node.id_str() != target.as_str() && eligible(node))
                    .filter_map(|node| {
                        boxes
                            .get(node.id_str())
                            .map(|rect| precise_origin(node, *rect))
                    })
                    .collect()
            } else {
                Vec::new()
            };
        let origin = (
            moving.base().x.unwrap_or(0.0),
            moving.base().y.unwrap_or(0.0),
        );
        if !origin.0.is_finite() || !origin.1.is_finite() {
            return None;
        }
        Some(Self {
            target,
            origin,
            rect,
            others,
            fixed_size: (moving.width_px(), moving.height_px()),
        })
    }

    fn for_selection(&self, state: &EditorState) -> bool {
        state.selection_count() == 1 && state.selection.anchor == self.target
    }
}

/// Snap the raw Scale handle point before calculating the uniform
/// factor. As with Move, the next pointer sample starts from press
/// geometry, not from where the previous guide placed the handle.
pub(super) fn scale_delta(
    state: &EditorState,
    snap: Option<&CanvasSnap>,
    bounds: DocRect,
    handle: SelectionHandle,
    delta: (f64, f64),
    guides: &mut Vec<AlignmentGuide>,
) -> (f64, f64) {
    let config = &state.editor_ui.agent_settings;
    let snap = snap.filter(|snap| snap.for_selection(state) && config.snap_to_objects);
    let limit = GUIDE_RADIUS / f64::from(state.viewport.zoom.max(0.0001));
    let correct = |travel: f64, origin: f64, local_edge: f64, vertical: bool| {
        let mut local = local_edge + travel;
        let guide = snap.and_then(|snap| {
            let (correction, guide) =
                align_moving_lines(&[origin + local], snap.rect, &snap.others, vertical, limit)?;
            local += correction;
            Some(guide)
        });
        if config.snap_to_pixel_grid {
            local = local.round();
        }
        (local - local_edge, guide)
    };
    let mut result = delta;
    if handle.resizes_width() {
        let edge = if handle.moves_left_edge() {
            0.0
        } else {
            bounds.w
        };
        let (value, guide) = correct(delta.0, bounds.x, edge, true);
        result.0 = value;
        guides.extend(guide);
    }
    if handle.resizes_height() {
        let edge = if handle.moves_top_edge() {
            0.0
        } else {
            bounds.h
        };
        let (value, guide) = correct(delta.1, bounds.y, edge, false);
        result.1 = value;
        guides.extend(guide);
    }
    result
}

/// Convert raw total pointer travel to a live delta from the last
/// authored location. A correction never feeds back into pointer travel.
pub fn move_delta(
    state: &mut EditorState,
    snap: Option<&CanvasSnap>,
    travel: (f64, f64),
    fallback: (f64, f64),
) -> (f64, f64) {
    state.editor_ui.active_guides.clear();
    let Some(snap) = snap.filter(|basis| basis.for_selection(state)) else {
        return fallback;
    };
    // This snapshot was captured in page-root coordinates. Once a free
    // frame accepts the node, its authored x/y are parent-relative.
    let Some(node) = state
        .active_children()
        .iter()
        .find(|node| node.id_str() == snap.target.as_str() && eligible(node))
    else {
        return fallback;
    };
    let current = (node.base().x.unwrap_or(0.0), node.base().y.unwrap_or(0.0));
    let config = &state.editor_ui.agent_settings;
    let limit = GUIDE_RADIUS / f64::from(state.viewport.zoom.max(0.0001));
    let mut next = [snap.origin.0 + travel.0, snap.origin.1 + travel.1];
    if config.snap_to_pixel_grid {
        next = next.map(f64::round);
    }
    let moving = (
        snap.rect.0 + next[0] - snap.origin.0,
        snap.rect.1 + next[1] - snap.origin.1,
        snap.rect.2,
        snap.rect.3,
    );
    for (axis, coordinate) in next.iter_mut().enumerate() {
        let (start, extent) = if axis == 0 {
            (moving.0, moving.2)
        } else {
            (moving.1, moving.3)
        };
        if let Some((delta, guide)) = config
            .snap_to_objects
            .then(|| {
                align_moving_lines(
                    &axis_lines(start, extent),
                    moving,
                    &snap.others,
                    axis == 0,
                    limit,
                )
            })
            .flatten()
        {
            // With both settings on, Pen tests the rounded geometry and
            // moves toward the guide only by whole document pixels.
            *coordinate += if config.snap_to_pixel_grid {
                delta.trunc()
            } else {
                delta
            };
            state.editor_ui.active_guides.push(guide);
        }
    }
    (next[0] - current.0, next[1] - current.1)
}

/// Apply only the axes the active handle moves, leaving normal Fill/Hug
/// reflow, document writes and history to the existing resize mutator.
pub fn resize(
    state: &mut EditorState,
    snap: Option<&CanvasSnap>,
    mut start: Rect,
    handle: SelectionHandle,
    travel: (f32, f32),
    origin: (Option<f64>, Option<f64>),
) -> Rect {
    let axes = handle.resize_axes();
    let node = state.selected_node().filter(|node| eligible(node));
    let snap = snap.filter(|basis| basis.for_selection(state) && node.is_some());
    if let Some(snap) = snap {
        // Numeric Rectangle sizes may have been quantized by layout.
        // Start from their authored size for the measured free resize.
        if matches!(node, Some(PenNode::Rectangle(_))) {
            if let Some(w) = snap.fixed_size.0.filter(|w| {
                *w > 0.0 && w.is_finite() && matches!(axes, ResizeAxes::Width | ResizeAxes::Both)
            }) {
                start.size.x = w as f32;
            }
            if let Some(h) = snap.fixed_size.1.filter(|h| {
                *h > 0.0 && h.is_finite() && matches!(axes, ResizeAxes::Height | ResizeAxes::Both)
            }) {
                start.size.y = h as f32;
            }
        }
    }
    let mut bounds = resize_bounds(start, handle, travel.0, travel.1);
    state.editor_ui.active_guides.clear();
    if let Some(snap) = snap {
        let prefs = &state.editor_ui.agent_settings;
        let limit = GUIDE_RADIUS / f64::from(state.viewport.zoom.max(0.0001));
        for (axis, active, from_near) in [
            (
                0,
                matches!(axes, ResizeAxes::Width | ResizeAxes::Both),
                handle.moves_left_edge(),
            ),
            (
                1,
                matches!(axes, ResizeAxes::Height | ResizeAxes::Both),
                handle.moves_top_edge(),
            ),
        ] {
            if !active {
                continue;
            }
            let moving = (
                bounds.origin.x.into(),
                bounds.origin.y.into(),
                bounds.size.x.into(),
                bounds.size.y.into(),
            );
            let sign = if from_near { -1.0 } else { 1.0 };
            let size = f64::from(bounds.size[axis]);
            let pixel_size = if prefs.snap_to_pixel_grid {
                size.round().max(1.0)
            } else {
                size
            };
            let edge = f64::from(bounds.origin[axis])
                + if from_near {
                    size - pixel_size
                } else {
                    pixel_size
                };
            let object = prefs
                .snap_to_objects
                .then(|| align_moving_lines(&[edge], moving, &snap.others, axis == 0, limit))
                .flatten()
                .filter(|(delta, _)| pixel_size + sign * delta >= 1.0);
            let target_size = if let Some((delta, guide)) = object {
                state.editor_ui.active_guides.push(guide);
                pixel_size
                    + sign
                        * if prefs.snap_to_pixel_grid {
                            delta.trunc()
                        } else {
                            delta
                        }
            } else {
                pixel_size
            };
            bounds.size[axis] = target_size as f32;
            if from_near {
                bounds.origin[axis] -= (target_size - size) as f32;
            }
        }
    }
    let new_x = handle
        .moves_left_edge()
        .then(|| origin.0.unwrap_or(0.0) + f64::from(bounds.origin.x - start.origin.x));
    let new_y = handle
        .moves_top_edge()
        .then(|| origin.1.unwrap_or(0.0) + f64::from(bounds.origin.y - start.origin.y));
    state.resize_selected_bounds(
        DocRect {
            x: bounds.origin.x.into(),
            y: bounds.origin.y.into(),
            w: bounds.size.x.into(),
            h: bounds.size.y.into(),
        },
        axes,
        new_x,
        new_y,
    );
    bounds
}
