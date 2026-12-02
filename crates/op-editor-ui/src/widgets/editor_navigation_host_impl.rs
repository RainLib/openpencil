//! Expand the professional editor adapter in each platform host.

/// Both host skins expose the same state and event hooks. Expand the
/// adapters next to each host so the shared widget code does not depend on
/// host crates or require exposing their private fields as public API.
#[macro_export]
macro_rules! impl_professional_editor_host {
    ($host:ty) => {
        impl $crate::widgets::editor_navigation_host::NavigationHost for $host {
            fn navigation_state(&mut self) -> &mut op_editor_core::EditorState {
                &mut self.editor_state
            }

            fn navigation_scene(
                &mut self,
            ) -> (
                &mut op_editor_core::EditorState,
                &$crate::layout_scene::LayoutScene,
            ) {
                self.refresh_layout_scene();
                (&mut self.editor_state, &self.layout_scene)
            }

            fn navigation_cached_scene(
                &self,
            ) -> (
                &op_editor_core::EditorState,
                &$crate::layout_scene::LayoutScene,
            ) {
                (&self.editor_state, &self.layout_scene)
            }

            fn navigation_metrics(&self) -> (f32, f32, u64) {
                (self.last_viewport_w, self.last_viewport_h, self.now_ms)
            }
            fn navigation_composer(&self, w: f32, h: f32) -> Option<$crate::Rect> {
                self.ai_chat_rect(w, h)
            }
            fn navigation_model_picker_bounds(&self, w: f32, h: f32) -> Option<$crate::Rect> {
                self.chat_model_picker_rect(w, h)
            }

            fn navigation_input_active(&self) -> bool {
                self.input_active()
            }
            fn navigation_invalidate(&mut self) {
                self.mark_dirty();
            }
            fn navigation_property_action(&mut self, action: $crate::widgets::PropertyPanelAction) {
                self.apply_property_action(action);
            }
            fn navigation_chat_hit(&mut self, hit: $crate::widgets::AIChatHit) -> bool {
                self.dispatch_chat_click(hit)
            }
            fn navigation_tool(&mut self, tool: op_editor_core::Tool) {
                self.apply_set_tool(tool);
            }
            fn navigation_toolbar(&mut self, action: op_editor_core::ToolbarAction) {
                self.dispatch_toolbar_action(action);
            }

            fn navigation_duplicate(&mut self) {
                self.apply_duplicate();
            }

            fn navigation_delete(&mut self) {
                self.apply_delete();
            }

            fn navigation_insert_component_ref(
                &mut self,
                origin: &op_editor_core::editor_ui_state::left_assets::ComponentOrigin,
                center: $crate::Point2D,
            ) {
                self.insert_left_component_ref(origin, center);
            }

            fn navigation_document_epoch(&self) -> u64 {
                self.document_epoch
            }

            fn navigation_component_drop_covered(
                &self,
                point: $crate::Point2D,
                w: f32,
                h: f32,
            ) -> bool {
                self.over_topmost_panel(point.x, point.y, w, h)
                    || self.over_dropdown_overlay(point.x, point.y, w, h)
                    || self.model_picker_overlay_contains(point.x, point.y, w, h)
            }

            fn navigation_play(&mut self) -> bool {
                self.activate_top_bar_play()
            }

            fn navigation_scale_key(
                &mut self,
                key: &str,
                modifiers: (bool, bool, bool),
            ) -> Option<bool> {
                self.numeric_scale_key(key, modifiers)
            }

            fn navigation_menu_effect(
                &mut self,
                effect: $crate::widgets::editor_menus::Effect,
            ) -> bool {
                use op_editor_core::editor_ui_state::LayerContextTarget;
                use $crate::widgets::editor_menus::Effect;
                match effect {
                    Effect::Handled => {}
                    Effect::Shape(choice) => {
                        let action = $crate::widgets::press_flow::apply_shape_picker_choice(
                            &mut self.editor_state,
                            Some(choice),
                        );
                        return self.finish_shape_picker_press(action);
                    }
                    Effect::Tool(tool) => self.apply_set_tool(tool),
                    Effect::RailAction(action) => return self.dispatch_toolbar_action(action),
                    Effect::OpenCanvasSettings => {
                        self.navigation_blur();
                        self.close_image_popovers_for_higher_overlay();
                        let ui = &mut self.editor_state.editor_ui;
                        ui.layer_context_menu = None;
                        op_editor_core::editor_ui_state::editor_menus::tick(ui, self.now_ms);
                        ui.blur_collab_join_input();
                        ui.agent_settings.tab = op_editor_core::AgentSettingsTab::System;
                        ui.agent_settings.scroll_y.offset = 0.0;
                        ui.agent_settings.system_switch_focus = None;
                        $crate::widgets::press_flow::apply_shared_top_bar_hit(
                            &mut self.editor_state,
                            $crate::widgets::TopBarHit::OpenAgentSettings,
                            self.now_ms,
                        );
                    }
                    Effect::Layer(action, target) => {
                        use $crate::widgets::layer_context_menu::LayerContextAction;
                        // Shift+A can arrive while the pointer still owns a
                        // geometry gesture against the pre-edit tree.
                        if action == LayerContextAction::AddFlexLayout
                            && (self.node_drag.is_some()
                                || self.handle_drag.is_some()
                                || self.scale_gesture.is_some()
                                || self.move_selection.is_some()
                                || self.marquee_drag.is_some())
                        {
                            return true;
                        }
                        if let (LayerContextAction::Copy, LayerContextTarget::Layer(id)) =
                            (action, &target)
                        {
                            $crate::widgets::editor_navigation_host::copy_context_layer(self, id);
                        } else {
                            self.dispatch_layer_context_action(action, target);
                        }
                        let ui = &mut self.editor_state.editor_ui;
                        if !action.restores_context_focus()
                            || !op_editor_core::editor_ui_state::editor_menus::dismiss(
                                ui,
                                op_editor_core::editor_ui_state::editor_menus::MenuKind::Layer,
                                true,
                                self.now_ms,
                            )
                        {
                            ui.layer_context_menu = None;
                        }
                    }
                    Effect::CopyAsPng(id) => {
                        if $crate::widgets::editor_menus::finish_layer_png_copy(
                            &mut self.editor_state,
                            &id,
                            self.now_ms,
                        ) {
                            self.deliver_layer_copy_png(id);
                        }
                    }
                    Effect::CopyAsText(format, id) => {
                        if let Some(text) = $crate::widgets::editor_menus::copy_layer_text(
                            &mut self.editor_state,
                            &id,
                            format,
                            self.now_ms,
                        ) {
                            self.deliver_layer_copy_text(format, text);
                        }
                    }
                    Effect::Eye(id) => self.dispatch_layer_context_action(
                        $crate::widgets::layer_context_menu::LayerContextAction::ToggleVisibility,
                        LayerContextTarget::Layer(id),
                    ),
                    Effect::Select(id) => self.editor_state.set_single_selection(id),
                }
                self.mark_dirty();
                true
            }

            fn navigation_file_anchor(&self, w: f32) -> $crate::Rect {
                self.editor_file_anchor(w)
            }

            fn navigation_file_choice(
                &mut self,
                choice: $crate::widgets::file_menu::FileMenuChoice,
            ) {
                self.activate_editor_file_choice(choice);
            }

            fn navigation_blur(&mut self) {
                self.editor_state.editor_ui.left_assets.blur();
                self.editor_state.editor_ui.mixed_stroke_edge = None;
                self.editor_state.editor_ui.inspector_alignment_focus = None;
                self.editor_state.editor_ui.path_context_focus = None;
                self.blur_text_inputs_on_blank_press();
                self.set_space_pan(false);
            }

            fn clear_editor_menu_focus_on_press(&mut self, point: $crate::Point2D, w: f32, h: f32) {
                if self
                    .editor_state
                    .editor_ui
                    .editor_menus
                    .returned_focus
                    .is_some()
                    && !$crate::widgets::editor_menus::return_target_contains(
                        &self.editor_state,
                        &self.layer_panel(),
                        (w, h),
                        point,
                    )
                {
                    self.editor_state.editor_ui.editor_menus.returned_focus = None;
                }
            }
            fn apply_editor_menu_a11y(&mut self, target: u64, focus: bool) -> Option<bool> {
                let panel = self.layer_panel();
                let (w, h, now) = self.navigation_metrics();
                let effect = $crate::widgets::editor_menus::accessibility_action(
                    &mut self.editor_state,
                    &panel,
                    (w, h),
                    target,
                    focus,
                    now,
                )?;
                Some(self.navigation_menu_effect(effect))
            }
        }

        impl $host {
            /// Floating panels capture input within the bounds painted by each host.
            pub(in crate::widget_host) fn over_topmost_panel(
                &self,
                x: f32,
                y: f32,
                viewport_w: f32,
                viewport_h: f32,
            ) -> bool {
                let p = $crate::Point2D::new(x, y);
                $crate::widgets::property_panel_inner_shadow::shader_color_covers(
                    &self.editor_state,
                    (viewport_w, viewport_h),
                    p,
                    self.now_ms,
                ) || self
                    .html_import_diagnostics_rect(viewport_w, viewport_h)
                    .is_some_and(|r| r.contains(p))
                    || self
                        .design_md_panel_rect(viewport_w, viewport_h)
                        .is_some_and(|r| r.contains(p))
                    || self
                        .variables_panel_rect(viewport_w, viewport_h)
                        .is_some_and(|r| r.contains(p))
                    || self
                        .icon_picker_panel_rect(viewport_w, viewport_h)
                        .is_some_and(|r| r.contains(p))
                    || self
                        .prompt_center_panel_rect(viewport_w, viewport_h)
                        .is_some_and(|r| r.contains(p))
                    || self
                        .component_browser_panel_rect(viewport_w, viewport_h)
                        .is_some_and(|r| r.contains(p))
            }

            pub fn component_placement_captured(&self) -> bool {
                self.editor_state
                    .editor_ui
                    .left_assets
                    .component_placement_captured()
            }

            pub fn track_component_placement(&mut self, x: f32, y: f32) -> Option<bool> {
                $crate::widgets::left_assets_panel::track_component_placement(
                    self,
                    $crate::Point2D::new(x, y),
                )
            }

            pub fn cancel_component_placement(&mut self) -> bool {
                self.editor_state
                    .editor_ui
                    .left_assets
                    .cancel_component_placement()
            }

            pub fn editor_rail_menu_active(&self) -> bool {
                use $crate::widgets::editor_menus::{layer_open, shape_open};
                shape_open(&self.editor_state) || layer_open(&self.editor_state)
            }

            pub(super) fn dispatch_file_menu_press(&mut self, x: f32, y: f32, w: f32) {
                $crate::widgets::editor_navigation_host::NavigationHost::press_editor_file_menu(
                    self,
                    $crate::Point2D::new(x, y),
                    w,
                );
            }

            pub(super) fn file_menu_rect(&self, w: f32) -> Option<$crate::Rect> {
                let ui = &self.editor_state.editor_ui;
                ui.file_menu_open.then(|| {
                    $crate::widgets::file_menu::FileMenu::from_editor_ui(ui, 0).rect_in(
                        self.editor_file_anchor(w),
                        w,
                        self.last_viewport_h,
                    )
                })
            }

            pub(super) fn paint_run_settings(
                &self,
                backend: &mut dyn $crate::RenderBackend,
                w: f32,
                h: f32,
            ) {
                if $crate::widgets::ai_chat_run_settings::visible(&self.editor_state) {
                    if let Some(rect) = self.ai_chat_rect(w, h) {
                        $crate::widgets::ai_chat_run_settings::draw(
                            backend,
                            &self.editor_state,
                            rect,
                            (w, h),
                            self.now_ms,
                        );
                    }
                }
            }

            pub(super) fn run_settings_ime_anchor(&self, w: f32, h: f32) -> Option<$crate::Rect> {
                if !$crate::widgets::ai_chat_run_settings::search_active(&self.editor_state) {
                    return None;
                }
                $crate::widgets::ai_chat_run_settings::ime_rect(
                    &self.editor_state,
                    self.ai_chat_rect(w, h)?,
                    (w, h),
                    self.now_ms,
                )
            }

            pub fn set_modifier_direct_select(&mut self, held: bool) {
                self.editor_state.editor_ui.canvas_direct_select_held = held;
            }

            // Same inspector rect and image-popover dispatch on both hosts.
            // The cached caret/selection geometry remains host-owned.
            pub(super) fn dismiss_image_popovers_on_press(
                &mut self,
                x: f32,
                y: f32,
                w: f32,
                h: f32,
            ) -> bool {
                use $crate::widgets::{PropertyPanel, PropertyPanelAction as A};
                let panel_state = &self.editor_state.editor_ui.image_panel;
                if !panel_state.search_open && !panel_state.generate_open {
                    return false;
                }
                self.refresh_layout_scene();
                if let Some(panel) = PropertyPanel::for_selection(&self.editor_state) {
                    let rect = self.property_rect(w, h);
                    let point = $crate::Point2D::new(x, y);
                    if let Some(
                        action @ (A::RunImageSearch
                        | A::SelectImageSearchResult(_)
                        | A::RunImageGenerate
                        | A::ApplyGeneratedImage
                        | A::RetryImageGenerate
                        | A::OpenImageGenSettings
                        | A::ToggleImageSearchPopover
                        | A::ToggleImageGeneratePopover),
                    ) = panel.hit_test_action(rect, point)
                    {
                        self.apply_property_action(action);
                        return true;
                    }
                    if let Some((kind, offset)) = self.image_popover_input_at(&panel, rect, point) {
                        self.begin_image_input_selection_drag(kind, offset);
                        return true;
                    }
                    if panel.image_popovers_contain(rect, point) {
                        return true;
                    }
                }
                self.clear_image_input_selection_drag();
                self.editor_state.editor_ui.image_panel.close_popovers();
                self.mark_dirty();
                true
            }
        }
    };
}
