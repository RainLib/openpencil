//! Back-to-front artwork partition for a rigid single-layer drag.
//!
//! Rasters are a host detail. The three pieces here use the actual scene,
//! the same painters as the canvas, and the exact authored sibling order.

use super::{AgentIndicators, CanvasViewport, PaintCx, Point2D, Rect};
use crate::layout_scene::{NodeKind, SceneNode};
use crate::widgets::{
    canvas_viewport_fill_layers::paint_fill_layers,
    canvas_viewport_overlay::paint_node_fill,
    canvas_viewport_paint::{
        cached_subtree_visual_bounds, paint_scene_nodes_with_options_hiding_mode,
    },
};
use crate::ImageBlendMode;

#[derive(Clone, Copy)]
enum Draw<'a> {
    Siblings(&'a [SceneNode]),
    AncestorFill(&'a SceneNode),
}

struct Piece<'a> {
    draw: Draw<'a>,
    clip: Option<Rect>,
}

pub struct RigidDragPlan<'a> {
    below: Vec<Piece<'a>>,
    above: Vec<Piece<'a>>,
    pub moving: &'a SceneNode,
    /// Stationary ancestor clip in document coordinates. Rectangular,
    /// unrotated clips can be replayed on the moving texture.
    pub moving_clip: Option<Rect>,
}

impl<'a> CanvasViewport<'a> {
    pub fn can_cache_rigid_drag(&self) -> bool {
        self.node_drag_active
            && self.fast_interaction
            && self.selected_set.len() == 1
            && self.can_prepare_rigid_drag_artwork()
    }

    pub fn can_prepare_rigid_drag_artwork(&self) -> bool {
        self.canvas_writes
            .as_ref()
            .is_none_or(|writes| writes.deadline_ms(self.now_ms).is_none())
            && self.node_drag_overlay.is_none()
            && self.pen_in_progress.is_none()
            && self.svg_path_point_edit.is_none()
            && self.text_editing.is_none()
            && !self.image_crop_edit_active
            && self.starter_ghost.is_none()
            && self.focused_board.is_none()
            && self.canvas_background.a == 1.0
            && !self.show_grid
    }

