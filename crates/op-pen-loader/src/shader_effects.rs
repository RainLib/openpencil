//! Projection for authored effect chains and named SkSL child samplers.

use crate::layout_scene::array_to_color;
use crate::payload::ShaderPayload;
use jian_ops_schema::style::{
    PenEffect, PenFill, ShaderEffectBody, ShaderFillBody, ShaderTexture, ShaderUniformValue,
};
use jian_scene::layout_scene::{
    stable_image_source_id, Effect, SceneEffectStage, SceneFillLayer, SceneNode, SceneShader,
    SceneShaderTexture, SceneShaderUniform,
};
use op_editor_core::ascii_motion::{self, Field};
use std::collections::BTreeMap;

/// CanvasKit binds children positionally and cannot reflect their names.
/// Walk simple declarations in source order, ignoring comments. Building
/// fewer children than the compiler requires fails closed in both hosts.
pub(crate) fn texture_bindings(
    source: &str,
    bindings: Option<&BTreeMap<String, ShaderUniformValue>>,
) -> Vec<(String, ShaderTexture)> {
    let Some(bindings) = bindings else {
        return Vec::new();
    };
    if !bindings
        .values()
        .any(|v| matches!(v, ShaderUniformValue::Texture(_)))
    {
        return Vec::new();
    }
    let mut result = Vec::new();
    let mut source = source;
    while let Some(token) = next_token(&mut source) {
        if token != "uniform" {
            continue;
        }
        let mut declaration = source;
        if next_token(&mut declaration) != Some("shader") {
            continue;
        }
        let Some(name) = next_token(&mut declaration) else {
            return Vec::new();
        };
        if next_token(&mut declaration) != Some(";") {
            return Vec::new();
        }
        let Some(ShaderUniformValue::Texture(input)) = bindings.get(name) else {
            return Vec::new();
        };
        result.push((name.to_owned(), input.clone()));
        source = declaration;
    }
    result
}

fn next_token<'a>(source: &mut &'a str) -> Option<&'a str> {
    loop {
        *source = source.trim_start();
        if let Some(rest) = source.strip_prefix("//") {
            *source = rest.find('\n').map_or("", |end| &rest[end + 1..]);
        } else if let Some(rest) = source.strip_prefix("/*") {
            *source = rest.find("*/").map_or("", |end| &rest[end + 2..]);
        } else {
            let first = source.chars().next()?;
            let is_ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
            let len = if is_ident(first) {
                source.find(|c| !is_ident(c)).unwrap_or(source.len())
            } else {
                first.len_utf8()
            };
            let (token, rest) = source.split_at(len);
            *source = rest;
            return Some(token);
        }
    }
}

pub(crate) fn project(effects: &[PenEffect]) -> Vec<SceneEffectStage> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            PenEffect::Shader(shader) if shader.visible != Some(false) => {
                let body = effect_program(shader)?;
                let payload = crate::style_payload::shader_payload(&PenFill::Shader(body))?;
                let mut scene = payload_shader_to_scene(&payload, 1.0, [0.0, 0.0]);
                if shader.preset.as_deref() == Some(ascii_motion::PRESET)
                    && Field::Speed.value(shader) == 0.0
                {
                    scene.sample_time = Some(0.0);
                }
                Some(SceneEffectStage::Shader(scene))
            }
            PenEffect::Blur(body) if body.visible != Some(false) => {
                crate::effects::blur_effect_from_payload(Some(body.radius))
                    .map(SceneEffectStage::Ordinary)
            }
            PenEffect::BackgroundBlur(body) if body.visible != Some(false) => {
                crate::effects::background_blur_effect_from_payload(Some(body.radius))
                    .map(SceneEffectStage::Ordinary)
            }
            PenEffect::Shadow(body) if body.visible != Some(false) => {
                let color = crate::style_payload::parse_color(&body.color)?;
                Some(SceneEffectStage::Ordinary(Effect::DropShadow(
                    jian_scene::layout_scene::DropShadow {
                        offset_x: body.offset_x,
                        offset_y: body.offset_y,
                        blur: body.blur,
                        color: op_editor_core::render_backend::Color {
                            r: color[0],
                            g: color[1],
                            b: color[2],
                            a: color[3],
                        },
                        inner: body.inner.unwrap_or(false),
                    },
                )))
            }
            _ => None,
        })
        .collect()
}

