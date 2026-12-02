//! Accessible controls for the professional editor's dock chrome.

use accesskit::{Action, Node, Role};
use op_editor_core::{
    editor_ui_state::{
        editor_chrome_motion::ChromeControl, inspector_presentation::InspectorPresentation,
    },
    EditorState, LeftPanelTab, TopBarButton,
};

use crate::widgets::{
    editor_panel_chrome, editor_workspace, host_canvas_geometry as geometry, slides_panel_flow,
    top_bar_tooltip, LayoutBox, LayoutCx, PaintCx, Toolbar, TopBar, Widget, WidgetId,
};
use crate::{Rect, RenderBackend, Theme};

#[cfg(not(target_arch = "wasm32"))]
type ChromeLabel = std::borrow::Cow<'static, str>;
#[cfg(target_arch = "wasm32")]
type ChromeLabel = &'static str;

pub(crate) struct ChromeButton {
    pub control: ChromeControl,
    pub rect: Rect,
    label: ChromeLabel,
    expanded: bool,
    shortcut: Option<&'static str>,
    #[cfg(not(target_arch = "wasm32"))]
    description: Option<&'static str>,
}

pub const TOP_BAR_PLAY_ID: u64 = 1_021;
pub const COMPONENTS_TAB_ID: u64 = 1_013;
pub const LIBRARIES_TAB_ID: u64 = 1_014;
pub const CHAT_HISTORY_TAB_ID: u64 = 1_015;
pub const TOP_BAR_SIDEBAR_ID: u64 = 1_022;
pub const TOP_BAR_NEW_FILE_ID: u64 = 1_023;
pub const TOP_BAR_BROWSER_ID: u64 = 1_024;

const DESKTOP_COMMANDS: &[(TopBarButton, u64)] = &[
    (TopBarButton::OpenAccount, 1_025),
    (TopBarButton::OpenCollaboration, 1_026),
    (TopBarButton::OpenAgentSettings, 1_027),
    (TopBarButton::ToggleTheme, 1_028),
    (TopBarButton::ToggleLocale, 1_029),
    (TopBarButton::OpenExportMenu, 1_030),
    (TopBarButton::ToggleFullscreen, 1_031),
];

pub fn desktop_command_id(button: TopBarButton) -> Option<u64> {
    DESKTOP_COMMANDS
        .iter()
        .find_map(|&(b, id)| (b == button).then_some(id))
}

pub fn desktop_command_for_id(id: u64) -> Option<TopBarButton> {
    DESKTOP_COMMANDS
        .iter()
        .find_map(|&(b, target)| (target == id).then_some(b))
}

pub fn desktop_command_focus(button: TopBarButton) -> ChromeControl {
    if button == TopBarButton::TogglePreview {
        ChromeControl::Play
    } else {
        ChromeControl::TopBar(button)
    }
}

/// Same bounds as paint and native pointer hit-testing. A raised dropdown
/// owns input until it closes, including against stale semantic requests.
pub fn desktop_command_targets(state: &EditorState, width: f32) -> Vec<(TopBarButton, Rect)> {
    let bar = TopBar::for_editor(state);
    desktop_targets(state, &bar, editor_workspace::top_bar_rect(width))
        .map(|targets| targets.collect())
        .unwrap_or_default()
}

fn desktop_targets<'a>(
    state: &'a EditorState,
    bar: &'a TopBar,
    top: Rect,
) -> Option<impl Iterator<Item = (TopBarButton, Rect)> + 'a> {
    use TopBarButton as B;
    let ui = &state.editor_ui;
    if !crate::widgets::editor_navigation::available(state)
        || ui.editor_navigation.view.is_some()
        || ui.home.dashboard.interactive()
        || ui.scene_template_center.open
        || ui.file_menu_open
        || ui.import_menu_open
    {
        return None;
    }
    let owner = if ui.collab.panel.open {
        Some(B::OpenCollaboration)
    } else if ui.account_menu_open || ui.export_quick_menu_open || ui.locale_picker.open {
        Some(B::OpenAccount)
    } else {
        None
    };
    Some(bar.native_command_order()?.filter_map(move |b| {
        (owner.is_none() || owner == Some(b))
            .then(|| bar.button_rect(top, b))
            .flatten()
            .map(|bounds| (b, bounds))
    }))
}

