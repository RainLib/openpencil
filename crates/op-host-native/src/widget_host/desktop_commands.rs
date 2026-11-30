//! Native keyboard and semantic activation of the painted workspace commands.

use crate::widget_host::WidgetHostNative;
use op_editor_core::{EmbedHost, Locale, TopBarButton as B};
use op_editor_ui::widgets::{
    account_menu::{accessibility as account_ax, AccountMenu},
    account_press_flow as account, collab_ui, editor_workspace,
    locale_picker::LocalePicker,
    press_flow, touch_overlay_geometry, CollabPanel, CollabPanelHit, ExportQuickMenu, TopBar,
};
use op_editor_ui::workspace_accessibility as ax;

#[cfg(all(test, feature = "gl-host"))]
#[path = "desktop_commands_tests.rs"]
mod tests;

impl WidgetHostNative {
    pub(in crate::widget_host) fn desktop_account_menu_access(
        &mut self,
        id: u64,
        focus: bool,
    ) -> Option<bool> {
        let row = account_ax::row_for_id(id)?;
        if !account_ax::open_workspace_menu(&self.editor_state)
            .is_some_and(|menu| menu.rows().any(|item| item == row))
        {
            return Some(false);
        }
        self.editor_state.editor_ui.account_menu_focus = Some(row);
        if !focus {
            let action =
                account::activate_account_menu_row(&mut self.editor_state, row, self.now_ms);
            self.finish_account_menu_press(action);
        }
        self.mark_dirty();
        Some(true)
    }

    pub(in crate::widget_host) fn desktop_command_access(
        &mut self,
        target: u64,
        focus: bool,
    ) -> Option<bool> {
        let button = match target {
            ax::TOP_BAR_PLAY_ID => B::TogglePreview,
            ax::TOP_BAR_BROWSER_ID => B::BrowserSidebar,
            op_editor_ui::accessibility_regions::GOODIES_TRIGGER_ID
                if !self.editor_state.editor_ui.scene_template_center.open =>
            {
                B::OpenAssetCenter
            }
            _ => ax::desktop_command_for_id(target)?,
        };
        if !self.in_native_workspace() {
            return ax::desktop_command_for_id(target).map(|_| false);
        }
        Some(self.activate_desktop_command(button, focus))
    }

    fn in_native_workspace(&self) -> bool {
        self.editor_state.editor_ui.embed == EmbedHost::None
            && editor_workspace::active(&self.editor_state)
    }

    fn activate_desktop_command(&mut self, button: B, focus: bool) -> bool {
        let (w, h) = (self.last_viewport_w, self.last_viewport_h);
        let Some((_, rect)) = ax::desktop_command_targets(&self.editor_state, w)
            .into_iter()
            .find(|(b, _)| *b == button)
        else {
            return false;
        };
        self.blur_text_inputs_on_blank_press();
        self.set_space_pan(false);
        let ui = &mut self.editor_state.editor_ui;
        ui.scene_template_center.chrome_focus = Default::default();
        ui.editor_chrome_motion.keyboard_focus = Some(ax::desktop_command_focus(button));
        if focus {
            ui.account_menu_focus = None;
            self.mark_dirty();
            return true;
        }
        if button == B::OpenAccount && self.editor_state.editor_ui.account_menu_open {
            account::close_account_menu(&mut self.editor_state);
            self.mark_dirty();
            return true;
        }
        let top = editor_workspace::top_bar_rect(w);
        TopBar::for_editor(&self.editor_state)
            .hit_test(top, rect.origin + rect.size * 0.5)
            .and_then(|hit| {
                self.prepare_top_bar_hit(hit);
                self.activate_top_bar_command(hit, w, h)
            })
            .unwrap_or(false)
    }

