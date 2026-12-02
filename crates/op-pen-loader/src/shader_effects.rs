//! Projection for authored effect chains and named SkSL child samplers.

use crate::layout_scene::array_to_color;
use crate::payload::{GeneratedShaderChildPayload, ShaderChildPayload, ShaderPayload};
use jian_ops_schema::style::{
    PenEffect, PenFill, ShaderEffectBody, ShaderFillBody, ShaderTexture, ShaderUniformValue,
};
use jian_scene::layout_scene::{
    stable_image_source_id, Effect, GeneratedShaderInput, SceneEffectStage, SceneFillLayer,
    SceneGeneratedShaderTexture, SceneNode, SceneShader, SceneShaderTexture, SceneShaderUniform,
};
use op_editor_core::ascii_motion::{self, Field};
use std::collections::BTreeMap;

const ASCII_MOTION: &str = include_str!("ascii_motion.sksl");

/// These built-in pixels already use the composed Object's exact coverage.
/// A backdrop read alone does not require a second silhouette clip for them.
pub fn shader_preserves_effect_coverage(shader: &SceneShader) -> bool {
    shader.sksl == ASCII_MOTION
}

/// CanvasKit binds children positionally and cannot reflect their names.
/// Walk simple declarations in source order, ignoring comments. Building
/// fewer children than the compiler requires fails closed in both hosts.
pub(crate) fn texture_bindings(
    source: &str,
    bindings: Option<&BTreeMap<String, ShaderUniformValue>>,
) -> Vec<(String, ShaderChildPayload)> {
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
        result.push((name.to_owned(), ShaderChildPayload::Authored(input.clone())));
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
                if let Some(source) = &shader.pen_shader {
                    let payload =
                        crate::pen_glsl_payload::project(source, shader.uniforms.as_ref(), true)?;
                    Some(SceneEffectStage::PenShader(
                        payload.to_scene(1.0, [0.0, 0.0]),
                    ))
                } else {
                    let body = effect_program(shader)?;
                    let payload = crate::style_payload::shader_payload(&PenFill::Shader(body))?;
                    Some(SceneEffectStage::Shader(payload.to_scene(1.0, [0.0, 0.0])))
                }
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
                        blend_mode: crate::blend_mode_to_scene(body.blend_mode.as_ref()),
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
    let fill_shaders = fill_layers.iter().filter_map(|layer| match layer {
        SceneFillLayer::Shader { shader, .. } => Some(shader),
        _ => None,
    });
    let uses_shader_textures = !effect_stack.is_empty()
        || fill_shaders.clone().any(SceneShader::has_children)
        || children.iter().any(|c| c.uses_shader_textures);
    // Keep the sampleable ancestor surfaces stable across ASCII Motion
    // source changes. Switching between a saveLayer and a compatible
    // surface can quantize fractional crop edges differently. Only an
    // actual Backdrop child asks the stage for a lower-scene snapshot.
    let needs_shader_backdrop = effect_stack.iter().any(|stage| {
        stage.reads_backdrop() || stage.shader().is_some_and(shader_preserves_effect_coverage)
    }) || fill_shaders
        .flat_map(|shader| &shader.textures)
        .any(|t| matches!(t.input, ShaderTexture::Backdrop))
        || children.iter().any(|c| c.needs_shader_backdrop);
    (uses_shader_textures, needs_shader_backdrop)
}

impl ShaderPayload {
    /// Bind this resolved payload to a paint scene. A caller projecting an
    /// automatic child must supply its producer before attempting to draw.
    /// `k` is the paint opacity multiplier; `size` is the logical node size.
    pub fn to_scene(&self, k: f32, size: [f32; 2]) -> SceneShader {
        payload_shader_to_scene(self, k, size)
    }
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
    let mut textures = Vec::new();
    let mut generated_textures = Vec::new();
    for (position, (name, input)) in s.textures.iter().enumerate() {
        match input {
            ShaderChildPayload::Authored(input) => textures.push(SceneShaderTexture {
                name: name.clone(),
                image_id: match input {
                    ShaderTexture::Image { url } => stable_image_source_id(url.as_ref()),
                    _ => 0,
                },
                input: input.clone(),
            }),
            ShaderChildPayload::Generated(kind) => {
                generated_textures.push(SceneGeneratedShaderTexture {
                    position,
                    name: name.clone(),
                    input: match kind {
                        GeneratedShaderChildPayload::GeometrySdf => {
                            GeneratedShaderInput::GeometrySdf
                        }
                        GeneratedShaderChildPayload::SubtreeSdf => GeneratedShaderInput::SubtreeSdf,
                    },
                })
            }
        }
    }
    SceneShader {
        sample_time: None,
        sksl: s.sksl.clone(),
        uniforms,
        textures,
        generated_textures,
        opacity: (s.opacity * k).clamp(0.0, 1.0),
        fallback: array_to_color(s.fallback),
    }
}

