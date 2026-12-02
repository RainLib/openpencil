//! Accessibility region tree for the native host (#67).
//!
//! The region set / ordering / focus rules and the action routing live in
//! the platform-free `op_editor_ui::accessibility_regions` (shared with
//! the web host's `a11y_bridge.rs`); the tree shape / node-id mapping
//! lives one layer below in `op_editor_ui::accessibility`. This file is
//! only the native geometry hand-off: it reuses the very same
//! `canvas_region` / `*_rect` helpers paint uses, so the a11y tree and
//! the painted frame never drift.

use super::WidgetHostNative;
use op_editor_ui::accessibility_regions::{self as a11y_regions, RegionPlacement};
use op_editor_ui::widgets::left_assets_panel::locate_dialog;
use op_editor_ui::widgets::presentation_shell::accessibility as play_a11y;
use op_preview_core::presentation_host::PresentationHost;

impl WidgetHostNative {
    /// Assemble the accessibility tree for the current editor frame.
    ///
    /// Hosts call this on the same cadence they paint (initial publish +
    /// every dirty frame); the assembler suppresses no-op events on the
    /// adapter side.
    ///
    /// Takes `&mut self` because the canvas region reads the
    /// layout-resolved scene, which `refresh_layout_scene` lazily rebuilds
    /// when the editor state is dirty — same contract as `paint`.
    pub fn accessibility_tree_update(
        &mut self,
        viewport_width: f32,
        viewport_height: f32,
    ) -> accesskit::TreeUpdate {
        self.publish_viewport_geometry(viewport_width, viewport_height);
        if let Some(tree) = self.welcome_tree(viewport_width, viewport_height) {
            return tree;
        }
        let epoch = self.document_epoch();
        let generation = self.editor_state.document_generation();
        let assets = &mut self.editor_state.editor_ui.left_assets;
        if assets
            .link_picker(generation)
            .is_some_and(|scope| scope.document_epoch != epoch)
        {
            assets.set_link_picker(None);
        }
        locate_dialog::dismiss_stale(&mut self.editor_state, epoch, self.now_ms);
        if let Some(tree) = locate_dialog::accessibility_tree(
            &self.editor_state,
            epoch,
            self.now_ms,
            viewport_width,
            viewport_height,
        ) {
            return tree;
        }
        // Keep the canvas scene in sync with editor state (cheap no-op
        // when not dirty) so the CanvasViewport widget is consistent
        // with what paint draws.
        self.refresh_layout_scene();

        if self.preview_active() {
            return play_a11y::tree(
                self.presentation_shell(viewport_width, viewport_height),
                &self.editor_state.editor_ui.preview,
                self.editor_state.editor_ui.window_fullscreen,
            );
        }
        let placement = RegionPlacement {
            viewport_width,
            viewport_height,
            slides_rail: (self.left_rail_visible()
                && op_editor_ui::widgets::slides_panel_flow::slides_tab_active(&self.editor_state))
            .then(|| self.slides_panel_rect(viewport_width, viewport_height)),
            ai_chat_rect: (!self.preview_slideshow_active())
                .then(|| self.ai_chat_rect(viewport_width, viewport_height))
                .flatten(),
            chat_owner: self.chat_panel_owner,
            status_bar_rect: (!self.preview_slideshow_active())
                .then(|| self.status_bar_rect(viewport_width, viewport_height))
                .flatten(),
            dashboard_trigger: op_editor_ui::widgets::TopBar::for_editor(&self.editor_state)
                .home_button_rect(op_editor_ui::widgets::host_overlay_geometry::top_bar_rect(
                    viewport_width,
                )),
            file_menu_trigger: self.editor_file_anchor(viewport_width),
        };
        let layer_panel = self.layer_panel();
        self.editor_tree_with_prototype_link(&layer_panel, placement)
    }

