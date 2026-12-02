//! `LayerPanel` hit-test + drop-target resolution — split out of
//! `layer_panel.rs` to honor the 800-line file ceiling. These methods
//! mirror the paint geometry (same clipped viewports + row heights) so
//! clicks and drop indicators land on the rows the user sees.

use super::layer_panel::*;
use super::layer_panel_metrics::{
    add_page_target, collapse_target, delete_page_target, layer_action_targets, layer_drag_target,
};
use super::layer_panel_walkers::row_index_at;
use crate::{Point2D, Rect};
use op_editor_core::{EditorState, NodeId};
use std::collections::HashSet;

impl LayerPanel {
    /// Shift adds a range in tree order. The first retained selection is the
    /// origin, not the editor's last-added (Inspector) anchor. Collapsed
    /// descendants are not rows; scrolling does not change row order.
    pub(super) fn extend_selection_to(&self, state: &mut EditorState, id: &NodeId) {
        let Some(end) = self.items.iter().position(|row| &row.node_id == id) else {
            return;
        };
        let start = state
            .selection
            .set
            .first()
            .and_then(|first| self.items.iter().position(|row| &row.node_id == first))
            .unwrap_or(end);
        let selected: HashSet<_> = state.selection.set.iter().collect();
        let span = &self.items[start.min(end)..=start.max(end)];
        let mut added: Vec<_> = span
            .iter()
            .filter(|row| !selected.contains(&row.node_id))
            .map(|row| row.node_id.clone())
            .collect();
        if end < start {
            added.reverse();
        }
        if let Some(anchor) = added.last() {
            state.editor_ui.image_panel.close_popovers();
            state.editor_ui.image_crop_editing = None;
            state.selection.anchor = anchor.clone();
            state.selection.set.extend(added);
        }
    }

    /// Node owned by the explicit touch reorder grip under `point`.
    pub fn drag_source_at(&self, rect: Rect, point: Point2D) -> Option<op_editor_core::NodeId> {
        if !rect.contains(point) || !self.metrics.touch {
            return None;
        }
        let r = self.regions(rect);
        let (index, y) = row_index_at(
            self.items.len(),
            r.layers_rows_top,
            r.layers.offset,
            r.layers_view_h,
            self.metrics.layer_row_height,
            point.y,
        )?;
        let item = &self.items[index];
        if item.renaming {
            return None;
        }
        let row = Rect {
            origin: Point2D::new(rect.origin.x + 6.0, y + 2.0),
            size: Point2D::new(rect.size.x - 12.0, self.metrics.layer_row_height - 4.0),
        };
        layer_drag_target(row, self.metrics)
            .filter(|target| target.contains(point))
            .map(|_| item.node_id.clone())
    }

    /// Drop target for a drag-in-progress. Over a row: top-25 %
    /// Before, middle 50 % Into (container rows only), bottom 25 %
    /// After. Below-rows area: After-last. Outside / above rows:
    /// None.
    pub fn drop_target_at(&self, rect: Rect, point: Point2D) -> Option<DropTarget> {
        if !(rect).contains(point) {
            return None;
        }
        let r = self.regions(rect);
        // A drop is only valid when the cursor is inside the visible
        // (clipped) Layers viewport — a row scrolled out of view, or
        // the cursor over the Pages section / headers, is no drop
        // target. Mirrors the paint clip so the drop-indicator the
        // user sees and where the node actually lands always agree.
        if point.y < r.layers_rows_top || point.y > r.layers_rows_top + r.layers_view_h {
            return None;
        }
        let layers_top = r.layers_rows_top - r.layers.offset;
        if let Some((index, row_top)) = row_index_at(
            self.items.len(),
            r.layers_rows_top,
            r.layers.offset,
            r.layers_view_h,
            self.metrics.layer_row_height,
            point.y,
        ) {
            let item = &self.items[index];
            let row_bottom = row_top + self.metrics.layer_row_height;
            // Container rows use Before / Into / After bands; leaves
            // fall back to a two-way Before / After split.
            let local = point.y - row_top;
            let position = if item.is_container {
                if local < self.metrics.layer_row_height * 0.25 {
                    DropPosition::Before
                } else if local > self.metrics.layer_row_height * 0.75 {
                    DropPosition::After
                } else {
                    DropPosition::Into
                }
            } else if local < self.metrics.layer_row_height / 2.0 {
                DropPosition::Before
            } else {
                DropPosition::After
            };
            let indicator_y = match position {
                DropPosition::Before => row_top,
                DropPosition::After => row_bottom,
                DropPosition::Into => row_top,
            };
            return Some(DropTarget {
                anchor: item.node_id.clone(),
                position,
                indicator_y,
            });
        }
        // Cursor is below the last row but still inside the panel —
        // drop at end (anchor = last layer, position = After). `y`
        // already points at the bottom of the final row, which is
        // exactly where the indicator paints.
        if point.y > layers_top {
            if let Some(last) = self.items.last() {
                let y = layers_top + self.items.len() as f32 * self.metrics.layer_row_height;
                return Some(DropTarget {
                    anchor: last.node_id.clone(),
                    position: DropPosition::After,
                    indicator_y: y,
                });
            }
        }
        None
    }

