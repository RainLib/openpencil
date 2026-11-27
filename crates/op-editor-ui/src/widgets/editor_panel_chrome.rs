//! Shared floating-panel trim and the inspector disclosure affordance.

use super::editor_state_ext::theme_for;
use super::editor_workspace::PANEL_RADIUS;
use super::host_canvas_geometry::{EDITOR_PANEL_INSET, EDITOR_PANEL_TOP};
use super::icons::{draw_icon, Icon};
use crate::{Point2D, Rect, RenderBackend, Theme};
use op_editor_core::{toolbar_state::EditorNavigationView, EditorState};

pub fn begin_card(backend: &mut dyn RenderBackend, rect: Rect, radius: f32) {
    backend.save();
    backend.clip_round_rect(rect, radius);
}

pub fn end_card(backend: &mut dyn RenderBackend, rect: Rect, radius: f32, theme: &Theme) {
    backend.restore();
    backend.stroke_round_rect(rect, radius, theme.editor_panel_colors().1, 1.0);
}

pub fn begin_sidebar(backend: &mut dyn RenderBackend, rect: Rect) {
    begin_card(backend, rect, PANEL_RADIUS);
}

pub fn end_sidebar(
    backend: &mut dyn RenderBackend,
    state: &EditorState,
    rect: Rect,
    theme: &Theme,
) {
    end_card(backend, rect, PANEL_RADIUS, theme);
    crate::workspace_accessibility::paint_tab_focus(backend, state, rect, theme);
}

pub fn inspector_button(state: &EditorState, width: f32) -> Option<Rect> {
    let ui = &state.editor_ui;
    if ui.touch_chrome()
        || ui.home.visible
        || ui.workspace.visible
        || ui.works_reader_visible()
        || ui.preview.mode
        || ui.agent_settings_open
        || ui.editor_navigation.view == Some(EditorNavigationView::Layers)
        || !state.has_property_panel_content()
    {
        return None;
    }
    let gap = if ui.property_panel_collapsed {
        0.0
    } else {
        12.0
    };
    Some(Rect::xywh(
        width - EDITOR_PANEL_INSET - gap - 28.0,
        EDITOR_PANEL_TOP + 6.0,
        28.0,
        28.0,
    ))
}

pub fn inspector_button_at(state: &EditorState, width: f32, height: f32) -> Option<Rect> {
    (height >= EDITOR_PANEL_TOP + 34.0 && width >= 56.0)
        .then(|| inspector_button(state, width))
        .flatten()
}

pub fn inspector_hover(state: &mut EditorState, point: Point2D, width: f32) -> bool {
    let over = inspector_button(state, width).is_some_and(|button| button.contains(point));
    let hovered = &mut state.editor_ui.property_panel_disclosure_hovered;
    std::mem::replace(hovered, over) != over
}

pub fn paint_inspector_button(backend: &mut dyn RenderBackend, state: &EditorState, width: f32) {
    let Some(rect) = inspector_button(state, width) else {
        return;
    };
    let ui = &state.editor_ui;
    let theme = theme_for(ui);
    if ui.property_panel_collapsed {
        let (fill, border) = theme.editor_panel_colors();
        backend.fill_round_rect(rect, 8.0, fill);
        backend.stroke_round_rect(rect, 8.0, border, 1.0);
    }
    if ui.property_panel_disclosure_hovered {
        backend.fill_round_rect(rect, 8.0, theme.button_hover);
    }
    let icon = if ui.property_panel_collapsed {
        Icon::ChevronLeft
    } else {
        Icon::ChevronRight
    };
    draw_icon(
        backend,
        icon,
        rect.origin + Point2D::splat(7.0),
        14.0,
        theme.foreground,
        1.4,
    );
    use op_editor_core::editor_ui_state::editor_chrome_motion::ChromeControl;
    if ui.editor_chrome_motion.keyboard_focus == Some(ChromeControl::Inspector) {
        crate::workspace_accessibility::paint_focus(backend, rect, 8.0, &theme);
    }
}
