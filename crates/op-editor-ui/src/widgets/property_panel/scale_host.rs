//! One keyboard and popup lifecycle for the two widget hosts.

#[macro_export]
macro_rules! impl_scale_inspector {
    ($host:ty) => {
        impl $host {
            pub fn apply_selection_tool_shortcut(&mut self, tool: op_editor_core::Tool) {
                self.apply_set_tool(tool);
                self.focus_numeric_scale_if_selected();
            }

            fn focus_numeric_scale_if_selected(&mut self) {
                if self.editor_state.tool != op_editor_core::Tool::Scale {
                    return;
                }
                self.refresh_layout_scene();
                if $crate::widgets::property_panel::scale::focus(
                    &mut self.editor_state,
                    op_editor_core::selection_scale::ScaleField::Factor,
                    self.now_ms,
                    true,
                ) {
                    self.mark_dirty();
                }
            }

            fn commit_numeric_scale_on_enter(&mut self) -> bool {
                if !matches!(
                    self.editor_state.ui.property_focus,
                    Some(op_editor_core::PropertyFocus::Scale(_))
                ) {
                    return false;
                }
                self.commit_property_focus_if_any();
                self.apply_set_tool(op_editor_core::Tool::Select);
                true
            }

            fn apply_numeric_scale_action(
                &mut self,
                action: &$crate::widgets::PropertyPanelAction,
            ) -> bool {
                let $crate::widgets::PropertyPanelAction::Scale(action) = action else {
                    return false;
                };
                self.commit_property_focus_if_any();
                self.refresh_layout_scene();
                $crate::widgets::property_panel::scale::apply(
                    &mut self.editor_state,
                    *action,
                    self.now_ms,
                );
                self.mark_dirty();
                true
            }

            fn close_numeric_scale_presets(&mut self, restore_focus: bool) -> bool {
                let reduced = self.editor_state.editor_ui.reduced_motion;
                let inspector = &mut self.editor_state.ui.scale_inspector;
                if !inspector.close_presets(self.now_ms, reduced) {
                    return false;
                }
                inspector.button_focus =
                    restore_focus.then_some(op_editor_core::selection_scale::ScaleButton::Presets);
                self.mark_dirty();
                true
            }

            fn blur_numeric_scale_button(&mut self) {
                if self
                    .editor_state
                    .ui
                    .scale_inspector
                    .button_focus
                    .take()
                    .is_some()
                {
                    self.mark_dirty();
                }
            }

            fn press_numeric_scale_popup(
                &mut self,
                point: $crate::Point2D,
                w: f32,
                h: f32,
            ) -> bool {
                use $crate::widgets::property_panel::scale::ScaleAction;
                use $crate::widgets::{PropertyPanel, PropertyPanelAction};
                if !self.editor_state.ui.scale_inspector.presets_open {
                    return false;
                }
                self.refresh_layout_scene();
                if let Some(panel) =
                    PropertyPanel::for_selection_at(&self.editor_state, self.now_ms)
                {
                    if let Some(row) = panel.scale_preset_popup_at(self.property_rect(w, h), point)
                    {
                        if let Some(index) = row {
                            self.apply_property_action(PropertyPanelAction::Scale(
                                ScaleAction::Preset(index),
                            ));
                        }
                        return true;
                    }
                }
                self.close_numeric_scale_presets(false);
                true
            }

            fn hover_numeric_scale_popup(
                &mut self,
                point: $crate::Point2D,
                w: f32,
                h: f32,
            ) -> Option<bool> {
                if !self.editor_state.ui.scale_inspector.presets_open {
                    return None;
                }
                let hover = $crate::widgets::PropertyPanel::for_selection_at(
                    &self.editor_state,
                    self.now_ms,
                )
                .and_then(|panel| panel.scale_preset_popup_at(self.property_rect(w, h), point))
                .flatten();
                if self.editor_state.ui.scale_inspector.preset_hover == hover {
                    return Some(false);
                }
                self.editor_state.ui.scale_inspector.preset_hover = hover;
                self.mark_dirty();
                Some(true)
            }

            fn numeric_scale_a11y(&mut self, id: u64, is_focus: bool) -> Option<bool> {
                use a11y::Target;
                use $crate::widgets::property_panel::scale_accessibility as a11y;
                let target = a11y::target_for_id(id)?;
                let size = (self.last_viewport_w, self.last_viewport_h);
                self.refresh_layout_scene();
                if !a11y::target_present(&self.editor_state, self.now_ms, size, target) {
                    return Some(false);
                }
                match target {
                    Target::Input(field) => {
                        if self.editor_state.ui.property_focus
                            != Some(op_editor_core::PropertyFocus::Scale(field))
                        {
                            self.commit_property_focus_if_any();
                            self.refresh_layout_scene();
                            $crate::widgets::property_panel::scale::focus(
                                &mut self.editor_state,
                                field,
                                self.now_ms,
                                true,
                            );
                        }
                    }
                    Target::Button(button) if is_focus => {
                        if self.editor_state.ui.scale_inspector.button_focus != Some(button) {
                            self.commit_property_focus_if_any();
                            self.editor_state.ui.scale_inspector.button_focus = Some(button);
                        }
                    }
                    Target::Preset(i) if is_focus => {
                        self.editor_state.ui.scale_inspector.preset_focus = Some(i);
                    }
                    Target::Button(button) => {
                        self.apply_property_action($crate::widgets::PropertyPanelAction::Scale(
                            button.into(),
                        ));
                    }
                    Target::Preset(index) => {
                        let action =
                            $crate::widgets::property_panel::scale::ScaleAction::Preset(index);
                        self.apply_property_action($crate::widgets::PropertyPanelAction::Scale(
                            action,
                        ));
                    }
                    Target::List => return Some(false),
                }
                self.mark_dirty();
                Some(true)
            }

            fn numeric_scale_key(
                &mut self,
                key: &str,
                (modified, shift, alt): (bool, bool, bool),
            ) -> Option<bool> {
                use op_editor_core::selection_scale::{
                    ScaleButton as Button, ScaleField as Field, ScalePivot, SCALE_PRESETS,
                };
                use $crate::widgets::property_panel::scale::{self, ScaleAction};
                use $crate::widgets::PropertyPanelAction;
                if modified || alt || self.editor_state.tool != op_editor_core::Tool::Scale {
                    return None;
                }
                let inspector = &self.editor_state.ui.scale_inspector;
                if inspector.presets_open {
                    let index = inspector.preset_focus;
                    let last = SCALE_PRESETS.len() - 1;
                    let focus = match key {
                        "Escape" => return Some(self.close_numeric_scale_presets(true)),
                        "Tab" => return Some(true),
                        "Enter" | " " => {
                            if let Some(i) = index {
                                self.apply_property_action(PropertyPanelAction::Scale(
                                    ScaleAction::Preset(i),
                                ));
                            }
                            return Some(true);
                        }
                        "ArrowDown" => index.map_or(0, |i| (i + 1).min(last)),
                        "ArrowUp" => index.map_or(last, |i| i.saturating_sub(1)),
                        "Home" => 0,
                        "End" => last,
                        _ => return None,
                    };
                    let inspector = &mut self.editor_state.ui.scale_inspector;
                    inspector.preset_focus = Some(focus);
                    inspector.preset_hover = None;
                    self.mark_dirty();
                    return Some(true);
                }
                if inspector.source(&self.editor_state).is_none() {
                    return None;
                }
                let focused = inspector
                    .button_focus
                    .filter(|_| self.editor_state.ui.property_focus.is_none());
                if let Some(button) = focused {
                    if matches!(key, "Enter" | " ") {
                        self.apply_property_action(PropertyPanelAction::Scale(button.into()));
                        return Some(true);
                    }
                }
                if key != "Tab" {
                    return None;
                }
                let input = |field| {
                    self.editor_state.ui.property_focus
                        == Some(op_editor_core::PropertyFocus::Scale(field))
                };
                match (focused, shift) {
                    (Some(Button::Presets), true) | (Some(Button::Close), false) => {
                        let field = if shift { Field::Factor } else { Field::Width };
                        scale::focus(&mut self.editor_state, field, self.now_ms, true);
                    }
                    (None, false) if input(Field::Factor) => {
                        self.commit_property_focus_if_any();
                        self.editor_state.ui.scale_inspector.button_focus = Some(Button::Presets);
                    }
                    (None, true) if input(Field::Width) => {
                        self.commit_property_focus_if_any();
                        self.editor_state.ui.scale_inspector.button_focus = Some(Button::Close);
                    }
                    (Some(Button::Presets), false) => {
                        self.editor_state.ui.scale_inspector.button_focus =
                            Some(Button::Pivot(ScalePivot::ALL[0]));
                    }
                    (Some(Button::Pivot(p)), backward) => {
                        let next = if backward {
                            p.index().checked_sub(1)
                        } else {
                            Some(p.index() + 1).filter(|i| *i < ScalePivot::ALL.len())
                        };
                        self.editor_state.ui.scale_inspector.button_focus =
                            if backward && next.is_none() {
                                Some(Button::Presets)
                            } else {
                                next.map(|i| Button::Pivot(ScalePivot::ALL[i]))
                            };
                        if !backward && next.is_none() {
                            self.mark_dirty();
                            return None;
                        }
                    }
                    _ => return None,
                }
                self.mark_dirty();
                Some(true)
            }
        }
    };
}
