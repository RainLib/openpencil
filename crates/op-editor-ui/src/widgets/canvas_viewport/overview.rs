//! Artwork and live chrome for the native compact-scene pan raster.

use super::{
    AgentIndicators, CanvasViewport, FrameLabel, PaintCx, Point2D, Rect, PAINT_CULL_MARGIN,
};
use crate::layout_scene::SceneNode;
use crate::widgets::{
    canvas_agent_cursor, canvas_agent_swarm, canvas_collab_presence, canvas_frame_labels,
    canvas_generator_badge,
    canvas_viewport_paint::{cached_subtree_visual_bounds, static_hover_hits, static_hover_path},
};

impl CanvasViewport<'_> {
    /// Thin desktop overview path. Editing overlays that depend on the
    /// paint traversal still use the normal viewport painter.
    pub fn can_cache_overview_artwork(&self) -> bool {
        self.pen_in_progress.is_none()
            && self.svg_path_point_edit.is_none()
            && self.text_editing.is_none()
            && !self.image_crop_edit_active
            && self.starter_ghost.is_none()
            && self.drop_indicator.is_none()
            && self.active_guides.is_empty()
            && self.focused_board.is_none()
            && self.canvas_background.a == 1.0
            && !self.show_grid
            && self.hovered_for_chrome().is_none_or(|id| {
                self.scene
                    .active_page()
                    .is_some_and(|page| static_hover_path(self.focused_roots(page), id).is_some())
            })
    }

    /// Bound the projected cache by the union of actual artwork, not
    /// the much wider window. A bad extent disables this optimization.
    pub fn overview_artwork_bounds(&self) -> Option<Rect> {
        let roots = self.focused_roots(self.scene.active_page()?);
        let mut bounds = None::<Rect>;
        for root in roots.iter().filter(|root| !root.hidden) {
            let next = cached_subtree_visual_bounds(root)?;
            bounds = Some(match bounds {
                None => next,
                Some(rect) => {
                    let min = rect.origin.min(next.origin);
                    let max = (rect.origin + rect.size).max(next.origin + next.size);
                    Rect {
                        origin: min,
                        size: max - min,
                    }
                }
            });
        }
        bounds
    }

    /// Paint only the backdrop and editable artwork into a detached raster.
    /// Callers must keep effects that depend on agent state on the live path.
    pub fn paint_overview_artwork(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        self.paint_canvas(cx, rect, None, true);
    }

    /// Canvas exterior is filled by the host before blitting the artwork.
    /// Root labels and cursor/collaboration chrome follow the live camera.
    pub fn paint_overview_chrome(
        &self,
        cx: &mut PaintCx<'_>,
        rect: Rect,
        indicators: Option<&AgentIndicators>,
    ) {
        let Some(page) = self.scene.active_page() else {
            return;
        };
        let roots = self.focused_roots(page);
        let origin = rect.origin + Point2D::new(self.viewport.pan_x, self.viewport.pan_y);
        cx.backend.save();
        cx.backend.clip_rect(rect);
        self.paint_agent_chrome(cx, roots, origin, rect, indicators);
        let hovered = self.hovered_for_chrome();
        if let Some(path) = hovered.and_then(|id| static_hover_path(roots, id)) {
            let margin = Point2D::splat(PAINT_CULL_MARGIN);
            let hits = static_hover_hits(
                &path,
                origin,
                self.viewport.zoom,
                cx.backend.dpi_scale(),
                Rect {
                    origin: rect.origin - margin,
                    size: rect.size + 2.0 * margin,
                },
                self.selected_set
                    .first()
                    .map(String::as_str)
                    .filter(|_| self.selected_set.len() == 1),
            );
            self.paint_hierarchy_hover(cx, hovered, &hits);
        }
        let show_selected_root_label = !self.image_crop_edit_active
            && self.selected_set.len() == 1
            && roots.iter().any(|root| root.id == self.selected_set[0]);
        let hidden_labels = if show_selected_root_label {
            &[][..]
        } else {
            &self.selected_set
        };
        self.paint_root_chrome(
            cx,
            roots,
            &self.frame_labels_with_hover(hovered),
            hidden_labels,
            origin,
            rect,
        );
        self.paint_selection_chrome(
            cx,
            rect,
            indicators,
            &self.overview_selection_hits(roots, origin),
        );
        cx.backend.restore();
    }

    pub(super) fn paint_agent_chrome(
        &self,
        cx: &mut PaintCx<'_>,
        roots: &[SceneNode],
        origin: Point2D,
        rect: Rect,
        indicators: Option<&AgentIndicators>,
    ) {
        if let Some(indicators) = indicators {
            let swarm = canvas_agent_swarm::swarm_frame(
                self.agent_swarm,
                roots,
                indicators,
                origin,
                self.viewport.zoom,
                rect,
                self.starter_ghost,
                self.now_ms,
            );
            canvas_agent_swarm::paint_swarm(cx, &swarm, self.now_ms, self.pencil_cursor_style);
            canvas_agent_cursor::paint_agent_cursors(
                cx,
                roots,
                origin,
                self.viewport.zoom,
                self.now_ms,
                indicators,
                self.pencil_cursor_style,
                rect.origin + rect.size * 0.5,
            );
        }
        if let Some(feedback) = self.canvas_writes.as_ref() {
            crate::widgets::canvas_write_feedback::paint_cursor(
                cx,
                feedback,
                roots,
                origin,
                self.viewport.zoom,
                self.now_ms,
                self.pencil_cursor_style,
                self.reduced_motion,
            );
        }
    }

    pub(super) fn paint_root_chrome(
        &self,
        cx: &mut PaintCx<'_>,
        roots: &[SceneNode],
        labels: &[FrameLabel],
        hidden_labels: &[String],
        origin: Point2D,
        rect: Rect,
    ) {
        let viewport = &self.viewport;
        canvas_frame_labels::paint_frame_labels(
            cx,
            roots,
            labels,
            hidden_labels,
            origin,
            viewport,
            rect,
        );
        canvas_generator_badge::paint_generator_badges(
            cx,
            roots,
            &self.generator_badges,
            &self.theme,
            origin,
            viewport,
            rect,
        );
        canvas_collab_presence::paint(
            cx,
            roots,
            &self.collab_presence,
            rect,
            viewport,
            self.pencil_cursor_style,
        );
    }
}
