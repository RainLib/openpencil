//! A portable fragment adapter for the WebGL 1 shader sources used in Pen
//! documents. Skia still validates and compiles the translated program.
//! This is not a GLSL preprocessor or a replacement WebGL implementation.

pub mod catalog_fill;
mod defines;
mod lexer;
mod project_sources;
mod texture;

pub use project_sources::materialize_project_sources;
pub use texture::{texture_extent_uniform, TextureDefault};

use std::fmt::{self, Write};

pub const MAX_SOURCE_BYTES: usize = 32 * 1024;
const MAX_PARAMETERS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterKind {
    Float,
    Integer,
    Boolean,
    Vector(u8),
    Color(u8),
    Texture { default: TextureDefault },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub name: String,
    /// The renderer binds this emitted name, not the authored identifier.
    pub slot: String,
    pub kind: ParameterKind,
    pub label: Option<String>,
    pub default: Option<String>,
    pub range: Option<[f32; 2]>,
}

#[derive(Debug, PartialEq)]
pub struct Program {
    pub sksl: String,
    pub parameters: Vec<Parameter>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Error {
    pub line: usize,
    pub message: &'static str,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Copy)]
enum Binding {
    Resolution,
    Time,
    Input(ParameterKind),
}

struct Uniform<'a> {
    name: &'a str,
    ty: &'a str,
    annotation: &'a str,
    binding: Binding,
    line: usize,
}

fn annotation<'a>(comment: &'a str, tag: &str) -> Option<&'a str> {
    comment.lines().find_map(|line| {
        line.split('@').skip(1).find_map(|item| {
            let item = item.trim_end_matches(['*', '/', ' ']);
            let (key, value) = item.split_once(char::is_whitespace).unwrap_or((item, ""));
            (key == tag).then_some(value.trim())
        })
    })
}

fn range(description: &str) -> Option<[f32; 2]> {
    let (min, max) = annotation(description, "range")?.split_once(',')?;
    let (min, max) = (
        min.trim().parse::<f32>().ok()?,
        max.trim().parse::<f32>().ok()?,
    );
    (min.is_finite() && max.is_finite() && min <= max).then_some([min, max])
}

fn binding(ty: &str, description: &str) -> Option<Binding> {
    if annotation(description, "resolution").is_some() {
        return (ty == "vec2").then_some(Binding::Resolution);
    }
    if annotation(description, "time").is_some() {
        return (ty == "float").then_some(Binding::Time);
    }
    Some(Binding::Input(match ty {
        "float" => ParameterKind::Float,
        "int" => ParameterKind::Integer,
        "bool" => ParameterKind::Boolean,
        "vec2" => ParameterKind::Vector(2),
        "vec3" | "vec4" if annotation(description, "color").is_some() => {
            ParameterKind::Color(if ty == "vec3" { 3 } else { 4 })
        }
        "vec3" => ParameterKind::Vector(3),
        "vec4" => ParameterKind::Vector(4),
        "sampler2D" if annotation(description, "sdf").is_none() => ParameterKind::Texture {
            default: match (
                annotation(description, "backdrop").is_some(),
                annotation(description, "content").is_some(),
            ) {
                (true, false) => TextureDefault::Backdrop,
                (false, true) => TextureDefault::Content,
                (false, false) => TextureDefault::Explicit,
                (true, true) => return None,
            },
        },
        _ => return None,
    }))
}

fn sksl_type(token: &str) -> &str {
    match token {
        "vec2" => "float2",
        "vec3" => "float3",
        "vec4" => "float4",
        "ivec2" => "int2",
        "ivec3" => "int3",
        "ivec4" => "int4",
        "bvec2" => "bool2",
        "bvec3" => "bool3",
        "bvec4" => "bool4",
        "mat2" => "float2x2",
        "mat3" => "float3x3",
        "mat4" => "float4x4",
        _ => token,
    }
}

fn precision(token: &str) -> bool {
    matches!(token, "lowp" | "mediump" | "highp")
}

fn error(line: usize, message: &'static str) -> Error {
    Error { line, message }
}

fn authored_name(prefix: &str, name: &str) -> String {
    if matches!(name, "size" | "time" | "resolution" | "zoom") {
        format!("{prefix}_{name}")
    } else {
        name.to_owned()
    }
}

