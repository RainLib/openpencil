//! `PropertyPanel` hit-testing — action dispatch, focusable input
//! rows, hover indices, and the popover-priority ladder that lets
//! floating surfaces win over the scrolling panel body.
//!
//! Split out of `property_panel.rs` to keep both files under the
//! openpencil 800-line cap.

use super::{EffectAddMenuHit, PropertyPanel, PropertyPanelAction};
use crate::widgets::property_panel_interactions::InteractionMenuHit;
use crate::widgets::property_panel_sections as sections;
use crate::{Point2D, Rect};
use jian_widgets::components::select::SelectHit;
use op_editor_core::PropertyFocus;

impl PropertyPanel {
    pub(super) fn variant_dropdown_layout(
        &self,
        panel: Rect,
    ) -> Option<crate::widgets::property_panel_variants::dropdown::Layout<'_>> {
        if !matches!(
            self.component_variants,
            crate::widgets::property_panel_variants::VariantView::Choice { menu: Some(_), .. }
        ) || self.tab != op_editor_core::PropertyTab::Design
        {
            return None;
        }
        let visible = self.visible_sections();
        let scrolled = self.scrolled_rect(panel);
        let alignment = super::move_alignment::aggregate_section(scrolled, visible);
        let mut y = super::move_alignment::aggregate_body_y(scrolled, alignment);
        if visible.create_component {
            y += crate::widgets::property_panel_inputs::create_component_block_height(
                visible.component_button,
            );
        }
        let pinned = self.pinned_height();
        let viewport = Rect::xywh(
            panel.origin.x,
            panel.origin.y + pinned,
            panel.size.x,
            panel.size.y - pinned,
        );
        crate::widgets::property_panel_variants::dropdown::layout(
            &self.component_variants,
            Point2D::new(scrolled.origin.x, y),
            panel.size.x,
            viewport,
        )
    }

    /// Whether a physical point is in the Code tab's horizontal framework
    /// strip. Native touch arbitration uses this one bounded query instead of
    /// duplicating the panel's density coordinate mapping.
    pub fn code_framework_strip_contains(&self, panel_rect: Rect, point: Point2D) -> bool {
        if !matches!(self.tab, op_editor_core::PropertyTab::Code) || !panel_rect.contains(point) {
            return false;
        }
        let logical_rect = self.logical_rect(panel_rect);
        let logical_point = self.logical_point(panel_rect, point);
        let (top, bottom) = crate::widgets::property_panel_code::framework_row_band_for(
            logical_rect.origin.y,
            self.density_scale > 1.0,
        );
        logical_point.y >= top && logical_point.y <= bottom
    }

    /// Map a physical surface point over the Code tab to its hover state.
    /// The panel-owned Codegen snapshot already carries logical scroll offsets.
    pub(crate) fn code_hover_at(
        &self,
        panel_rect: Rect,
        point: Point2D,
    ) -> (
        Option<op_editor_core::codegen::Framework>,
        Option<op_editor_core::codegen::CodegenHover>,
    ) {
        if !matches!(self.tab, op_editor_core::PropertyTab::Code) {
            return (None, None);
        }
        crate::widgets::property_panel_code::code_hover_at_with_locale_for_touch(
            self.logical_rect(panel_rect),
            &self.codegen,
            self.logical_point(panel_rect, point),
            self.locale,
            self.density_scale > 1.0,
        )
    }

    /// Map a physical surface point inside the generated-code preview to a
    /// byte offset. Hosts use this for caret placement and selection drags.
    pub fn code_text_offset_at(&self, panel_rect: Rect, point: Point2D) -> Option<usize> {
        if !matches!(self.tab, op_editor_core::PropertyTab::Code) {
            return None;
        }
        crate::widgets::property_panel_code::code_text_offset_at(
            self.logical_rect(panel_rect),
            &self.codegen,
            self.logical_point(panel_rect, point),
        )
    }

    /// Hit-test the flex / size buttons + checkboxes. Returns the
    /// action the host should dispatch, or `None` if the cursor
    /// missed every clickable shape. Called AFTER `hit_test` so
    /// text inputs win over the action rects they overlap with.
    pub fn hit_test_action(&self, panel_rect: Rect, point: Point2D) -> Option<PropertyPanelAction> {
        self.hit_test_action_logical(
            self.logical_rect(panel_rect),
            self.logical_point(panel_rect, point),
        )
    }

    fn hit_test_action_logical(
        &self,
        panel_rect: Rect,
        point: Point2D,
    ) -> Option<PropertyPanelAction> {
        if let Some(menu) = self.variant_dropdown_layout(panel_rect) {
            if panel_rect.contains(point) {
                if let Some(action) = menu.action_at(point) {
                    return Some(PropertyPanelAction::ComponentVariant(action));
                }
                return (!menu.contains(point)).then_some(PropertyPanelAction::ComponentVariant(
                    crate::widgets::property_panel_variants::VariantAction::CloseChoice,
                ));
            }
        }
        if let Some(layout) = self.ascii_motion_layout(panel_rect) {
            return layout.action_at(self, point);
        }
        // Design / Code tab strip — clickable on either tab, incl. multi-select.
        if let Some(tab) = self.tab_at_logical(panel_rect, point) {
            return Some(PropertyPanelAction::SetPropertyTab(tab));
        }
        if self.scale.is_some() {
            return self
                .point_in_section_viewport(panel_rect, point)
                .then(|| self.scale_action_at(self.scrolled_rect(panel_rect), point))
                .flatten();
        }
        if self.is_multi && self.mixed.is_none() {
            // Only the supported alignment row and component-origin grouping
            // take actions in the otherwise inert aggregate body.
            if self.tab != op_editor_core::PropertyTab::Design
                || !self.point_in_section_viewport(panel_rect, point)
            {
                return None;
            }
            let rect = self.scrolled_rect(panel_rect);
            let alignment = super::move_alignment::aggregate_section(rect, self.visible_sections());
            if let Some(action) = alignment.and_then(|row| {
                row.actions()
                    .find_map(|(action, hit)| hit.contains(point).then_some(action))
            }) {
                return Some(action);
            }
            let y = super::move_alignment::aggregate_body_y(rect, alignment);
            return self.component_variants.rows().create_action_at(
                rect.origin.x,
                y,
                rect.size.x,
                point,
            );
        }
        if matches!(self.tab, op_editor_core::PropertyTab::Code) {
            return crate::widgets::property_panel_code::code_action_hit_with_locale_for_touch(
                panel_rect,
                &self.codegen,
                point,
                self.locale,
                self.density_scale > 1.0,
            );
        }
        if self.page_only {
            return self.page_action_at(panel_rect, point);
        }
        if self.image_fill_popover_open {
            if let Some(action) = sections::image_fill_popover_action_at(
                self.scrolled_rect(panel_rect),
                self.visible_sections(),
                &self.snapshot,
                point,
            ) {
                return Some(action);
            }
        }
        if self.compositing_picker.open {
            match self.compositing_picker_hit_logical(panel_rect, point) {
                SelectHit::Row(index) => {
                    if let Some(target) = self.compositing_picker_target {
                        return crate::widgets::property_panel_compositing::action_for_row(
                            target, index,
                        );
                    }
                }
                SelectHit::Inside => return None,
                SelectHit::Outside => {}
            }
        }
        // Image Search / Generate popovers — overlay controls win
        // over everything beneath them (they extend out of the rail).
        if self.image_panel.search_open || self.image_panel.generate_open {
            if let Some(action) =
                crate::widgets::property_panel_image_assets::image_popover_action_at(
                    self.scrolled_rect(panel_rect),
                    self.visible_sections(),
                    &self.image_panel,
                    self.image_gen_profile.as_ref(),
                    point,
                )
            {
                return Some(action);
            }
        }
        // Font-family picker rows (searchable overlay).
        if self.font_picker.open {
            let entries = self.font_picker_entries();
            if let Some(action) = crate::widgets::property_panel_typography::font_picker_action_at(
                self.scrolled_rect(panel_rect),
                self.visible_sections(),
                &entries,
                self.font_import_supported,
                &self.font_picker,
                point,
            ) {
                return Some(action);
            }
        }
        if self.fill_type_picker.open {
            match self.fill_type_picker_hit_logical(panel_rect, point) {
                SelectHit::Row(idx) => {
                    return crate::widgets::property_panel_fill_picker::action_for_row(
                        self.fill_type_picker_index,
                        idx,
                        self.fill_type_picker_shader_sources,
                    );
                }
                SelectHit::Inside => return None,
                SelectHit::Outside => {}
            }
        }
        // Effects "+" add-menu: when open, its rows win over the panel
        // body; clicks inside its chrome are swallowed.
        if self.effect_add_picker_open {
            match self.effect_add_menu_hit_logical(panel_rect, point) {
                EffectAddMenuHit::Row(action) => return Some(action),
                EffectAddMenuHit::Inside => return None,
                EffectAddMenuHit::Outside => {}
            }
        }
        if self.interaction_menu_open {
            match self.interaction_menu_hit_logical(panel_rect, point) {
                InteractionMenuHit::Row(action) => return Some(action),
                InteractionMenuHit::Inside => return None,
                InteractionMenuHit::Outside => {}
            }
        }
        if !self.point_in_section_viewport(panel_rect, point) {
            return None;
        }
        let scrolled = self.scrolled_rect(panel_rect);
        let component_block_y = scrolled.origin.y
            + crate::widgets::property_panel_inputs::TAB_HEIGHT
            + crate::widgets::property_panel_inputs::HEADER_HEIGHT;
        if let Some(index) = crate::widgets::property_panel_instance::option_index_at(
            scrolled.origin.x,
            component_block_y,
            scrolled.size.x,
            self.visible_sections().component_button,
            point,
        ) {
            if let Some(option) = self.instance_component_options.get(index) {
                return Some(PropertyPanelAction::SetInstanceComponent(option.id.clone()));
            }
        }
        let rects = sections::action_button_rects_with_fill_picker(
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
        );
        // Picker rows live in `rects` AFTER the dropdown rect, so
        // a row hit takes priority — `rev()` makes the picker rows
        // tested first and short-circuits before the dropdown
        // toggle, otherwise clicking a row would just re-toggle.
        for (action, rect) in rects.into_iter().rev() {
            if (rect).contains(point) {
                if matches!(action, PropertyPanelAction::OpenInnerShadow(_))
                    && !self.can_add_inner_shadow
                {
                    return None;
                }
                if let PropertyPanelAction::AdjustEffectParam { effect, field, .. } = &action {
                    return Some(PropertyPanelAction::AdjustEffectParam {
                        effect: *effect,
                        field: *field,
                        new_value: crate::widgets::property_panel_effects::slider_value(
                            rect, point.x,
                        ),
                    });
                }
                return Some(action);
            }
        }
        None
    }

    /// Row index of the open Export select popup under `point`, or
    /// `None` when no popup is open / the cursor is off every row.
    /// The index counts only the option rows (`SetExportScale` /
    /// `SetExportFormat`), matching `paint_select_popup`'s row walk,
    /// so it can drive the popup's hover highlight.
    pub fn export_picker_row_at(&self, panel_rect: Rect, point: Point2D) -> Option<usize> {
        self.export_picker_row_at_logical(
            self.logical_rect(panel_rect),
            self.logical_point(panel_rect, point),
        )
    }

    fn export_picker_row_at_logical(&self, panel_rect: Rect, point: Point2D) -> Option<usize> {
        if !self.export_scale_picker_open && !self.export_format_picker_open {
            return None;
        }
        if !self.point_in_section_viewport(panel_rect, point) {
            return None;
        }
        sections::action_button_rects_with_fill_picker(
            self.scrolled_rect(panel_rect),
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
        .filter(|(a, _)| {
            matches!(
                a,
                PropertyPanelAction::SetExportScale(_) | PropertyPanelAction::SetExportFormat(_)
            )
        })
        .position(|(_, rect)| (rect).contains(point))
    }

    pub fn image_adjustment_drag_action(
        &self,
        panel_rect: Rect,
        field: op_editor_core::ImageAdjustmentField,
        x: f32,
    ) -> Option<PropertyPanelAction> {
        let point = self.logical_point(panel_rect, Point2D::new(x, panel_rect.origin.y));
        let panel_rect = self.logical_rect(panel_rect);
        if self.is_multi || !self.image_fill_popover_open {
            return None;
        }
        sections::image_fill_popover_adjustment_action_for_drag(
            self.scrolled_rect(panel_rect),
            self.visible_sections(),
            &self.snapshot,
            field,
            point.x,
        )
    }

    pub fn effect_radius_drag_action(
        &self,
        panel_rect: Rect,
        effect_index: usize,
        x: f32,
    ) -> Option<PropertyPanelAction> {
        let point = self.logical_point(panel_rect, Point2D::new(x, panel_rect.origin.y));
        let panel_rect = self.logical_rect(panel_rect);
        if self.is_multi {
            return None;
        }
        sections::action_button_rects_with_fill_picker(
            self.scrolled_rect(panel_rect),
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
        .find_map(|(action, rect)| match action {
            PropertyPanelAction::AdjustEffectParam { effect, field, .. }
                if effect == effect_index =>
            {
                Some(PropertyPanelAction::AdjustEffectParam {
                    effect,
                    field,
                    new_value: crate::widgets::property_panel_effects::slider_value(rect, point.x),
                })
            }
            _ => None,
        })
    }

    pub fn image_fill_popover_contains(&self, panel_rect: Rect, point: Point2D) -> bool {
        self.image_fill_popover_contains_logical(
            self.logical_rect(panel_rect),
            self.logical_point(panel_rect, point),
        )
    }

    fn image_fill_popover_contains_logical(&self, panel_rect: Rect, point: Point2D) -> bool {
        !self.is_multi
            && self.image_fill_popover_open
            && sections::image_fill_popover_contains(
                self.scrolled_rect(panel_rect),
                self.visible_sections(),
                &self.snapshot,
                point,
            )
    }

    /// Focusable Tile-scale input inside the floating image-fill
    /// editor. Hosts call this before the rail's regular input walker
    /// because the popover can extend left over the canvas.
    pub fn image_fill_popover_input_at(
        &self,
        panel_rect: Rect,
        point: Point2D,
    ) -> Option<PropertyFocus> {
        let point = self.logical_point(panel_rect, point);
        let panel_rect = self.logical_rect(panel_rect);
        if self.is_multi || !self.image_fill_popover_open {
            return None;
        }
        sections::image_fill_popover_input_at(
            self.scrolled_rect(panel_rect),
            self.visible_sections(),
            &self.snapshot,
            point,
        )
    }

    // Font-picker / image-popover overlay accessors (entries,
    // contains, hover index, max scroll) live in
    // `property_panel_overlay_hit.rs` — same `impl PropertyPanel`,
    // split for the 800-line cap.

    /// Hit-test the panel at `point` and return which input row
    /// (if any) contains the click. The layout walk mirrors the
    /// per-kind section filtering applied in `paint`, so rects
    /// after a skipped section don't drift out of alignment.
    pub fn hit_test(&self, panel_rect: Rect, point: Point2D) -> Option<PropertyFocus> {
        let point = self.logical_point(panel_rect, point);
        let panel_rect = self.logical_rect(panel_rect);
        if panel_rect.contains(point) && self.variant_dropdown_layout(panel_rect).is_some() {
            return None;
        }
        if let Some(layout) = self.ascii_motion_layout(panel_rect) {
            return panel_rect
                .contains(point)
                .then(|| layout.focus_at(point))
                .flatten();
        }
        if self.is_multi && self.mixed.is_none() && self.scale.is_none() {
            // Inputs inert in v1 multi-select aggregate view.
            return None;
        }
        if matches!(self.tab, op_editor_core::PropertyTab::Code) {
            // The Code tab paints no Design input rows — a click must
            // not focus an invisible input (paint + hit-test agree).
            return None;
        }
        if self.page_only {
            return self.page_input_at(panel_rect, point);
        }
        if self.shape.is_some_and(|profile| profile.editable)
            && super::shape::name_rect(panel_rect).contains(point)
            && panel_rect.contains(point)
        {
            return Some(PropertyFocus::NodeName);
        }
        if !self.point_in_section_viewport(panel_rect, point) {
            return None;
        }
        if self.primary_linear_editor
            && self.scale.is_none()
            && self.shape.is_none()
            && !self.aggregate_move_alignment()
        {
            let scrolled = self.scrolled_rect(panel_rect);
            if super::super::primary_gradient::name_rect(
                scrolled,
                scrolled.origin.y + self.pinned_height(),
            )
            .contains(point)
            {
                return Some(PropertyFocus::NodeName);
            }
        }
        if self.scale.is_some() {
            return self.scale_input_at(self.scrolled_rect(panel_rect), point);
        }
        for (focus, rect) in sections::editable_input_rects_with_interactions(
            self.scrolled_rect(panel_rect),
            self.visible_sections(),
            &self.snapshot.fills,
            &self.snapshot.effects,
            &self.snapshot.interactions,
        ) {
            if rect.contains(point)
                && !self.path_stroke.as_ref().is_some_and(|profile| {
                    !profile.layout.editable && super::path_stroke::owns_field(focus)
                })
            {
                return Some(focus);
            }
        }
        None
    }

    /// Index into `action_button_rects_with_fill_picker` of the action
    /// button under `point`, or `None`. Design-tab single-select only —
    /// drives the per-button `theme.button_hover` wash. Shares the
    /// walker geometry with `hit_test_action` + paint so it can't drift.
    pub fn action_hover_index(&self, panel_rect: Rect, point: Point2D) -> Option<usize> {
        self.action_hover_index_logical(
            self.logical_rect(panel_rect),
            self.logical_point(panel_rect, point),
        )
    }

    fn action_hover_index_logical(&self, panel_rect: Rect, point: Point2D) -> Option<usize> {
        if (self.is_multi && !self.move_alignment)
            || matches!(self.tab, op_editor_core::PropertyTab::Code)
        {
            return None;
        }
        if self.page_only || self.scale.is_some() || self.ascii_motion.is_some() {
            return None;
        }
        if self.fill_type_picker.open
            && !matches!(
                self.fill_type_picker_hit_logical(panel_rect, point),
                SelectHit::Outside
            )
        {
            return None;
        }
        if self.compositing_picker_contains_logical(panel_rect, point) {
            return None;
        }
        if !self.point_in_section_viewport(panel_rect, point) {
            return None;
        }
        sections::action_button_rects_with_fill_picker(
            self.scrolled_rect(panel_rect),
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
        .iter()
        .position(|(action, r)| {
            (!self.is_multi
                || matches!(
                    action,
                    PropertyPanelAction::Shape(super::shape::ShapeAction::Align(_))
                ))
                && r.contains(point)
        })
    }

    /// Pinned Design / Code tab under the cursor.
    pub fn tab_hover_at(
        &self,
        panel_rect: Rect,
        point: Point2D,
    ) -> Option<op_editor_core::PropertyTab> {
        let point = self.logical_point(panel_rect, point);
        let panel_rect = self.logical_rect(panel_rect);
        self.tab_at_logical(panel_rect, point)
    }

    fn tab_at_logical(
        &self,
        panel_rect: Rect,
        point: Point2D,
    ) -> Option<op_editor_core::PropertyTab> {
        if self.aggregate_move_alignment() {
            return (self.code_tab_available
                && super::move_alignment::code_rect(panel_rect).contains(point))
            .then_some(op_editor_core::PropertyTab::Code);
        }
        if self.content_sized() {
            return None;
        }
        sections::tab_strip_hit(
            &self.labels,
            panel_rect.origin.x,
            panel_rect.origin.y,
            point,
            self.snapshot.widget.is_some(),
            self.code_tab_available,
            self.density_scale > 1.0,
        )
    }
}
