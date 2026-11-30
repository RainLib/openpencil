//! Sign-in modal and account-dropdown press flow shared by the
//! native and web widget hosts.
//!
//! Their `widget_host/account_press.rs` twins used to carry this
//! hit-test + state walk twice; the only genuine difference is the
//! platform arm each press ends in (native talks to `op-auth-bridge`
//! directly, the web host queues a `PendingAuthAction` for the daemon
//! poll). Everything here is `EditorState` mutation plus widget-layer
//! hit-tests, so it stays wasm32-clean; hosts run only the arm the
//! returned outcome asks for and then `mark_dirty()`.

use op_editor_core::editor_ui_state::editor_chrome_motion::ChromeControl;
use op_editor_core::{
    host_press_transitions, AccountMenuRow, AccountState, AgentSettingsTab, ButtonPressTarget,
    EditorState, TopBarButton,
};

use crate::widgets::account_menu::AccountMenu;
use crate::widgets::login_modal::{LoginModal, LoginModalHit};
use crate::widgets::{press_flow, top_bar_commands, TopBarHit};
use crate::Point2D;

/// What the host still owes after a sign-in-modal press. Every variant
/// consumes the press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginModalPress {
    /// Close button — the modal already closed itself; the host cancels
    /// any in-flight login flow.
    Closed,
    /// Outside press — as [`Self::Closed`], plus the host blurs chrome
    /// text inputs (blank-press parity).
    Dismissed,
    /// Primary sign-in button — the host runs its platform login arm.
    SignIn,
    /// Press on modal chrome — the host blurs chrome text inputs.
    Inside,
}

/// Sign-in-modal press: hit-test, record the pressed button for the
/// press-feedback wash, and close the modal on the two dismiss paths.
///
/// The blur / cancel tails are host-side and touch disjoint state
/// (text inputs, `login_modal_status`), so running them after this
/// returns matches the twins' original inline order.
pub fn press_login_modal(
    state: &mut EditorState,
    x: f32,
    y: f32,
    viewport_width: f32,
    viewport_height: f32,
) -> LoginModalPress {
    let modal = LoginModal::for_editor(state);
    let panel_rect = modal.rect(viewport_width, viewport_height);
    let hit = modal.hit_test(panel_rect, Point2D::new(x, y));
    state.editor_ui.pressed_button = crate::widgets::editor_state_ext::login_modal_button(hit)
        .map(ButtonPressTarget::LoginModal);
    match hit {
        LoginModalHit::Close => {
            close_login_modal(state);
            LoginModalPress::Closed
        }
        LoginModalHit::Outside => {
            close_login_modal(state);
            LoginModalPress::Dismissed
        }
        LoginModalHit::SignIn => LoginModalPress::SignIn,
        LoginModalHit::Inside => LoginModalPress::Inside,
    }
}

/// Close the sign-in modal and drop its transient hover + stub-hint
/// state. Shared by the dismiss paths and by the hosts' sign-in arms
/// (the dev fake-login fast path closes the modal on success).
pub fn close_login_modal(state: &mut EditorState) {
    state.editor_ui.login_modal_open = false;
    state.editor_ui.login_modal_hover = None;
    state.editor_ui.login_modal_stub_hint_shown = false;
}

/// What the host still owes after an account-dropdown press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountMenuPress {
    /// Row handled entirely in editor state.
    Handled,
    /// MCP-tokens row — the menu closed; the host opens the hub portal's
    /// token page (online web only; other hosts never surface this row).
    OpenMcpTokens,
    /// Sign-out row — display state is already `Anonymous`; the host
    /// revokes the device session through its platform transport.
    SignOut,
    /// Outside press — the menu closed; the host blurs chrome text
    /// inputs (blank-press parity).
    Dismissed,
    /// Press inside the menu chrome but not on a row.
    Ignored,
    /// The account surface disappeared, so the menu closed defensively.
    Vanished,
}

const TRIGGER: ChromeControl = ChromeControl::TopBar(TopBarButton::OpenAccount);

