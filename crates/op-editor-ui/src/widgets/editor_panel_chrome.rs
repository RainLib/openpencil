//! Shared floating-panel trim and the inspector disclosure affordance.

use super::editor_state_ext::theme_for;
use super::editor_workspace::PANEL_RADIUS;
use super::host_canvas_geometry::{EDITOR_PANEL_INSET, EDITOR_PANEL_TOP};
use super::icons::{draw_icon, Icon};
use crate::{Point2D, Rect, RenderBackend, TextLayout, Theme};
use op_editor_core::{toolbar_state::EditorNavigationView, EditorState, PenNodeExt};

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
    if super::editor_workspace::active(state) {
        backend.restore();
        let edge = super::sidebar_navigation_chrome::SidebarColors::new(theme).edge;
        backend.stroke_round_rect(rect, PANEL_RADIUS, edge, 1.0);
    } else {
        end_card(backend, rect, PANEL_RADIUS, theme);
    }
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
    if shape_title(state).is_some() || multi_scale_header(state) {
        return Some(Rect::xywh(
            width - EDITOR_PANEL_INSET - 38.0,
            EDITOR_PANEL_TOP + 8.0,
            24.0,
            24.0,
        ));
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
    let shape = shape_title(state);
    if let Some(header) = collapsed_inspector_header(state, width) {
        let (fill, border) = theme.editor_panel_colors();
        backend.fill_round_rect(header, 14.0, fill);
        backend.stroke_round_rect(header, 14.0, border, 1.0);
        if let Some((name, icon)) = shape {
            draw_icon(
                backend,
                icon,
                header.origin + Point2D::new(16.0, 13.0),
                14.0,
                theme.muted_foreground,
                1.4,
            );
            let available = (rect.origin.x - header.origin.x - 42.0).max(0.0);
            let name = super::text_metrics::fit_chrome(backend, name, available, 11.0);
            let text = TextLayout::single_run(
                &name,
                "system-ui",
                11.0,
                theme.foreground.to_jian(),
                Point2D::ZERO,
            );
            backend.draw_text(&text, header.origin + Point2D::new(36.0, 24.0));
        }
    } else if ui.property_panel_collapsed {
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
    if shape.is_some() || multi_scale_header(state) {
        let p = rect.origin + Point2D::splat(6.0);
        let color = theme.muted_foreground;
        backend.stroke_round_rect(Rect::xywh(p.x, p.y, 12.0, 12.0), 1.3, color, 1.2);
        backend.stroke_line(
            p + Point2D::new(8.0, 0.0),
            p + Point2D::new(8.0, 12.0),
            color,
            1.0,
        );
    } else {
        draw_icon(
            backend,
            icon,
            rect.origin + Point2D::splat(7.0),
            14.0,
            theme.foreground,
            1.4,
        );
    }
    use op_editor_core::editor_ui_state::editor_chrome_motion::ChromeControl;
    if ui.editor_chrome_motion.keyboard_focus == Some(ChromeControl::Inspector) {
        crate::workspace_accessibility::paint_focus(backend, rect, 8.0, &theme);
    }
}

fn shape_title(state: &EditorState) -> Option<(&str, Icon)> {
    use jian_ops_schema::node::PenNode;
    use op_editor_core::PropertyTab;
    if state.selection_count() != 1
        || state.editor_ui.effective_property_tab() != PropertyTab::Design
    {
        return None;
    }
    let node = state.selected_node()?;
    let (fallback, icon) = match node {
        PenNode::Rectangle(_) => ("Rectangle", Icon::Square),
        PenNode::Frame(_) => ("Frame", Icon::Hash),
        _ => return None,
    };
    Some((node.base().name.as_deref().unwrap_or(fallback), icon))
}

fn multi_scale_header(state: &EditorState) -> bool {
    state.tool == op_editor_core::Tool::Scale
        && state.selection_count() > 1
        && !state.editor_ui.property_panel_collapsed
        && state.ui.scale_inspector.source(state).is_some()
}

pub(crate) fn collapsed_inspector_header(state: &EditorState, width: f32) -> Option<Rect> {
    if !state.editor_ui.property_panel_collapsed || shape_title(state).is_none() {
        return None;
    }
    inspector_button(state, width)?;
    let mut rect = super::editor_workspace::EditorWorkspaceLayout::inspector(
        state,
        width,
        EDITOR_PANEL_TOP + 40.0 + EDITOR_PANEL_INSET,
    );
    rect.size.y = 40.0;
    Some(rect)
}
