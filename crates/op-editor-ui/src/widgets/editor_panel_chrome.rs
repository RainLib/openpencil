//! Shared floating-panel trim and the inspector disclosure affordance.

use super::editor_state_ext::theme_for;
use super::editor_workspace::{INSPECTOR_RADIUS, PANEL_RADIUS};
use super::host_canvas_geometry::{EDITOR_PANEL_INSET, EDITOR_PANEL_TOP};
use super::icons::{draw_icon, Icon};
use crate::{Point2D, Rect, RenderBackend, TextLayout, Theme};
use op_editor_core::{
    editor_ui_state::inspector_presentation::InspectorPresentation, EditorState, PenNodeExt,
};

const INSPECTOR_HEADER_HEIGHT: f32 = 40.0;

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

fn inspector_button(state: &EditorState, width: f32) -> Option<Rect> {
    let ui = &state.editor_ui;
    let mode = state.inspector_presentation_at(width);
    if !ui.professional_canvas_visible()
        || ui.agent_settings_open
        || mode == InspectorPresentation::Hidden
    {
        return None;
    }
    if pane_disclosure(state, width, mode) {
        return Some(Rect::xywh(
            width - EDITOR_PANEL_INSET - 38.0,
            EDITOR_PANEL_TOP + 8.0,
            24.0,
            24.0,
        ));
    }
    Some(Rect::xywh(
        width - EDITOR_PANEL_INSET - 12.0 - 28.0,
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

pub fn inspector_hover(state: &mut EditorState, point: Point2D, width: f32, height: f32) -> bool {
    let over =
        inspector_button_at(state, width, height).is_some_and(|button| button.contains(point));
    let hovered = &mut state.editor_ui.property_panel_disclosure_hovered;
    std::mem::replace(hovered, over) != over
}

pub fn paint_inspector_button(
    backend: &mut dyn RenderBackend,
    state: &EditorState,
    width: f32,
    height: f32,
) {
    let Some(rect) = inspector_button_at(state, width, height) else {
        return;
    };
    let ui = &state.editor_ui;
    let theme = theme_for(ui);
    let mode = state.inspector_presentation_at(width);
    if let Some(header) = collapsed_inspector_header(state, width, height) {
        let (fill, border) = theme.editor_panel_colors();
        backend.fill_round_rect(header, INSPECTOR_RADIUS, fill);
        backend.stroke_round_rect(header, INSPECTOR_RADIUS, border, 1.0);
        let (name, icon) = inspector_title(state);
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
    if ui.property_panel_disclosure_hovered {
        backend.fill_round_rect(rect, 8.0, theme.button_hover);
    }
    if pane_disclosure(state, width, mode) {
        let p = rect.origin + Point2D::splat(6.0);
        let color = theme.muted_foreground;
        backend.stroke_round_rect(Rect::xywh(p.x, p.y, 12.0, 12.0), 1.3, color, 1.2);
        backend.stroke_line(
            p + Point2D::new(8.0, 0.0),
            p + Point2D::new(8.0, 12.0),
            color,
            1.0,
        );
        if mode == InspectorPresentation::Header {
            backend.stroke_line(
                p + Point2D::new(5.5, 4.0),
                p + Point2D::new(3.5, 6.0),
                color,
                1.0,
            );
            backend.stroke_line(
                p + Point2D::new(3.5, 6.0),
                p + Point2D::new(5.5, 8.0),
                color,
                1.0,
            );
        }
    } else {
        draw_icon(
            backend,
            Icon::ChevronRight,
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

fn inspector_title(state: &EditorState) -> (&str, Icon) {
    use super::layer_panel_walkers::{icon_for_node, kind_label};
    let ui = &state.editor_ui;
    if state.selection_count() == 1
        && ui.effective_property_tab() == op_editor_core::PropertyTab::Design
    {
        if let Some(node) = state.selected_node() {
            return (
                node.base()
                    .name
                    .as_deref()
                    .unwrap_or_else(|| kind_label(node)),
                icon_for_node(node),
            );
        }
    }
    (
        super::editor_state_ext::translate(ui, "rightPanel.design"),
        Icon::Layers,
    )
}

fn pane_disclosure(state: &EditorState, width: f32, mode: InspectorPresentation) -> bool {
    use jian_ops_schema::node::PenNode;
    mode == InspectorPresentation::Header
        || state.editor_ui.compact_inspector_workspace(width)
        || (state.selection_count() == 1
            && state.editor_ui.effective_property_tab() == op_editor_core::PropertyTab::Design
            && matches!(
                state.selected_node(),
                Some(PenNode::Rectangle(_) | PenNode::Frame(_))
            ))
        || (state.tool == op_editor_core::Tool::Scale
            && state.selection_count() > 1
            && state.ui.scale_inspector.source(state).is_some())
}

pub(crate) fn collapsed_inspector_header(
    state: &EditorState,
    width: f32,
    height: f32,
) -> Option<Rect> {
    if state.inspector_presentation_at(width) != InspectorPresentation::Header {
        return None;
    }
    inspector_button_at(state, width, height)?;
    let mut rect = super::editor_workspace::EditorWorkspaceLayout::inspector(state, width, height);
    rect.size.y = INSPECTOR_HEADER_HEIGHT.min(rect.size.y);
    Some(rect)
}