    /// Tab towards the commands from an idle canvas, and back to the
    /// editor at either edge. Existing text owners keep their own keys.
    pub fn apply_desktop_command_key(
        &mut self,
        key: &str,
        (modified, shift, alt): (bool, bool, bool),
    ) -> bool {
        if !self.in_native_workspace() || key.is_empty() || modified || alt {
            return false;
        }
        if self.desktop_command_popup_key(key, shift) {
            return true;
        }
        if self.input_active() || !matches!(key, "Tab" | "Enter" | " " | "Escape") {
            return false;
        }
        let targets = ax::desktop_command_targets(&self.editor_state, self.last_viewport_w);
        let ui = &mut self.editor_state.editor_ui;
        let current = ui.editor_chrome_motion.keyboard_focus;
        let index = targets
            .iter()
            .position(|(button, _)| current == Some(ax::desktop_command_focus(*button)));
        if key == "Tab" {
            let next = match (index, shift) {
                (Some(i), true) => i.checked_sub(1),
                (Some(i), false) => Some(i + 1),
                (None, true) => targets.len().checked_sub(1),
                (None, false) => Some(0),
            };
            if let Some((button, _)) = next.and_then(|i| targets.get(i)) {
                return self.activate_desktop_command(*button, true);
            }
            if index.is_none() {
                return false;
            }
        } else if !shift && matches!(key, "Enter" | " ") {
            return index.is_some_and(|i| self.activate_desktop_command(targets[i].0, false));
        } else if key != "Escape" || index.is_none() {
            return false;
        }
        ui.editor_chrome_motion.keyboard_focus = None;
        ui.scene_template_center.chrome_focus = Default::default();
        self.mark_dirty();
        true
    }

    fn desktop_command_popup_key(&mut self, key: &str, reverse: bool) -> bool {
        let ui = &mut self.editor_state.editor_ui;
        if ui.agent_settings_open || ui.save_name_dialog.open {
            return false;
        }
        if ui.account_ui_available && ui.login_modal_open {
            match key {
                "Escape" => {
                    account::close_login_modal(&mut self.editor_state);
                    self.cancel_auth_login();
                }
                "Enter" | " " if !reverse => self.begin_login_from_modal(),
                _ => {}
            }
        } else if AccountMenu::is_open(ui) {
            return self.account_command_key(key, reverse);
        } else if ui.export_quick_menu_open {
            return self.export_command_key(key, reverse);
        } else if ui.collab.panel.open {
            return self.collaboration_command_key(key, reverse);
        } else if ui.locale_picker.open {
            let current = ui.locale_picker.hover.or_else(|| {
                Locale::ALL
                    .iter()
                    .position(|locale| *locale == ui.effective_locale())
            });
            match key {
                "Escape" => op_editor_core::host_press_transitions::close_locale_picker(ui),
                "Enter" | " " if !reverse => {
                    if let Some(i) = current {
                        press_flow::activate_locale_picker_row(&mut self.editor_state, i);
                    }
                }
                "Tab" | "ArrowUp" | "ArrowDown" => {
                    let next = step(
                        current,
                        Locale::ALL.len(),
                        key == "ArrowUp" || (key == "Tab" && reverse),
                    );
                    let picker = &mut ui.locale_picker;
                    let item_y = next as f32 * LocalePicker::row_height();
                    picker.hover = Some(next);
                    picker.scroll.offset = picker.scroll.offset.clamp(
                        (item_y + LocalePicker::row_height() - LocalePicker::panel_height())
                            .clamp(0.0, LocalePicker::max_scroll()),
                        item_y.min(LocalePicker::max_scroll()),
                    );
                }
                _ => {}
            }
        } else {
            return false;
        }
        self.mark_dirty();
        true
    }

    fn account_command_key(&mut self, key: &str, reverse: bool) -> bool {
        let Some(menu) = account_ax::open_workspace_menu(&self.editor_state) else {
            return false;
        };
        let rows: Vec<_> = menu.rows().collect();
        let ui = &mut self.editor_state.editor_ui;
        let current = rows
            .iter()
            .position(|row| ui.account_menu_focus == Some(*row));
        match key {
            "Escape" => account::close_account_menu(&mut self.editor_state),
            "Enter" | " " if !reverse => {
                let row = rows[current.unwrap_or(0)];
                let action =
                    account::activate_account_menu_row(&mut self.editor_state, row, self.now_ms);
                self.finish_account_menu_press(action);
            }
            "Tab" | "ArrowUp" | "ArrowDown" | "Home" | "End" => {
                let next = menu_index(key, current, rows.len(), reverse);
                ui.account_menu_hover = None;
                ui.account_menu_focus = Some(rows[next]);
            }
            _ => return true,
        }
        self.mark_dirty();
        true
    }

