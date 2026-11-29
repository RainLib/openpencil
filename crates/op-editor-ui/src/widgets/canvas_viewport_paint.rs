//! Per-kind node painter for [`super::canvas_viewport::CanvasViewport`].
//!
//! Walks a [`LayoutScene`](crate::layout_scene::LayoutScene)
//! [`SceneNode`] tree and reproduces the canvas pixel-for-pixel:
//! per-kind paint (Frame / Group / Rect / Ellipse / Polygon / Line /
//! Path / Text / `icon_font`), per-node rotation, corner radius,
//! pre-resolved fills / strokes, drop-shadow effects, viewport culling
//! and CJK-aware text wrap.
//!
//! Split out of `canvas_viewport.rs` to keep that file under the
//! 800-line ceiling. The scene's geometry is already layout-resolved
//! and its fills are already `$ref`-resolved, so this painter applies
//! only the viewport transform — no second layout pass, no variable
//! lookup.
//!
//! Shapes, path projection, reveal timing, paint in/out types and the
//! public entry points live in the sibling `canvas_viewport_paint/`
//! directory so every file stays under the 800-line cap; they are
//! re-exported here so existing `canvas_viewport_paint::…` paths keep
//! resolving.

use crate::layout_scene::{regular_polygon_points, SceneNode};
use crate::layout_scene::{Effect, NodeKind};
use crate::widgets::canvas_viewport_fill_layers::{
    fill_layer_fallback_color, paint_clipped_fill_layers_with, paint_clipped_shape_rich_fill_layer,
    paint_fill_layers, paint_fill_layers_then_stroke,
};
use crate::widgets::canvas_viewport_image::{paint_image_node, paint_image_node_without_stroke};
use crate::widgets::canvas_viewport_overlay::{
    paint_node_fill, paint_node_stroke, scaled_non_uniform_corner_radii,
};
use crate::widgets::canvas_viewport_text::paint_text_node_with_line_box;
use crate::widgets::canvas_viewport_widget::paint_widget_visual;
use crate::widgets::PaintCx;
use crate::{Point2D, Rect};
use jian_scene::path_geometry::flatten_path_points;

#[path = "canvas_viewport_paint_mask.rs"]
mod mask;
use mask::paint_child_siblings;

#[path = "canvas_viewport_layer_bounds.rs"]
mod layer_bounds;
pub use layer_bounds::ordered_effect_visual_bounds;
use layer_bounds::{
    node_composite_layer_bounds, sibling_mask_layer_bounds, subtree_intersects_cull,
};

mod pen_effects;
pub use pen_effects::{PenEffectCut, PenEffectPlan, PenEffectScale};

#[path = "canvas_viewport_paint_video_badge.rs"]
mod video_badge;
use video_badge::paint_video_badge;

#[path = "canvas_viewport_paint/content.rs"]
mod content;
#[path = "canvas_viewport_paint/entry.rs"]
mod entry;
#[path = "canvas_viewport_paint/hits.rs"]
mod hits;
#[path = "canvas_viewport_paint/inner_shadow.rs"]
mod inner_shadow;
#[path = "canvas_viewport_paint/legacy_layers.rs"]
mod legacy_layers;
#[path = "canvas_viewport_paint/node_layers.rs"]
mod node_layers;
#[path = "canvas_viewport_paint/path_points.rs"]
mod path_points;
#[path = "canvas_viewport_paint/rect_join.rs"]
mod rect_join;
#[path = "canvas_viewport_paint/reveal.rs"]
mod reveal;
#[path = "canvas_viewport_paint/segment_cap.rs"]
mod segment_cap;
mod shadow_blend;
#[path = "canvas_viewport_paint/shapes.rs"]
mod shapes;
#[path = "canvas_viewport_paint/vector_mask.rs"]
mod vector_mask;

#[cfg(test)]
pub(crate) use entry::paint_scene_nodes_with_options_hiding;
pub use entry::{
    paint_node, paint_scene_nodes, paint_scene_nodes_with_stroke_geometry, paint_scene_page,
    paint_scene_page_with_options, paint_scene_page_without_video_badge,
};
#[allow(unused_imports)]
pub(crate) use entry::{
    paint_node_with_options, paint_node_with_options_hiding,
    paint_node_with_options_hiding_without_video_badge,
    paint_scene_nodes_with_options_hiding_without_video_badge,
};
pub(super) use entry::{
    paint_node_with_options_hiding_mode, paint_scene_nodes_with_options_hiding_mode,
};
pub use hits::PaintNodeHits;
use hits::PaintNodeOptions;
use path_points::doc_to_world_point;
pub(crate) use path_points::world_path_points;
#[cfg(test)]
pub(crate) use path_points::{flatten_path, WorldPathPoints};
pub use reveal::RevealSchedule;
#[cfg(test)]
pub(crate) use reveal::REVEAL_POP_MS;
use reveal::{reveal_paint_state, RevealPaintState};
pub(crate) use reveal::{reveal_pop_scale, REVEAL_WIREFRAME_MS};
pub(crate) use shapes::paint_svg_path_node;
pub(crate) use shapes::{arc_polygon, is_full_oval};
use shapes::{paint_drop_shadows, paint_ellipse, push_clip_content};

