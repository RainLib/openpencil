//! A held Shader range previews one scalar without authoring intermediate history.

use jian_ops_schema::node::PenNode;

use super::parameters::{
    authored, bounded_scalar, default_value, parameter, set_parameter_value, write_uniform,
};
use super::{body, fills, live_owner, EditorState, Parameter, ParameterKind, PenEffect, Value};
use crate::NodeId;

#[derive(Debug, Clone, Copy)]
pub(super) struct Drag {
    row: usize,
    track: [f32; 2],
    value: f32,
}

/// The pinned reflected parameter and screen x/width of the captured track.
pub fn shader_range_track(state: &EditorState) -> Option<(&Parameter, [f32; 2])> {
    let drag = live_owner(state)?.shader_picker.range_drag?;
    Some((parameter(state, drag.row)?, drag.track))
}

pub fn shader_range_value(state: &EditorState, row: usize) -> Option<f32> {
    let drag = live_owner(state)?.shader_picker.range_drag?;
    (row == drag.row).then_some(drag.value)
}

pub fn begin_shader_range(
    state: &mut EditorState,
    row: usize,
    track: [f32; 2],
    value: f32,
) -> bool {
    let Some(value) = range_value(state, row, value) else {
        return false;
    };
    state
        .ui
        .inner_shadow_inspector
        .as_mut()
        .unwrap()
        .shader_picker
        .range_drag = Some(Drag { row, track, value });
    true
}

pub fn update_shader_range(state: &mut EditorState, value: f32) -> bool {
    let Some(drag) = live_owner(state).and_then(|owner| owner.shader_picker.range_drag) else {
        return false;
    };
    let Some(value) = range_value(state, drag.row, value) else {
        return false;
    };
    if value == drag.value {
        return false;
    }
    state
        .ui
        .inner_shadow_inspector
        .as_mut()
        .unwrap()
        .shader_picker
        .range_drag = Some(Drag { value, ..drag });
    true
}

fn range_value(state: &EditorState, row: usize, value: f32) -> Option<f32> {
    let parameter = parameter(state, row)?;
    let [min, max] = parameter.range?;
    (value.is_finite()
        && max > min
        && matches!(
            parameter.kind,
            ParameterKind::Float | ParameterKind::Integer
        ))
    .then(|| bounded_scalar(parameter, value))
}

fn take(state: &mut EditorState) -> Option<Drag> {
    state
        .ui
        .inner_shadow_inspector
        .as_mut()?
        .shader_picker
        .range_drag
        .take()
}

pub fn finish_shader_range(state: &mut EditorState) -> bool {
    let Some(drag) = take(state) else {
        return false;
    };
    // A stale card cannot apply a draft to a replacement shader or selection.
    set_parameter_value(state, drag.row, Value::Float(drag.value));
    true
}

pub fn cancel_shader_range(state: &mut EditorState) -> bool {
    take(state).is_some()
}

/// One ephemeral value for the interactive scene cache, never for save/export.
#[derive(Debug, Clone, PartialEq)]
pub struct ShaderParameterPreview {
    node: NodeId,
    effect: usize,
    name: String,
    value: Option<Value>,
}

pub fn shader_range_preview(state: &EditorState) -> Option<ShaderParameterPreview> {
    let drag = live_owner(state)?.shader_picker.range_drag?;
    parameter_preview(state, drag.row, Value::Float(drag.value))
}

pub(super) fn parameter_preview(
    state: &EditorState,
    row: usize,
    value: Value,
) -> Option<ShaderParameterPreview> {
    let owner = live_owner(state)?;
    let param = parameter(state, row)?;
    let default = default_value(param);
    (authored(state, param).unwrap_or(&default) != &value).then(|| ShaderParameterPreview {
        node: owner.target.node.clone(),
        effect: owner.target.index,
        name: param.name.clone(),
        value: (value != default).then_some(value),
    })
}

impl ShaderParameterPreview {
    /// Project the draft only into the exact effect on the disposable paint tree.
    pub fn apply(&self, state: &EditorState, roots: &mut [PenNode]) -> bool {
        if state.selection.anchor != self.node || super::index(state) != Some(self.effect) {
            return false;
        }
        let Some(PenEffect::Shader(effect)) = crate::walkers::find_node_mut(roots, &self.node)
            .and_then(fills::node_effects_mut)
            .and_then(|effects| effects.get_mut(self.effect))
        else {
            return false;
        };
        if body(state) != Some(&*effect) {
            return false;
        }
        write_uniform(effect, self.name.clone(), self.value.clone());
        true
    }
}
