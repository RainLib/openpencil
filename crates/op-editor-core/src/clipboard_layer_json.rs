//! A static, single-layer view of canonical node JSON. This is a text
//! clipboard receipt, not a document or the editable in-app clipboard.

use crate::{walkers::find_node, EditorState, NodeId};
use serde_json::{Map, Value};

impl EditorState {
    /// Read only the current active-page selection. Preserve its authored
    /// coordinates rather than rebasing, resolving references, or inspecting
    /// another page. The Layers menu supplies its own activation gate.
    pub fn selected_layer_json(&self, id: &NodeId) -> Option<String> {
        if self.selection_count() != 1 || !self.is_selected(id) {
            return None;
        }
        let node = find_node(self.active_children(), id)?;
        let canonical = serde_json::to_value(node).ok()?;
        serde_json::to_string_pretty(&layer(canonical)?).ok()
    }
}

// Positive lists at each level are intentional. New runtime fields in the
// canonical schema must not enter a system text clipboard by default.
const FIELDS: &[&str] = &[
    "type",
    "id",
    "name",
    "x",
    "y",
    "x2",
    "y2",
    "width",
    "height",
    "minWidth",
    "maxWidth",
    "minHeight",
    "maxHeight",
    "rotation",
    "visible",
    "locked",
    "flipX",
    "flipY",
    "cornerRadius",
    "blendMode",
    "layout",
    "gap",
    "padding",
    "justifyContent",
    "alignItems",
    "clipContent",
    "polygonCount",
    "d",
    "closed",
    "fillRule",
    "startAngle",
    "sweepAngle",
    "innerRadius",
    "fontFamily",
    "fontSize",
    "fontWeight",
    "fontStyle",
    "letterSpacing",
    "lineHeight",
    "textAlign",
    "textAlignVertical",
    "textGrowth",
    "underline",
    "strikethrough",
];

const TEXT_RUN_FIELDS: &[&str] = &[
    "text",
    "fontFamily",
    "fontSize",
    "fontWeight",
    "fontStyle",
    "fill",
    "underline",
    "strikethrough",
];

fn layer(value: Value) -> Option<Value> {
    let Value::Object(object) = value else {
        return None;
    };
    if !object.get("type").is_some_and(Value::is_string)
        || !object.get("id").is_some_and(Value::is_string)
    {
        return None;
    }
    Some(Value::Object(
        object
            .into_iter()
            .filter_map(|(key, value)| {
                let value = match key.as_str() {
                    "children" => project_array(value, child_layer),
                    // Canonical opacity and enabled also accept expressions.
                    "opacity" => value.is_number().then_some(value),
                    "enabled" => value.is_boolean().then_some(value),
                    "content" => match value {
                        Value::Array(_) => project_array(value, |run| fields(run, TEXT_RUN_FIELDS)),
                        Value::String(_) => scalar(value),
                        _ => None,
                    },
                    "fill" => project_array(value, paint),
                    "stroke" => stroke(value),
                    "effects" => project_array(value, effect),
                    "anchors" => project_array(value, anchor),
                    key if FIELDS.contains(&key) => scalar_or_list(value),
                    _ => None,
                };
                value.map(|value| (key, value))
            })
            .collect(),
    ))
}

fn child_layer(value: Value) -> Option<Value> {
    // A hidden root may be copied by explicitly choosing its Layers row.
    // Do not include a hidden descendant just because its parent was chosen.
    (value.get("visible").and_then(Value::as_bool) != Some(false)).then_some(())?;
    layer(value)
}

fn paint(value: Value) -> Option<Value> {
    let Value::Object(mut object) = value else {
        return None;
    };
    let fields_for_paint: &[&str] = match object.get("type")?.as_str()? {
        "solid" => &["type", "color", "opacity", "blendMode"],
        "linear_gradient" => &["type", "angle", "opacity", "blendMode"],
        "radial_gradient" => &["type", "cx", "cy", "radius", "opacity", "blendMode"],
        "mesh_gradient" => &["type", "rows", "cols", "opacity", "blendMode"],
        // Do not copy media sources, shader programs, uniforms, or textures.
        _ => return None,
    };
    let stops = object.remove("stops");
    let mut out = scalar_fields(object, fields_for_paint);
    if let Some(stops) =
        stops.and_then(|v| project_array(v, |s| fields(s, &["offset", "color", "row", "col"])))
    {
        out.insert("stops".into(), stops);
    }
    Some(Value::Object(out))
}

