//! Typed document controls reflected from the active imported program.

use super::{
    body, live_owner, replace, EditorState, Parameter, ParameterKind as Kind, ShaderTexture, Value,
};
use crate::pen_glsl::TextureDefault;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShaderTextureMode {
    Image,
    Background,
    Object,
}

pub fn shader_parameters(state: &EditorState) -> Vec<Parameter> {
    live_owner(state).map_or_else(Vec::new, |owner| owner.shader_picker.parameters.clone())
}

pub(super) fn parameter(state: &EditorState, index: usize) -> Option<&Parameter> {
    live_owner(state)?.shader_picker.parameters.get(index)
}

pub(super) fn authored<'a>(state: &'a EditorState, param: &Parameter) -> Option<&'a Value> {
    body(state)?.uniforms.as_ref()?.get(&param.name)
}

pub fn shader_texture_mode(state: &EditorState, index: usize) -> Option<ShaderTextureMode> {
    let param = parameter(state, index)?;
    let Kind::Texture { default } = param.kind else {
        return None;
    };
    use ShaderTextureMode::*;
    Some(match authored(state, param) {
        Some(Value::Texture(ShaderTexture::Object)) => Object,
        Some(Value::Texture(ShaderTexture::Backdrop)) => Background,
        Some(Value::Color(source)) if source == "pencil:object" => Object,
        Some(Value::Color(source)) if source == "pencil:background" => Background,
        None if default == TextureDefault::Backdrop => Background,
        None if default == TextureDefault::Content => Object,
        _ => Image,
    })
}

/// The real sampler reference, not the name shown for an embedded import.
pub fn shader_image_reference(state: &EditorState, index: usize) -> Option<&str> {
    if shader_texture_mode(state, index) != Some(ShaderTextureMode::Image) {
        return None;
    }
    Some(match authored(state, parameter(state, index)?) {
        Some(Value::Color(path)) if !path.starts_with("pencil:") => path,
        Some(Value::Texture(ShaderTexture::Image { url })) => url.as_str(),
        _ => "",
    })
}

pub fn set_shader_texture_mode(
    state: &mut EditorState,
    index: usize,
    mode: ShaderTextureMode,
) -> bool {
    if shader_texture_mode(state, index).is_none_or(|current| current == mode) {
        return false;
    }
    let Some(param) = parameter(state, index) else {
        return false;
    };
    let Kind::Texture { default } = param.kind else {
        return false;
    };
    let value = match (mode, default) {
        (ShaderTextureMode::Image, _) => Some(Value::Color(String::new())),
        (ShaderTextureMode::Object, TextureDefault::Content)
        | (ShaderTextureMode::Background, TextureDefault::Backdrop) => None,
        (ShaderTextureMode::Object, _) => Some(Value::Color("pencil:object".into())),
        (ShaderTextureMode::Background, _) => Some(Value::Color("pencil:background".into())),
    };
    write(state, param.name.clone(), value)
}

/// Draft stores typed values as text without rounding. The widget may
/// round the resting label but must seed the actual authored precision.
pub fn shader_parameter_draft(state: &EditorState, index: usize) -> Option<String> {
    let param = parameter(state, index)?;
    let value = authored(state, param);
    if matches!(param.kind, Kind::Texture { .. }) {
        let reference = shader_image_reference(state, index).unwrap_or_default();
        return Some(super::image::display_path(reference).unwrap_or_else(|| reference.into()));
    }
    let value = value.cloned().unwrap_or_else(|| default_value(param));
    Some(match value {
        Value::Float(value) => value.to_string(),
        Value::Bool(value) => value.to_string(),
        Value::Color(color) => color,
        Value::Vec(vec) => vec
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", "),
        Value::Texture(_) => return None,
    })
}

