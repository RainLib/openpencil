//! `PropertyPanel` painting — the `Widget` impl (tab strip, section
//! stack, action feedback wash, every anchored popover) plus the
//! out-of-rail overlay pass hosts call late in composition.
//!
//! Split out of `property_panel.rs` to keep both files under the
//! openpencil 800-line cap.

use super::{
    action_wash_rect, shape::ShapeLayout, shape_paint, shape_style, PropertyPanel,
    PropertyPanelAction,
};
use crate::widgets::button::paint_button_feedback_wash;
use crate::widgets::property_panel_sections as sections;
use crate::widgets::{LayoutBox, LayoutCx, PaintCx, Widget, WidgetId};
use crate::{Point2D, Rect};

impl Widget for PropertyPanel {
    fn id(&self) -> WidgetId {
        self.id
    }

    fn layout(&self, cx: &LayoutCx) -> LayoutBox {
        // Vertical extent is "as much as you give me" — the host
        // clips at the rail rect. Reporting 800 here is just a
        // placeholder for the abstract widget tree.
        LayoutBox {
            rect: Rect {
                origin: Point2D::new(0.0, 0.0),
                size: Point2D::new(cx.available_width, 800.0),
            },
        }
    }

    fn paint(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        let rect = self.begin_density_paint(cx.backend, rect);
        let floating = self.density_scale <= 1.0;
        if floating {
            crate::widgets::editor_panel_chrome::begin_card(cx.backend, rect, 14.0);
            cx.backend
                .fill_rect(rect, self.theme.editor_panel_colors().0);
        } else {
            cx.backend.fill_rect(rect, self.theme.card);
            cx.backend.fill_rect(
                Rect {
                    origin: rect.origin,
                    size: Point2D::new(1.0, rect.size.y),
                },
                self.theme.border,
            );
        }

        let x = rect.origin.x;
        let w = rect.size.x;
        // The Design / Code tab strip is pinned to the panel top —
        // painted fixed, above (and never scrolled with) the section
        // content.
        let edit_ctx = sections::EditContext {
            focus: self.focus,
            draft: self.draft.as_str(),
            input: &self.input,
            caret: self.caret_pos,
            select_all: self.select_all,
            now_ms: self.now_ms,
        };
        if let Some(pane) = self.ascii_motion_layout(rect) {
            pane.paint(cx, self, &edit_ctx);
            self.end_card(cx, rect, floating);
            return;
        }
        let tab_bottom = if self.content_sized() || self.aggregate_move_alignment() {
            self.paint_shape_header(cx, rect, &edit_ctx);
            rect.origin.y + self.base_pinned_height()
        } else {
            sections::paint_tab_strip(
                cx,
                &self.theme,
                &self.labels,
                sections::TabStripState {
                    active: self.tab,
                    hover: self.tab_hover,
                    show_interact: self.snapshot.widget.is_some(),
                    show_code: self.code_tab_available,
                    touch_controls: self.density_scale > 1.0,
                },
                x,
                rect.origin.y,
                w,
            )
        };
        if self.paint_scale_if_any(cx, rect, &edit_ctx) {
            self.end_card(cx, rect, floating);
            return;
        }
        let caps = self.capabilities();
        if matches!(self.tab, op_editor_core::PropertyTab::Code) {
            crate::widgets::property_panel_code::paint_code_panel_in_panel_with_locale_pressed_and_touch(
                cx,
                &self.theme,
                &self.codegen,
                self.locale,
                rect,
                self.now_ms,
                self.codegen_pressed,
                self.density_scale > 1.0,
            );
            self.end_card(cx, rect, floating);
            return;
        }
        if self.page_only {
            cx.backend.save();
            cx.backend.clip_rect(Rect {
                origin: Point2D::new(x, tab_bottom),
                size: Point2D::new(w, (rect.origin.y + rect.size.y - tab_bottom).max(0.0)),
            });
            crate::widgets::property_panel_page::paint_page_inspector(
                cx,
                &self.theme,
                &edit_ctx,
                self.locale,
                &self.page_name,
                self.page_background.as_deref(),
                rect,
            );
            cx.backend.restore();
            self.end_card(cx, rect, floating);
            return;
        }
        if let (Some(browser), Some(area)) = (&self.browser, self.browser_rect(rect)) {
            browser.paint(cx, &self.theme, area);
        }
        let tab_bottom = tab_bottom + self.browser_height();
        // Section content scrolls below the pinned tab strip; clip it
        // so a scrolled-up section can't paint over the tabs or bleed
        // onto the neighbouring rail. Overlays anchor to `scrolled`,
        // walker uses (it adds `TAB_HEIGHT`), so paint + hit-test of
        // the sections agree.
        cx.backend.save();
        cx.backend.clip_rect(Rect {
            origin: Point2D::new(x, tab_bottom),
            size: Point2D::new(w, (rect.origin.y + rect.size.y - tab_bottom).max(0.0)),
        });
        let scroll = self.effective_scroll(rect);
        let scrolled = self.scrolled_rect(rect);
        // Paint and hit testing share the scrolled origin, including when
        // Move alignment replaces the ordinary aggregate header.
        let shape_layout = ShapeLayout::new(scrolled, self.visible_sections());
        let mut y;
        let flex_section_y;
        if let Some(layout) = &shape_layout {
            self.paint_shape_prefix(cx, layout, &edit_ctx);
            y = layout.styles;
            flex_section_y = layout.flex;
        } else {
            y = self.paint_aggregate_start(cx, scrolled, tab_bottom - scroll, &edit_ctx);
            if self.visible_sections().create_component {
                y = crate::widgets::property_panel_instance::paint_component_block(
                    cx,
                    &self.theme,
                    &self.labels,
                    self.visible_sections().component_button,
                    &self.instance_component_options,
                    self.instance_component_target.as_deref(),
                    tab_bottom,
                    rect.origin.y + rect.size.y,
                    x,
                    y,
                    w,
                );
            }
            y = crate::widgets::property_panel_variants::paint(
                cx,
                &self.theme,
                &self.component_variants,
                &edit_ctx,
                self.locale,
                x,
                y,
                w,
            );
            let visible = self.visible_sections();
            if let Some(section) = super::path_context::section(scrolled, visible) {
                super::path_context::paint(cx, self, section, &edit_ctx);
            }
            if let Some(section) = super::path_alignment::section(scrolled, visible) {
                super::path_alignment::paint(cx, self, section);
                y = section.bottom();
            }
            y = sections::paint_position_section(
                cx,
                &self.theme,
                &self.snapshot,
                &edit_ctx,
                &self.labels,
                self.snapshot.has_corner_radius,
                self.corner_expand_open,
                x,
                y,
                w,
            );
            flex_section_y = caps.flex_layout.then_some(y);
            if caps.flex_layout {
                y = crate::widgets::property_panel_flex::paint_flex_section(
                    cx,
                    &self.theme,
                    &self.snapshot,
                    &edit_ctx,
                    &self.labels,
                    self.locale,
                    self.padding_edit_mode,
                    self.density_scale > 1.0,
                    x,
                    y,
                    w,
                );
            }
            if caps.size_options {
                y = sections::paint_size_section(
                    cx,
                    &self.theme,
                    &self.snapshot,
                    &edit_ctx,
                    &self.labels,
                    self.size_flags,
                    self.snapshot.can_clip_content,
                    self.density_scale > 1.0,
                    x,
                    y,
                    w,
                );
            }
            if self.snapshot.icon.is_some() {
                y = crate::widgets::property_panel_icon::paint_icon_section(
                    cx,
                    &self.theme,
                    &self.snapshot,
                    self.locale,
                    x,
                    y,
                    w,
                );
            }
            if caps.text && self.snapshot.text.is_some() {
                y = crate::widgets::property_panel_text::paint_text_section(
                    cx,
                    &self.theme,
                    &self.snapshot,
                    &edit_ctx,
                    self.locale,
                    self.density_scale > 1.0,
                    x,
                    y,
                    w,
                );
            }
            if self.snapshot.widget.is_some() {
                y = crate::widgets::property_panel_widget::paint_widget_section(
                    cx,
                    &self.theme,
                    &self.snapshot,
                    &edit_ctx,
                    self.locale,
                    x,
                    y,
                    w,
                );
            }
            if caps.image && self.snapshot.is_image_node {
                y = crate::widgets::property_panel_image_node::paint_image_node_section(
                    cx,
                    &self.theme,
                    &self.snapshot,
                    self.image_panel_view
                        .as_ref()
                        .and_then(|v| v.warning.as_ref()),
                    self.locale,
                    x,
                    y,
                    w,
                );
            }
            if caps.image && self.snapshot.video.is_some() {
                y = crate::widgets::property_panel_video::paint_video_section(
                    cx,
                    &self.theme,
                    &self.snapshot,
                    &edit_ctx,
                    self.locale,
                    x,
                    y,
                    w,
                );
            }
            if self.snapshot.generator.is_some() {
                y = crate::widgets::property_panel_generator::paint_generator_section(
                    cx,
                    &self.theme,
                    &self.snapshot,
                    &edit_ctx,
                    self.locale,
                    x,
                    y,
                    w,
                );
            }
            if let Some(profile) = self.path_appearance {
                let section = super::path_appearance::Section::new(scrolled, y, profile);
                super::path_appearance::paint(cx, self, section, &edit_ctx);
                y = section.bottom();
            } else if caps.opacity {
                y = sections::paint_layer_section(
                    cx,
                    &self.theme,
                    &self.snapshot,
                    &self.labels,
                    &edit_ctx,
                    !self.is_multi,
                    self.density_scale > 1.0,
                    self.locale,
                    x,
                    y,
                    w,
                );
            }
        }
        if let Some(mixed) = &self.mixed {
            y = super::mixed::paint_fill_summary(cx, self, mixed, rect, y);
        } else if shape_layout.is_some() {
            y = shape_style::paint_fill(cx, self, rect, y, &edit_ctx);
        } else if caps.fill {
            y = sections::paint_fill_section(
                cx,
                &self.theme,
                &self.snapshot,
                &edit_ctx,
                &self.labels,
                self.primary_linear_editor,
                self.fill_type_picker.open,
                self.fill_variable_ref.as_deref(),
                self.color_variable_count > 0 || self.fill_variable_ref.is_some(),
                self.density_scale > 1.0,
                self.locale,
                x,
                y,
                w,
            );
        }
        if let Some(typography) = shape_layout.as_ref().and_then(ShapeLayout::typography) {
            typography.paint(cx, self, &edit_ctx);
            y = typography.bottom();
        }
        if let (Some(typography), Some(mixed)) = (
            shape_layout
                .as_ref()
                .and_then(ShapeLayout::mixed_typography),
            &self.mixed,
        ) {
            if let Some(stroke) = shape_layout.as_ref().and_then(ShapeLayout::mixed_stroke) {
                stroke.paint(cx, self, &mixed.stroke, &edit_ctx);
            }
            typography.paint(cx, self, mixed, &edit_ctx);
            y = typography.bottom();
        }
        if let Some(profile) = self
            .shape
            .filter(|profile| !profile.note && !profile.text() && !profile.mixed())
        {
            if profile.has_stroke {
                shape_paint::button_icon(
                    cx,
                    &self.theme,
                    shape_style::stroke_remove(rect, y),
                    crate::widgets::icons::Icon::Minus,
                    true,
                );
                y += shape_style::STYLE_TOP_INSET;
            } else {
                shape_paint::header_label(cx, &self.theme, rect, y, self.labels.stroke);
                shape_paint::button_icon(
                    cx,
                    &self.theme,
                    shape_style::plus(rect, y),
                    crate::widgets::icons::Icon::Plus,
                    true,
                );
                y += super::shape::COLLAPSED;
                shape_paint::divider(cx, &self.theme, rect, y);
            }
        }
        let stroke_section_y = y;
        if let Some(profile) = &self.path_stroke {
            y = super::path_stroke::paint_section(cx, self, profile, rect, y, &edit_ctx);
        } else if caps.stroke && self.shape.is_none_or(|profile| profile.has_stroke) {
            let open_cap = self.open_stroke_cap.is_some();
            let (bottom, cap_row) = crate::widgets::property_panel_stroke::paint_stroke_section(
                cx,
                &self.theme,
                &self.snapshot,
                &edit_ctx,
                &self.labels,
                self.stroke_variable_ref.as_deref(),
                self.color_variable_count > 0 || self.stroke_variable_ref.is_some(),
                x,
                y,
                w,
                self.stroke_edit_mode,
                open_cap,
            );
            y = bottom;
            if let Some(row) = cap_row {
                row.paint(cx, self);
            }
        }
        if shape_layout.is_some() && caps.effects && self.snapshot.effects.is_empty() {
            shape_paint::header_label(cx, &self.theme, rect, y, self.labels.effects);
            shape_paint::button_icon(
                cx,
                &self.theme,
                shape_style::plus(rect, y),
                crate::widgets::icons::Icon::Plus,
                true,
            );
            y += super::shape::COLLAPSED;
            shape_paint::divider(cx, &self.theme, rect, y);
        } else if caps.effects {
            if shape_layout.is_some() {
                y += shape_style::STYLE_TOP_INSET;
            }
            super::path_stroke::paint_effect_focus(cx, self, rect, y);
            y = sections::paint_effects_section(
                cx,
                &self.theme,
                &self.labels,
                &self.snapshot.effects,
                &edit_ctx,
                self.density_scale > 1.0,
                x,
                y,
                w,
            );
        }
        if caps.interactions && shape_layout.is_none() {
            y = crate::widgets::property_panel_motion::paint_motion_section(
                cx,
                &self.theme,
                &self.snapshot.interactions.motion,
                &edit_ctx,
                self.locale,
                x,
                y,
                w,
            );
            y = sections::paint_interactions_section(
                cx,
                &self.theme,
                &self.snapshot.interactions,
                &self.interaction_ctx,
                &edit_ctx,
                self.locale,
                x,
                y,
                w,
            );
        }
        if shape_layout.is_some() {
            shape_style::paint_code_and_export(cx, self, rect, y);
            self.paint_shape_scroll(cx, rect, scroll);
        } else if caps.export {
            let _ = sections::paint_export_section(
                cx,
                &self.theme,
                &self.labels,
                self.export_format,
                self.export_scale,
                x,
                y,
                w,
            );
        }
        // Base-action feedback belongs to the scrolling panel body. Paint it
        // before every floating menu so a stale hover/press wash can never be
        // composited over popup chrome. The menu-specific hover states below
        // then remain the sole feedback on the top-most surface.
        if self.action_hover.is_some() || self.action_pressed.is_some() {
            let rects = sections::action_button_rects_with_fill_picker(
                self.scrolled_rect(rect),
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
            if let Some(i) = self.action_hover {
                if let Some((action, r)) = rects.get(i) {
                    let wash = action_wash_rect(action, *r, &self.labels, self.locale, cx.backend);
                    paint_button_feedback_wash(
                        cx.backend,
                        &self.theme,
                        wash,
                        6.0,
                        true,
                        self.action_pressed == Some(i),
                    );
                    if matches!(action, PropertyPanelAction::ToggleCornerExpand) {
                        crate::widgets::property_panel_corner::paint_tooltip(
                            cx,
                            &self.theme,
                            *r,
                            self.labels.corner_per_corner,
                        );
                    }
                }
            }
            if let Some(i) = self.action_pressed {
                if self.action_hover != Some(i) {
                    if let Some((action, r)) = rects.get(i) {
                        let wash =
                            action_wash_rect(action, *r, &self.labels, self.locale, cx.backend);
                        paint_button_feedback_wash(cx.backend, &self.theme, wash, 6.0, false, true);
                    }
                }
            }
        }
        // Effects "+" add-menu overlay.
        if self.effect_add_picker_open {
            if let Some(menu) = self.effect_add_menu_rect_logical(rect) {
                crate::widgets::property_panel_effects::paint_effect_add_menu(
                    cx,
                    &self.theme,
                    &self.labels,
                    menu,
                    self.effect_add_menu_hover,
                    self.effect_add_options(),
                );
            }
        }
        // Interactions section's dropdown menu.
        if caps.interactions && self.interaction_menu_open {
            if let Some(menu) = self.interaction_menu_layout(rect) {
                crate::widgets::property_panel_interactions::paint_interaction_menu(
                    cx,
                    &self.theme,
                    &menu,
                    self.interaction_menu_hover,
                );
            }
        }
        // Fill-type picker overlay sits on top of everything below
        // the Fill section so it can extend past the section divider.
        if caps.fill && self.fill_type_picker.open {
            let fi = self.fill_type_picker_index;
            if let Some(action_rect) = sections::fill_type_toggle_action_rect(
                scrolled,
                self.visible_sections(),
                &self.snapshot.effects,
                &self.snapshot.fills,
                fi,
                self.fill_type_picker_shader_sources,
            ) {
                let viewport = self.scrolling_viewport(rect);
                let active = self
                    .snapshot
                    .fills
                    .get(fi)
                    .map(|f| f.fill_type)
                    .unwrap_or(self.fill_type);
                if self.fill_type_picker_shader_sources {
                    use crate::widgets::property_panel_shader_gallery as gallery;
                    gallery::paint(
                        cx,
                        &self.theme,
                        gallery::popup_rect(action_rect, viewport),
                        self.fill_type_picker.hover,
                        self.snapshot
                            .fills
                            .get(fi)
                            .and_then(|f| f.shader.as_ref())
                            .and_then(|s| s.choice),
                    );
                } else {
                    sections::paint_fill_type_picker(
                        cx,
                        &self.theme,
                        action_rect,
                        viewport,
                        &self.fill_type_picker,
                        active,
                        self.locale,
                    );
                }
            }
        }
        if caps.text && self.font_picker.open {
            if let Some(text) = self.snapshot.text.as_ref() {
                let entries = self.font_picker_entries();
                crate::widgets::property_panel_typography::paint_font_picker(
                    cx,
                    &self.theme,
                    scrolled,
                    self.visible_sections(),
                    self.locale,
                    &entries,
                    self.font_import_supported,
                    &self.font_picker_search,
                    &self.font_picker,
                    self.font_picker_import_hover,
                    &text.font_family,
                    self.now_ms,
                );
            }
        }
        if caps.text && self.font_weight_picker_open {
            if let Some(text) = self.snapshot.text.as_ref() {
                crate::widgets::property_panel_text::paint_font_weight_picker(
                    cx,
                    &self.theme,
                    scrolled,
                    self.visible_sections(),
                    self.locale,
                    text.font_weight,
                    self.font_weight_picker_hover,
                    self.font_weight_picker_pressed,
                );
            }
        }
        // Padding mode-selector popover — overlays the sections below
        // the gear. Anchored off the flex section's body top (after its
        // header), matching the y the action-rect walker passes to
        // `push_flex_action_rects`.
        let frame_details = shape_layout.as_ref().and_then(|layout| layout.frame_flex);
        if let Some(details) = frame_details.filter(|_| self.padding_mode_popover_open) {
            details.paint_popup(
                cx,
                &self.theme,
                self.locale,
                self.padding_edit_mode,
                self.padding_mode_popover_hover,
            );
        } else if let Some(flex_section_y) =
            flex_section_y.filter(|_| self.padding_mode_popover_open)
        {
            crate::widgets::property_panel_flex::paint_padding_mode_popover(
                cx,
                &self.theme,
                self.locale,
                self.padding_edit_mode,
                self.padding_mode_popover_hover,
                x,
                flex_section_y + crate::widgets::property_panel_inputs::SECTION_HEADER_HEIGHT,
                w,
                self.density_scale > 1.0,
            );
        }
        if caps.stroke && self.stroke_mode_popover_open && self.shape.is_none_or(|p| p.has_stroke) {
            crate::widgets::property_panel_stroke::paint_stroke_mode_popover(
                cx,
                &self.theme,
                self.locale,
                self.stroke_edit_mode,
                self.stroke_mode_popover_hover,
                x,
                stroke_section_y,
                w,
                self.density_scale > 1.0,
            );
        }
        if caps.export && (self.export_scale_picker_open || self.export_format_picker_open) {
            sections::paint_export_picker(
                cx,
                &self.theme,
                scrolled,
                self.visible_sections(),
                &self.snapshot.effects,
                &self.snapshot.fills,
                &self.snapshot.interactions,
                self.export_scale_picker_open,
                self.export_format_picker_open,
                self.export_scale,
                self.export_format,
                self.export_picker_hover,
            );
        }
        // The colour-variable picker paints as a floating popover over the
        // visible rail, so a long variable list scrolls inside its own
        // capped box instead of stretching the inspector.
        if let Some(layout) = self.color_variable_picker_layout_logical(rect) {
            crate::widgets::property_panel_color_variables::paint_color_variable_picker(
                cx,
                &self.theme,
                &layout,
                &self.color_variables,
                self.bound_color_variable_ref(),
                self.color_variable_picker_hover,
                self.locale,
            );
        }
        self.paint_compositing_picker(cx, rect);
        super::mixed_stroke_edges::paint_popup(self, cx, rect);
        if let Some(menu) = self.variant_dropdown_layout(rect) {
            menu.paint(cx, &self.theme);
        }
        cx.backend.restore();
        self.end_card(cx, rect, floating);
    }

    fn access_node(&self) -> accesskit::Node {
        let mut node = accesskit::Node::new(accesskit::Role::Group);
        node.set_label(if self.page_only {
            self.page_name.clone()
        } else {
            self.snapshot.kind.clone()
        });
        node
    }
}

impl PropertyPanel {
    fn end_card(&self, cx: &mut PaintCx<'_>, rect: Rect, floating: bool) {
        if floating {
            crate::widgets::editor_panel_chrome::end_card(cx.backend, rect, 14.0, &self.theme);
        }
        self.end_density_paint(cx.backend);
    }