fn stroke(value: Value) -> Option<Value> {
    let Value::Object(mut object) = value else {
        return None;
    };
    let fill = object.remove("fill").and_then(|v| project_array(v, paint));
    let thickness = object.remove("thickness").and_then(|v| {
        if v.is_object() {
            fields(v, &["top", "right", "bottom", "left"])
        } else {
            scalar_or_list(v)
        }
    });
    let mut out = scalar_fields(
        object,
        &["align", "join", "cap", "dashPattern", "dashOffset"],
    );
    out.insert("thickness".into(), thickness?);
    if let Some(fill) = fill {
        out.insert("fill".into(), fill);
    }
    Some(Value::Object(out))
}

fn effect(value: Value) -> Option<Value> {
    let keys: &[&str] = match value.get("type")?.as_str()? {
        "blur" | "background_blur" => &["type", "radius", "visible"],
        "shadow" => &[
            "type", "inner", "visible", "offsetX", "offsetY", "blur", "spread", "color",
        ],
        _ => return None,
    };
    fields(value, keys)
}

fn anchor(value: Value) -> Option<Value> {
    let Value::Object(mut object) = value else {
        return None;
    };
    let handles = ["handleIn", "handleOut"]
        .map(|key| (key, object.remove(key).and_then(|v| fields(v, &["x", "y"]))));
    let mut out = scalar_fields(object, &["x", "y", "pointType"]);
    for (key, handle) in handles {
        if let Some(handle) = handle {
            out.insert(key.into(), handle);
        }
    }
    Some(Value::Object(out))
}

fn fields(value: Value, allowed: &[&str]) -> Option<Value> {
    let Value::Object(object) = value else {
        return None;
    };
    Some(Value::Object(scalar_fields(object, allowed)))
}

fn scalar_fields(object: Map<String, Value>, allowed: &[&str]) -> Map<String, Value> {
    object
        .into_iter()
        .filter_map(|(key, value)| {
            if !allowed.contains(&key.as_str()) {
                return None;
            }
            scalar_or_list(value).map(|v| (key, v))
        })
        .collect()
}

fn project_array(value: Value, project: impl Fn(Value) -> Option<Value>) -> Option<Value> {
    let Value::Array(items) = value else {
        return None;
    };
    Some(Value::Array(
        items.into_iter().filter_map(project).collect(),
    ))
}

fn scalar_or_list(value: Value) -> Option<Value> {
    match value {
        Value::Array(_) => project_array(value, scalar),
        _ => scalar(value),
    }
}

fn scalar(value: Value) -> Option<Value> {
    match value {
        Value::String(text) => Some(Value::String(redact_url_tokens(&text))),
        Value::Bool(_) | Value::Number(_) => Some(value),
        _ => None,
    }
}

/// URL-bearing fields are already omitted. Also remove whole URL-like
/// tokens embedded in display strings, since user-info, paths, queries
/// and fragments can each contain credentials.
fn redact_url_tokens(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for part in text.split_inclusive(char::is_whitespace) {
        let token = part.trim_end_matches(char::is_whitespace);
        let lower = token.to_ascii_lowercase();
        if lower.contains("//")
            || lower.contains("\\\\")
            || [
                "http:", "https:", "ftp:", "wss:", "ws:", "data:", "file:", "blob:", "mailto:",
                "www.",
            ]
            .iter()
            .any(|marker| lower.contains(marker))
        {
            result.push_str("[URL omitted]");
            result.push_str(&part[token.len()..]);
        } else {
            result.push_str(part);
        }
    }
    result
}

#[cfg(test)]
#[path = "clipboard_layer_json_tests.rs"]
mod tests;