pub(crate) fn texture_flags(
    effect_stack: &[SceneEffectStage],
    fill_layers: &[SceneFillLayer],
    children: &[SceneNode],
) -> (bool, bool) {
    let fill_textures = fill_layers
        .iter()
        .filter_map(|layer| match layer {
            SceneFillLayer::Shader { shader, .. } => Some(shader.textures.as_slice()),
            _ => None,
        })
        .flatten();
    let uses_shader_textures = !effect_stack.is_empty()
        || fill_textures.clone().next().is_some()
        || children.iter().any(|c| c.uses_shader_textures);
    let needs_shader_backdrop = effect_stack
        .iter()
        .any(jian_scene::layout_scene::SceneEffectStage::reads_backdrop)
        || fill_textures
            .clone()
            .any(|t| matches!(t.input, jian_ops_schema::style::ShaderTexture::Backdrop))
        || children.iter().any(|c| c.needs_shader_backdrop);
    (uses_shader_textures, needs_shader_backdrop)
}

/// Convert a [`ShaderPayload`] into the paint-only [`SceneShader`].
/// The SkSL source + pre-resolved uniforms ride through unchanged, except an
/// exact `size` uniform is overwritten with the resolved node dimensions;
/// node opacity (`k`) folds into the shader's own opacity multiplier.
/// The `fallback` `[r,g,b,a]` becomes the visible solid colour for
/// backends that can't run the program.
pub(crate) fn payload_shader_to_scene(s: &ShaderPayload, k: f32, size: [f32; 2]) -> SceneShader {
    let mut uniforms: Vec<SceneShaderUniform> = s
        .uniforms
        .iter()
        .map(|uniform| SceneShaderUniform {
            name: uniform.name.clone(),
            values: uniform.values.clone(),
        })
        .collect();
    if let Some(uniform) = uniforms.iter_mut().find(|uniform| uniform.name == "size") {
        uniform.values = size.to_vec();
    } else if crate::shader_preset::declares_size(&s.sksl) {
        uniforms.push(SceneShaderUniform {
            name: "size".into(),
            values: size.to_vec(),
        });
    }
    SceneShader {
        sample_time: None,
        sksl: s.sksl.clone(),
        uniforms,
        textures: s
            .textures
            .iter()
            .map(|(name, input)| SceneShaderTexture {
                name: name.clone(),
                image_id: match input {
                    jian_ops_schema::style::ShaderTexture::Image { url } => {
                        stable_image_source_id(url.as_ref())
                    }
                    _ => 0,
                },
                input: input.clone(),
            })
            .collect(),
        opacity: (s.opacity * k).clamp(0.0, 1.0),
        fallback: array_to_color(s.fallback),
    }
}

fn effect_program(body: &ShaderEffectBody) -> Option<ShaderFillBody> {
    use ShaderTexture::{Backdrop, Object};
    use ShaderUniformValue::Texture;
    if body.preset.as_deref() == Some(ascii_motion::PRESET) {
        let mut uniforms = BTreeMap::from([("object".into(), Texture(Object))]);
        uniforms.extend(Field::ALL.map(|field| {
            (
                field.uniform().into(),
                ShaderUniformValue::Float(field.value(body)),
            )
        }));
        return Some(ShaderFillBody {
            sksl: Some(include_str!("ascii_motion.sksl").into()),
            uniforms: Some(uniforms),
            preset: None,
            explain: None,
            opacity: None,
            blend_mode: None,
        });
    }
    let (sksl, mut uniforms) = match body.preset.as_deref() {
        Some("ascii") => (ASCII, BTreeMap::from([("object".into(), Texture(Object))])),
        Some("dispersion") => (
            DISPERSION,
            BTreeMap::from([("object".into(), Texture(Object))]),
        ),
        Some("glass") => (
            GLASS,
            BTreeMap::from([
                ("object".into(), Texture(Object)),
                ("backdrop".into(), Texture(Backdrop)),
            ]),
        ),
        _ => (body.sksl.as_deref()?, BTreeMap::new()),
    };
    if let Some(authored) = &body.uniforms {
        uniforms.extend(authored.clone());
    }
    Some(ShaderFillBody {
        sksl: Some(sksl.into()),
        uniforms: Some(uniforms),
        preset: None,
        explain: None,
        opacity: None,
        blend_mode: None,
    })
}

