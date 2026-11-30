//! Hover tooltips for the TopBar's chrome buttons.
//!
//! The bar is almost all icon buttons, and an icon is not
//! self-explanatory: a palette glyph is the Asset Center, a download
//! glyph is the export menu. Resting on a button for a moment names it.
//!
//! A cold hover waits. The existing editor frame owner samples the
//! finite entrance/exit envelopes and stops at rest. Place a tooltip
//! underneath the painted hit target, never over its own open menu.

#[path = "top_bar_tooltip_frame.rs"]
mod frame;

use op_editor_core::editor_ui_state::EditorUiState;
use op_editor_core::scene_template_catalog::TemplateScene;
use op_editor_core::TopBarButton;

use crate::widgets::editor_state_ext::translate;
use crate::widgets::{PaintCx, TopBar};
use crate::Rect;

pub use op_editor_core::editor_ui_state::top_bar_tip_motion::DWELL_MS as TOOLTIP_DWELL_MS;

/// What a top-bar button's tooltip says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TopBarTooltip {
    /// What the button is — never how to use it.
    pub label: &'static str,
    /// Its keyboard shortcut, when one really exists in this build.
    pub shortcut: Option<&'static str>,
}

/// The Settings shortcut belongs to the native desktop dispatch.
const DESKTOP_SHORTCUTS: bool = !cfg!(target_arch = "wasm32");

/// Fullscreen is reachable only through the macOS menu bar's
/// `⌃⌘F` accelerator (`op-host-desktop/src/menu.rs`); the muda menu
/// backend is macOS-gated, so no other platform has the binding.
const MACOS_MENU_SHORTCUTS: bool = cfg!(target_os = "macos") && !cfg!(target_arch = "wasm32");

pub fn play_label(ui: &EditorUiState) -> &'static str {
    if ui.preview.mode {
        translate(ui, "tooltip.topbar.exitPreview")
    } else if ui.scenario == Some(TemplateScene::Slides) {
        translate(ui, "tooltip.topbar.startPresentation")
    } else {
        translate(ui, "tooltip.topbar.preview")
    }
}

pub(crate) fn play_uses_command_key(ui: &EditorUiState) -> bool {
    cfg!(target_os = "macos") || ui.editor_chrome_motion.web_mac_shortcuts
}

/// The label + shortcut for `button`, resolved against the live UI state
/// so toggles name the action they will perform.
pub fn tooltip_for(ui: &EditorUiState, button: TopBarButton) -> TopBarTooltip {
    let (label, shortcut) = match button {
        TopBarButton::ToggleSidebar => (
            if ui.sidebar_open {
                translate(ui, "topbar.hideLayers")
            } else {
                translate(ui, "topbar.showLayers")
            },
            None,
        ),
        TopBarButton::ToggleFileMenu => (translate(ui, "tooltip.topbar.file"), None),
        TopBarButton::OpenImportMenu => (translate(ui, "tooltip.topbar.import"), None),
        TopBarButton::Home => (translate(ui, "topbar.home"), None),
        TopBarButton::FileTitle => (translate(ui, "common.untitled"), None),
        #[cfg(not(target_arch = "wasm32"))]
        TopBarButton::ActivateDocumentTab(_) => (translate(ui, "topbar.documentTabs"), None),
        #[cfg(not(target_arch = "wasm32"))]
        TopBarButton::CloseDocumentTab(_) => (translate(ui, "common.close"), None),
        TopBarButton::NewFile => (translate(ui, "fileMenu.newFile"), None),
        TopBarButton::ToggleTheme => (
            // The glyph shows the destination, so the label must too: a
            // Sun in dark mode means "go light".
            match ui.effective_theme_mode() {
                op_editor_core::ThemeMode::Dark => translate(ui, "topbar.lightMode"),
                op_editor_core::ThemeMode::Light => translate(ui, "topbar.darkMode"),
            },
            None,
        ),
        TopBarButton::ToggleLocale => (translate(ui, "tooltip.topbar.language"), None),
        TopBarButton::OpenExportMenu => (translate(ui, "export.title"), None),
        TopBarButton::OpenAssetCenter => (translate(ui, "assetCenter.title"), None),
        TopBarButton::OpenAgentSettings => (
            translate(ui, "topbar.agentsAndMcp"),
            // op-host-desktop/src/keyboard_input.rs — `"," =>
            // apply_toggle_agent_settings()` under the Cmd/Ctrl guard.
            DESKTOP_SHORTCUTS.then_some("⌘,"),
        ),
        TopBarButton::OpenCollaboration => (translate(ui, "tooltip.topbar.collaboration"), None),
        TopBarButton::ToggleGitPanel => (
            if ui.git_panel.open {
                translate(ui, "git.closePanel")
            } else {
                translate(ui, "git.openPanel")
            },
            None,
        ),
        TopBarButton::ToggleFullscreen => (
            if ui.window_fullscreen {
                translate(ui, "topbar.exitFullscreen")
            } else {
                translate(ui, "topbar.fullscreen")
            },
            // op-host-desktop/src/menu.rs — View ▸ Toggle Full Screen,
            // `Accelerator::new(META | CONTROL, Code::KeyF)`. Modifier
            // order follows the repo's existing labels (`⌘⇧S`, `⌘⇧F`),
            // which lead with ⌘ rather than the Apple HIG ordering.
            MACOS_MENU_SHORTCUTS.then_some("⌘⌃F"),
        ),
        TopBarButton::TogglePreview => (
            play_label(ui),
            // Both hosts already dispatch primary+Enter. This is a
            // display hint, not a new shortcut or a remapping.
            Some(if play_uses_command_key(ui) {
                "⌘↩︎"
            } else {
                "Ctrl+Enter"
            }),
        ),
        TopBarButton::ReplayMotion => (translate(ui, "tooltip.topbar.replayMotion"), None),
        TopBarButton::BrowserSidebar => (translate(ui, "editorRail.browserSidebar"), None),
        TopBarButton::OpenAccount
            if super::top_bar_commands::desktop_style(ui) && !ui.account.is_signed_in() =>
        {
            (translate(ui, "settings.account.signIn"), None)
        }
        TopBarButton::OpenAccount => (translate(ui, "tooltip.topbar.account"), None),
    };
    TopBarTooltip { label, shortcut }
}

