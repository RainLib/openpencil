//! Bind an imported fragment by its annotated controls. Keep the authored
//! uniforms sparse and unchanged and supply defaults only to the renderer.

use std::collections::BTreeMap;

use jian_ops_schema::style::{PenShaderSource, ShaderUniformValue as Value};
use op_editor_core::pen_glsl::{self, Parameter, ParameterKind as Kind};

use crate::payload::{ShaderPayload, ShaderUniformPayload};
use crate::style_payload::parse_color;

pub(super) fn project(
    source: &PenShaderSource,
    values: Option<&BTreeMap<String, Value>>,
    effect: bool,
) -> Option<ShaderPayload> {
    let program = pen_glsl::compile(source.glsl.as_deref()?).ok()?;
    let mut uniforms = Vec::new();
    let mut textures = Vec::new();
    // Program order is the declaration order of SkSL child slots.
    for parameter in program.parameters {
        let value = values.and_then(|values| values.get(&parameter.name));
        match parameter.kind {
            Kind::Texture { default } => {
                textures.push((parameter.slot, default.resolve(value, effect)?));
            }
            _ => {
                let values = numbers(&parameter, value);
                uniforms.push(ShaderUniformPayload {
                    name: parameter.slot,
                    values,
                });
            }
        }
    }
    Some(ShaderPayload {
        sksl: program.sksl,
        uniforms,
        textures,
        opacity: 1.0,
        fallback: [0.0; 4],
    })
}

fn numbers(parameter: &Parameter, value: Option<&Value>) -> Vec<f32> {
    let default = parameter.default.as_deref().unwrap_or("");
    match parameter.kind {
        Kind::Float | Kind::Integer => vec![match value {
            Some(Value::Float(value)) if value.is_finite() => *value,
            _ => finite_number(default).unwrap_or(0.0),
        }],
        Kind::Boolean => vec![f32::from(u8::from(match value {
            Some(Value::Bool(value)) => *value,
            _ => matches!(default, "true" | "1"),
        }))],
        Kind::Color(n) => {
            let color = match value {
                Some(Value::Color(color)) => parse_color(color),
                _ => None,
            };
            color.or_else(|| parse_color(default)).unwrap_or([0.0; 4])[..usize::from(n)].to_vec()
        }
        Kind::Vector(n) => {
            let n = usize::from(n);
            if let Some(Value::Vec(values)) = value {
                if values.len() == n && values.iter().all(|n| n.is_finite()) {
                    return values.clone();
                }
            }
            let parsed: Option<Vec<_>> = default
                .trim_matches(['(', ')', '[', ']'])
                .split(|c: char| c == ',' || c.is_ascii_whitespace())
                .filter(|part| !part.is_empty())
                .map(finite_number)
                .collect();
            parsed
                .filter(|values| values.len() == n)
                .unwrap_or_else(|| vec![0.0; n])
        }
        Kind::Texture { .. } => unreachable!("texture slots are not numeric"),
    }
}

fn finite_number(text: &str) -> Option<f32> {
    text.parse::<f32>().ok().filter(|value| value.is_finite())
}

#[cfg(test)]
mod tests {
    use jian_ops_schema::style::ShaderTexture;

    use super::*;

    #[test]
    fn sparse_pen_content_projects_to_the_right_canvas_stage() {
        let src = PenShaderSource {
            url: "content.glsl".into(),
            glsl: Some(
                "/** @content */ uniform sampler2D content; void main() { gl_FragColor = texture2D(content, vec2(0.5)); }"
                    .into(),
            ),
        };
        let fill = project(&src, None, false).unwrap();
        let effect = project(&src, None, true).unwrap();
        assert_eq!(fill.textures[0].1, ShaderTexture::PreviousFill);
        assert_eq!(effect.textures[0].1, ShaderTexture::Object);
        assert_eq!(fill.textures[0].0, effect.textures[0].0);
        let explicit =
            BTreeMap::from([("content".into(), Value::Color("pencil:background".into()))]);
        assert_eq!(
            project(&src, Some(&explicit), true).unwrap().textures[0].1,
            ShaderTexture::Backdrop,
        );
    }
}
