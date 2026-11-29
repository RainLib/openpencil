//! A transient Inspector owner for a canonical inner shadow (no effect IDs in the wire).

use jian_ops_schema::style::{PenEffect, ShadowBody};

use crate::color_picker::{parse_hex_alpha, parse_hex_rgb, rgb_to_hex};
use crate::color_picker_snapshot::splice_alpha;
use crate::ui_draft::ColorTarget;
use crate::{
    CollabEditSource, CollabGateAction, EditorCommand, EditorState, EffectField, NodeId,
    PropertyFocus,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorField {
    Hex,
    Opacity,
}

#[derive(Debug, Clone)]
pub struct InnerShadowInspector {
    target: NodeId,
    generation: u64,
    page: usize,
    revision: u64,
    index: usize,
}

pub fn available(state: &EditorState) -> bool {
    state.editor_ui.professional_canvas_visible()
        && state.selection_count() == 1
        && state.property_panel_visible()
        && state.editor_ui.effective_property_tab() == crate::PropertyTab::Design
        && state.tool != crate::Tool::Scale
        && state.can_add_inner_shadow_to_selected()
        && state
            .editor_ui
            .collab
            .gate(
                CollabGateAction::Document(
                    PropertyFocus::InnerShadowColor(ColorField::Hex).collab_document_mutation(),
                ),
                CollabEditSource::User,
            )
            .is_ok()
}

fn at(state: &EditorState, index: usize) -> Option<&ShadowBody> {
    match crate::fills::node_effects(state.selected_node()?).get(index)? {
        PenEffect::Shadow(shadow) if shadow.inner == Some(true) => Some(shadow),
        _ => None,
    }
}

pub fn index(state: &EditorState) -> Option<usize> {
    let owner = state.ui.inner_shadow_inspector.as_ref()?;
    (owner.revision == state.document_revision()
        && owner.generation == state.document_generation()
        && owner.page == state.ui.active_page_index
        && owner.target == state.selection.anchor
        && available(state)
        && at(state, owner.index).is_some())
    .then_some(owner.index)
}

pub fn shadow(state: &EditorState) -> Option<&ShadowBody> {
    at(state, index(state)?)
}

pub fn open(state: &mut EditorState, index: usize) -> bool {
    if !available(state) || at(state, index).is_none() {
        return false;
    }
    close(state);
    crate::primary_gradient::close(state);
    state.editor_ui.close_effect_add_picker();
    state.ui.inner_shadow_inspector = Some(InnerShadowInspector {
        target: state.selection.anchor.clone(),
        generation: state.document_generation(),
        page: state.ui.active_page_index,
        revision: state.document_revision(),
        index,
    });
    state.chat.focused = false;
    true
}

pub(crate) fn owns_picker(state: &EditorState, target: ColorTarget) -> bool {
    state
        .ui
        .inner_shadow_inspector
        .as_ref()
        .is_some_and(|owner| target == ColorTarget::EffectColor(owner.index))
}

pub(crate) fn accept_write(state: &mut EditorState, previous: u64) {
    let revision = state.document_revision();
    if let Some(owner) = state
        .ui
        .inner_shadow_inspector
        .as_mut()
        .filter(|owner| owner.revision == previous)
    {
        owner.revision = revision;
    }
}

pub(crate) fn finish_picker(state: &mut EditorState) -> bool {
    if state
        .ui
        .color_picker
        .as_ref()
        .is_some_and(|picker| owns_picker(state, picker.target))
    {
        state.close_color_picker()
    } else {
        false
    }
}

pub fn close(state: &mut EditorState) -> bool {
    let picker = finish_picker(state);
    discard(state) || picker
}

pub fn escape(state: &mut EditorState) -> bool {
    finish_picker(state) || discard(state)
}

pub(crate) fn discard(state: &mut EditorState) -> bool {
    let Some(owner) = state.ui.inner_shadow_inspector.take() else {
        return false;
    };
    if state
        .ui
        .color_picker
        .as_ref()
        .is_some_and(|picker| picker.target == ColorTarget::EffectColor(owner.index))
    {
        state.ui.color_picker = None;
        state.ui.pending_color_history = None;
    }
    if matches!(
        state.ui.property_focus,
        Some(PropertyFocus::InnerShadowColor(_))
    ) {
        crate::host_escape_transitions::escape_property_focus(state);
    }
    if state
        .editor_ui
        .effect_param_focus
        .is_some_and(|focus| focus.effect == owner.index)
    {
        crate::host_escape_transitions::escape_effect_param_focus(state);
    }
    true
}

pub fn discard_if_stale(state: &mut EditorState) -> bool {
    index(state).is_none() && discard(state)
}

pub fn color_value(field: ColorField, shadow: &ShadowBody) -> String {
    match field {
        ColorField::Hex => {
            let (r, g, b) = parse_hex_rgb(&shadow.color).unwrap_or((0.0, 0.0, 0.0));
            rgb_to_hex(r, g, b)
                .trim_start_matches('#')
                .to_ascii_uppercase()
        }
        ColorField::Opacity => (parse_hex_alpha(&shadow.color) * 100.0).round().to_string(),
    }
}

pub fn commit_color(state: &mut EditorState, field: ColorField, draft: &str) -> bool {
    let Some(index) = index(state) else {
        return false;
    };
    let shadow = at(state, index).unwrap();
    let previous_rgb = parse_hex_rgb(&shadow.color);
    let (r, g, b) = previous_rgb.unwrap_or((0.0, 0.0, 0.0));
    let rgb = rgb_to_hex(r, g, b).to_ascii_uppercase();
    let alpha = parse_hex_alpha(&shadow.color);
    let original = splice_alpha(&rgb, alpha);
    let draft = draft.trim();
    let next = match field {
        ColorField::Hex => {
            let rgb = draft.strip_prefix('#').unwrap_or(draft);
            if rgb.len() != 6 || !rgb.bytes().all(|c| c.is_ascii_hexdigit()) {
                return false;
            }
            splice_alpha(&format!("#{}", rgb.to_ascii_uppercase()), alpha)
        }
        ColorField::Opacity => {
            let Ok(value) = draft.trim_end_matches('%').trim().parse::<f32>() else {
                return false;
            };
            if !value.is_finite() || value == (alpha * 100.0).round() {
                return false;
            }
            splice_alpha(&rgb, (value / 100.0).clamp(0.0, 1.0))
        }
    };
    if previous_rgb.is_some() && original.eq_ignore_ascii_case(&next) {
        return false;
    }
    let node_id = state.selection.anchor.clone();
    write(
        state,
        EditorCommand::SetEffectColor {
            node_id,
            index: index as u32,
            hex: next,
        },
    )
}

pub fn scalar(shadow: &ShadowBody, field: EffectField) -> Option<f32> {
    Some(match field {
        EffectField::OffsetX => shadow.offset_x,
        EffectField::OffsetY => shadow.offset_y,
        EffectField::Blur => shadow.blur,
        _ => return None,
    })
}

pub fn commit_param(
    state: &mut EditorState,
    effect: usize,
    field: EffectField,
    value: f32,
) -> bool {
    if index(state) != Some(effect) || !value.is_finite() {
        return false;
    }
    let value = if field == EffectField::Blur {
        value.max(0.0)
    } else {
        value
    };
    if scalar(at(state, effect).unwrap(), field).is_none_or(|old| old == value) {
        return false;
    }
    let node_id = state.selection.anchor.clone();
    write(
        state,
        EditorCommand::SetEffectParam {
            node_id,
            index: effect as u32,
            field,
            value,
        },
    )
}

fn write(state: &mut EditorState, command: EditorCommand) -> bool {
    let revision = state.document_revision();
    let before = state.snapshot_for_history();
    if !state.apply(command) {
        return false;
    }
    state.history_push_past(before);
    accept_write(state, revision);
    true
}

pub fn set_visible(state: &mut EditorState, effect: usize, value: bool) -> bool {
    let retained = index(state) == Some(effect);
    if retained {
        finish_picker(state);
    } else {
        close(state);
    }
    let previous = state.document_revision();
    let changed = state.set_selected_effect_visible(effect, value);
    if changed && retained {
        accept_write(state, previous);
    }
    changed
}

#[cfg(test)]
#[path = "inner_shadow_tests.rs"]
mod tests;
