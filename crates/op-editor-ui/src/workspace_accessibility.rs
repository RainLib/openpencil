//! Accessible controls for the professional editor's dock chrome.

use accesskit::{Action, Node, Role};
use op_editor_core::{
    editor_ui_state::editor_chrome_motion::ChromeControl, EditorState, LeftPanelTab,
};

use crate::widgets::{
    editor_panel_chrome, editor_workspace, host_canvas_geometry as geometry, slides_panel_flow,
    LayoutBox, LayoutCx, PaintCx, Toolbar, Widget, WidgetId,
};
use crate::{Rect, RenderBackend, Theme};

pub(crate) struct ChromeButton {
    pub control: ChromeControl,
    pub rect: Rect,
    label: &'static str,
    expanded: bool,
}

impl ChromeButton {
    pub fn controls(state: &EditorState, w: f32, h: f32, rail: Rect, toolbar: Rect) -> Vec<Self> {
        if !editor_workspace::active(state) || state.editor_ui.editor_navigation.view.is_some() {
            return Vec::new();
        }
        let ui = &state.editor_ui;
        let t = |key| crate::widgets::editor_state_ext::translate(ui, key);
        let mut buttons = Vec::with_capacity(5);
        if toolbar.size.y > 0.0 {
            buttons.push(Self {
                control: ChromeControl::Sidebar,
                rect: Toolbar::for_editor(state).sidebar_button_rect(toolbar),
                label: t("editorRail.sidebar"),
                expanded: ui.sidebar_open,
            });
        }
        if ui.sidebar_open {
            if let Some(tabs) = slides_panel_flow::tab_row(state, rail) {
                let labels = slides_panel_flow::tab_labels(state);
                for (tab, rect, label) in [
                    (LeftPanelTab::Chat, tabs.chat, labels.0),
                    (LeftPanelTab::Layers, tabs.layers, labels.1),
                    (LeftPanelTab::Slides, tabs.slides, labels.2),
                ] {
                    if rect.size.x > 0.0 && rect.size.y > 0.0 {
                        buttons.push(Self {
                            control: ChromeControl::WorkspaceTab(tab),
                            rect,
                            label,
                            expanded: ui.slides_panel.tab == tab,
                        });
                    }
                }
            }
        }
        if let Some(rect) = editor_panel_chrome::inspector_button_at(state, w, h) {
            buttons.push(Self {
                control: ChromeControl::Inspector,
                rect,
                label: t("rightPanel.design"),
                expanded: !ui.property_panel_collapsed,
            });
        }
        buttons
    }
}

pub fn control_for_id(target: u64) -> Option<ChromeControl> {
    Some(match target {
        3010 => ChromeControl::Sidebar,
        2010 => ChromeControl::Inspector,
        1010 => ChromeControl::WorkspaceTab(LeftPanelTab::Chat),
        1011 => ChromeControl::WorkspaceTab(LeftPanelTab::Layers),
        1012 => ChromeControl::WorkspaceTab(LeftPanelTab::Slides),
        _ => return None,
    })
}

fn control_id(control: ChromeControl) -> WidgetId {
    WidgetId::new(match control {
        ChromeControl::Sidebar => 3010,
        ChromeControl::Inspector => 2010,
        ChromeControl::WorkspaceTab(LeftPanelTab::Chat) => 1010,
        ChromeControl::WorkspaceTab(LeftPanelTab::Layers) => 1011,
        ChromeControl::WorkspaceTab(LeftPanelTab::Slides) => 1012,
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
        let mut node = Node::new(Role::Button);
        node.set_label(self.label);
        node.add_action(Action::Click);
        node.add_action(Action::Focus);
        node.set_toggled(if self.expanded {
            accesskit::Toggled::True
        } else {
            accesskit::Toggled::False
        });
        node
    }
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
    let Some(ChromeControl::WorkspaceTab(tab)) =
        state.editor_ui.editor_chrome_motion.keyboard_focus
    else {
        return;
    };
    if let Some(tabs) = slides_panel_flow::tab_row(state, rail) {
        let rect = match tab {
            LeftPanelTab::Chat => tabs.chat,
            LeftPanelTab::Layers => tabs.layers,
            LeftPanelTab::Slides => tabs.slides,
        };
        if rect.size.x > 0.0 {
            paint_focus(backend, rect, 8.0, theme);
        }
    }
}