fn effect_program(body: &ShaderEffectBody) -> Option<ShaderFillBody> {
    use ShaderTexture::{Backdrop, Object};
    use ShaderUniformValue::Texture;
    if body.preset.as_deref() == Some(ascii_motion::PRESET) {
        let mut uniforms = BTreeMap::from([
            ("object".into(), Texture(Object)),
            (
                ascii_motion::SAMPLE_INPUT.into(),
                Texture(ascii_motion::source(body)),
            ),
        ]);
        uniforms.extend(Field::ALL.map(|field| {
            (
                field.uniform().into(),
                ShaderUniformValue::Float(field.value(body)),
            )
        }));
        return Some(ShaderFillBody {
            sksl: Some(ASCII_MOTION.into()),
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
    use crate::payload::PenShaderStage;
    use jian_ops_schema::style::PenShaderSource;
    use jian_scene::layout_scene::SceneShaderChild;
    use op_editor_core::pen_glsl;
    use op_editor_core::render_backend::ImageBlendMode;

    const MIXED_SDF: &str = r"
/** @content */ uniform sampler2D zObject;
/** @sdf */ uniform sampler2D distanceField;
/** @default 0.25 */ uniform float strength;
/** @backdrop */ uniform sampler2D aBackdrop;
uniform sampler2D bitmap;
void main() {
    ivec2 extent = textureSize(distanceField, 0) + textureSize(bitmap, 0);
    vec2 uv = gl_FragCoord.xy / vec2(extent);
    gl_FragColor = texture2D(zObject, uv) + texture2D(distanceField, uv) * strength
        + texture2D(aBackdrop, uv) + texture2D(bitmap, uv);
}
";

    #[test]
    fn mixed_effect_reaches_the_scene_in_declaration_order_without_changing_authored_data() {
        let authored = PenEffect::Shader(ShaderEffectBody {
            visible: None,
            preset: None,
            sksl: None,
            uniforms: Some(BTreeMap::from([(
                "bitmap".into(),
                ShaderUniformValue::Texture(ShaderTexture::Image {
                    url: "ink.png".into(),
                }),
            )])),
            pen_shader: Some(PenShaderSource {
                url: "shaders/mixed.glsl".into(),
                glsl: Some(MIXED_SDF.into()),
            }),
        });
        let saved = serde_json::to_value(&authored).unwrap();
        let PenEffect::Shader(body) = &authored else {
            unreachable!()
        };
        let mut payload = ShaderPayload::from_pen_shader(
            body.pen_shader.as_ref().unwrap(),
            body.uniforms.as_ref(),
            PenShaderStage::Effect,
        )
        .unwrap();
        payload.opacity = 0.75;
        let program = pen_glsl::compile(MIXED_SDF).unwrap();
        let slots: Vec<_> = program
            .child_slots()
            .iter()
            .map(|child| child.slot.as_str())
            .collect();

        let paint_wire = serde_json::to_value(&payload).unwrap();
        assert_eq!(
            paint_wire["textures"],
            serde_json::json!([
                [slots[0], {"source": "object"}],
                [slots[1], "subtree_sdf"],
                [slots[2], {"source": "backdrop"}],
                [slots[3], {"source": "image", "url": "ink.png"}],
            ])
        );
        let round_trip: ShaderPayload = serde_json::from_value(paint_wire).unwrap();
        let scene = round_trip.to_scene(0.5, [64.0, 48.0]);
        assert_eq!(scene.sksl, program.sksl);
        assert_eq!(scene.opacity, 0.375);
        assert_eq!(
            scene.textures.len(),
            3,
            "only authored sources enter asset discovery"
        );
        let children: Vec<_> = scene.child_slots().collect();
        let [SceneShaderChild::Authored(object), SceneShaderChild::Generated(field), SceneShaderChild::Authored(backdrop), SceneShaderChild::Authored(bitmap)] =
            children.as_slice()
        else {
            panic!("expected Object, SDF, Backdrop, bitmap")
        };
        assert_eq!(
            [
                object.name.as_str(),
                field.name.as_str(),
                backdrop.name.as_str(),
                bitmap.name.as_str()
            ],
            slots.as_slice(),
        );
        assert_eq!(object.input, ShaderTexture::Object);
        assert_eq!(field.input, GeneratedShaderInput::SubtreeSdf);
        assert_eq!(field.position, 1);
        assert_eq!(backdrop.input, ShaderTexture::Backdrop);
        assert_eq!(bitmap.image_id, stable_image_source_id("ink.png"));
        assert!(SceneEffectStage::Shader(scene.clone()).reads_backdrop());
        for name in [&field.name, &bitmap.name] {
            let extent = pen_glsl::texture_extent_uniform(&scene.sksl, name).unwrap();
            assert!(scene.uniforms.iter().all(|u| u.name != extent));
        }
        assert_eq!(
            scene
                .uniforms
                .iter()
                .find(|u| u.name == "strength")
                .unwrap()
                .values,
            [0.25]
        );
        assert_eq!(
            scene
                .uniforms
                .iter()
                .find(|u| u.name == "size")
                .unwrap()
                .values,
            [64.0, 48.0]
        );
        assert_eq!(serde_json::to_value(authored).unwrap(), saved);
        assert_eq!(saved["penShader"]["url"], "shaders/mixed.glsl");
        assert_eq!(
            saved["uniforms"],
            serde_json::json!({"bitmap": {"source": "image", "url": "ink.png"}})
        );
    }

    #[test]
    fn fill_with_only_sdf_requests_geometry_not_previous_ink_or_backdrop() {
        let source = PenShaderSource {
            url: "distance.glsl".into(),
            glsl: Some("/** @sdf */ uniform sampler2D field; void main() { gl_FragColor = texture2D(field, vec2(0.5)); }".into()),
        };
        assert!(crate::pen_glsl_payload::project(&source, None, false).is_none());
        let payload = ShaderPayload::from_pen_shader(&source, None, PenShaderStage::Fill).unwrap();
        let scene = payload.to_scene(1.0, [64.0, 48.0]);
        assert!(scene.textures.is_empty());
        let children: Vec<_> = scene.child_slots().collect();
        let [SceneShaderChild::Generated(field)] = children.as_slice() else {
            panic!("expected a geometry input even with no previous ink")
        };
        assert_eq!(field.input, GeneratedShaderInput::GeometrySdf);
        assert_eq!(field.position, 0);
        let layer = SceneFillLayer::Shader {
            shader: scene,
            blend_mode: ImageBlendMode::Normal,
        };
        assert_eq!(texture_flags(&[], &[layer], &[]), (true, false));
    }

    #[test]
    fn unavailable_generated_stage_leaves_the_neighboring_effects_in_order() {
        let effects: Vec<PenEffect> = serde_json::from_value(serde_json::json!([
            {"type": "blur", "radius": 8.0},
            {"type": "shader", "penShader": {"url": "mixed.glsl", "glsl": MIXED_SDF}},
            {"type": "shader", "preset": "ascii"},
            {"type": "background_blur", "radius": 12.0},
        ]))
        .unwrap();
        let stages = project(&effects);
        let [SceneEffectStage::Ordinary(Effect::Blur(_)), SceneEffectStage::Shader(shader), SceneEffectStage::Ordinary(Effect::BackgroundBlur { .. })] =
            stages.as_slice()
        else {
            panic!("unavailable stage must leave its neighbors in order")
        };
        assert_eq!(shader.sksl, ASCII);
    }

    #[test]
    fn loaded_pen_effect_preserves_binding_cut_provenance_without_reclassifying_sksl() {
        let effects: Vec<PenEffect> = serde_json::from_value(serde_json::json!([
            {"type": "shader", "penShader": {
                "url": "fixture.glsl", "glsl": "void main() { fragColor = vec4(0.0, 0.5, 1.0, 1.0); }"
            }},
            {"type": "blur", "radius": 8.0},
            {"type": "shader", "penShader": {
                "url": "unavailable.glsl"
            }},
            {"type": "shader", "preset": "ascii"},
        ])).unwrap();
        let stages = project(&effects);
        let [SceneEffectStage::PenShader(pen), SceneEffectStage::Ordinary(Effect::Blur(_)), SceneEffectStage::Shader(native)] =
            stages.as_slice()
        else {
            panic!("loaded Pen and native shader kinds stay distinct across projection")
        };
        assert!(pen.sksl.contains("half4 main(float2 p)"));
        assert_eq!(native.sksl, ASCII);
    }

    #[test]
    fn ascii_motion_projects_separate_coverage_and_reference_while_fixed_ascii_stays_unchanged() {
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
        assert!(!shader_preserves_effect_coverage(legacy));
        assert!(shader_preserves_effect_coverage(motion));
        assert_eq!(
            motion.sample_time, None,
            "Speed zero still has live shimmer"
        );
        assert_eq!(motion.textures.len(), 2);
        assert_eq!(motion.textures[0].name, "object");
        assert!(matches!(&motion.textures[0].input, ShaderTexture::Object));
        assert_eq!(motion.textures[1].name, ascii_motion::SAMPLE_INPUT);
        assert_eq!(motion.textures[1].input, ShaderTexture::Backdrop);
        assert!(!stages[0].reads_backdrop());
        assert!(stages[1].reads_backdrop());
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
        let object = decode(
            r#"{"type":"shader","preset":"ascii_motion","uniforms":{
            "sampleInput":{"source":"object"}
        }}"#,
        );
        let image = decode(
            r#"{"type":"shader","preset":"ascii_motion","uniforms":{
            "sampleInput":{"source":"image","url":"witness.png"}
        }}"#,
        );
        let stages = project(&[object, image]);
        assert!(!stages.iter().any(SceneEffectStage::reads_backdrop));
        for stage in &stages {
            assert_eq!(
                texture_flags(std::slice::from_ref(stage), &[], &[]),
                (true, true),
                "switching sources keeps the same sampleable ancestor surfaces"
            );
        }
        let [SceneEffectStage::Shader(object), SceneEffectStage::Shader(image)] = &stages[..]
        else {
            panic!("Object and Image project");
        };
        assert_eq!(object.textures[1].input, ShaderTexture::Object);
        assert!(
            matches!(&image.textures[1].input, ShaderTexture::Image { url }
            if url.as_str() == "witness.png")
        );
        assert_ne!(image.textures[1].image_id, 0);
    }

    #[test]
    fn ascii_motion_project_image_binding_rewrites_only_the_paint_input() {
        let document = jian_ops_schema::load_str(
            r#"{"version":"1.1","children":[{
            "type":"frame","id":"f","width":160,"height":120,
            "effects":[{"type":"shader","preset":"ascii_motion","uniforms":{
                "sampleInput":{"source":"image","url":"pattern.png"}
            }}]
        }]}"#,
        )
        .unwrap()
        .value;
        let mut state = op_editor_core::EditorState::from_document(document);
        let image = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO9nQioAAAAASUVORK5CYII=";
        state.project_images = op_editor_core::project_images::ProjectImages::from_wire(
            serde_json::json!({"pattern.png": image}),
        );
        let scene = crate::editor_state_to_active_page_layout_scene(&state);
        let [SceneEffectStage::Shader(stage)] =
            &scene.active_page().unwrap().children[0].effect_stack[..]
        else {
            panic!("ASCII Motion projected")
        };
        assert_eq!(stage.textures[0].input, ShaderTexture::Object);
        assert!(
            matches!(&stage.textures[1].input, ShaderTexture::Image { url } if url.as_str() == image)
        );
        assert_eq!(stage.textures[1].image_id, stable_image_source_id(image));
        assert!(serde_json::to_string(&state.doc)
            .unwrap()
            .contains("\"pattern.png\""));
        assert!(!serde_json::to_string(&state.doc)
            .unwrap()
            .contains("data:image"));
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
