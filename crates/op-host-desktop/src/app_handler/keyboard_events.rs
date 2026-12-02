//! IME / modifier / key-release handlers for `DesktopApp`'s
//! `window_event` dispatcher. Carved out of the `app_handler.rs` spine
//! to keep it under the 800-line cap; pure code motion.
//!
//! The key-*press* path itself lives in `crate::keyboard_input`
//! (`handle_key_pressed`); this module only holds the thin winit-event
//! adapters the dispatcher calls.

use crate::DesktopApp;
use winit::keyboard::{Key, NamedKey};

impl DesktopApp {
    pub(super) fn on_ime_preedit(&mut self, text: &str, cursor: Option<(usize, usize)>) {
        let changed = self.host.apply_ime_preedit(text, cursor);
        self.sync_native_ime();
        if changed {
            self.request_redraw(true);
        }
    }

    pub(super) fn on_ime_commit(&mut self, text: &str) {
        if self.host.linked_library_locate_owns_input() {
            return;
        }
        let transaction = self.collab_runtime.begin_local_edit(&mut self.host);
        let changed = self.host.apply_ime_commit(text);
        if transaction {
            self.collab_runtime.finish_local_edit(&mut self.host);
        }
        self.sync_native_ime();
        if changed {
            self.request_redraw(true);
        }
    }

    pub(super) fn on_ime_disabled(&mut self) {
        // Focus left the IME-capable surface mid-composition —
        // drop the preedit so the bubble doesn't linger.
        if self.host.apply_ime_preedit("", None) {
            self.request_redraw(true);
        }
    }

    pub(super) fn on_modifiers_changed(&mut self, mods: winit::event::Modifiers) {
        let state = mods.state();
        self.zoom_modifier = state.super_key() || state.control_key();
        self.shift_modifier = state.shift_key();
        self.alt_modifier = state.alt_key();
        // Forward shift state into the host so the next
        // mouse press can branch on shift+click for
        // multi-select.
        self.host.set_modifier_shift(self.shift_modifier);
        self.host.set_modifier_alt(self.alt_modifier);
        self.host
            .set_modifier_direct_select(self.zoom_modifier && !self.alt_modifier);
    }

    pub(super) fn on_space_released(&mut self) {
        // End transient space-pan (the press side lives in
        // `keyboard_input.rs`).
        self.host.set_space_pan(false);
    }

    pub(super) fn on_key_pressed(&mut self, logical_key: &Key, text: Option<&str>, repeat: bool) {
        if !repeat
            && *logical_key == Key::Named(NamedKey::Escape)
            && self.cancel_document_tab_drag()
        {
            self.request_redraw(true);
            return;
        }
        if self.host.linked_library_locate_owns_input() {
            if !repeat {
                self.handle_key_pressed(logical_key, text);
            }
            self.sync_native_ime();
            return;
        }
        if self.host.chat_input_owns_keyboard_pub()
            && self.host.editor_state().chat.input.composition().is_some()
            && matches!(logical_key, Key::Named(NamedKey::Enter | NamedKey::Escape))
        {
            return; // The IME commits or cancels its candidate, not the editor.
        }
        // After a composer menu choice, a held Enter must not send the
        // draft that just regained focus. A fresh press still acts normally.
        if repeat
            && !self.shift_modifier
            && matches!(logical_key, Key::Named(NamedKey::Enter))
            && self.host.chat_input_owns_keyboard_pub()
        {
            return;
        }
        if !self.zoom_modifier && !self.alt_modifier && !self.host.preview_active() {
            let key = match logical_key {
                Key::Named(NamedKey::Tab) => Some("Tab"),
                Key::Named(NamedKey::Space) => Some(" "),
                Key::Named(NamedKey::Enter) => Some("Enter"),
                _ => None,
            };
            if key.is_some_and(|key| {
                op_editor_ui::widgets::agent_settings_system::apply_native_system_switch_key(
                    self.host.editor_state_mut(),
                    key,
                    repeat,
                    self.shift_modifier,
                )
            }) {
                self.host.mark_editor_state_dirty();
                self.request_redraw(true);
                return;
            }
        }
        let collaboration_history_chord = self.zoom_modifier
            && matches!(
                logical_key,
                Key::Character(character)
                    if matches!(character.to_lowercase().as_str(), "z" | "y")
            );
        let transaction =
            !collaboration_history_chord && self.collab_runtime.begin_local_edit(&mut self.host);
        let ui = &self.host.editor_state().editor_ui;
        let file_action_overlay = ui.welcome.landing
            || ui.file_menu_open
            || ui.export_quick_menu_open
            || ui.home.dashboard.interactive()
            || self.host.editor_rail_menu_active();
        self.handle_key_pressed(logical_key, text);
        if transaction {
            self.collab_runtime.finish_local_edit(&mut self.host);
        }
        if crate::chat_attachment::drain_attachment_pick(self) {
            self.request_redraw(true);
        }
        if file_action_overlay {
            self.drain_editor_file_action();
        }
        self.sync_native_ime();
    }
}
