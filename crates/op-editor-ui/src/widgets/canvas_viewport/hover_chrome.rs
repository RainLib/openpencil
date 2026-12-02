//! Hierarchy-hover chrome shared by direct painting and artwork-only blits.

use super::{paint_dashed_rect, CanvasViewport, FrameLabel, PaintCx};
use crate::widgets::{canvas_overlay_transform, canvas_viewport_paint::PaintNodeHits};
use crate::Color;
use std::borrow::Cow;

impl CanvasViewport<'_> {
    pub(super) fn hovered_for_chrome(&self) -> Option<&str> {
        if self.node_drag_active || self.svg_path_point_edit.is_some() {
            None
        } else {
            self.hovered.as_deref()
        }
    }

    pub(super) fn frame_labels_with_hover(&self, id: Option<&str>) -> Cow<'_, [FrameLabel]> {
        if let Some(index) = id
            .filter(|id| !self.selected_set.iter().any(|selected| selected == id))
            .and_then(|id| {
                self.frame_labels
                    .iter()
                    .position(|label| label.id == id && !label.variant)
            })
        {
            let mut labels = self.frame_labels.clone();
            labels[index].color = self.theme.primary;
            Cow::Owned(labels)
        } else {
            Cow::Borrowed(&self.frame_labels)
        }
    }

    pub(super) fn paint_hierarchy_hover(
        &self,
        cx: &mut PaintCx<'_>,
        id: Option<&str>,
        hits: &PaintNodeHits<'_>,
    ) {
        const HOVER: Color = Color {
            r: 0.231,
            g: 0.51,
            b: 0.965,
            a: 1.0,
        };
        if let Some(rect) = hits
            .hover_rect
            .filter(|_| !id.is_some_and(|id| self.selected_set.iter().any(|node| node == id)))
        {
            let transformed =
                canvas_overlay_transform::replay_on_backend(cx, &hits.hover_transforms);
            cx.backend.stroke_rect(rect, HOVER, 1.5);
            if transformed {
                cx.backend.restore();
            }
        }
        // A direct child may add its own rotation after the focus
        // transform. Replay each hint independently.
        for (rect, transforms) in &hits.hover_child_rects {
            let transformed = canvas_overlay_transform::replay_on_backend(cx, transforms);
            paint_dashed_rect(cx, *rect, HOVER, 1.5);
            if transformed {
                cx.backend.restore();
            }
        }
    }
}