    /// Resolve against the rows that are still painted under the pointer.
    /// The desktop keeps the source in place, so explicitly reject both
    /// the source and its visible subtree as targets.
    pub fn reorder_drop_target(
        &self,
        rect: Rect,
        point: Point2D,
        source: &NodeId,
    ) -> Option<DropTarget> {
        let drop = self.drop_target_at(rect, point)?;
        if &drop.anchor == source {
            return None;
        }
        if let Some(index) = self.items.iter().position(|row| &row.node_id == source) {
            let depth = self.items[index].depth;
            if self.items[index + 1..]
                .iter()
                .take_while(|row| row.depth > depth)
                .any(|row| row.node_id == drop.anchor)
            {
                return None;
            }
        }
        Some(drop)
    }

    /// Touch preserves its grip, compacted rows and floating ghost. Mouse
    /// dragging leaves the original rows as landmarks and paints just the
    /// existing insertion guide.
    pub fn update_reorder_feedback(
        &mut self,
        state: &EditorState,
        rect: Rect,
        point: Point2D,
        source: &NodeId,
    ) {
        self.drop_target = self.reorder_drop_target(rect, point, source);
        if self.metrics.touch {
            self.drag_ghost = Self::ghost_item_for(state, source).map(|item| (item, point.y));
        }
    }

    /// Hit test a (rect, point) — returns `Page(idx)` for a page
    /// row, `Layer(node_id)` for a layer row, eye/lock/chevron
    /// toggles for the trailing icons, or `AddPage` for the `+`
    /// on the Pages section header (at the bottom in the workbench).
    pub fn hit_test(&self, rect: Rect, point: Point2D) -> Option<LayerPanelHit> {
        if !(rect).contains(point) {
            return None;
        }
        // Pages section header — `+` add-page affordance at top-right.
        let r = self.regions(rect);
        if add_page_target(rect, r.pages_header_y, self.metrics).contains(point) {
            return Some(LayerPanelHit::AddPage);
        }
        // Bounded Pages / Layers viewports — a row only counts as a
        // hit when the cursor is inside its (clipped) viewport, so a
        // row scrolled out of view can't be clicked through.
        if let Some((index, y)) = row_index_at(
            self.pages.len(),
            r.pages_rows_top,
            r.pages.offset,
            r.pages_view_h,
            self.metrics.page_row_height,
            point.y,
        ) {
            let page = &self.pages[index];
            let row = Rect {
                origin: Point2D::new(rect.origin.x, y),
                size: Point2D::new(rect.size.x, self.metrics.page_row_height),
            };
            let actions_visible = self.metrics.touch || self.is_page_hovered(page.page_index);
            if row.contains(point)
                && actions_visible
                && delete_page_target(rect, y, self.metrics).contains(point)
            {
                return Some(LayerPanelHit::DeletePage(page.page_index));
            }
            if (row).contains(point) {
                return Some(LayerPanelHit::Page(page.page_index));
            }
        }
        if let Some((index, y)) = row_index_at(
            self.items.len(),
            r.layers_rows_top,
            r.layers.offset,
            r.layers_view_h,
            self.metrics.layer_row_height,
            point.y,
        ) {
            let item = &self.items[index];
            let inner = self.inner_layer_row(rect, y);
            if self.metrics.workbench
                && (point.x < inner.origin.x || point.x >= inner.origin.x + inner.size.x)
            {
                return None;
            }
            // Match the same action targets the painter uses.
            let (eye_target, lock_target) = layer_action_targets(inner, self.metrics);
            let row_hovered = self.is_row_hovered(&item.node_id);
            let actions_visible = self.metrics.touch || row_hovered;
            if actions_visible && !item.renaming && lock_target.contains(point) {
                return Some(LayerPanelHit::ToggleLocked(item.node_id.clone()));
            }
            if (actions_visible || self.focused_eye.as_ref() == Some(&item.node_id))
                && !item.renaming
                && eye_target.contains(point)
            {
                return Some(LayerPanelHit::ToggleHidden(item.node_id.clone()));
            }
            if item.has_children {
                let indent = self.metrics.row_pad_x + item.depth as f32 * 12.0;
                if collapse_target(inner, indent, r.layers.horizontal_offset, self.metrics)
                    .contains(point)
                {
                    return Some(LayerPanelHit::ToggleCollapsed(item.node_id.clone()));
                }
            }
            return Some(LayerPanelHit::Layer(item.node_id.clone()));
        }
        None
    }

    pub(super) fn inner_layer_row(&self, rect: Rect, y: f32) -> Rect {
        if self.metrics.workbench {
            return Rect::xywh(
                rect.origin.x + 1.0,
                y,
                (rect.size.x - 2.0).max(0.0),
                self.metrics.layer_row_height,
            );
        }
        Rect::xywh(
            rect.origin.x + 6.0,
            y + 2.0,
            rect.size.x - 12.0,
            self.metrics.layer_row_height - 4.0,
        )
    }
}