pub(crate) fn command_label(
    ui: &EditorUiState,
    bar: &TopBar,
    button: TopBarButton,
) -> &'static str {
    match button {
        TopBarButton::OpenCollaboration if bar.desktop_share_label.is_some() => {
            translate(ui, "tooltip.topbar.shareLive")
        }
        TopBarButton::OpenAgentSettings if bar.desktop_commands => translate(ui, "settings.title"),
        _ => tooltip_for(ui, button).label,
    }
}

/// Whether `button`'s own surface is already open. Its dropdown or modal
/// says more than a tooltip would, and the tooltip would paint over it.
pub fn suppressed(ui: &EditorUiState, button: TopBarButton) -> bool {
    // Touch chrome paints its own navigation and More button. The desktop
    // hit-test underneath it must not label those controls or arm a dwell.
    if ui.touch_chrome() || ui.preview.mode || ui.home.visible || ui.workspace.visible {
        return true;
    }
    match button {
        TopBarButton::ToggleFileMenu => ui.file_menu_open,
        TopBarButton::OpenImportMenu => ui.import_menu_open || ui.import_menu.open,
        TopBarButton::ToggleLocale => ui.locale_picker.open,
        TopBarButton::OpenExportMenu => ui.export_quick_menu_open,
        TopBarButton::OpenAssetCenter => ui.scene_template_center.open,
        TopBarButton::OpenAgentSettings => ui.agent_settings_open,
        TopBarButton::OpenCollaboration => ui.collab.panel.open,
        TopBarButton::ToggleGitPanel => ui.git_panel.open,
        TopBarButton::OpenAccount => ui.account_menu_open,
        #[cfg(not(target_arch = "wasm32"))]
        TopBarButton::ActivateDocumentTab(_) | TopBarButton::CloseDocumentTab(_) => {
            ui.home.dashboard.interactive()
        }
        // Sidebar / theme / fullscreen / preview act immediately — they
        // open no surface that could cover or repeat the tooltip.
        TopBarButton::ToggleSidebar
        | TopBarButton::Home
        | TopBarButton::FileTitle
        | TopBarButton::NewFile
        | TopBarButton::BrowserSidebar
        | TopBarButton::ToggleTheme
        | TopBarButton::ToggleFullscreen
        | TopBarButton::TogglePreview
        | TopBarButton::ReplayMotion => false,
    }
}

/// The reveal instant stays valid after it has elapsed so the Web timer
/// can check that the wake still belongs to the current hover.
pub fn dwell_deadline_ms(ui: &EditorUiState) -> Option<u64> {
    let button = ui.topbar_button_hover?;
    if suppressed(ui, button) {
        return None;
    }
    Some(
        ui.editor_chrome_motion
            .top_bar_tip
            .reveal_at(ui.topbar_hover_since_ms?),
    )
}