    pub fn rigid_drag_plan(&self) -> Option<RigidDragPlan<'a>> {
        self.rigid_drag_plan_for(self.selected_set.first()?)
    }

    pub fn rigid_drag_plan_for(&self, id: &str) -> Option<RigidDragPlan<'a>> {
        let roots = &self.scene.active_page()?.children;
        let mut path = Vec::new();
        if !find_path(roots, id, &mut path) {
            return None;
        }
        let mut below = Vec::new();
        let mut above = Vec::new();
        let mut clip = None;
        for (depth, (siblings, index)) in path.iter().copied().enumerate() {
            let (front, rest) = siblings.split_at(index);
            let (node, back) = rest.split_first()?;
            // A sibling mask owns a run spanning this boundary.
            if siblings
                .iter()
                .any(|n| !n.hidden && (n.is_mask || n.mask_type.is_some()))
            {
                return None;
            }
            if !front.iter().chain(back).all(detachable) {
                return None;
            }
            if !back.is_empty() {
                below.push(Piece {
                    draw: Draw::Siblings(back),
                    clip,
                });
            }
            if !front.is_empty() {
                above.push(Piece {
                    draw: Draw::Siblings(front),
                    clip,
                });
            }
            if depth + 1 == path.len() {
                if !detachable(node) {
                    return None;
                }
                above.reverse();
                return Some(RigidDragPlan {
                    below,
                    above,
                    moving: node,
                    moving_clip: clip,
                });
            }
            if !flat_ancestor(node) {
                return None;
            }
            below.push(Piece {
                draw: Draw::AncestorFill(node),
                clip,
            });
            if node.clip_content && node.bounds.size.min_element() > 0.0 {
                clip = Some(match clip {
                    Some(parent) => intersection(parent, node.bounds).unwrap_or(Rect::ZERO),
                    None => node.bounds,
                });
            }
        }
        None
    }

    pub fn rigid_drag_static_bounds(
        &self,
        plan: &RigidDragPlan<'_>,
        above: bool,
        viewport: Rect,
    ) -> Option<Rect> {
        let mut union = None;
        for piece in plan.pieces(above) {
            let bounds = match piece.draw {
                Draw::AncestorFill(node) => Some(node.bounds),
                Draw::Siblings(nodes) => {
                    let mut bounds = None;
                    for node in nodes.iter().filter(|n| !n.hidden) {
                        let Some(next) = cached_subtree_visual_bounds(node) else {
                            // Unknown extents may still paint. Retain the
                            // viewport instead of silently clipping them out.
                            bounds = Some(viewport);
                            break;
                        };
                        bounds = merge(bounds, next);
                    }
                    bounds
                }
            };
            if let Some(bounds) = bounds.and_then(|b| match piece.clip {
                Some(clip) => intersection(b, clip),
                None => Some(b),
            }) {
                union = merge(union, bounds);
            }
        }
        union
    }

    pub fn paint_rigid_drag_static(
        &self,
        cx: &mut PaintCx<'_>,
        plan: &RigidDragPlan<'_>,
        above: bool,
        origin: Point2D,
        cull: Rect,
    ) {
        self.paint_rigid_drag_pieces(cx, plan.pieces(above).iter(), origin, cull);
    }

    /// A settled atlas is safe as the underlay only when everything
    /// stationary draws below the source and no stationary sibling
    /// intersects the region where the old source must be removed.
    pub fn can_reuse_drag_backdrop(&self, plan: &RigidDragPlan<'_>, hole: Option<Rect>) -> bool {
        if !plan.above.is_empty() {
            return false;
        }
        let mut has_siblings = false;
        for piece in &plan.below {
            if let Draw::Siblings(nodes) = piece.draw {
                for node in nodes.iter().filter(|node| !node.hidden) {
                    has_siblings = true;
                    if let Some(hole) = hole {
                        let Some(bounds) = cached_subtree_visual_bounds(node) else {
                            return false;
                        };
                        if intersection(bounds, hole).is_some() {
                            return false;
                        }
                    }
                }
            }
        }
        has_siblings
    }

    /// In the certified backdrop hole there are only the canvas and the
    /// moving layer's stationary ancestor fills, not sibling artwork.
    pub fn repair_drag_backdrop(
        &self,
        cx: &mut PaintCx<'_>,
        plan: &RigidDragPlan<'_>,
        origin: Point2D,
        patch: Rect,
    ) {
        cx.backend.fill_rect(patch, self.canvas_background);
        self.paint_rigid_drag_pieces(
            cx,
            plan.below
                .iter()
                .filter(|piece| matches!(piece.draw, Draw::AncestorFill(_))),
            origin,
            patch,
        );
    }

    fn paint_rigid_drag_pieces<'p>(
        &self,
        cx: &mut PaintCx<'_>,
        pieces: impl Iterator<Item = &'p Piece<'p>>,
        origin: Point2D,
        cull: Rect,
    ) {
        for piece in pieces {
            if let Some(clip) = piece.clip {
                cx.backend.save();
                cx.backend
                    .clip_rect(project(clip, origin, self.viewport.zoom));
            }
            match piece.draw {
                Draw::Siblings(nodes) => self.paint_rigid_drag_nodes(cx, nodes, origin, cull, None),
                Draw::AncestorFill(node) => {
                    let zoom = self.viewport.zoom;
                    let rect = project(node.bounds, origin, zoom);
                    if !paint_fill_layers(cx, node, rect, zoom) {
                        paint_node_fill(cx, node, rect, zoom, node.fill);
                    }
                }
            }
            if piece.clip.is_some() {
                cx.backend.restore();
            }
        }
    }

    pub fn paint_rigid_drag_moving(
        &self,
        cx: &mut PaintCx<'_>,
        node: &'a SceneNode,
        origin: Point2D,
        cull: Rect,
        use_unclipped_source: bool,
    ) {
        self.paint_rigid_drag_nodes(
            cx,
            std::slice::from_ref(node),
            origin,
            cull,
            use_unclipped_source.then_some(node.id.as_str()),
        );
    }

    fn paint_rigid_drag_nodes(
        &self,
        cx: &mut PaintCx<'_>,
        nodes: &[SceneNode],
        origin: Point2D,
        cull: Rect,
        ignore_lifted_drag_root_clip: Option<&str>,
    ) {
        paint_scene_nodes_with_options_hiding_mode(
            cx,
            nodes,
            origin,
            self.viewport.zoom,
            None,
            cull,
            None,
            None,
            None,
            None,
            None,
            self.now_ms,
            None,
            None,
            None,
            true,
            true,
            super::CanvasPaintDetails {
                ignore_lifted_drag_root_clip,
                ..self.details
            },
        );
    }

    pub fn paint_rigid_drag_chrome(
        &self,
        cx: &mut PaintCx<'_>,
        rect: Rect,
        indicators: Option<&AgentIndicators>,
    ) {
        let Some(page) = self.scene.active_page() else {
            return;
        };
        let roots = &page.children;
        let origin = rect.origin + Point2D::new(self.viewport.pan_x, self.viewport.pan_y);
        cx.backend.save();
        cx.backend.clip_rect(rect);
        self.paint_agent_chrome(cx, roots, origin, rect, indicators);
        self.paint_root_chrome(
            cx,
            roots,
            &self.frame_labels,
            &self.selected_set,
            origin,
            rect,
        );
        self.paint_drag_chrome(cx, rect);
        cx.backend.restore();
    }
}

