//! Shared ordered Inspector keyboard traversal and draft seeding.

use super::{property_focus_initial, EditorState, PropertyFocus, PropertyPanel};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTabStop {
    Input(PropertyFocus),
    StrokeEdge(op_editor_core::editor_ui_state::mixed_stroke_edges::StrokeEdge),
}

/// A focused field uses the ordered workspace traversal only for panels
/// that actually expose its sequence of inputs and combo boxes.
pub fn workspace_tab_anchor(
    state: &EditorState,
    scene: &crate::layout_scene::LayoutScene,
) -> Option<PropertyFocus> {
    state.ui.property_focus.filter(|_| {
        PropertyPanel::for_selection_with_scene(state, scene)
            .is_some_and(|panel| panel.has_ordered_tab_stops())
    })
}

/// The host commits the current draft with its own compiler before calling.
pub fn step_workspace_input(
    state: &mut EditorState,
    scene: &crate::layout_scene::LayoutScene,
    panel_rect: crate::Rect,
    previous: PropertyFocus,
    backward: bool,
    now_ms: u64,
) -> Option<InspectorTabStop> {
    step_workspace_stop(
        state,
        scene,
        panel_rect,
        InspectorTabStop::Input(previous),
        backward,
        now_ms,
    )
}

/// Traverse real input and combobox rows in their shared painted order.
pub(crate) fn step_workspace_stop(
    state: &mut EditorState,
    scene: &crate::layout_scene::LayoutScene,
    panel_rect: crate::Rect,
    previous: InspectorTabStop,
    backward: bool,
    now_ms: u64,
) -> Option<InspectorTabStop> {
    use crate::widgets::property_panel::mixed_stroke_edges as edges;
    use crate::widgets::property_panel::{path_stroke, PropertyPanelAction};
    use crate::widgets::property_panel_sections::editable_input_rects_with_interactions;
    use InspectorTabStop::{Input, StrokeEdge};
    let panel = PropertyPanel::for_selection_with_scene(state, scene)?;
    if !panel.has_ordered_tab_stops() {
        return None;
    }
    let panel_rect = if panel.path_stroke.is_some() {
        panel.logical_rect(panel_rect)
    } else {
        panel_rect
    };
    if let Some(outcome) = crate::widgets::property_panel::ascii_motion::step_tab(
        &panel, state, panel_rect, previous, backward, now_ms,
    ) {
        return outcome;
    }
    let mut fields: Vec<_> = if let Some(scale) = panel.scale_layout(panel_rect) {
        let mut fields: Vec<_> = scale
            .fields()
            .map(|(field, rect)| (Input(PropertyFocus::Scale(field)), rect))
            .collect();
        if let Some(shape) = scale.shape.filter(|s| s.profile.context_open) {
            fields.push((Input(PropertyFocus::NodeContext), shape.context_input()));
        }
        fields
    } else {
        editable_input_rects_with_interactions(
            panel_rect,
            panel.visible_sections(),
            &panel.snapshot.fills,
            &panel.snapshot.effects,
            &panel.snapshot.interactions,
        )
        .into_iter()
        .map(|(field, rect)| (Input(field), rect))
        .collect()
    };
    if edges::tab_enabled(&panel, state) {
        fields.extend(
            edges::rects(&panel, panel_rect, false).map(|(edge, rect)| (StrokeEdge(edge), rect)),
        );
        if panel.path_stroke.is_some()
            && crate::widgets::property_panel_inner_shadow::shader_card::can_add(state)
        {
            fields.extend(
                crate::widgets::property_panel_layout::action_button_rects(
                    panel_rect,
                    panel.visible_sections(),
                    &panel.snapshot.effects,
                    &panel.snapshot.fills,
                    &panel.snapshot.interactions,
                )
                .into_iter()
                .find_map(|(action, rect)| {
                    (action == PropertyPanelAction::ToggleEffectAddPicker)
                        .then_some((StrokeEdge(edges::Edge::EffectsAdd), rect))
                }),
            );
        }
    } else if panel
        .path_stroke
        .as_ref()
        .is_some_and(|profile| !profile.layout.editable)
    {
        fields.retain(|(stop, _)| !matches!(stop, Input(field) if path_stroke::owns_field(*field)));
    }
    if panel.content_sized() && !panel.is_multi {
        fields.push((
            Input(PropertyFocus::NodeName),
            crate::widgets::property_panel::shape::name_rect(panel_rect),
        ));
    }
    fields.sort_by(|(_, a), (_, b)| {
        a.origin
            .y
            .total_cmp(&b.origin.y)
            .then(a.origin.x.total_cmp(&b.origin.x))
    });
    let index = fields.iter().position(|(focus, _)| *focus == previous)?;
    let index = if backward {
        index.checked_sub(1)?
    } else {
        index + 1
    };
    let &(focus, rect) = fields.get(index)?;
    match focus {
        Input(field) => {
            seed_workspace_input(state, field, property_focus_initial(field, &panel), now_ms)
        }
        StrokeEdge(edge) => edges::focus(state, edge, None),
    }
    if focus != Input(PropertyFocus::NodeName) {
        let top = panel_rect.origin.y + panel.pinned_height() + 4.0;
        let bottom = panel_rect.origin.y + panel_rect.size.y - 4.0;
        let min = rect.origin.y + rect.size.y - bottom;
        let max = rect.origin.y - top;
        let offset = panel.scroll.max(min).min(max);
        let height = if panel.path_stroke.is_some() {
            panel.logical_content_height(panel_rect)
        } else {
            panel.content_height(panel_rect)
        };
        state.editor_ui.property_panel_scroll.offset =
            offset.clamp(0.0, (height - panel_rect.size.y).max(0.0));
    }
    Some(focus)
}

pub fn seed_workspace_input(
    state: &mut EditorState,
    focus: PropertyFocus,
    initial: String,
    now_ms: u64,
) {
    state.editor_ui.mixed_stroke_edge = None;
    state.ui.property_focus = Some(focus);
    let motion = matches!(focus, PropertyFocus::AsciiMotion(_));
    let select_all =
        motion || crate::widgets::property_panel::path_stroke::select_all(state, focus);
    state.ui.property_geometry_initial =
        (focus.is_canvas_geometry() || select_all).then(|| (focus, initial.clone()));
    state.ui.property_caret_pos = initial.len();
    state.ui.property_input.set_text(initial.clone());
    state.ui.property_input.touch(now_ms);
    state.ui.property_input_draft = initial;
    state.ui.property_caret_anchor_ms = now_ms;
    if select_all {
        state.ui.property_input.select_all();
    }
    state.ui.property_draft_select_all = select_all;
    state.chat.focused = false;
}