const ASCII: &str = r"
    uniform shader object;
    half4 main(float2 p) {
        float2 center = floor(p / 8.0) * 8.0 + 4.0;
        half4 c = object.eval(center);
        float2 q = floor(p - center + 4.0);
        float light = dot(c.rgb, half3(0.299, 0.587, 0.114));
        bool bar = q.x >= 1.0 && q.x <= 6.0 && (q.y == 3.0 || (light > 0.4 && q.y == 5.0));
        bool stem = light > 0.27 && (q.x == 2.0 || (light > 0.62 && q.x == 5.0)) && q.y >= 1.0 && q.y <= 6.0;
        if (bar || stem) return half4(c.rgb * 0.8 + half3(0.2) * c.a, c.a);
        return c * 0.20;
    }
";

const DISPERSION: &str = r"
    uniform shader object;
    half4 main(float2 p) {
        half4 r = object.eval(p - float2(5.0, 0.0));
        half4 g = object.eval(p);
        half4 b = object.eval(p + float2(5.0, 0.0));
        return half4(r.r, g.g, b.b, max(max(r.a, g.a), b.a));
    }
";

const GLASS: &str = r"
    uniform shader backdrop;
    uniform shader object;
    half4 main(float2 p) {
        float2 d = float2(10.0 + 4.0 * sin(p.y / 16.0), 0.0);
        half4 bg = backdrop.eval(p + d);
        bg.rgb = bg.rgb * half3(0.82, 0.92, 0.99) + bg.a * half3(0.08, 0.06, 0.01);
        half4 foreground = object.eval(p);
        return foreground + bg * (1.0 - foreground.a);
    }
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_motion_projects_typed_object_only_and_fixed_ascii_stays_unchanged() {
        let decode = |value: &str| serde_json::from_str::<PenEffect>(value).unwrap();
        let old = decode(r#"{"type":"shader","preset":"ascii"}"#);
        let new = decode(
            r#"{"type":"shader","preset":"ascii_motion","uniforms":{
            "rows":42.75,"speed":0,"keyLevel":0.25,"time":8,
            "object":{"source":"backdrop"}
        }}"#,
        );
        let stages = project(&[old, new]);
        let [SceneEffectStage::Shader(legacy), SceneEffectStage::Shader(motion)] = &stages[..]
        else {
            panic!("both effects project in original order");
        };
        assert_eq!(legacy.sksl, ASCII);
        assert_eq!(legacy.sample_time, None);
        assert_eq!(motion.sksl, include_str!("ascii_motion.sksl"));
        assert_eq!(motion.sample_time, Some(0.0));
        assert_eq!(motion.textures.len(), 1);
        assert!(matches!(&motion.textures[0].input, ShaderTexture::Object));
        let value = |name: &str| {
            motion
                .uniforms
                .iter()
                .find(|uniform| uniform.name == name)
                .map(|uniform| uniform.values[0])
        };
        assert_eq!(value("rows"), Some(42.75));
        assert_eq!(value("keyLevel"), Some(0.25));
        assert_eq!(value("speed"), Some(0.0));
        assert_eq!(
            value("time"),
            None,
            "clock is transient, not an authored override"
        );
        let stages = project(&[decode(r#"{"type":"shader","preset":"ascii_motion"}"#)]);
        assert!(matches!(&stages[..], [SceneEffectStage::Shader(s)] if s.sample_time.is_none()));
    }

    #[test]
    fn resolves_declaration_order_not_map_order_and_ignores_comments() {
        let bindings = BTreeMap::from([
            (
                "a".into(),
                ShaderUniformValue::Texture(ShaderTexture::Object),
            ),
            (
                "z".into(),
                ShaderUniformValue::Texture(ShaderTexture::Backdrop),
            ),
        ]);
        let source = "// uniform shader fake;\n uniform /* gap */ shader z; uniform float time; uniform shader a;";
        assert_eq!(
            texture_bindings(source, Some(&bindings))
                .iter()
                .map(|b| b.0.as_str())
                .collect::<Vec<_>>(),
            ["z", "a"]
        );
        assert!(
            texture_bindings("uniform shader z; uniform shader missing;", Some(&bindings))
                .is_empty()
        );
    }
}
