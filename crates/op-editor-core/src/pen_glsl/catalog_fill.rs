//! A portable Pen-derived fill without a schema fork. The native fill's
//! SkSL remains executable, and two comments retain source provenance and
//! the exact editable GLSL offline. Effects already have PenShaderSource.

use std::collections::BTreeMap;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use jian_ops_schema::style::{
    PenFill, PenShaderSource, ShaderFillBody, ShaderTexture, ShaderUniformValue,
};

use super::{ParameterKind, Program, MAX_SOURCE_BYTES};

const HEADER: &str = "// openpencil:pen-catalog-fill-v1 ";
const ORIGINAL: &str = "\n// openpencil:pen-catalog-glsl-base64 ";

pub(crate) fn make(
    source: &PenShaderSource,
    program: &Program,
    uniforms: BTreeMap<String, ShaderUniformValue>,
) -> PenFill {
    let glsl = STANDARD.encode(source.glsl.as_deref().unwrap_or_default());
    let sksl = format!("{HEADER}{}\n{}{ORIGINAL}{glsl}\n", source.url, program.sksl);
    PenFill::Shader(ShaderFillBody {
        preset: None,
        sksl: Some(sksl),
        uniforms: Some(uniforms),
        explain: None,
        opacity: None,
        blend_mode: None,
    })
}

/// Stable project-relative source label, not a path to read or download.
pub fn reference(body: &ShaderFillBody) -> Option<&str> {
    let (name, _) = body
        .sksl
        .as_deref()?
        .strip_prefix(HEADER)?
        .split_once('\n')?;
    let stem = name.strip_prefix("shaders/")?.strip_suffix(".glsl")?;
    (!stem.is_empty()
        && stem.len() <= 96
        && stem
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-'))
    .then_some(name)
}

/// Return the authored original, and the compiled-source text with its
/// archival comments omitted. Never fetch a reference while rendering.
pub fn embedded_source(body: &ShaderFillBody) -> Option<(PenShaderSource, &str)> {
    let reference = reference(body)?;
    let (_, sksl) = body.sksl.as_deref()?.split_once('\n')?;
    let (sksl, encoded) = sksl.rsplit_once(ORIGINAL)?;
    let encoded = encoded.trim_end();
    if encoded.len() > MAX_SOURCE_BYTES.div_ceil(3) * 4 {
        return None;
    }
    let bytes = STANDARD.decode(encoded).ok()?;
    if bytes.len() > MAX_SOURCE_BYTES {
        return None;
    }
    Some((
        PenShaderSource {
            url: reference.into(),
            glsl: Some(String::from_utf8(bytes).ok()?),
        },
        sksl,
    ))
}

/// Catalogue authors append front-most paints to the authored list. Keep
/// old canonical paints in their previous order and keep true array
/// indices for variable bindings and Inspector edits.
pub fn stack_order<'a, T>(
    items: &'a [T],
    is_catalog: impl Fn(&T) -> bool + Copy + 'a,
) -> impl Iterator<Item = (usize, &'a T)> + 'a {
    items
        .iter()
        .enumerate()
        .rev()
        .filter(move |(_, item)| is_catalog(item))
        .chain(
            items
                .iter()
                .enumerate()
                .filter(move |(_, item)| !is_catalog(item)),
        )
}

pub fn is_catalog(fill: &PenFill) -> bool {
    matches!(fill, PenFill::Shader(body) if reference(body).is_some())
}

pub(crate) fn validate_inputs(
    program: &Program,
    uniforms: &BTreeMap<String, ShaderUniformValue>,
    effect: bool,
) -> Result<(), String> {
    use ShaderUniformValue as Value;
    for parameter in &program.parameters {
        let ParameterKind::Texture { backdrop } = parameter.kind else {
            continue;
        };
        let supplied = uniforms.get(&parameter.name);
        let supported = match supplied {
            None => backdrop,
            Some(Value::Texture(ShaderTexture::Backdrop)) => true,
            Some(Value::Texture(ShaderTexture::PreviousFill)) => !effect,
            Some(Value::Texture(ShaderTexture::Object)) => effect,
            Some(Value::Color(value)) => {
                value == "pencil:background" || (value == "pencil:object" && effect)
            }
            _ => false,
        };
        if !supported {
            return Err(format!(
                "The Shader input {} needs an unavailable texture.",
                parameter.name
            ));
        }
    }
    Ok(())
}