impl ChromeButton {
    fn new(control: ChromeControl, rect: Rect, label: impl Into<ChromeLabel>) -> Self {
        Self {
            control,
            rect,
            label: label.into(),
            expanded: false,
            shortcut: None,
            #[cfg(not(target_arch = "wasm32"))]
            description: None,
        }
    }

    pub fn controls(state: &EditorState, w: f32, h: f32, rail: Rect, toolbar: Rect) -> Vec<Self> {
        if !editor_workspace::active(state) || state.editor_ui.editor_navigation.view.is_some() {
            return Vec::new();
        }
        let ui = &state.editor_ui;
        let t = |key| crate::widgets::editor_state_ext::translate(ui, key);
        let mut buttons = Vec::with_capacity(8);
        if super::widgets::editor_navigation::available(state)
            && !ui.file_menu_open
            && !ui.scene_template_center.open
            && !ui.home.dashboard.interactive()
        {
            let bar = TopBar::for_editor(state);
            let top = editor_workspace::top_bar_rect(w);
            let is_native = bar.native_command_order().is_some();
            for button in [
                TopBarButton::ToggleSidebar,
                TopBarButton::NewFile,
                TopBarButton::BrowserSidebar,
            ] {
                #[cfg(not(target_arch = "wasm32"))]
                if button == TopBarButton::NewFile {
                    document_tabs::append_controls(&mut buttons, &bar, top, ui);
                }
                if button == TopBarButton::BrowserSidebar
                    && (is_native || !op_editor_core::browser_layer::can_toggle_sidebar(state))
                {
                    continue;
                }
                if let Some(rect) = bar.button_rect(top, button) {
                    let mut control = Self::new(
                        ChromeControl::TopBar(button),
                        rect,
                        top_bar_tooltip::tooltip_for(ui, button).label,
                    );
                    control.expanded = match button {
                        TopBarButton::ToggleSidebar => ui.sidebar_open,
                        TopBarButton::BrowserSidebar => {
                            ui.editor_navigation.browser_presentation.sidebar_open
                        }
                        _ => false,
                    };
                    buttons.push(control);
                }
            }
            if let Some(commands) = desktop_targets(state, &bar, top) {
                for (button, rect) in commands {
                    if button == TopBarButton::OpenAssetCenter {
                        continue; // Existing Goodies dialog and trigger own this ID.
                    }
                    let mut control = Self::new(
                        desktop_command_focus(button),
                        rect,
                        top_bar_tooltip::command_label(ui, &bar, button),
                    );
                    #[cfg(not(target_arch = "wasm32"))]
                    if button == TopBarButton::OpenAccount {
                        let peers = bar.collab.avatars.len() + bar.collab.participant_overflow;
                        if peers > 0 {
                            let count = t("collab.topbar.participants")
                                .replace("{{count}}", &peers.to_string());
                            control.label = format!("{} · {count}", control.label).into();
                        }
                    }
                    control.expanded = match button {
                        TopBarButton::BrowserSidebar => {
                            ui.editor_navigation.browser_presentation.sidebar_open
                        }
                        TopBarButton::OpenAccount => ui.account_menu_open,
                        TopBarButton::OpenCollaboration => ui.collab.panel.open,
                        TopBarButton::ToggleLocale => ui.locale_picker.open,
                        TopBarButton::OpenExportMenu => ui.export_quick_menu_open,
                        _ => false,
                    };
                    control.shortcut = command_shortcut(ui, button);
                    buttons.push(control);
                }
            } else if !is_native {
                if let Some(rect) = bar.button_rect(top, TopBarButton::TogglePreview) {
                    let mut play =
                        Self::new(ChromeControl::Play, rect, top_bar_tooltip::play_label(ui));
                    play.shortcut = command_shortcut(ui, TopBarButton::TogglePreview);
                    buttons.push(play);
                }
            };
        }
        let sidebar_rect = Toolbar::for_editor(state).sidebar_button_rect(toolbar);
        if sidebar_rect.size.y > 0.0 {
            let mut sidebar = Self::new(
                ChromeControl::Sidebar,
                sidebar_rect,
                t("editorRail.sidebar"),
            );
            sidebar.expanded = ui.sidebar_open;
            buttons.push(sidebar);
        }
        if ui.sidebar_open {
            if let Some(tabs) = slides_panel_flow::tab_row(state, rail) {
                let labels = slides_panel_flow::tab_row_desc(state);
                if tabs.history.size.x > 0.0 {
                    let mut history = Self::new(
                        ChromeControl::ChatHistory,
                        tabs.history,
                        t("ai.chatHistory"),
                    );
                    history.expanded = tabs.history_open;
                    buttons.push(history);
                }
                for tab in LeftPanelTab::ORDER {
                    let rect = tabs.rect_of(tab);
                    if rect.size.x > 0.0 && rect.size.y > 0.0 {
                        let mut button =
                            Self::new(ChromeControl::WorkspaceTab(tab), rect, labels.label(tab));
                        button.expanded = tabs.selected(tab);
                        buttons.push(button);
                    }
                }
            }
        }
        if let Some(rect) = editor_panel_chrome::inspector_button_at(state, w, h) {
            let mut inspector = Self::new(ChromeControl::Inspector, rect, t("rightPanel.design"));
            inspector.expanded = state.inspector_presentation_at(w) == InspectorPresentation::Full;
            buttons.push(inspector);
        }
        buttons
    }
}

