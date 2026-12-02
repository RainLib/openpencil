//! Floating-menu geometry + hit-testing for the `PropertyPanel` —
//! the Effects "+" add-menu and the Interactions dropdown menus.
//!
//! Split out of `property_panel.rs` to keep both files under the
//! openpencil 800-line cap.

use super::{EffectAddMenuHit, PropertyPanel, PropertyPanelAction};
use crate::widgets::property_panel_interactions::{InteractionMenuHit, InteractionMenuLayout};
use crate::widgets::property_panel_sections as sections;
use crate::{Point2D, Rect};

impl PropertyPanel {
    pub(crate) fn effect_add_options(
        &self,
    ) -> crate::widgets::property_panel_effects::EffectAddOptions {
        crate::widgets::property_panel_effects::EffectAddOptions {
            inner_shadow: self.can_add_inner_shadow,
            shader: self.can_add_effect_shader && self.density_scale <= 1.0,
        }
    }

    /// Hit-test the Effects "+" add-menu against `point` (panel space).
    /// `Row` = a choice was clicked, `Inside` = swallow (keep open),
    /// `Outside` = dismiss. Only meaningful while the menu is open.
    pub fn effect_add_menu_hit(&self, panel_rect: Rect, point: Point2D) -> EffectAddMenuHit {
        self.effect_add_menu_hit_logical(
            self.logical_rect(panel_rect),
            self.logical_point(panel_rect, point),
        )
    }

    pub(super) fn effect_add_menu_hit_logical(
        &self,
        panel_rect: Rect,
        point: Point2D,
    ) -> EffectAddMenuHit {
        let Some(menu) = self.effect_add_menu_rect_logical(panel_rect) else {
            return EffectAddMenuHit::Outside;
        };
        for (action, row) in self.effect_add_menu_rows(menu) {
            if row.contains(point) {
                return EffectAddMenuHit::Row(action);
            }
        }
        if menu.contains(point) {
            EffectAddMenuHit::Inside
        } else {
            EffectAddMenuHit::Outside
        }
    }

    /// Exact painted bounds of the open Effects add-menu, including its
    /// padded chrome. Hosts use this as the O(1) ownership/occlusion test;
    /// deriving it here keeps popup paint, hit, and hover geometry identical.
    pub fn effect_add_menu_rect(&self, panel_rect: Rect) -> Option<Rect> {
        let logical = self.logical_rect(panel_rect);
        self.effect_add_menu_rect_logical(logical)
            .map(|rect| self.physical_rect(logical, rect))
    }

    pub(crate) fn effect_add_menu_rect_logical(&self, panel_rect: Rect) -> Option<Rect> {
        if !self.effect_add_picker_open || self.ascii_motion.is_some() {
            return None;
        }
        let trigger = self.effect_add_button_rect(self.scrolled_rect(panel_rect))?;
        let mut menu = crate::widgets::property_panel_effects::effect_add_menu_rect(
            trigger,
            self.effect_add_options(),
        );
        if self.content_sized() {
            let viewport = self.scrolling_viewport(panel_rect);
            let bottom = viewport.origin.y + viewport.size.y;
            if trigger.origin.y >= bottom || trigger.origin.y + trigger.size.y <= viewport.origin.y
            {
                return None;
            }
            if menu.origin.y + menu.size.y > bottom {
                menu.origin.y = (trigger.origin.y - menu.size.y)
                    .min(bottom - menu.size.y)
                    .max(viewport.origin.y);
            }
            menu.size.x = menu.size.x.min(viewport.size.x);
            menu.origin.x = menu.origin.x.max(viewport.origin.x);
        }
        Some(menu)
    }

    /// Whether `point` lies anywhere inside the open Effects add-menu chrome.
    pub fn effect_add_menu_contains(&self, panel_rect: Rect, point: Point2D) -> bool {
        self.effect_add_menu_rect(panel_rect)
            .is_some_and(|menu| menu.contains(point))
    }

    /// Row index under `point` in the open Effects add-menu — drives the
    /// hover highlight (mirrors [`Self::export_picker_row_at`]).
    pub fn effect_add_menu_row_at(&self, panel_rect: Rect, point: Point2D) -> Option<usize> {
        let point = self.logical_point(panel_rect, point);
        let panel_rect = self.logical_rect(panel_rect);
        let menu = self.effect_add_menu_rect_logical(panel_rect)?;
        self.effect_add_menu_rows(menu)
            .into_iter()
            .position(|(_, row)| row.contains(point))
    }

    pub(crate) fn effect_add_menu_rows(&self, menu: Rect) -> Vec<(PropertyPanelAction, Rect)> {
        crate::widgets::property_panel_effects::effect_add_menu_row_rects(
            menu,
            self.effect_add_options(),
        )
    }

    /// The scroll offset that brings Motion row `index` to the top of the
    /// section viewport (just under the tab strip), clamped to the
    /// content. `None` when the row is not laid out.
    pub(crate) fn motion_row_scroll(&self, panel_rect: Rect, index: usize) -> Option<f32> {
        let logical = self.logical_rect(panel_rect);
        let row = sections::action_button_rects_with_fill_picker(
            logical,
            self.visible_sections(),
            &self.snapshot.effects,
            &self.snapshot.fills,
            &self.snapshot.interactions,
            self.fill_type_picker.open,
            self.fill_type_picker_index,
            self.font_picker.open,
            self.font_weight_picker_open,
            self.export_scale_picker_open,
            self.export_format_picker_open,
            self.padding_mode_popover_open,
        )
        .into_iter()
        .find(|(action, _)| *action == PropertyPanelAction::ToggleMotionRow(index))?
        .1;
        let top = self.pinned_height() + 8.0;
        let max = (self.logical_content_height(logical) - logical.size.y).max(0.0);
        let offset = (row.origin.y - logical.origin.y - top).clamp(0.0, max);
        Some(self.physical_length(offset))
    }

