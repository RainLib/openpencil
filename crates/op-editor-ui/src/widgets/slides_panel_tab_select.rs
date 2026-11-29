//! Shared tab selection for both editor hosts.

use op_editor_core::{EditorState, LeftPanelTab};

/// Switch tabs. Returns whether the rail changed what it shows.
///
/// Leaving the slides tab drops the pointer bookkeeping with it: a
/// hover or a half-finished drag belonging to a list that is no longer
/// on screen would otherwise wake up when the user came back. Taking
/// the CHAT tab goes through the state-layer entry that owns the
/// one-time width bump.
pub fn select_tab(state: &mut EditorState, tab: LeftPanelTab) -> bool {
    if tab == LeftPanelTab::Chat {
        return state.editor_ui.enter_chat_tab();
    }
    if tab.is_assets() && !super::super::editor_workspace::active(state) {
        return false;
    }
    let panel = &mut state.editor_ui.slides_panel;
    if panel.tab == tab {
        return false;
    }
    state.editor_ui.pinned_chat_header = Default::default();
    panel.tab = tab;
    panel.clear_pointer();
    state.editor_ui.left_assets.blur();
    true
}

pub fn select_tab_at(state: &mut EditorState, tab: LeftPanelTab, now_ms: u64) -> bool {
    let changed = select_tab(state, tab);
    if super::super::editor_workspace::active(state) {
        if tab.is_assets() {
            state.editor_ui.editor_chrome_motion.keyboard_focus = Some(
                op_editor_core::editor_ui_state::editor_chrome_motion::ChromeControl::WorkspaceTab(
                    tab,
                ),
            );
        }
        if tab == LeftPanelTab::Chat && state.editor_ui.chat_tab_available() {
            state.chat.focus_input_at_end(now_ms);
            return true;
        }
        if state.chat.focused {
            state.chat.blur_input(now_ms);
            state.editor_ui.close_chat_model_picker();
            return true;
        }
    }
    changed
}