/// Lower typed uniforms, texture reads, and WebGL's fragment coordinates
/// before feeding the existing native/CanvasKit shader compilers. Keep the
/// author-facing identifier and metadata separate from the renderer slots.
pub fn compile(source: &str) -> Result<Program, Error> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err(error(1, "shader exceeds 32 KiB"));
    }
    let tokens = defines::expand(lexer::tokens(source.trim_start_matches('\u{feff}'))?)?;
    let at = |i: usize| tokens.get(i).map_or("", |t| t.text);
    let mut removed = vec![false; tokens.len()];
    let mut uniforms = Vec::new();
    let mut extent_queries = std::collections::BTreeSet::new();
    let mut main = None;
    let mut depth = 0u32;
    let mut index = 0;
    while let Some(token) = tokens.get(index) {
        let start = index;
        let line = token.line;
        match at(index) {
            "{" => depth = depth.saturating_add(1),
            "}" => {
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| error(line, "unexpected brace"))?
            }
            "precision" if depth == 0 => {
                if !precision(at(index + 1)) || at(index + 3) != ";" {
                    return Err(error(line, "invalid precision declaration"));
                }
                index += 4;
            }
            "uniform" if depth == 0 => {
                index += 1 + usize::from(precision(at(index + 1)));
                let (ty, name) = (at(index), at(index + 1));
                if !lexer::identifier(name)
                    || at(index + 2) != ";"
                    || uniforms.iter().any(|u: &Uniform<'_>| u.name == name)
                    || uniforms.len() >= MAX_PARAMETERS
                {
                    return Err(error(
                        line,
                        "expected a unique scalar, vector or sampler uniform",
                    ));
                }
                let annotation = token.annotation;
                let binding = binding(ty, annotation)
                    .ok_or_else(|| error(line, "unsupported uniform type or annotation"))?;
                uniforms.push(Uniform {
                    name,
                    ty,
                    annotation,
                    binding,
                    line,
                });
                index += 3;
            }
            "void" if depth == 0 && at(index + 1) == "main" => {
                let close = index + 3 + usize::from(at(index + 3) == "void");
                if main.is_some()
                    || at(index + 2) != "("
                    || at(close) != ")"
                    || at(close + 1) != "{"
                {
                    return Err(error(line, "expected one void main() entry point"));
                }
                main = Some((index, close + 1));
            }
            "textureSize" => {
                if at(index + 1) != "("
                    || !lexer::identifier(at(index + 2))
                    || at(index + 3) != ","
                    || at(index + 4).parse::<i32>() != Ok(0)
                    || at(index + 5) != ")"
                {
                    return Err(error(
                        line,
                        "textureSize needs a named sampler and literal level 0",
                    ));
                }
                extent_queries.insert(at(index + 2));
            }
            "discard" | "gl_FragDepth" | "gl_FragData" | "gl_FrontFacing" | "gl_PointCoord"
            | "varying" | "attribute" => {
                return Err(error(line, "fragment input or operation is not supported"));
            }
            _ => {}
        }
        if index > start {
            removed[start..index].fill(true);
        } else {
            index += 1;
        }
    }
    let main = main.ok_or_else(|| error(1, "missing void main() entry point"))?;
    if depth != 0 {
        return Err(error(tokens.last().map_or(1, |t| t.line), "unclosed brace"));
    }
    let mut prefix = "_op_pen".to_string();
    while tokens.iter().any(|t| t.text.starts_with(&prefix)) {
        prefix.push('_');
    }
    let extent_header = if extent_queries.is_empty() {
        ""
    } else {
        texture::EXTENT_HEADER
    };
    let mut program = Program {
        sksl: format!("{extent_header}uniform float2 size;\nfloat4 {prefix}_pixel;\nfloat4 {prefix}_output;\n"),
        parameters: Vec::new(),
    };
    let sksl = &mut program.sksl;
    let mut setup = String::new();
    let mut has_time = false;
    let mut samplers = std::collections::BTreeMap::new();
    for (i, uniform) in uniforms.iter().enumerate() {
        let Uniform {
            name,
            ty,
            annotation: notes,
            binding,
            line,
        } = *uniform;
        let authored = authored_name(&prefix, name);
        let slot = format!("{prefix}_u{i}");
        let ty = sksl_type(ty);
        let kind = match binding {
            Binding::Resolution => {
                writeln!(sksl, "float2 {authored};").unwrap();
                writeln!(setup, "{authored} = size;").unwrap();
                continue;
            }
            Binding::Time => {
                if has_time {
                    return Err(error(line, "only one time uniform is supported"));
                }
                has_time = true;
                writeln!(sksl, "uniform float time;\nfloat {authored};").unwrap();
                writeln!(setup, "{authored} = time;").unwrap();
                continue;
            }
            Binding::Input(kind) => kind,
        };
        let slot = match kind {
            ParameterKind::Texture { .. } => {
                let helper = format!("{prefix}_sample{i}");
                writeln!(sksl, "uniform shader {slot};\nfloat4 {helper}(float2 uv) {{\n  return float4({slot}.eval(float2(uv.x, 1.0 - uv.y) * size));\n}}").unwrap();
                let extent = extent_queries
                    .contains(name)
                    .then(|| texture::extent_name(&slot));
                if let Some(extent) = &extent {
                    writeln!(sksl, "uniform float2 {extent};").unwrap();
                }
                samplers.insert(name, (helper, extent));
                slot
            }
            ParameterKind::Integer | ParameterKind::Boolean => {
                // The shared runtime binder deliberately accepts only float
                // slots. Convert once, retaining GLSL int and bool semantics.
                writeln!(sksl, "uniform float {slot};\n{ty} {authored};").unwrap();
                let convert = if kind == ParameterKind::Integer {
                    format!("int({slot})")
                } else {
                    format!("{slot} != 0.0")
                };
                writeln!(setup, "{authored} = {convert};").unwrap();
                slot
            }
            _ => {
                writeln!(sksl, "uniform {ty} {authored};").unwrap();
                authored
            }
        };
        program.parameters.push(Parameter {
            name: name.into(),
            slot,
            kind,
            label: annotation(notes, "label")
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            default: annotation(notes, "default")
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            range: range(notes),
        });
    }
    let mut i = 0;
    let mut last_line = 1;
    while let Some(token) = tokens.get(i) {
        for _ in last_line..token.line {
            sksl.push('\n');
        }
        last_line = token.line;
        if removed[i] || precision(token.text) {
            i += 1;
            continue;
        }
        if i == main.0 {
            write!(sksl, "void {prefix}_fragment() ").unwrap();
            i = main.1;
            continue;
        }
        match token.text {
            "gl_FragCoord" => write!(sksl, "{prefix}_pixel ").unwrap(),
            "gl_FragColor" => write!(sksl, "{prefix}_output ").unwrap(),
            "texture2D" if at(i + 1) == "(" && at(i + 3) == "," => {
                let (sample, _) = samplers.get(at(i + 2)).ok_or_else(|| {
                    error(token.line, "texture2D must use a named sampler uniform")
                })?;
                write!(sksl, "{sample}(").unwrap();
                i += 3;
            }
            "textureSize" => {
                let extent = samplers
                    .get(at(i + 2))
                    .and_then(|(_, extent)| extent.as_deref())
                    .ok_or_else(|| {
                        error(token.line, "textureSize must use a named sampler uniform")
                    })?;
                // The shared binder carries float slots. Restore GLSL's integer
                // result here, including use in integer expressions/swizzles.
                write!(sksl, "int2({extent}) ").unwrap();
                i += 5;
            }
            "size" | "time" | "resolution" | "zoom" => {
                write!(sksl, "{} ", authored_name(&prefix, token.text)).unwrap()
            }
            word => write!(sksl, "{} ", sksl_type(word)).unwrap(),
        }
        i += 1;
    }
    writeln!(sksl, "\nhalf4 main(float2 p) {{\n{setup}  {prefix}_pixel = float4(p.x, size.y - p.y, 0.5, 1.0);\n  {prefix}_output = float4(0.0);\n  {prefix}_fragment();\n  float a = clamp({prefix}_output.a, 0.0, 1.0);\n  return half4(clamp({prefix}_output.rgb, 0.0, 1.0) * a, a);\n}}").unwrap();
    Ok(program)
}

#[cfg(test)]
mod tests;
