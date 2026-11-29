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
    for annotation in ["@sdf", "@content @backdrop"] {
        let invalid = shader.replace("@content", annotation);
        assert_eq!(
            compile(&invalid).unwrap_err().message,
            "unsupported uniform type or annotation"
        );
    }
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
