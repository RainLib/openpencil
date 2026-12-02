//! Bind an imported fragment by its annotated controls. Keep the authored
//! uniforms sparse and unchanged and supply defaults only to the renderer.

use std::collections::BTreeMap;

use jian_ops_schema::style::{PenShaderSource, ShaderTexture, ShaderUniformValue as Value};
use op_editor_core::pen_glsl::{self, ChildKind, Parameter, ParameterKind as Kind, Program};

use crate::payload::{
    GeneratedShaderChildPayload, ShaderChildPayload, ShaderPayload, ShaderUniformPayload,
};
use crate::style_payload::parse_color;

// One clear RGBA pixel. This is a paint-only child, never an authored URL.
const EMPTY_PEN_TEXTURE: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAC0lEQVR4nGNgAAIAAAUAAXpeqz8AAAAASUVORK5CYII=";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PenShaderStage {
    Fill,
    Effect,
}

// The default document loader stays gated until the shared painter can
// produce both geometry and subtree fields.
pub(super) fn project(
    source: &PenShaderSource,
    values: Option<&BTreeMap<String, Value>>,
    effect: bool,
) -> Option<ShaderPayload> {
    let program = pen_glsl::compile(source.glsl.as_deref()?).ok()?;
    program.validate_runtime_inputs(input_keys(values)).ok()?;
    let stage = if effect {
        PenShaderStage::Effect
    } else {
        PenShaderStage::Fill
    };
    bind(program, values, stage)
}

impl ShaderPayload {
    /// Project Pen GLSL for a paint caller that can supply all its automatic
    /// children for this stage. This does not enable document or gallery use.
    pub fn from_pen_shader(
        source: &PenShaderSource,
        values: Option<&BTreeMap<String, Value>>,
        stage: PenShaderStage,
    ) -> Option<Self> {
        let program = pen_glsl::compile(source.glsl.as_deref()?).ok()?;
        program
            .reject_generated_overrides(input_keys(values))
            .ok()?;
        bind(program, values, stage)
    }
}

fn input_keys(values: Option<&BTreeMap<String, Value>>) -> impl Iterator<Item = &str> {
    values
        .into_iter()
        .flat_map(BTreeMap::keys)
        .map(String::as_str)
}

fn bind(
    program: Program,
    values: Option<&BTreeMap<String, Value>>,
    stage: PenShaderStage,
) -> Option<ShaderPayload> {
    let mut textures = Vec::with_capacity(program.child_slots().len());
    for child in program.child_slots() {
        let input = match child.kind {
            ChildKind::Texture { default } => {
                let value = values.and_then(|values| values.get(&child.name));
                let texture = if default.uses_empty_texture(value) {
                    ShaderTexture::Image {
                        url: EMPTY_PEN_TEXTURE.into(),
                    }
                } else {
                    default.resolve(value, stage == PenShaderStage::Effect)?
                };
                ShaderChildPayload::Authored(texture)
            }
            ChildKind::GeneratedSdf => ShaderChildPayload::Generated(match stage {
                PenShaderStage::Fill => GeneratedShaderChildPayload::GeometrySdf,
                PenShaderStage::Effect => GeneratedShaderChildPayload::SubtreeSdf,
            }),
        };
        textures.push((child.slot.clone(), input));
    }
    let mut uniforms = Vec::new();
    for parameter in program.parameters {
        if matches!(parameter.kind, Kind::Texture { .. }) {
            continue;
        }
        let value = values.and_then(|values| values.get(&parameter.name));
        let values = numbers(&parameter, value);
        uniforms.push(ShaderUniformPayload {
            name: parameter.slot,
            values,
        });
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
    use super::*;
    use ShaderChildPayload::Authored;

    #[test]
    fn generated_sdf_never_projects_as_a_regular_or_clear_texture() {
        let src = PenShaderSource {
            url: "distance.glsl".into(),
            glsl: Some(
                "/** @content */ uniform sampler2D art; /** @sdf */ uniform sampler2D field; \
                 void main() { gl_FragColor = texture2D(art, vec2(0.5)) + texture2D(field, vec2(0.5)); }"
                    .into(),
            ),
        };
        for effect in [false, true] {
            assert!(project(&src, None, effect).is_none());
            for value in [
                Value::Color("pencil:object".into()),
                Value::Color(String::new()),
                Value::Texture(ShaderTexture::Image {
                    url: "./owned.png".into(),
                }),
            ] {
                let authored = BTreeMap::from([("field".into(), value)]);
                assert!(project(&src, Some(&authored), effect).is_none());
            }
        }
    }

    #[test]
    fn paint_projection_rejects_every_sparse_generated_override() {
        let src = PenShaderSource {
            url: "distance.glsl".into(),
            glsl: Some(
                "/** @sdf */ uniform sampler2D field;\n\
                 void main() { gl_FragColor = texture2D(field, vec2(textureSize(field, 0))); }"
                    .into(),
            ),
        };
        let program = pen_glsl::compile(src.glsl.as_deref().unwrap()).unwrap();
        let slot = program.generated_slots().next().unwrap();
        for stage in [PenShaderStage::Fill, PenShaderStage::Effect] {
            assert!(ShaderPayload::from_pen_shader(&src, None, stage).is_some());
            for key in [
                &slot.name,
                &slot.slot,
                slot.extent_uniform.as_ref().unwrap(),
            ] {
                for value in [Value::Color(String::new()), Value::Float(1.0)] {
                    let authored = BTreeMap::from([(key.clone(), value)]);
                    assert!(ShaderPayload::from_pen_shader(&src, Some(&authored), stage).is_none());
                }
            }
        }
    }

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
        assert_eq!(fill.textures[0].1, Authored(ShaderTexture::PreviousFill));
        assert_eq!(effect.textures[0].1, Authored(ShaderTexture::Object));
        assert_eq!(fill.textures[0].0, effect.textures[0].0);
        let explicit =
            BTreeMap::from([("content".into(), Value::Color("pencil:background".into()))]);
        assert_eq!(
            project(&src, Some(&explicit), true).unwrap().textures[0].1,
            Authored(ShaderTexture::Backdrop),
        );
    }

    #[test]
    fn unbound_pen_image_supplies_a_paint_only_child() {
        let src = PenShaderSource {
            url: "missing-image.glsl".into(),
            glsl: Some("uniform sampler2D optionalImage; void main() { gl_FragColor = texture2D(optionalImage, vec2(0.5)); }".into()),
        };
        assert_eq!(
            project(&src, None, true).unwrap().textures[0].1,
            Authored(ShaderTexture::Image {
                url: EMPTY_PEN_TEXTURE.into()
            })
        );
        let path = BTreeMap::from([("optionalImage".into(), Value::Color("./owned.png".into()))]);
        assert_eq!(
            project(&src, Some(&path), true).unwrap().textures[0].1,
            Authored(ShaderTexture::Image {
                url: "./owned.png".into()
            })
        );
    }
}