/// Effects whose zoom-scaled footprint stays under this many device
/// pixels are invisible — but their save-layers still break the GPU
/// render pass (measured: a zoomed-out page with ~4.6k blur effects
/// spent ~85% of every panned frame in per-draw render-pass submits
/// on the macOS GL-on-Metal driver). Sub-pixel effects skip instead.
const MIN_VISIBLE_EFFECT_DEVICE_PX: f32 = 0.3;

use super::canvas_overlay_transform::OverlayTransform;

/// Resolve the active tab option by authored/live value. Missing or stale
/// values deterministically fall back to the first tab/panel.
///
/// Thin forwarder to [`SceneWidget::active_tab_index`] — the canonical rule
/// lives in jian-scene so the canvas hit-test shares it verbatim.
pub fn tabs_active_index(widget: &crate::layout_scene::SceneWidget) -> usize {
    widget.active_tab_index()
}

/// Tabs are the only first-class widget whose children are alternative
/// panels rather than ordinary descendants. `tabs[i]` maps to `children[i]`.
///
/// Single-sourced with the canvas hit-test
/// ([`LayoutScene::node_path_at_doc_point`](jian_scene::layout_scene::LayoutScene::node_path_at_doc_point)):
/// both walk [`SceneNode::visible_children`]. A second copy of this rule is
/// what let a click land on a panel the painter never drew.
fn widget_children_to_paint(node: &SceneNode) -> &[SceneNode] {
    node.visible_children()
}

fn node_world_rect(node: &SceneNode, viewport_origin: Point2D, zoom: f32) -> Rect {
    Rect::xywh(
        viewport_origin.x + node.bounds.origin.x * zoom,
        viewport_origin.y + node.bounds.origin.y * zoom,
        node.bounds.size.x * zoom,
        node.bounds.size.y * zoom,
    )
}