    /// Route an accesskit action targeting a known editor region back
    /// into host state. Returns `true` when the action changed state (so
    /// the runner repaints + re-publishes the tree).
    ///
    /// `target` is the raw `accesskit::NodeId.0` (== `WidgetId.0`), and
    /// `is_focus` distinguishes a `Focus` request from a `Click` /
    /// `Default` activation.
    pub fn apply_a11y_action(&mut self, target: u64, is_focus: bool) -> bool {
        if let Some(changed) = self.welcome_ax_action(target, is_focus) {
            return changed;
        }
        let epoch = self.document_epoch();
        if let Some(changed) = locate_dialog::accessibility_action(
            &mut self.editor_state,
            epoch,
            self.now_ms,
            self.last_viewport_w,
            self.last_viewport_h,
            target,
            is_focus,
        ) {
            if changed {
                self.mark_dirty();
            }
            return changed;
        }
        if self.linked_library_locate_owns_input() || locate_dialog::is_id(target) {
            return false;
        }
        if self.preview_active() {
            let shell = self.presentation_shell(self.last_viewport_w, self.last_viewport_h);
            let Some(button) = play_a11y::target(
                shell,
                &mut self.editor_state.editor_ui.preview,
                target,
                is_focus,
            ) else {
                return false;
            };
            if !is_focus {
                self.activate_play_control(button);
            }
            self.mark_dirty();
            return true;
        }
        if let Some(handled) = self.desktop_account_menu_access(target, is_focus) {
            return handled;
        }
        if op_editor_ui::widgets::account_menu::accessibility::open_workspace_menu(
            &self.editor_state,
        )
        .is_some()
            && op_editor_ui::workspace_accessibility::desktop_command_for_id(target)
                != Some(op_editor_core::TopBarButton::OpenAccount)
        {
            return false;
        }
        let top_bar_blurred = op_editor_ui::workspace_accessibility::clear_top_bar_focus(
            &mut self.editor_state,
            target,
            is_focus,
        );
        if let Some(handled) = self.desktop_command_access(target, is_focus) {
            return handled;
        }
        let chat_owner = self.chat_panel_owner;
        if let Some(result) =
            a11y_regions::editor_control_action(self, chat_owner, target, is_focus)
        {
            return result;
        }
        if let Some(result) = self.numeric_scale_a11y(target, is_focus) {
            return result;
        }
        if a11y_regions::apply_region_action(self, target, is_focus) || top_bar_blurred {
            self.mark_editor_state_dirty();
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_ui::accessibility::node_id;
    use op_editor_ui::accessibility_regions::{AI_CHAT_WIDGET_ID, CANVAS_WIDGET_ID};
    use op_editor_ui::widgets::{WidgetId, ROOT_WIDGET_ID};

    fn host() -> WidgetHostNative {
        WidgetHostNative::new()
    }

    #[test]
    fn tree_includes_always_present_regions() {
        let mut h = host();
        let update = h.accessibility_tree_update(1280.0, 800.0);
        // Root + at least: top bar, layer panel, canvas, toolbar,
        // chat, status bar (property panel only with a selection).
        let ids: Vec<_> = update.nodes.iter().map(|(id, _)| *id).collect();
        assert!(ids.contains(&node_id(ROOT_WIDGET_ID)));
        assert!(ids.contains(&node_id(WidgetId::new(5000))), "top bar");
        assert!(ids.contains(&node_id(WidgetId::new(4000))), "canvas");
        assert!(ids.contains(&node_id(WidgetId::new(7000))), "chat");
        // Root advertises every emitted child.
        let (_, root) = &update.nodes[0];
        for child in root.children() {
            assert!(
                update.nodes.iter().any(|(id, _)| id == child),
                "root child {child:?} missing a node"
            );
        }
    }

    #[test]
    fn focus_defaults_to_canvas() {
        let mut h = host();
        let update = h.accessibility_tree_update(1280.0, 800.0);
        assert_eq!(update.focus, node_id(WidgetId::new(CANVAS_WIDGET_ID)));
    }

    #[test]
    fn focused_chat_input_takes_focus() {
        let mut h = host();
        h.editor_state_mut().chat.focused = true;
        let update = h.accessibility_tree_update(1280.0, 800.0);
        assert_eq!(update.focus, node_id(WidgetId::new(AI_CHAT_WIDGET_ID)));
    }

    #[test]
    fn a11y_action_on_chat_focuses_input() {
        let mut h = host();
        h.set_now_ms(1234);
        let changed = h.apply_a11y_action(AI_CHAT_WIDGET_ID, true);
        assert!(changed);
        assert!(h.editor_state().chat.focused);
    }

    #[test]
    fn a11y_focus_on_canvas_blurs_chat() {
        let mut h = host();
        h.editor_state_mut().chat.focused = true;
        let changed = h.apply_a11y_action(CANVAS_WIDGET_ID, true);
        assert!(changed);
        assert!(!h.editor_state().chat.focused);
    }

    #[test]
    fn a11y_action_on_unknown_region_is_noop() {
        let mut h = host();
        assert!(!h.apply_a11y_action(99999, true));
    }

    #[test]
    fn comment_rail_action_keeps_the_open_chat_sidebar() {
        let mut h = host();
        h.accessibility_tree_update(1280.0, 1130.0);
        assert!(h.apply_a11y_action(1010, false)); // Workspace Chat tab.
        assert!(h.editor_state().editor_ui.sidebar_open);
        h.accessibility_tree_update(1280.0, 1130.0);

        assert!(h.apply_a11y_action(71_009, false)); // Comment rail action.
        let ui = &h.editor_state().editor_ui;
        assert!(ui.comments.mode);
        assert!(ui.sidebar_open, "opening Comments must not close Chat");
    }

    #[test]
    fn collapsed_sidebar_drops_layer_panel_region() {
        let mut h = host();
        h.editor_state_mut().editor_ui.sidebar_open = false;
        let update = h.accessibility_tree_update(1280.0, 800.0);
        let ids: Vec<_> = update.nodes.iter().map(|(id, _)| *id).collect();
        assert!(
            !ids.contains(&node_id(WidgetId::new(1000))),
            "layer panel hidden"
        );
    }
}