    fn export_command_key(&mut self, key: &str, reverse: bool) -> bool {
        let ui = &mut self.editor_state.editor_ui;
        let menu = ExportQuickMenu::for_editor_ui(ui);
        let rows = menu.rows();
        let current = rows
            .iter()
            .position(|row| ui.export_quick_menu_hover == Some(*row));
        match key {
            "Escape" => op_editor_core::host_press_transitions::close_export_quick_menu(ui),
            "Enter" | " " if !reverse => {
                if let Some(row) = rows.get(current.unwrap_or(0)).copied() {
                    press_flow::apply_export_quick_row(&mut self.editor_state, row);
                }
            }
            "Tab" | "ArrowUp" | "ArrowDown" | "Home" | "End" if !rows.is_empty() => {
                let next = menu_index(key, current, rows.len(), reverse);
                ui.export_quick_menu_hover = Some(rows[next]);
            }
            _ => return true,
        }
        self.mark_dirty();
        true
    }

    fn collaboration_command_key(&mut self, key: &str, reverse: bool) -> bool {
        if key == "Escape" {
            self.apply_workspace_collab_hit(CollabPanelHit::Close);
            self.mark_dirty();
            return true;
        }
        let state = &self.editor_state;
        let ui = &state.editor_ui;
        if ui.editor_chrome_motion.keyboard_focus
            != Some(ax::desktop_command_focus(B::OpenCollaboration))
            || (ui.collab_join_input_active() && key != "Tab")
        {
            return false;
        }
        let Some(panel) = CollabPanel::for_editor_ui(ui) else {
            return false;
        };
        let bounds = touch_overlay_geometry::collaboration_panel_rect(
            state,
            &panel,
            self.last_viewport_w,
            self.last_viewport_h,
        );
        let targets = panel.command_key_targets(bounds);
        let current = targets
            .iter()
            .position(|(hover, _)| ui.collab.panel.hover == Some(*hover));
        match key {
            "Tab" | "ArrowUp" | "ArrowDown" if !targets.is_empty() => {
                let i = step(
                    current,
                    targets.len(),
                    key == "ArrowUp" || (key == "Tab" && reverse),
                );
                let ui = &mut self.editor_state.editor_ui;
                ui.blur_collab_join_input();
                ui.collab.panel.hover = Some(targets[i].0);
            }
            "Enter" | " " if !reverse => {
                if let Some((_, hit)) = current.and_then(|i| targets.into_iter().nth(i)) {
                    self.apply_workspace_collab_hit(hit);
                }
            }
            _ => return false,
        }
        self.mark_dirty();
        true
    }

    pub(in crate::widget_host) fn apply_workspace_collab_hit(&mut self, hit: CollabPanelHit) {
        match hit {
            CollabPanelHit::CopyInvite(invite) | CollabPanelHit::CopyShareEndpoint(invite) => {
                self.editor_state.chat.queue_copy_text(invite);
            }
            hit => {
                collab_ui::apply_panel_hit(&mut self.editor_state.editor_ui, hit);
            }
        }
    }
}

fn menu_index(key: &str, current: Option<usize>, len: usize, reverse: bool) -> usize {
    match key {
        "Home" => 0,
        "End" => len - 1,
        _ => step(current, len, key == "ArrowUp" || (key == "Tab" && reverse)),
    }
}

fn step(current: Option<usize>, len: usize, reverse: bool) -> usize {
    current.map_or(if reverse { len - 1 } else { 0 }, |i| {
        (i + if reverse { len - 1 } else { 1 }) % len
    })
}
