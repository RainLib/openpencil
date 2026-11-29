//! A transient Inspector owner for one canonical effect (no effect IDs in the wire).

use jian_ops_schema::node::PenNode;
use jian_ops_schema::style::{BlendMode, BlurBody, PenEffect, ShaderEffectBody, ShadowBody};

use crate::color_picker::{parse_hex_alpha, parse_hex_rgb, rgb_to_hex};
use crate::color_picker_snapshot::splice_alpha;
use crate::ui_draft::ColorTarget;
use crate::{
    CollabDocumentMutation, CollabEditSource, CollabGateAction, CollabUnsupportedFeature,
    DocumentIdAllocator, EditorCommand, EditorState, EffectField, NodeId, PropertyFocus,
};

#[path = "inner_shadow_history.rs"]
mod history;
#[path = "inner_shadow_shader.rs"]
mod shader;
use history::EffectInspectorEdit;
pub(crate) use history::{history_index, EffectInspectorChange};
pub use shader::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorField {
    Hex,
    Opacity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectInspectorKind {
    DropShadow,
    InnerShadow,
    LayerBlur,
    BackgroundBlur,
    Shader,
}

impl EffectInspectorKind {
    fn of(effect: &PenEffect) -> Self {
        match effect {
            PenEffect::Shadow(shadow) if shadow.inner == Some(true) => Self::InnerShadow,
            PenEffect::Shadow(_) => Self::DropShadow,
            PenEffect::Blur(_) => Self::LayerBlur,
            PenEffect::BackgroundBlur(_) => Self::BackgroundBlur,
            PenEffect::Shader(_) => Self::Shader,
        }
    }

    fn supported_on(self, node: &PenNode) -> bool {
        if self == Self::InnerShadow {
            crate::fills::node_supports_inner_shadow(node)
        } else {
            crate::fills::node_supports_effects(node)
        }
    }

    /// Kind conversion has its own defaults, independent of Effects +.
    pub(crate) fn replacement(self, node: &PenNode, index: usize) -> Option<PenEffect> {
        let current = crate::fills::node_effects(node).get(index)?;
        if Self::of(current) == self || !self.supported_on(node) {
            return None;
        }
        let visible = match current {
            PenEffect::Shadow(body) => body.visible,
            PenEffect::Blur(body) | PenEffect::BackgroundBlur(body) => body.visible,
            PenEffect::Shader(body) => body.visible,
        };
        Some(match self {
            Self::DropShadow | Self::InnerShadow => PenEffect::Shadow(ShadowBody {
                inner: (self == Self::InnerShadow).then_some(true),
                visible,
                blend_mode: None,
                offset_x: 0.0,
                offset_y: 4.0,
                blur: 4.0,
                spread: 0.0,
                color: "#00000040".to_owned(),
            }),
            Self::LayerBlur => PenEffect::Blur(BlurBody {
                radius: 4.0,
                visible,
            }),
            Self::BackgroundBlur => PenEffect::BackgroundBlur(BlurBody {
                radius: 4.0,
                visible,
            }),
            Self::Shader => PenEffect::Shader(ShaderEffectBody {
                pen_shader: None,
                visible,
                preset: None,
                sksl: None,
                uniforms: None,
            }),
        })
    }
}

/// Focus/selection inside the transient kind picker. Retired with its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectTypePicker {
    Idle,
    Trigger,
    Menu(EffectInspectorKind),
}

