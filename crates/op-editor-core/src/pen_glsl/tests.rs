use super::*;

#[test]
fn reads_pen_controls_and_translates_lexically_without_losing_operators() {
    let program = compile(
        r"
precision highp float;
/** @resolution */
uniform vec2 view;
/** @time */
uniform float clock;
/** @label Rows
 * @default 48
 * @range 16, 140
 */
uniform float count;
/** @label Tone @color @default #dbabae80 */
uniform vec4 tone;
/** @backdrop */
uniform sampler2D inputFrame;
uniform bool enabled;
uniform int iteration;
uniform vec2 size;
float extra(float x) {
    for (int i = 0; i < 1; i++) x += 3.e-2;
    return x;
}
void main(void) {
    // Unknown syntax in a comment: #version 300 and discard
    vec2 dims = view + size;
    vec4 source = texture2D(inputFrame, gl_FragCoord.xy / dims);
    gl_FragColor = enabled && iteration > 0 ? source : tone * extra(clock);
}
",
    )
    .unwrap();
    assert_eq!(
        program
            .parameters
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        [
            "count",
            "tone",
            "inputFrame",
            "enabled",
            "iteration",
            "size"
        ]
    );
    assert_eq!(program.parameters[0].label.as_deref(), Some("Rows"));
    assert_eq!(program.parameters[0].range, Some([16.0, 140.0]));
    assert_eq!(program.parameters[1].kind, ParameterKind::Color(4));
    assert_eq!(program.parameters[1].default.as_deref(), Some("#dbabae80"));
    assert_eq!(
        program.parameters[2].kind,
        ParameterKind::Texture {
            default: TextureDefault::Backdrop
        }
    );
    assert_eq!(program.parameters[3].kind, ParameterKind::Boolean);
    assert_eq!(program.parameters[4].kind, ParameterKind::Integer);
    assert_ne!(program.parameters[5].slot, "size");
    assert!(program.sksl.contains("uniform float time;"));
    assert!(program.sksl.contains("float4(p.x, size.y - p.y, 0.5, 1.0)"));
    assert!(program.sksl.contains("+= 3.e-2"));
    assert!(program.sksl.contains("i ++"));
    assert!(!program.sksl.contains("texture2D"));
}

#[test]
fn recognizes_content_as_a_texture_default_without_conflating_sdf() {
    let shader = "/** @content */ uniform sampler2D art; void main() { gl_FragColor = texture2D(art, vec2(0.5)); }";
    let program = compile(shader).unwrap();
    assert_eq!(
        program.parameters[0].kind,
        ParameterKind::Texture {
            default: TextureDefault::Content,
        }
    );
    assert_eq!(
        compile(&shader.replace("@content", "@content @backdrop"))
            .unwrap_err()
            .message,
        "unsupported uniform type or annotation"
    );
}

const MIXED_SAMPLERS: &str = r"
/** @content */ uniform sampler2D underneath;
/** @sdf @label(Field on a layer) */ uniform sampler2D field;
uniform float strength;
/** @backdrop */ uniform sampler2D room;
/** @sdf() */ uniform sampler2D bevel;
void main() {
    ivec2 extent = textureSize(field, 0) + textureSize(underneath, 0);
    vec2 uv = gl_FragCoord.xy / vec2(extent);
    gl_FragColor = texture2D(underneath, uv) + texture2D(field, uv) * strength
        + texture2D(room, uv) + texture2D(bevel, uv);
}
";