impl<'a> RigidDragPlan<'a> {
    fn pieces(&self, above: bool) -> &[Piece<'a>] {
        if above {
            &self.above
        } else {
            &self.below
        }
    }
}

fn find_path<'a>(
    nodes: &'a [SceneNode],
    id: &str,
    path: &mut Vec<(&'a [SceneNode], usize)>,
) -> bool {
    for (i, node) in nodes.iter().enumerate().filter(|(_, n)| !n.hidden) {
        path.push((nodes, i));
        if node.id == id || find_path(&node.children, id, path) {
            return true;
        }
        path.pop();
    }
    false
}

fn flat_ancestor(node: &SceneNode) -> bool {
    matches!(node.kind, NodeKind::Frame | NodeKind::Group)
        && node.widget.is_none()
        && node.composite_opacity == 1.0
        && node.blend_mode == ImageBlendMode::Normal
        && node.image_src.is_none()
        && node.stroke.is_none()
        && node.effects.is_empty()
        && node.effect_stack.is_empty()
        && node.shader.is_none()
        && normal_fills(node)
        && !node.flip_x
        && !node.flip_y
        && node.rotation == 0.0
        && (!node.clip_content || (node.corner_radius == 0.0 && node.corner_radii.is_none()))
}

fn detachable(node: &SceneNode) -> bool {
    // Legacy blur/shadows already use the ordinary fast-interaction paint.
    // Ordered effects, shaders and non-Normal compositing can sample the
    // other pieces, so the live painter must retain ownership.
    node.hidden
        || (node.blend_mode == ImageBlendMode::Normal
            && node.image_blend_mode == ImageBlendMode::Normal
            && node.shader.is_none()
            && !node.uses_shader_textures
            && !node.needs_shader_backdrop
            && node.effect_stack.is_empty()
            && normal_fills(node)
            && node.children.iter().all(detachable))
}

fn normal_fills(node: &SceneNode) -> bool {
    node.fill_layers
        .iter()
        .all(|layer| layer.blend_mode() == ImageBlendMode::Normal)
}

pub fn project(bounds: Rect, origin: Point2D, zoom: f32) -> Rect {
    Rect {
        origin: origin + bounds.origin * zoom,
        size: bounds.size * zoom,
    }
}

fn intersection(a: Rect, b: Rect) -> Option<Rect> {
    let origin = a.origin.max(b.origin);
    let end = (a.origin + a.size).min(b.origin + b.size);
    let size = end - origin;
    (size.min_element() > 0.0).then_some(Rect { origin, size })
}

fn merge(current: Option<Rect>, next: Rect) -> Option<Rect> {
    Some(match current {
        Some(current) => {
            let origin = current.origin.min(next.origin);
            let end = (current.origin + current.size).max(next.origin + next.size);
            Rect {
                origin,
                size: end - origin,
            }
        }
        None => next,
    })
}