    /// Paint inspector overlays that are allowed to extend out of the
    /// right rail. Hosts call this late in their composition pass so
    /// the image-fill / search / generate popovers sit above floating
    /// canvas controls.
    pub fn paint_overlays(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        if self.paint_scale_overlay_if_any(cx, rect) {
            return;
        }
        if self.page_only || self.ascii_motion.is_some() {
            return;
        }
        let caps = self.capabilities();
        if !(caps.fill || caps.image) {
            return;
        }
        // The Code tab paints no Design sections — none of the
        // Design-anchored popovers may float over it.
        if matches!(self.tab, op_editor_core::PropertyTab::Code) {
            return;
        }
        let rect = self.begin_density_paint(cx.backend, rect);
        let scroll = self.effective_scroll(rect);
        let scrolled = Rect {
            origin: Point2D::new(rect.origin.x, rect.origin.y - scroll),
            size: rect.size,
        };
        if self.image_fill_popover_open {
            let edit_ctx = sections::EditContext {
                focus: self.focus,
                draft: self.draft.as_str(),
                input: &self.input,
                caret: self.caret_pos,
                select_all: self.select_all,
                now_ms: self.now_ms,
            };
            sections::paint_image_fill_popover(
                cx,
                &self.theme,
                scrolled,
                self.visible_sections(),
                &self.snapshot,
                &edit_ctx,
                self.locale,
            );
        }
        if caps.image && self.image_panel.search_open {
            crate::widgets::property_panel_image_popovers::paint_search_popover(
                cx,
                &self.theme,
                scrolled,
                self.visible_sections(),
                &self.image_panel,
                self.locale,
                self.now_ms,
            );
        }
        if caps.image && self.image_panel.generate_open {
            crate::widgets::property_panel_image_popovers::paint_generate_popover(
                cx,
                &self.theme,
                scrolled,
                self.visible_sections(),
                &self.image_panel,
                self.image_gen_profile.as_ref(),
                self.locale,
                self.now_ms,
            );
        }
        self.end_density_paint(cx.backend);
    }
}
