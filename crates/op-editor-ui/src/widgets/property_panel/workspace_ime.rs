//! Map compact inspector text inputs to their on-screen IME anchors.

use super::PropertyPanel;
use op_editor_core::{EditorState, PropertyFocus};

/// Follow the active compact Inspector field, even after Tab or scroll.
pub fn workspace_text_inspector_ime_rect(
    state: &EditorState,
    w: f32,
    h: f32,
) -> Option<crate::Rect> {
    use super::shape::ShapeLayout;
    use PropertyFocus as F;
    if let Some(rect) = super::super::property_panel_inner_shadow::ime_rect(state, w, h) {
        return Some(rect);
    }
    let focus = state.ui.property_focus?;
    if !state.property_panel_visible() {
        return None;
    }
    let panel = PropertyPanel::for_selection(state)?;
    let physical = crate::widgets::host_canvas_geometry::property_panel_rect(state, w, h);
    let logical = panel.logical_rect(physical);
    let visible = panel.visible_sections();
    let scrolled = panel.scrolled_rect(logical);
    let open_stroke = (visible.open_stroke_cap && matches!(focus, F::StrokeHex | F::StrokeWidth))
        || visible.path_stroke.is_some() && super::path_stroke::owns_field(focus);
    let frame_flex = super::shape::frame_flex_ime_rect(&panel, scrolled, focus);
    let row = if let F::AsciiMotion(field) = focus {
        panel.ascii_motion_layout(logical)?.input_rect(field)?
    } else if let F::Scale(field) = focus {
        panel.scale_input_rect(scrolled, field)?
    } else if focus == F::NodeContext && visible.path_context.is_some() {
        super::path_context::section(scrolled, visible)?.input()?.1
    } else if focus == F::Opacity && visible.path_appearance.is_some() {
        super::path_appearance::focused_input_rect(&panel, scrolled)?
    } else if open_stroke {
        super::open_stroke_cap::focused_input_rect(&panel, scrolled, focus)?
    } else if let Some((rect, _)) = frame_flex {
        rect
    } else if panel.mixed.is_some() {
        ShapeLayout::new(scrolled, visible)?
            .input_rects(visible, &panel.snapshot.interactions)
            .into_iter()
            .find_map(|(key, rect)| (key == focus).then_some(rect))?
    } else if matches!(focus, F::FontSize | F::LineHeight | F::LetterSpacing) {
        ShapeLayout::new(scrolled, visible)?
            .typography()?
            .inputs()
            .into_iter()
            .find_map(|(key, rect)| (key == focus).then_some(rect))?
    } else {
        return None;
    };
    if row.origin.y < logical.origin.y + panel.pinned_height()
        || row.origin.y + row.size.y > logical.origin.y + logical.size.y
    {
        return None;
    }
    let inset = frame_flex.map(|(_, inset)| inset).unwrap_or(match focus {
        F::StrokeOpacity | F::StrokePaintOpacity(_) => 7.0,
        F::StrokePattern => 7.0,
        F::Scale(op_editor_core::selection_scale::ScaleField::Factor) => 20.0,
        F::NodeContext => 8.0,
        F::AsciiMotion(_) => (row.size.x - 32.0).max(0.0),
        F::StrokePaintHex(_) | F::StrokeHex if visible.path_stroke.is_some() => {
            crate::widgets::property_panel_stroke::PATH_STROKE_HEX_INSET
        }
        F::StrokeHex if open_stroke => 30.0,
        _ => 24.0,
    });
    let caret = crate::Rect::xywh(row.origin.x + inset, row.origin.y, 1.5, row.size.y);
    Some(panel.physical_rect(logical, caret))
}