/// Full native wake chain. Web uses the one-shot for the cold dwell
/// and the editor's existing paint-side coalescer for finite motion.
pub fn next_deadline_ms(ui: &EditorUiState, now_ms: u64) -> Option<u64> {
    let dwell = dwell_deadline_ms(ui).filter(|&at| now_ms < at);
    dwell
        .into_iter()
        .chain(animation_deadline_ms(ui, now_ms))
        .min()
}

pub fn animation_deadline_ms(ui: &EditorUiState, now_ms: u64) -> Option<u64> {
    if ui.touch_chrome() || ui.preview.mode || ui.home.visible || ui.workspace.visible {
        return None;
    }
    let chrome = ui.editor_chrome_motion;
    chrome.top_bar_tip.frame_deadline(
        dwell_deadline_ms(ui).and(ui.topbar_hover_since_ms),
        now_ms,
        chrome.sampled_at(),
        ui.reduced_motion,
    )
}

/// Ready is distinct from opacity at the exact first tick. Native also
/// owes the reveal when reduced motion leaves no envelope to schedule.
pub fn visible_button(ui: &EditorUiState, now_ms: u64) -> Option<TopBarButton> {
    (now_ms >= dwell_deadline_ms(ui)?).then_some(ui.topbar_button_hover?)
}

/// Paint the due tooltip, if any, under its button. Hosts call this
/// after the TopBar and the rails (so it can hang over the canvas) but
/// before every dropdown and modal.
///
/// Returns the painted rect, for tests.
pub fn paint_top_bar_tooltip(
    cx: &mut PaintCx<'_>,
    ui: &EditorUiState,
    top_bar: &TopBar,
    top_bar_rect: Rect,
    viewport_width: f32,
    now_ms: u64,
) -> Option<Rect> {
    let motion = ui.editor_chrome_motion.top_bar_tip;
    let leaving = motion.leaving(now_ms, ui.reduced_motion);
    let entering = visible_button(ui, now_ms)
        .zip(ui.topbar_hover_since_ms)
        .map(|(button, since)| (button, motion.opening(since, now_ms, ui.reduced_motion)));
    let mut painted = None;
    for (button, opacity) in [leaving, entering].into_iter().flatten() {
        if opacity > 0.0 && !suppressed(ui, button) {
            painted = paint_button(
                cx,
                ui,
                top_bar,
                top_bar_rect,
                viewport_width,
                button,
                opacity,
            )
            .or(painted);
        }
    }
    painted
}

fn paint_button(
    cx: &mut PaintCx<'_>,
    ui: &EditorUiState,
    top_bar: &TopBar,
    top_bar_rect: Rect,
    viewport_width: f32,
    button: TopBarButton,
    opacity: f32,
) -> Option<Rect> {
    let anchor = top_bar.button_rect_with_measure(top_bar_rect, button, |text, size| {
        crate::widgets::text_metrics::measure_chrome(cx.backend, text, size)
    })?;
    let shortcut = tooltip_for(ui, button).shortcut;
    let label = match button {
        TopBarButton::FileTitle => top_bar.file_name.as_str(),
        #[cfg(not(target_arch = "wasm32"))]
        TopBarButton::ActivateDocumentTab(id) => top_bar
            .document_tabs
            .as_ref()?
            .tabs
            .iter()
            .find(|tab| tab.id == id)?
            .title
            .as_str(),
        _ => command_label(ui, top_bar, button),
    };
    if label.is_empty() {
        return None;
    }
    frame::paint(
        cx,
        ui.effective_theme_mode(),
        anchor,
        viewport_width,
        label,
        shortcut,
        opacity,
    )
}

/// Static buttons for coverage checks. Document targets depend on live tabs.
pub const ALL_TOP_BAR_BUTTONS: [TopBarButton; 18] = [
    TopBarButton::ToggleSidebar,
    TopBarButton::ToggleFileMenu,
    TopBarButton::OpenImportMenu,
    TopBarButton::Home,
    TopBarButton::FileTitle,
    TopBarButton::NewFile,
    TopBarButton::ToggleTheme,
    TopBarButton::ToggleLocale,
    TopBarButton::OpenExportMenu,
    TopBarButton::OpenAssetCenter,
    TopBarButton::OpenAgentSettings,
    TopBarButton::OpenCollaboration,
    TopBarButton::ToggleGitPanel,
    TopBarButton::ToggleFullscreen,
    TopBarButton::TogglePreview,
    TopBarButton::BrowserSidebar,
    TopBarButton::ReplayMotion,
    TopBarButton::OpenAccount,
];