/// Focus/scroll state inside the shadow blend picker. Not part of the effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectBlendPicker {
    Idle,
    Trigger,
    Menu { highlight: u8, top: u8 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InspectorTarget {
    node: NodeId,
    generation: u64,
    page: usize,
    index: usize,
}

#[derive(Debug, Clone)]
pub struct InnerShadowInspector {
    target: InspectorTarget,
    revision: u64,
    pub type_picker: EffectTypePicker,
    pub blend_picker: EffectBlendPicker,
    pub shader_picker: ShaderPicker,
}

/// The original inner-shadow authoring gate (also used by the legacy add menu).
pub fn available(state: &EditorState) -> bool {
    inspector_context(state) && state.can_add_inner_shadow_to_selected()
}

fn inspector_context(state: &EditorState) -> bool {
    state.editor_ui.professional_canvas_visible()
        && state.selection_count() == 1
        && state.property_panel_visible()
        && state.editor_ui.effective_property_tab() == crate::PropertyTab::Design
        && state.tool != crate::Tool::Scale
        && effect_edits_allowed(state)
}

pub(crate) fn effect_edits_allowed(state: &EditorState) -> bool {
    state
        .editor_ui
        .collab
        .gate(
            CollabGateAction::Document(CollabDocumentMutation::Unsupported(
                CollabUnsupportedFeature::Effects,
            )),
            CollabEditSource::User,
        )
        .is_ok()
}

fn inspector_available(state: &EditorState) -> bool {
    inspector_context(state) && state.is_editable(&state.selection.anchor)
}

fn effect_at(state: &EditorState, index: usize) -> Option<&PenEffect> {
    crate::fills::node_effects(state.selected_node()?).get(index)
}

fn at(state: &EditorState, index: usize) -> Option<&ShadowBody> {
    match effect_at(state, index)? {
        PenEffect::Shadow(shadow) => Some(shadow),
        _ => None,
    }
}

fn live_owner(state: &EditorState) -> Option<&InnerShadowInspector> {
    let owner = state.ui.inner_shadow_inspector.as_ref()?;
    let target = &owner.target;
    (owner.revision == state.document_revision()
        && target.generation == state.document_generation()
        && target.page == state.ui.active_page_index
        && target.node == state.selection.anchor
        && inspector_available(state)
        && effect_at(state, target.index).is_some())
    .then_some(owner)
}

pub fn index(state: &EditorState) -> Option<usize> {
    Some(live_owner(state)?.target.index)
}

pub fn kind(state: &EditorState) -> Option<EffectInspectorKind> {
    Some(EffectInspectorKind::of(effect_at(state, index(state)?)?))
}

/// Includes the checked choice (choosing it still does not write anything).
pub fn can_set_kind(state: &EditorState, choice: EffectInspectorKind) -> bool {
    kind(state).is_some_and(|current| {
        current == choice
            || state
                .selected_node()
                .is_some_and(|node| choice.supported_on(node))
    })
}

pub fn shadow(state: &EditorState) -> Option<&ShadowBody> {
    at(state, index(state)?)
}

/// The active shadow's authored mode. An omitted mode renders as Normal.
pub fn blend_mode(state: &EditorState) -> Option<&BlendMode> {
    shadow(state)?.blend_mode.as_ref()
}

pub(crate) fn same_blend_mode(current: Option<&BlendMode>, next: &BlendMode) -> bool {
    current.unwrap_or(&BlendMode::Normal) == next
}

pub(crate) fn sparse_blend_mode(mode: BlendMode) -> Option<BlendMode> {
    (mode != BlendMode::Normal).then_some(mode)
}

pub fn open(state: &mut EditorState, index: usize) -> bool {
    if !inspector_available(state) || effect_at(state, index).is_none() {
        return false;
    }
    close(state);
    crate::primary_gradient::close(state);
    state.editor_ui.close_effect_add_picker();
    bind(state, index);
    true
}

/// Rebind only the transient state. History restoration must not commit a draft.
pub(crate) fn bind(state: &mut EditorState, index: usize) {
    let shader_picker = ShaderPicker::for_effect(effect_at(state, index));
    state.ui.inner_shadow_inspector = Some(InnerShadowInspector {
        target: InspectorTarget {
            node: state.selection.anchor.clone(),
            generation: state.document_generation(),
            page: state.ui.active_page_index,
            index,
        },
        revision: state.document_revision(),
        type_picker: EffectTypePicker::Idle,
        blend_picker: EffectBlendPicker::Idle,
        shader_picker,
    });
    state.chat.focused = false;
}

pub(crate) fn owns_picker(state: &EditorState, target: ColorTarget) -> bool {
    state
        .ui
        .inner_shadow_inspector
        .as_ref()
        .is_some_and(|owner| target == ColorTarget::EffectColor(owner.target.index))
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
    close_shader_color(state) || finish_picker(state) || discard(state)
}

pub(crate) fn discard(state: &mut EditorState) -> bool {
    let Some(owner) = state.ui.inner_shadow_inspector.take() else {
        return false;
    };
    if state
        .ui
        .color_picker
        .as_ref()
        .is_some_and(|picker| picker.target == ColorTarget::EffectColor(owner.target.index))
    {
        state.ui.color_picker = None;
        state.ui.pending_color_history = None;
    }
    clear_card_drafts(state, owner.target.index);
    true
}

fn clear_card_drafts(state: &mut EditorState, index: usize) {
    if matches!(
        state.ui.property_focus,
        Some(PropertyFocus::InnerShadowColor(_))
    ) || matches!(
        state.ui.property_focus,
        Some(PropertyFocus::EffectRadius(row)
            | PropertyFocus::ShaderEffectTexture(row, _)
            | PropertyFocus::ShaderEffectSource(row)
            | PropertyFocus::ShaderEffectParameter(row, _)
            | PropertyFocus::ShaderEffectColor(row, _))
            if row == index
    ) {
        crate::host_escape_transitions::escape_property_focus(state);
    }
    if state
        .editor_ui
        .effect_param_focus
        .is_some_and(|focus| focus.effect == index)
    {
        crate::host_escape_transitions::escape_effect_param_focus(state);
    }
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
    let Some(shadow) = at(state, index) else {
        return false;
    };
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

/// Read only fields carried by the active card's effect type.
pub fn param(state: &EditorState, field: EffectField) -> Option<f32> {
    match (effect_at(state, index(state)?)?, field) {
        (PenEffect::Shadow(shadow), field) => scalar(shadow, field),
        (PenEffect::Blur(blur) | PenEffect::BackgroundBlur(blur), EffectField::Radius) => {
            Some(blur.radius)
        }
        _ => None,
    }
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
    let value = if matches!(field, EffectField::Blur | EffectField::Radius) {
        value.max(0.0)
    } else {
        value
    };
    if param(state, field).is_none_or(|old| old == value) {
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

/// Replace the active row, retaining the card on this exact history edge.
pub fn set_kind(state: &mut EditorState, choice: EffectInspectorKind) -> bool {
    let Some(from) = kind(state) else {
        return false;
    };
    if from == choice || !can_set_kind(state, choice) {
        return false;
    }
    write_inspected_change(
        state,
        EffectInspectorEdit::Kind { from, to: choice },
        |node_id, index| EditorCommand::SetEffectKind {
            node_id,
            index,
            kind: choice,
        },
    )
}

/// Change only the active shadow's blend mode and record that exact edge.
pub fn set_blend_mode(state: &mut EditorState, mode: BlendMode) -> bool {
    let Some(shadow) = shadow(state) else {
        return false;
    };
    if same_blend_mode(shadow.blend_mode.as_ref(), &mode) {
        return false;
    }
    let edit = EffectInspectorEdit::Blend {
        from: shadow.blend_mode.clone(),
        to: sparse_blend_mode(mode.clone()),
    };
    write_inspected_change(state, edit, |node_id, index| {
        EditorCommand::SetEffectBlendMode {
            node_id,
            index,
            mode,
        }
    })
}

fn write_inspected_change(
    state: &mut EditorState,
    edit: EffectInspectorEdit,
    command: impl FnOnce(NodeId, u32) -> EditorCommand,
) -> bool {
    let Some(index) = index(state).and_then(|index| u32::try_from(index).ok()) else {
        return false;
    };
    // Prepare the command's allocator before committing any older picker
    // draft. A rejected edit must not create a history entry.
    let Ok(mut allocator) = DocumentIdAllocator::sequential_for_document(&state.doc) else {
        return false;
    };
    finish_picker(state);
    let Some(owner) = live_owner(state).cloned() else {
        return false;
    };
    let before = state.snapshot_for_history();
    let command = command(owner.target.node.clone(), index);
    if !matches!(
        state.apply_with_allocator(command, &mut allocator),
        Ok(true)
    ) {
        return false;
    }
    let index = owner.target.index;
    clear_card_drafts(state, index);
    if matches!(&edit, EffectInspectorEdit::Kind { .. })
        && state.editor_ui.focused_ascii_effect(&owner.target.node) == Some(index)
    {
        state.dismiss_ascii_effect_inspector();
    }
    remember_change(state, owner, before, edit, index);
    true
}

fn remember_change(
    state: &mut EditorState,
    owner: InnerShadowInspector,
    before: crate::history::EditorSnapshot,
    edit: EffectInspectorEdit,
    index: usize,
) {
    state.history_push_past(before);
    let edge = EffectInspectorChange::new(owner, edit, state.document_revision());
    state
        .history
        .past
        .back_mut()
        .unwrap()
        .effect_inspector_change = Some(edge);
    bind(state, index);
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
    if !effect_edits_allowed(state) {
        return false;
    }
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

#[cfg(test)]
#[path = "inner_shadow_blend_tests.rs"]
mod blend_tests;