fn paint_node_inner<'a>(
    cx: &mut PaintCx<'_>,
    node: &'a SceneNode,
    options: &PaintNodeOptions<'_, '_>,
    transforms: &mut Vec<OverlayTransform>,
    parent_hovered: bool,
) -> PaintNodeHits<'a> {
    if options.hidden == Some(node.id.as_str()) {
        return PaintNodeHits::default();
    }
    let viewport_origin = options.viewport_origin;
    let zoom = options.zoom;
    let cull = options.cull;
    // Hidden nodes (and their subtree) skip canvas paint entirely.
    // Layer panel still shows them, dimmed, so the user can unhide.
    let reveal_state = options
        .reveals
        .map(|schedule| reveal_paint_state(schedule, &node.id))
        .unwrap_or(RevealPaintState::Idle);
    if node.hidden || matches!(reveal_state, RevealPaintState::Pending) {
        return PaintNodeHits::default();
    }
    // A zero-alpha Normal layer has no pixel contribution. Inactive motion
    // cards should not allocate layers or shape their text on every frame.
    // Keep traversing if this subtree owes the editor an interaction outline.
    if node.composite_opacity <= 0.0
        && node.blend_mode == crate::ImageBlendMode::Normal
        && matches!(reveal_state, RevealPaintState::Idle)
        && !node
            .effects
            .iter()
            .any(|e| matches!(e, Effect::BackgroundBlur { .. }))
        && [options.hovered, options.selected, options.pen]
            .into_iter()
            .flatten()
            .all(|id| node.find(id).is_none())
    {
        return PaintNodeHits::default();
    }
    let world_rect = node_world_rect(node, viewport_origin, zoom);
    // Wireframe ghost: the first beat of a reveal paints the node as a blue
    // outline box (content and children withheld) — the Pencil-style
    // materialization: ghost box → real element.
    if !options.clean_scene {
        if let RevealPaintState::Active { elapsed_ms } = reveal_state {
            if elapsed_ms < REVEAL_WIREFRAME_MS
                && world_rect.size.x > 0.0
                && world_rect.size.y > 0.0
            {
                let blue = super::canvas_generation_scan::SKELETON_BLUE;
                let t = elapsed_ms as f32 / REVEAL_WIREFRAME_MS as f32;
                // Brighten in fast, hold; the pop right after replaces it.
                let ramp = (t * 3.0).clamp(0.3, 1.0);
                let radius = node.corner_radius * zoom;
                cx.backend
                    .fill_rect(world_rect, blue.with_alpha(0.08 * ramp));
                if radius > 0.5 {
                    if let Some(radii) = scaled_non_uniform_corner_radii(node, zoom) {
                        cx.backend.stroke_round_rect_per_corner(
                            world_rect,
                            radii,
                            blue.with_alpha(0.8 * ramp),
                            1.0,
                        );
                    } else {
                        cx.backend.stroke_round_rect(
                            world_rect,
                            radius,
                            blue.with_alpha(0.8 * ramp),
                            1.0,
                        );
                    }
                } else {
                    cx.backend
                        .stroke_rect(world_rect, blue.with_alpha(0.8 * ramp), 1.0);
                }
                return PaintNodeHits::default();
            }
        }
    }
    let pop_scale = match reveal_state {
        RevealPaintState::Active { elapsed_ms } => {
            reveal_pop_scale(elapsed_ms.saturating_sub(REVEAL_WIREFRAME_MS))
        }
        _ => None,
    };
    // Viewport culling — skip a complete off-screen subtree, not only leaves.
    // Open containers include overflowing descendants; transforms, strokes,
    // shadows, and blur use the same conservative bounds as save layers.
    if !subtree_intersects_cull(
        node,
        viewport_origin,
        zoom,
        cull,
        options.hidden,
        transforms,
    ) {
        return PaintNodeHits::default();
    }
    let dpi_scale = cx.backend.dpi_scale();
    // Sub-pixel LOD: a leaf under ~3/4 of a device pixel contributes
    // nothing visible, but its fill/stroke/clip ops still reach the
    // GPU — a zoomed-out 38k-node page carries ~8k such leaves per
    // frame. Always skipped (not only mid-gesture): it makes the
    // gesture-end full-quality repaint and every zoomed-out resting
    // frame proportionally cheaper at no visible cost.
    if node.children.is_empty()
        && world_rect.size.x.abs().max(world_rect.size.y.abs()) * dpi_scale < 0.75
    {
        return PaintNodeHits::default();
    }
    // Wrap the paint in save/transform/restore when the node carries
    // a mirror, a non-zero rotation, or an in-flight reveal pop. All
    // pivot around the node's own bounds centre; containers use their
    // aggregate centre.
    let flipped = node.flip_x || node.flip_y;
    let rotated = node.rotation.abs() > f32::EPSILON;
    let transformed = flipped || rotated || pop_scale.is_some();
    // Flip/rotation (not the transient reveal pop) also joins the
    // overlay transform chain so the hover outline replays it.
    let overlay_transformed = flipped || rotated;
    if transformed {
        let pivot_doc = node.aggregate_bounds();
        let pivot = Point2D::new(
            viewport_origin.x + (pivot_doc.origin.x + pivot_doc.size.x / 2.0) * zoom,
            viewport_origin.y + (pivot_doc.origin.y + pivot_doc.size.y / 2.0) * zoom,
        );
        cx.backend.save();
        if let Some(pop) = pop_scale {
            cx.backend.scale(Point2D::new(pop, pop), pivot);
        }
        if flipped {
            cx.backend.scale(
                Point2D::new(
                    if node.flip_x { -1.0 } else { 1.0 },
                    if node.flip_y { -1.0 } else { 1.0 },
                ),
                pivot,
            );
        }
        if rotated {
            cx.backend.rotate(node.rotation, pivot);
        }
        if overlay_transformed {
            transforms.push(OverlayTransform {
                rotation: node.rotation,
                flip_x: node.flip_x,
                flip_y: node.flip_y,
                pivot,
            });
        }
    }
    let is_hovered = options.hovered == Some(node.id.as_str());
    let mut hits = PaintNodeHits::for_node(node, options, transforms, parent_hovered);

    node_layers::paint_node_layers(cx, node, options, transforms, is_hovered, &mut hits);

    if transformed {
        cx.backend.restore();
    }
    if overlay_transformed {
        transforms.pop();
    }
    hits
}

#[cfg(test)]
#[path = "canvas_viewport_paint_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "canvas_viewport_reveal_tests.rs"]
mod reveal_tests;

#[cfg(test)]
#[path = "canvas_viewport_stroke_align_tests.rs"]
mod stroke_align_tests;

#[cfg(test)]
#[path = "canvas_viewport_layered_shape_tests.rs"]
mod layered_shape_tests;

#[cfg(test)]
#[path = "canvas_viewport_node_blend_tests.rs"]
mod node_blend_tests;

#[cfg(test)]
#[path = "canvas_viewport_tabs_tests.rs"]
mod tabs_tests;