fn command_shortcut(
    ui: &op_editor_core::EditorUiState,
    button: TopBarButton,
) -> Option<&'static str> {
    match button {
        TopBarButton::TogglePreview => Some(if top_bar_tooltip::play_uses_command_key(ui) {
            "Meta+Enter"
        } else {
            "Control+Enter"
        }),
        TopBarButton::OpenAgentSettings => Some(if cfg!(target_os = "macos") {
            "Meta+,"
        } else {
            "Control+,"
        }),
        _ => None,
    }
}

pub fn control_for_id(target: u64) -> Option<ChromeControl> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(button) = document_tabs::button_for_id(target) {
        return Some(ChromeControl::TopBar(button));
    }
    if let Some(button) = desktop_command_for_id(target) {
        return Some(ChromeControl::TopBar(button));
    }
    Some(match target {
        TOP_BAR_PLAY_ID => ChromeControl::Play,
        TOP_BAR_SIDEBAR_ID => ChromeControl::TopBar(TopBarButton::ToggleSidebar),
        TOP_BAR_NEW_FILE_ID => ChromeControl::TopBar(TopBarButton::NewFile),
        TOP_BAR_BROWSER_ID => ChromeControl::TopBar(TopBarButton::BrowserSidebar),
        3010 => ChromeControl::Sidebar,
        2010 => ChromeControl::Inspector,
        1010 => ChromeControl::WorkspaceTab(LeftPanelTab::Chat),
        1011 => ChromeControl::WorkspaceTab(LeftPanelTab::Layers),
        1012 => ChromeControl::WorkspaceTab(LeftPanelTab::Slides),
        COMPONENTS_TAB_ID => ChromeControl::WorkspaceTab(LeftPanelTab::Components),
        LIBRARIES_TAB_ID => ChromeControl::WorkspaceTab(LeftPanelTab::Libraries),
        CHAT_HISTORY_TAB_ID => ChromeControl::ChatHistory,
        _ => return None,
    })
}

fn control_id(control: ChromeControl) -> WidgetId {
    WidgetId::new(match control {
        ChromeControl::Play => TOP_BAR_PLAY_ID,
        ChromeControl::TopBar(TopBarButton::ToggleSidebar) => TOP_BAR_SIDEBAR_ID,
        ChromeControl::TopBar(TopBarButton::NewFile) => TOP_BAR_NEW_FILE_ID,
        ChromeControl::TopBar(TopBarButton::BrowserSidebar) => TOP_BAR_BROWSER_ID,
        #[cfg(not(target_arch = "wasm32"))]
        ChromeControl::TopBar(button) if document_tabs::owns(button) => document_tabs::id(button),
        ChromeControl::TopBar(button) => {
            desktop_command_id(button).expect("registered top-bar semantic control")
        }
        ChromeControl::Sidebar => 3010,
        ChromeControl::Inspector => 2010,
        ChromeControl::ChatHistory => CHAT_HISTORY_TAB_ID,
        ChromeControl::WorkspaceTab(LeftPanelTab::Chat) => 1010,
        ChromeControl::WorkspaceTab(LeftPanelTab::Layers) => 1011,
        ChromeControl::WorkspaceTab(LeftPanelTab::Slides) => 1012,
        ChromeControl::WorkspaceTab(LeftPanelTab::Components) => COMPONENTS_TAB_ID,
        ChromeControl::WorkspaceTab(LeftPanelTab::Libraries) => LIBRARIES_TAB_ID,
    })
}