#[test]
fn automatic_sdf_slots_keep_declaration_order_and_base_level_extents() {
    let program = compile(MIXED_SAMPLERS).unwrap();
    let children = program.child_slots();
    use ChildKind::{GeneratedSdf, Texture};
    assert_eq!(
        children
            .iter()
            .map(|child| (child.name.as_str(), child.kind))
            .collect::<Vec<_>>(),
        [
            (
                "underneath",
                Texture {
                    default: TextureDefault::Content
                }
            ),
            ("field", GeneratedSdf),
            (
                "room",
                Texture {
                    default: TextureDefault::Backdrop
                }
            ),
            ("bevel", GeneratedSdf),
        ]
    );
    assert_eq!(
        program
            .parameters
            .iter()
            .map(|parameter| parameter.name.as_str())
            .collect::<Vec<_>>(),
        ["underneath", "strength", "room"]
    );
    assert_eq!(
        program.generated_slots().collect::<Vec<_>>(),
        [&children[1], &children[3]]
    );
    let actual_declarations: Vec<_> = program
        .sksl
        .lines()
        .filter_map(|line| line.strip_prefix("uniform shader "))
        .map(|line| line.strip_suffix(';').unwrap())
        .collect();
    assert_eq!(
        actual_declarations,
        children
            .iter()
            .map(|child| child.slot.as_str())
            .collect::<Vec<_>>()
    );
    for child in &children[..2] {
        let extent = child.extent_uniform.as_ref().unwrap();
        assert_eq!(
            texture_extent_uniform(&program.sksl, &child.slot).as_ref(),
            Some(extent)
        );
        assert!(program.sksl.contains(&format!("int2({extent})")));
    }
    assert!(children[2..]
        .iter()
        .all(|child| child.extent_uniform.is_none()));
    assert!(!program.sksl.contains("texture2D"));
    assert!(
        compile(&MIXED_SAMPLERS.replace("textureSize(field, 0)", "textureSize(field, 1)"))
            .unwrap_err()
            .message
            .contains("literal level 0")
    );
}

#[test]
fn sdf_accepts_only_an_automatic_sampler_binding() {
    for directive in [
        "@sdf 1",
        "@sdf( )",
        "@sdf(1)",
        "@sdf(",
        "@sdf() extra",
        "@sdf @sdf",
        "@sdf @default",
        "@sdf @default path.png",
        "@sdf @mipmap(false)",
        "@sdf @color",
        "@sdf @min 0",
        "@sdf @max 1",
        "@sdf @range 0,1",
        "@content @sdf",
        "@sdf @backdrop",
        "@sdf @time",
        "@sdf @resolution",
        "@sdf @mouse",
        "@sdf @unknown",
        "@sdf @label",
        "Misplaced @sdf",
    ] {
        let source = format!("/** {directive} */ uniform sampler2D shape; void main() {{ }}");
        let err = compile(&source).unwrap_err();
        assert_eq!(err.line, 1);
        assert!(err.message.contains("@sdf"), "{directive}: {err}");
    }
    for ty in ["float", "vec2", "samplerCube"] {
        let source = format!("\n/** @sdf */ uniform {ty} field; void main() {{ }}");
        let err = compile(&source).unwrap_err();
        assert_eq!(err.line, 2);
        assert_eq!(err.message, "@sdf requires sampler2D");
    }
}

#[test]
fn sparse_overrides_cannot_supply_a_generated_child_or_extent() {
    let program = compile(MIXED_SAMPLERS).unwrap();
    let field = program.generated_slots().next().unwrap();
    assert!(program
        .reject_generated_overrides(["underneath", "strength", "room"])
        .is_ok());
    for key in [
        field.name.as_str(),
        field.slot.as_str(),
        field.extent_uniform.as_deref().unwrap(),
    ] {
        let err = program.reject_generated_overrides([key]).unwrap_err();
        assert!(err.contains("field") && err.contains("cannot be overridden"));
    }
    assert!(program
        .validate_runtime_inputs(["field"])
        .unwrap_err()
        .contains("cannot be overridden"));
    assert!(program
        .validate_runtime_inputs(["underneath"])
        .unwrap_err()
        .contains("not yet supported"));
    let regular = compile("uniform sampler2D atlas; void main() { }").unwrap();
    assert!(regular.validate_runtime_inputs(["atlas"]).is_ok());
}

#[test]
fn refuses_unsupported_shader_structure_explicitly() {
    for (source, error) in [
        (
            "#version 300 es\nvoid main() {}",
            "only GLSL ES version 100",
        ),
        ("#define X (1 + 2)\nvoid main() {}", "numeric object-like"),
        ("#define T(X) 0.2\nvoid main() {}", "numeric object-like"),
        ("#define X NaN\nvoid main() {}", "numeric object-like"),
        (
            "#define T 0.2\n#define T 0.4\nvoid main() {}",
            "conflicting",
        ),
        ("#if 0\n#endif\nvoid main() {}", "numeric object-like"),
        (
            "#define X 1\n#version 100\nvoid main() {}",
            "only GLSL ES version 100",
        ),
        ("float a; #define M 0.2\nvoid main() {}", "begin its line"),
        ("uniform float field[2]; void main() {}", "unique scalar"),
        ("void main() { discard; }", "not supported"),
        (
            "void main() { texture2D(missing, vec2(1.0)); }",
            "named sampler",
        ),
        ("void main() {", "unclosed brace"),
    ] {
        assert!(
            compile(source).unwrap_err().message.contains(error),
            "{source}"
        );
    }
}

