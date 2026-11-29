//! Validate the selected artifact before giving it to the regular Pen
//! loader. Example content cannot expand the transport's GET allowlist.

use jian_ops_schema::{
    node::PenNode,
    style::{PenEffect, PenFill, PenShaderSource, ShaderUniformValue},
};
use serde_json::{json, Value};

use crate::{
    fills,
    pen_glsl::{catalog_fill, Program},
    PenNodeExt,
};

use super::{Tile, MAX_EXAMPLE_BYTES};

type Uniforms = std::collections::BTreeMap<String, ShaderUniformValue>;

pub(super) fn prepare(
    raw: &str,
    tile: &Tile,
    source: &PenShaderSource,
    program: &Program,
) -> Result<String, String> {
    if raw.len() > MAX_EXAMPLE_BYTES {
        return Err("The catalogue example exceeds 512 KiB.".into());
    }
    let examples: [Value; 5] = serde_json::from_str(raw)
        .map_err(|_| "The catalogue example does not contain five editable variants.")?;
    let mut root = examples
        .into_iter()
        .nth(tile.example_index)
        .ok_or("The catalogue example index is missing.")?;
    if root.get("type").and_then(Value::as_str) != Some("frame")
        || root.get("width").and_then(Value::as_f64) != Some(f64::from(tile.size[0]))
        || root.get("height").and_then(Value::as_f64) != Some(f64::from(tile.size[1]))
    {
        return Err("The example frame does not match the reviewed catalogue dimensions.".into());
    }
    let mut node_count = 0;
    let mut shader_count = 0;
    let mut pending = vec![&mut root];
    while let Some(node) = pending.pop() {
        let map = node
            .as_object_mut()
            .ok_or("The example contains an invalid layer.")?;
        node_count += 1;
        if node_count > 2_000
            || !matches!(
                map.get("type").and_then(Value::as_str),
                Some(
                    "frame"
                        | "group"
                        | "rectangle"
                        | "ellipse"
                        | "polygon"
                        | "path"
                        | "line"
                        | "text"
                        | "icon_font"
                )
            )
            || [
                "src",
                "url",
                "script",
                "generator",
                "interactions",
                "bindings",
                "effects",
            ]
            .iter()
            .any(|key| map.contains_key(*key))
        {
            return Err(
                "The example contains layers or dependencies this importer cannot preserve.".into(),
            );
        }
        // Static catalogue fragments omit document IDs. Give the regular
        // Pen loader unique temporary IDs; insertion remaps the entire tree.
        map.insert("id".into(), json!(format!("catalog-example-{node_count}")));
        if let Some(fill) = map.get_mut("fill") {
            visit_entries(fill, |paint| {
                match paint.get("type").and_then(Value::as_str) {
                    Some("shader") => {
                        let uniforms = checked_uniforms(paint, tile, program, false)?;
                        let shader = catalog_fill::make(source, program, uniforms);
                        let PenFill::Shader(mut shader) = shader else {
                            unreachable!()
                        };
                        if paint.get("enabled").and_then(Value::as_bool) == Some(false) {
                            shader.opacity = Some(0.0);
                        } else if let Some(opacity) = paint.get("opacity").and_then(Value::as_f64) {
                            shader.opacity = Some(opacity as f32);
                        }
                        if let Some(mode) = paint.get("blendMode") {
                            shader.blend_mode =
                                Some(serde_json::from_value(mode.clone()).map_err(|_| {
                                    "The example uses an unsupported Shader blend mode."
                                })?);
                        }
                        *paint = serde_json::to_value(PenFill::Shader(shader))
                            .map_err(|err| err.to_string())?;
                        shader_count += 1;
                    }
                    Some("image") => {
                        return Err(
                            "The example needs a bitmap outside the reviewed asset plan.".into(),
                        )
                    }
                    _ => {}
                }
                Ok(())
            })?;
        }
        if let Some(effect) = map.get_mut("effect") {
            visit_entries(effect, |effect| {
                match effect.get("type").and_then(Value::as_str) {
                    Some("shader") => {
                        checked_uniforms(effect, tile, program, true)?;
                        // The regular loader lifts the Pen effect wire fields.
                        effect["url"] = json!(source.url);
                        shader_count += 1;
                    }
                    Some("shadow" | "blur" | "background_blur") => {}
                    None if effect.is_null() => {}
                    _ => return Err("The example uses an unsupported effect.".into()),
                }
                Ok(())
            })?;
        }
        if let Some(stroke) = map.get_mut("stroke") {
            let paints = if stroke.get("fill").is_some() {
                &mut stroke["fill"]
            } else {
                stroke
            };
            visit_entries(paints, |paint| {
                if matches!(
                    paint.get("type").and_then(Value::as_str),
                    Some("shader" | "image")
                ) {
                    return Err("The example uses an unsupported Shader or image stroke.".into());
                }
                Ok(())
            })?;
        }
        if let Some(children) = map.get_mut("children") {
            pending.extend(
                children
                    .as_array_mut()
                    .ok_or("The example contains an invalid child list.")?,
            );
        }
    }
    if shader_count == 0 {
        return Err("The editable example has no matching Shader source reference.".into());
    }
    Ok(json!({"version": "2.0", "children": [root]}).to_string())
}

fn visit_entries(
    value: &mut Value,
    mut visit: impl FnMut(&mut Value) -> Result<(), String>,
) -> Result<(), String> {
    if let Some(entries) = value.as_array_mut() {
        entries.iter_mut().try_for_each(visit)
    } else {
        visit(value)
    }
}

fn checked_uniforms(
    paint: &Value,
    tile: &Tile,
    program: &Program,
    effect: bool,
) -> Result<Uniforms, String> {
    let url = tile.source_url();
    let path = url.strip_prefix("https://app.pen.dev/").unwrap();
    if !paint
        .get("url")
        .and_then(Value::as_str)
        .is_some_and(|reference| {
            reference == url || reference == path || reference.strip_prefix('/') == Some(path)
        })
    {
        return Err("The example references a Shader outside the reviewed asset plan.".into());
    }
    let uniforms = paint
        .get("uniforms")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|_| "The example contains unrecognized Shader uniform values.")?
        .unwrap_or_default();
    catalog_fill::validate_inputs(program, &uniforms, effect)?;
    Ok(uniforms)
}

pub(super) fn materialize_effects(root: &mut PenNode, source: &PenShaderSource) {
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if !fills::node_effects(node).is_empty() {
            for effect in fills::node_effects_mut(node).unwrap() {
                if let PenEffect::Shader(body) = effect {
                    if body
                        .pen_shader
                        .as_ref()
                        .is_some_and(|old| old.url == source.url)
                    {
                        body.pen_shader = Some(source.clone());
                    }
                }
            }
        }
        if node.children().is_some_and(|children| !children.is_empty()) {
            pending.extend(node.children_mut().unwrap());
        }
    }
}