impl Widget for ChromeButton {
    fn id(&self) -> WidgetId {
        control_id(self.control)
    }
    fn layout(&self, _: &LayoutCx) -> LayoutBox {
        LayoutBox { rect: self.rect }
    }
    fn paint(&self, _: &mut PaintCx<'_>, _: Rect) {}
    fn access_node(&self) -> Node {
        #[cfg(not(target_arch = "wasm32"))]
        if let ChromeControl::TopBar(button) = self.control {
            if document_tabs::owns(button) {
                return document_tabs::access_node(self, button);
            }
        }
        let mut node = Node::new(Role::Button);
        let label: &str = self.label.as_ref();
        node.set_label(label);
        node.add_action(Action::Click);
        node.add_action(Action::Focus);
        if self.control == ChromeControl::TopBar(TopBarButton::OpenAccount) {
            node.set_has_popup(accesskit::HasPopup::Menu);
        }
        if let Some(shortcut) = self.shortcut {
            node.set_keyboard_shortcut(shortcut);
        } else if matches!(
            self.control,
            ChromeControl::Inspector
                | ChromeControl::TopBar(
                    TopBarButton::BrowserSidebar
                        | TopBarButton::OpenAccount
                        | TopBarButton::OpenCollaboration
                        | TopBarButton::ToggleLocale
                        | TopBarButton::OpenExportMenu
                )
        ) {
            node.set_expanded(self.expanded);
        } else if !matches!(
            self.control,
            ChromeControl::TopBar(
                TopBarButton::NewFile | TopBarButton::ToggleTheme | TopBarButton::ToggleFullscreen
            )
        ) {
            node.set_toggled(if self.expanded {
                accesskit::Toggled::True
            } else {
                accesskit::Toggled::False
            });
        }
        node
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[path = "workspace_document_tab_accessibility.rs"]
mod document_tabs;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use document_tabs::group as group_document_tabs;

/// Top-bar document clicks that can queue a host-side file action. Desktop
/// uses this alongside the file menu when draining AX activation events.
#[cfg(not(target_arch = "wasm32"))]
pub fn is_document_tab_action_id(id: u64) -> bool {
    id == TOP_BAR_NEW_FILE_ID || document_tabs::button_for_id(id).is_some()
}

pub fn clear_top_bar_focus(state: &mut EditorState, target: u64, is_focus: bool) -> bool {
    is_focus
        && state
            .editor_ui
            .editor_chrome_motion
            .keyboard_focus
            .take_if(|c| {
                matches!(*c, ChromeControl::Play | ChromeControl::TopBar(_))
                    && control_for_id(target) != Some(*c)
            })
            .is_some()
}

pub(crate) fn present(control: ChromeControl, state: &EditorState, w: f32, h: f32) -> bool {
    ChromeButton::controls(
        state,
        w,
        h,
        geometry::layer_panel_rect_at(state, w, h),
        geometry::toolbar_rect_for(state, w, h),
    )
    .iter()
    .any(|button| button.control == control)
}

pub fn paint_focus(backend: &mut dyn RenderBackend, rect: Rect, radius: f32, theme: &Theme) {
    backend.stroke_round_rect(rect, radius, theme.primary, 1.5);
}

pub fn paint_tab_focus(
    backend: &mut dyn RenderBackend,
    state: &EditorState,
    rail: Rect,
    theme: &Theme,
) {
    let Some(focus) = state.editor_ui.editor_chrome_motion.keyboard_focus else {
        return;
    };
    if let Some(tabs) = slides_panel_flow::tab_row(state, rail) {
        let rect = match focus {
            ChromeControl::WorkspaceTab(tab) => tabs.rect_of(tab),
            ChromeControl::ChatHistory => tabs.history,
            _ => return,
        };
        if rect.size.x <= 0.0 {
            return;
        }
        if editor_workspace::active(state) && theme.background.r < 0.5 {
            // The measured dark focus ring sits outside the tab. It
            // mustn't make an inactive tab read as selected or hovered.
            let ring = Rect::xywh(
                rect.origin.x - 1.5,
                rect.origin.y - 1.5,
                rect.size.x + 3.0,
                rect.size.y + 3.0,
            );
            backend.stroke_round_rect(
                ring,
                9.5,
                crate::Color::rgb_u8(83, 81, 90).with_alpha(0.5),
                3.0,
            );
        } else {
            paint_focus(backend, rect, 8.0, theme);
        }
    }
}