    /// The Effects section "+" button rect — `scrolled` is the already
    /// scroll-adjusted panel rect (`scrolled_rect`). The anchor the
    /// add-menu popover drops from.
    pub(crate) fn effect_add_button_rect(&self, scrolled: Rect) -> Option<Rect> {
        sections::action_button_rects_with_fill_picker(
            scrolled,
            self.visible_sections(),
            &self.snapshot.effects,
            &self.snapshot.fills,
            &self.snapshot.interactions,
            self.fill_type_picker.open,
            self.fill_type_picker_index,
            self.font_picker.open,
            self.font_weight_picker_open,
            self.export_scale_picker_open,
            self.export_format_picker_open,
            self.padding_mode_popover_open,
        )
        .into_iter()
        .find(|(a, _)| matches!(a, PropertyPanelAction::ToggleEffectAddPicker))
        .map(|(_, r)| r)
    }

    /// Rows of the open Interactions menu (empty when closed).
    pub(crate) fn interaction_menu_rows(&self) -> Vec<(PropertyPanelAction, String)> {
        match &self.interaction_menu_target {
            Some(target) if self.interaction_menu_open => {
                crate::widgets::property_panel_interactions::interaction_menu_rows(
                    self.locale,
                    target,
                    &self.snapshot.interactions,
                    &self.interaction_ctx,
                )
            }
            _ => Vec::new(),
        }
    }

    /// Paint and hit-testing share the clipped menu viewport and scroll.
    pub(crate) fn interaction_menu_layout(
        &self,
        panel_rect: Rect,
    ) -> Option<InteractionMenuLayout> {
        let anchor = self.interaction_menu_anchor_rect(self.scrolled_rect(panel_rect))?;
        let viewport = self.scrolling_viewport(panel_rect);
        if viewport.size.y <= 0.0
            || anchor.origin.y >= viewport.origin.y + viewport.size.y
            || anchor.origin.y + anchor.size.y <= viewport.origin.y
        {
            return None;
        }
        let rows = self.interaction_menu_rows();
        if rows.is_empty() {
            return None;
        }
        let menu = crate::widgets::property_panel_interactions::interaction_menu_rect(
            anchor,
            rows.len(),
            viewport,
        );
        let offset = self.logical_length(self.interaction_menu_scroll);
        Some(InteractionMenuLayout::new(menu, rows, offset))
    }

    /// Wheel events over the popup stay with it, even at the scroll limits.
    pub(crate) fn interaction_menu_scroll_limit(
        &self,
        panel_rect: Rect,
        point: Point2D,
    ) -> Option<f32> {
        let point = self.logical_point(panel_rect, point);
        let layout = self.interaction_menu_layout(self.logical_rect(panel_rect))?;
        layout
            .rect
            .contains(point)
            .then(|| self.physical_length(layout.max_scroll()))
    }

    /// Hit-test the open Interactions menu against `point` (panel space).
    pub fn interaction_menu_hit(&self, panel_rect: Rect, point: Point2D) -> InteractionMenuHit {
        self.interaction_menu_hit_logical(
            self.logical_rect(panel_rect),
            self.logical_point(panel_rect, point),
        )
    }

    pub(super) fn interaction_menu_hit_logical(
        &self,
        panel_rect: Rect,
        point: Point2D,
    ) -> InteractionMenuHit {
        let Some(layout) = self.interaction_menu_layout(panel_rect) else {
            return InteractionMenuHit::Outside;
        };
        if let Some(index) = layout.row_at(point) {
            return InteractionMenuHit::Row(layout.rows[index].0.clone());
        }
        if layout.rect.contains(point) {
            InteractionMenuHit::Inside
        } else {
            InteractionMenuHit::Outside
        }
    }

    /// Row index under `point` in the open Interactions menu — drives
    /// the hover highlight.
    pub fn interaction_menu_row_at(&self, panel_rect: Rect, point: Point2D) -> Option<usize> {
        let point = self.logical_point(panel_rect, point);
        let panel_rect = self.logical_rect(panel_rect);
        self.interaction_menu_layout(panel_rect)?.row_at(point)
    }

    /// The rect of the dropdown row that opened the current menu.
    pub(crate) fn interaction_menu_anchor_rect(&self, scrolled: Rect) -> Option<Rect> {
        let target = self.interaction_menu_target.as_ref()?;
        sections::action_button_rects_with_fill_picker(
            scrolled,
            self.visible_sections(),
            &self.snapshot.effects,
            &self.snapshot.fills,
            &self.snapshot.interactions,
            self.fill_type_picker.open,
            self.fill_type_picker_index,
            self.font_picker.open,
            self.font_weight_picker_open,
            self.export_scale_picker_open,
            self.export_format_picker_open,
            self.padding_mode_popover_open,
        )
        .into_iter()
        .find(|(a, _)| matches!(a, PropertyPanelAction::ToggleInteractionMenu(t) if t == target))
        .map(|(_, r)| r)
    }
}
