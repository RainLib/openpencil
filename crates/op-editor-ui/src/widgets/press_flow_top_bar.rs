//! Native and web share the workspace header state transitions.

use crate::widgets::TopBarHit;
use op_editor_core::{host_press_transitions as core_press, EditorState};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TopBarPress {
    /// Handled — the host marks dirty and consumes the press.
    Handled,
    /// The file menu was toggled: the host also clears the layer-panel
    /// hover wash, then marks dirty and consumes the press.
    FileMenuToggled,
    /// Platform-specific hit (fullscreen / preview / git panel /
    /// account) — the host handles it itself.
    Platform,
}

/// Apply the TopBar hits whose behaviour is identical on both hosts.
/// The platform arms stay in each host's `press.rs`.
pub fn apply_shared_top_bar_hit(
    state: &mut EditorState,
    hit: TopBarHit,
    now_ms: u64,
) -> TopBarPress {
    state.editor_ui.dismiss_top_bar_tip();
    match hit {
        TopBarHit::ToggleSidebar => {
            crate::widgets::host_canvas_geometry::toggle_editor_sidebar(state);
            TopBarPress::Handled
        }
        TopBarHit::ToggleTheme => {
            state.editor_ui.theme_mode = state.editor_ui.theme_mode.flipped();
            TopBarPress::Handled
        }
        TopBarHit::ToggleLocale => {
            core_press::toggle_locale_picker(&mut state.editor_ui);
            TopBarPress::Handled
        }
        TopBarHit::OpenExportMenu => {
            core_press::toggle_export_quick_menu(&mut state.editor_ui);
            TopBarPress::Handled
        }
        // The full-size Asset Center supersedes open dropdowns.
        TopBarHit::OpenAssetCenter => {
            core_press::close_export_quick_menu(&mut state.editor_ui);
            core_press::close_locale_picker(&mut state.editor_ui);
            state.editor_ui.file_menu_open = false;
            state.editor_ui.file_menu.hover = None;
            state.editor_ui.import_menu_open = false;
            state.editor_ui.import_menu.open = false;
            state.editor_ui.import_menu.hover = None;
            state.editor_ui.account_menu_open = false;
            crate::widgets::scene_template_panel::goodies_catalog::open_goodies_from_trigger(
                state, now_ms,
            );
            state.chat.blur_input(now_ms);
            TopBarPress::Handled
        }
        TopBarHit::OpenAgentSettings => {
            state.editor_ui.agent_settings_open = true;
            state.chat.blur_input(now_ms);
            TopBarPress::Handled
        }
        TopBarHit::Collaboration => {
            toggle_collaboration_panel(state, now_ms, true);
            TopBarPress::Handled
        }
        TopBarHit::OpenImportMenu => {
            core_press::toggle_import_menu(&mut state.editor_ui);
            TopBarPress::Handled
        }
        TopBarHit::Home => {
            // The workspace Home button opens Dashboard. File → Studio
            // still opens the separate Studio surface.
            if !crate::widgets::dashboard::open(state, now_ms) {
                state.editor_ui.pending_file_action =
                    Some(op_editor_core::editor_ui_state::FileAction::Home);
                state.editor_ui.file_menu_open = false;
                state.editor_ui.file_menu.hover = None;
            }
            TopBarPress::Handled
        }
        TopBarHit::FileTitle => TopBarPress::Handled,
        #[cfg(not(target_arch = "wasm32"))]
        TopBarHit::ActivateDocumentTab(_) | TopBarHit::CloseDocumentTab(_) => {
            crate::widgets::top_bar_document_tabs::apply_hit(&mut state.editor_ui, hit);
            TopBarPress::Handled
        }
        TopBarHit::NewFile => {
            state.editor_ui.pending_file_action = Some(op_editor_core::FileAction::New);
            TopBarPress::Handled
        }
        TopBarHit::BrowserSidebar => {
            op_editor_core::browser_layer::request_sidebar_toggle(state);
            TopBarPress::Handled
        }
        TopBarHit::ToggleFileMenu => {
            core_press::toggle_file_menu(&mut state.editor_ui);
            TopBarPress::FileMenuToggled
        }
        TopBarHit::ToggleFullscreen
        | TopBarHit::TogglePreview
        | TopBarHit::ReplayMotion
        | TopBarHit::ToggleGitPanel
        | TopBarHit::Account => TopBarPress::Platform,
    }
}

/// Share leads to creation when possible; the menu entry leads to the
/// existing management screen instead, including Join in an idle session.
pub(in crate::widgets) fn toggle_collaboration_panel(
    state: &mut EditorState,
    now_ms: u64,
    from_share: bool,
) {
    use op_editor_core::{CollabConnectionPhase as Phase, CollabPanelView as View};
    let desktop = crate::widgets::top_bar_commands::desktop_style(&state.editor_ui);
    if desktop && !crate::widgets::top_bar_commands::collaboration_visible(state) {
        return;
    }
    let phase = state.editor_ui.collab.phase;
    let open_create = from_share
        && phase == Phase::Idle
        && crate::widgets::top_bar_commands::can_share_live(state);
    let ui = &mut state.editor_ui;
    let panel = &mut ui.collab.panel;
    panel.open = !panel.open;
    panel.hover = None;
    if panel.open {
        panel.view = if phase.is_authenticated() {
            View::Session
        } else if phase == Phase::Discovering {
            View::Join
        } else if open_create {
            View::Create
        } else {
            View::Home
        };
        ui.file_menu_open = false;
        ui.import_menu_open = false;
        ui.import_menu.open = false;
        core_press::close_locale_picker(ui);
        core_press::close_export_quick_menu(ui);
        crate::widgets::account_press_flow::close_account_menu(state);
    }
    state.chat.blur_input(now_ms);
}