#[test]
fn numeric_defines_expand_as_authored_constants_without_new_uniforms() {
    let source = r"#version 100
#define BRIGHTNESS .9550000000000001 // fixed scalar
/** @label Gain @default 0.5 */
uniform float gain;
float shade(float LIGHT_A) { return LIGHT_A; }
#define LIGHT_A -0.73
#define LIMIT 3
#define BOOST 2e-2
void main() {
    float x = -LIGHT_A + BRIGHTNESS + gain;
    for (int i = 0; i < LIMIT; i++) x += BOOST;
    gl_FragColor = vec4(shade(x), 0., 0., 1.);
}
";
    let program = compile(source).unwrap();
    assert_eq!(program.parameters.len(), 1);
    assert_eq!(program.parameters[0].label.as_deref(), Some("Gain"));
    assert!(program.sksl.contains("shade ( float LIGHT_A )"));
    assert!(program.sksl.contains("- -0.73 + .9550000000000001 + gain"));
    assert!(program.sksl.contains("i < 3"));
    assert!(program.sksl.contains("x += 2e-2"));
    assert!(!program.sksl.contains('#'));
}

#[test]
fn vector_defines_lower_as_typed_constants_without_becoming_parameters() {
    let p = compile(
        r"#version 100
#define TINT vec3(-0.4, .13, 2e-1) // RGB
#define TINT vec3( -0.4,.13,2e-1 )
#define SCALE vec2(2.0)
void main() { vec2 t = SCALE + vec2(0.1); gl_FragColor = vec4(TINT * t.x, 1.0); }",
    )
    .unwrap();
    assert!(p.parameters.is_empty());
    assert!(p.sksl.contains("float3 ( -0.4 , .13 , 2e-1 ) * t . x"));
    assert!(p.sksl.contains("float2 ( 2.0 ) + float2 ( 0.1 )"));
    for def in [
        "vec3(0., 1.)",
        "vec2(0., 1., 2.)",
        "vec2(1 + 2)",
        "vec2(other)",
        "vec2(NaN)",
    ] {
        let bad = format!("#define TINT {def}\nvoid main() {{}}");
        assert!(compile(&bad)
            .unwrap_err()
            .message
            .contains("numeric object-like"));
    }
}

#[test]
fn level_zero_size_is_measured_per_sampler_and_returns_integer_components() {
    let src = "uniform sampler2D paper; uniform sampler2D ink;\n\
        void main() { ivec2 p = textureSize(paper, 0); gl_FragColor = texture2D(ink, vec2(p) / 32.0); }";
    let p = compile(src).unwrap();
    let slot = texture_extent_uniform(&p.sksl, &p.parameters[0].slot).unwrap();
    assert!(p.sksl.contains(&format!("int2 p = int2({slot})")));
    assert!(texture_extent_uniform(&p.sksl, &p.parameters[1].slot).is_none());
    assert!(texture_extent_uniform("uniform float2 paper_texelExtent;\n", "paper").is_none());
    for call in [
        "textureSize(paper, 1)",
        "textureSize(paper, lod)",
        "textureSize(paper, 0, 0)",
        "textureSize(unknown, 0)",
    ] {
        let bad = src.replace("textureSize(paper, 0)", call);
        assert!(compile(&bad).unwrap_err().message.contains("named sampler"));
    }
}

#[test]
fn annotated_clock_is_the_only_automatic_time() {
    let program =
        compile("#version 100\nuniform float time; void main() { gl_FragColor = vec4(time); }")
            .unwrap();
    assert_eq!(program.parameters[0].name, "time");
    assert_ne!(program.parameters[0].slot, "time");
    assert!(!program.sksl.contains("uniform float time;"));
}