pub fn set_shader_parameter(state: &mut EditorState, row: usize, draft: &str) -> bool {
    let Some(param) = parameter(state, row) else {
        return false;
    };
    let draft = draft.trim();
    if matches!(param.kind, Kind::Texture { .. }) {
        let Some(reference) = shader_image_reference(state, row) else {
            return false;
        };
        if reference == draft || super::image::display_path(reference).as_deref() == Some(draft) {
            return false;
        }
        return write(state, param.name.clone(), Some(Value::Color(draft.into())));
    }
    let value = if param.kind == Kind::Float || param.kind == Kind::Integer {
        let Some(number) = finite(draft) else {
            return false;
        };
        Value::Float(bounded_scalar(param, number))
    } else {
        let Some(value) = parse(param.kind, draft) else {
            return false;
        };
        value
    };
    set_parameter_value(state, row, value)
}

pub(super) fn bounded_scalar(param: &Parameter, mut number: f32) -> f32 {
    if let Some([min, max]) = param.range {
        number = number.clamp(min, max);
    }
    if param.kind == Kind::Integer {
        number = number.trunc();
    }
    number
}

pub(super) fn set_parameter_value(state: &mut EditorState, row: usize, value: Value) -> bool {
    let Some(param) = parameter(state, row) else {
        return false;
    };
    let default = default_value(param);
    if authored(state, param).unwrap_or(&default) == &value {
        return false;
    }
    let value = (value != default).then_some(value);
    write(state, param.name.clone(), value)
}

pub(super) fn default_value(param: &Parameter) -> Value {
    param
        .default
        .as_deref()
        .and_then(|text| parse(param.kind, text))
        .unwrap_or_else(|| match param.kind {
            Kind::Float | Kind::Integer => Value::Float(0.0),
            Kind::Boolean => Value::Bool(false),
            Kind::Color(_) => Value::Color("#00000000".into()),
            Kind::Vector(n) => Value::Vec(vec![0.0; usize::from(n)]),
            Kind::Texture { default } => Value::Color(
                match default {
                    TextureDefault::Backdrop => "pencil:background",
                    TextureDefault::Content => "pencil:object",
                    TextureDefault::Explicit => "",
                }
                .into(),
            ),
        })
}

fn parse(kind: Kind, text: &str) -> Option<Value> {
    match kind {
        Kind::Float | Kind::Integer => finite(text).map(Value::Float),
        Kind::Boolean => match text {
            "true" | "1" => Some(Value::Bool(true)),
            "false" | "0" => Some(Value::Bool(false)),
            _ => None,
        },
        Kind::Color(_) => {
            let hex = text.trim_start_matches('#');
            (matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit()))
                .then(|| Value::Color(format!("#{hex}")))
        }
        Kind::Vector(n) => {
            let values: Option<Vec<_>> = text
                .trim_matches(['(', ')', '[', ']'])
                .split(|c: char| c == ',' || c.is_ascii_whitespace())
                .filter(|s| !s.is_empty())
                .map(finite)
                .collect();
            values.filter(|v| v.len() == usize::from(n)).map(Value::Vec)
        }
        Kind::Texture { .. } => Some(Value::Color(text.to_owned())),
    }
}

fn finite(text: &str) -> Option<f32> {
    text.parse::<f32>().ok().filter(|n| n.is_finite())
}

pub(super) fn write(state: &mut EditorState, key: String, value: Option<Value>) -> bool {
    let Some(mut next) = body(state).cloned() else {
        return false;
    };
    write_uniform(&mut next, key, value);
    let (focus, scroll) = {
        let picker = &live_owner(state).unwrap().shader_picker;
        (picker.focus, picker.scroll)
    };
    if !replace(state, next, false) {
        return false;
    }
    let picker = &mut state
        .ui
        .inner_shadow_inspector
        .as_mut()
        .unwrap()
        .shader_picker;
    picker.focus = focus;
    picker.scroll = scroll;
    true
}

pub(super) fn write_uniform(body: &mut super::ShaderEffectBody, key: String, value: Option<Value>) {
    if let Some(value) = value {
        body.uniforms
            .get_or_insert_with(Default::default)
            .insert(key, value);
    } else if let Some(values) = &mut body.uniforms {
        values.remove(&key);
        if values.is_empty() {
            body.uniforms = None;
        }
    }
}