/// Returns false for the legacy account entries (Home, Web or embed).
pub fn open_workspace_account_menu(state: &mut EditorState, now_ms: u64) -> bool {
    if !top_bar_commands::desktop_style(&state.editor_ui) {
        return false;
    }
    let ui = &mut state.editor_ui;
    ui.account_menu_open = true;
    ui.account_menu_hover = None;
    ui.account_menu_focus = None;
    ui.file_menu_open = false;
    ui.file_menu.hover = None;
    ui.import_menu_open = false;
    ui.import_menu.open = false;
    ui.import_menu.hover = None;
    host_press_transitions::close_locale_picker(ui);
    host_press_transitions::close_export_quick_menu(ui);
    ui.dismiss_top_bar_tip();
    if ui.editor_chrome_motion.keyboard_focus == Some(TRIGGER) {
        state.editor_ui.account_menu_focus =
            AccountMenu::for_editor(state).and_then(|m| m.rows().next());
    }
    state.chat.blur_input(now_ms);
    true
}

/// Hit-test the anchored account dropdown and apply the row's state effect.
pub fn press_account_menu(
    state: &mut EditorState,
    x: f32,
    y: f32,
    viewport_width: f32,
    now_ms: u64,
) -> AccountMenuPress {
    let Some(menu) = AccountMenu::for_editor(state) else {
        close_account_menu(state);
        return AccountMenuPress::Vanished;
    };
    let menu_rect =
        crate::widgets::touch_overlay_geometry::account_menu_rect(state, &menu, viewport_width);
    let point = Point2D::new(x, y);
    match menu.row_at(menu_rect, point) {
        Some(row) => activate_account_menu_row(state, row, now_ms),
        None if menu_rect.contains(point) => AccountMenuPress::Ignored,
        None => {
            close_account_menu(state);
            AccountMenuPress::Dismissed
        }
    }
}

pub fn activate_account_menu_row(
    state: &mut EditorState,
    row: AccountMenuRow,
    now_ms: u64,
) -> AccountMenuPress {
    if !AccountMenu::is_open(&state.editor_ui) {
        close_account_menu(state);
        return AccountMenuPress::Vanished;
    }
    if !AccountMenu::for_editor(state).is_some_and(|menu| menu.rows().any(|r| r == row)) {
        return AccountMenuPress::Ignored;
    }
    close_account_menu(state);
    let workspace = top_bar_commands::desktop_style(&state.editor_ui);
    match row {
        AccountMenuRow::SignIn => {
            state.editor_ui.login_modal_open = true;
            state.editor_ui.login_modal_hover = None;
            state.chat.blur_input(now_ms);
        }
        AccountMenuRow::Settings | AccountMenuRow::Account | AccountMenuRow::Fonts => {
            if row == AccountMenuRow::Fonts {
                state.editor_ui.agent_settings.tab = AgentSettingsTab::Fonts;
            } else if row == AccountMenuRow::Account || !workspace {
                state.editor_ui.agent_settings.tab = AgentSettingsTab::Account;
            }
            press_flow::apply_shared_top_bar_hit(state, TopBarHit::OpenAgentSettings, now_ms);
        }
        AccountMenuRow::Export | AccountMenuRow::Theme | AccountMenuRow::Language => {
            let hit = match row {
                AccountMenuRow::Export => TopBarHit::OpenExportMenu,
                AccountMenuRow::Theme => TopBarHit::ToggleTheme,
                _ => TopBarHit::ToggleLocale,
            };
            press_flow::apply_shared_top_bar_hit(state, hit, now_ms);
        }
        AccountMenuRow::Collaboration => {
            // The management panel can be keyboard-operated through the
            // same owner that operates it when launched from Share.
            state.editor_ui.editor_chrome_motion.keyboard_focus =
                Some(ChromeControl::TopBar(TopBarButton::OpenCollaboration));
            press_flow::toggle_collaboration_panel(state, now_ms, false);
        }
        AccountMenuRow::Fullscreen => state.editor_ui.pending_fullscreen_toggle = true,
        AccountMenuRow::McpToken => return AccountMenuPress::OpenMcpTokens,
        AccountMenuRow::SignOut => {
            state.editor_ui.account = AccountState::Anonymous;
            let _ = crate::collab_avatar_runtime::register_account_avatar_url(None);
            return AccountMenuPress::SignOut;
        }
    }
    AccountMenuPress::Handled
}

/// Close the dropdown and return its keyboard focus to the trigger.
pub fn close_account_menu(state: &mut EditorState) {
    let ui = &mut state.editor_ui;
    ui.account_menu_open = false;
    ui.account_menu_hover = None;
    if ui.account_menu_focus.take().is_some() && top_bar_commands::desktop_style(ui) {
        ui.editor_chrome_motion.keyboard_focus = Some(TRIGGER);
    }
}
