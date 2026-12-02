//! Live selection chrome used both after direct paint and after a cached canvas blit.

use super::{
    arc_handle_positions, overlays::paint_drop_indicator, AgentIndicators, CanvasViewport, PaintCx,
    Point2D, Rect,
};
use crate::layout_scene::SceneNode;
use crate::widgets::canvas_overlay_transform::OverlayTransform;
use crate::widgets::canvas_viewport_paint::PaintNodeHits;
use crate::Color;

impl CanvasViewport<'_> {
    pub(super) fn paint_drag_chrome(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        let viewport = &self.viewport;
        // 3a. Pen's orange alignment line over the two participants
        // during either gesture, cleared on release.
        if !self.active_guides.is_empty() {
            const GUIDE_COLOR: Color = Color::rgb_u8(242, 69, 24);
            for g in &self.active_guides {
                let (from, to) = if g.vertical {
                    let x = rect.origin.x + viewport.pan_x + (g.pos as f32) * viewport.zoom;
                    let y0 = rect.origin.y + viewport.pan_y + (g.start as f32) * viewport.zoom;
                    let y1 = rect.origin.y + viewport.pan_y + (g.end as f32) * viewport.zoom;
                    (Point2D::new(x, y0), Point2D::new(x, y1))
                } else {
                    let y = rect.origin.y + viewport.pan_y + (g.pos as f32) * viewport.zoom;
                    let x0 = rect.origin.x + viewport.pan_x + (g.start as f32) * viewport.zoom;
                    let x1 = rect.origin.x + viewport.pan_x + (g.end as f32) * viewport.zoom;
                    (Point2D::new(x0, y), Point2D::new(x1, y))
                };
                cx.backend.stroke_line(from, to, GUIDE_COLOR, 1.0);
            }
        }

        // 3b. Drag/drop preview — transient target highlight, ghost
        // bounds, and flex insertion line. It is painted over nodes
        // but below the final selection handles.
        if let Some(indicator) = self.drop_indicator.as_ref() {
            paint_drop_indicator(
                cx,
                rect,
                viewport,
                &self.theme,
                indicator,
                !self.node_drag_active,
            );
        }
    }

    pub(super) fn paint_selection_chrome(
        &self,
        cx: &mut PaintCx<'_>,
        rect: Rect,
        indicators: Option<&AgentIndicators>,
        paint_hits: &PaintNodeHits<'_>,
    ) {
        let viewport = &self.viewport;
        let selection_chrome_visible = !self.node_drag_active;
        let show_handles = selection_chrome_visible
            && !self.image_crop_edit_active
            && self.selected_set.len() == 1;
        let single_selected_id = self.selected_set.first().map(String::as_str);
        // 4. Selection overlay. Move and Scale own different union gestures.
        let active_page = self.scene.active_page();
        let single_selected_node = if show_handles {
            paint_hits.selected_node
        } else {
            None
        };
        let anchor_selected_node = if single_selected_id == Some(self.selected.as_str()) {
            single_selected_node
        } else {
            None
        };
        if selection_chrome_visible && self.svg_path_point_edit.is_none() {
            if let Some(page) = active_page {
                let selection_input =
                    crate::widgets::canvas_selection_overlay::SelectionPaintInput {
                        indicators,
                        now_ms: self.now_ms,
                        canvas_rect: rect,
                        viewport,
                        selection_label: self
                            .selection_label
                            .as_deref()
                            .filter(|_| self.note_badge.is_none()),
                        scale_geometry: self.selection_scale_geometry,
                        variant: self.variant_selection,
                        note_outline: self.note_badge.is_some(),
                    };
                if let Some(node) = paint_hits.selected_node {
                    crate::widgets::canvas_selection_overlay::paint_selected_node(
                        cx,
                        node,
                        &selection_input,
                        show_handles
                            && self.selection_transform_enabled
                            && (self.tool != op_editor_core::Tool::Scale
                                || self.selection_scale_geometry.is_some()),
                        &paint_hits.selected_transforms,
                    );
                } else if let Some(bounds) = self.selection_move_bounds {
                    crate::widgets::canvas_move_selection_overlay::MoveOverlay {
                        viewport,
                        canvas: rect,
                        details: self.details,
                    }
                    .paint(
                        cx,
                        bounds,
                        self.focused_roots(page),
                        &self.selected_set,
                    );
                } else if !self.selected_set.is_empty() {
                    crate::widgets::canvas_selection_overlay::paint_multi_selection_overlays(
                        cx,
                        self.focused_roots(page),
                        &self.selected_set,
                        &selection_input,
                    );
                }
            }
        }

        // 4b. Pen + path-editing overlays (`canvas_path_overlay.rs`):
        //     - TS `drawPenPreview` while a pen session is authoring
        //       (blue segments + dashed rubber band + anchor dots);
        //     - the ghost-handle edit overlay when the Pen tool has a
        //       single Path selected (pre-existing Rust superset);
        //     - TS `drawPathEditor` for a single selected Path under
        //       any other tool (Select-tool bezier editing, #5).
        crate::widgets::canvas_path_overlay::paint_path_overlays(
            cx,
            &self.theme,
            self.tool,
            self.pen_in_progress.is_some(),
            paint_hits.pen_node,
            self.pen_cursor_doc,
            self.pen_dragging_handle,
            self.svg_path_point_edit.as_ref(),
            self.selected_set.len(),
            anchor_selected_node,
            &paint_hits.selected_transforms,
            rect,
            viewport,
        );

        // 4c. Arc-edit handles for a single-selected Ellipse with the
        //     Select tool — start / sweep / inner-radius grab dots.
        if matches!(self.tool, op_editor_core::Tool::Select) && self.selected_set.len() == 1 {
            if let Some(node) = anchor_selected_node {
                if let Some(handles) = arc_handle_positions(node) {
                    let zoom = viewport.zoom;
                    let to_screen = |p: Point2D| {
                        Point2D::new(
                            rect.origin.x + viewport.pan_x + p.x * zoom,
                            rect.origin.y + viewport.pan_y + p.y * zoom,
                        )
                    };
                    // Replay the selected ellipse's transform chain so
                    // arc handles follow rotated/flipped ancestors too.
                    let transformed = crate::widgets::canvas_overlay_transform::replay_on_backend(
                        cx,
                        &paint_hits.selected_transforms,
                    ) || {
                        let rotated = node.rotation.abs() > f32::EPSILON;
                        if rotated {
                            let b = node.bounds;
                            let pivot = to_screen(Point2D::new(
                                b.origin.x + b.size.x / 2.0,
                                b.origin.y + b.size.y / 2.0,
                            ));
                            cx.backend.save();
                            cx.backend.rotate(node.rotation, pivot);
                        }
                        rotated
                    };
                    let r = 4.5; // screen-px radius
                    for (_, p) in handles {
                        let center = to_screen(p);
                        let bounds = Rect {
                            origin: Point2D::new(center.x - r, center.y - r),
                            size: Point2D::new(r * 2.0, r * 2.0),
                        };
                        // Filled primary dot — distinct from the white
                        // square resize handles.
                        cx.backend.fill_oval(bounds, self.theme.primary);
                        cx.backend.stroke_oval(bounds, self.theme.background, 1.5);
                    }
                    if transformed {
                        cx.backend.restore();
                    }
                }
            }
        }

        if selection_chrome_visible && !self.fast_interaction && self.svg_path_point_edit.is_none()
        {
            if let Some(badge) = self.note_badge {
                let size = self
                    .selection_label
                    .as_deref()
                    .filter(|_| show_handles && self.selection_transform_enabled);
                badge.paint(cx, rect, viewport, size);
            }
            if let Some(stops) = self.gradient_stops.as_ref() {
                stops.paint(cx, rect, viewport, &self.theme);
            } else if let Some(badge) = self.ascii_effect_badge {
                badge.paint(cx, rect, viewport);
            }
        }
    }

    /// Only probe the selected subtree path for editor chrome. No node paint
    /// or effect evaluation is needed to draw the live selection over a blit.
    pub(super) fn overview_selection_hits<'a>(
        &self,
        roots: &'a [SceneNode],
        origin: Point2D,
    ) -> PaintNodeHits<'a> {
        let [id] = self.selected_set.as_slice() else {
            return PaintNodeHits::default();
        };
        let mut path = Vec::new();
        if !find_visible_path(roots, id, &mut path) {
            return PaintNodeHits::default();
        }
        let zoom = self.viewport.zoom;
        PaintNodeHits {
            selected_node: path.last().copied(),
            selected_transforms: path
                .iter()
                .filter_map(|node| {
                    if !node.flip_x && !node.flip_y && node.rotation.abs() <= f32::EPSILON {
                        return None;
                    }
                    let bounds = node.aggregate_bounds();
                    Some(OverlayTransform {
                        pivot: origin + (bounds.origin + bounds.size * 0.5) * zoom,
                        rotation: node.rotation,
                        flip_x: node.flip_x,
                        flip_y: node.flip_y,
                    })
                })
                .collect(),
            ..Default::default()
        }
    }
}

fn find_visible_path<'a>(nodes: &'a [SceneNode], id: &str, path: &mut Vec<&'a SceneNode>) -> bool {
    for node in nodes.iter().filter(|node| !node.hidden) {
        path.push(node);
        if node.id == id || find_visible_path(node.visible_children(), id, path) {
            return true;
        }
        path.pop();
    }
    false
}
