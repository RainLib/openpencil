//! Require a real, mode-appropriate edit before a copy can land.

use std::collections::BTreeMap;

use jian_ops_schema::node::PenNode;
use op_editor_core::chat::IterationMode;
use serde_json::{Map, Value};

use super::IterationError;

const APPEARANCE: &[&str] = &[
    "fill",
    "stroke",
    "effect",
    "effects",
    "opacity",
    "blendMode",
    "cornerRadius",
    "fontFamily",
    "fontSize",
    "fontWeight",
    "fontStyle",
    "letterSpacing",
    "lineHeight",
    "textDecoration",
    "textColor",
    "iconFontFamily",
    "iconFontName",
];
const ARRANGEMENT: &[&str] = &[
    "width",
    "height",
    "rotation",
    "layout",
    "gap",
    "padding",
    "justifyContent",
    "alignItems",
    "layoutPosition",
    "layoutAlign",
    "textAlign",
    "textAlignVertical",
];

struct Layer<'a> {
    fields: &'a Map<String, Value>,
    parent: Option<&'a str>,
    index: usize,
}

fn flatten<'a>(nodes: &'a Value, parent: Option<&'a str>, out: &mut BTreeMap<&'a str, Layer<'a>>) {
    for (index, node) in nodes.as_array().into_iter().flatten().enumerate() {
        let Some(fields) = node.as_object() else {
            continue;
        };
        let Some(id) = node.get("id").and_then(Value::as_str) else {
            continue;
        };
        out.insert(
            id,
            Layer {
                fields,
                parent,
                index,
            },
        );
        if let Some(children) = fields.get("children") {
            flatten(children, Some(id), out);
        }
    }
}

fn different(left: &Layer<'_>, right: &Layer<'_>, keys: &[&str]) -> bool {
    keys.iter()
        .any(|&key| left.fields.get(key) != right.fields.get(key))
}

fn other_authored_change(left: &Layer<'_>, right: &Layer<'_>) -> bool {
    let same = |a: &Map<String, Value>, b: &Map<String, Value>| {
        a.iter().all(|(key, value)| {
            matches!(key.as_str(), "id" | "name" | "children")
                || (left.parent.is_none() && matches!(key.as_str(), "x" | "y"))
                || b.get(key) == Some(value)
        })
    };
    !same(left.fields, right.fields) || !same(right.fields, left.fields)
}

fn layout_only(left: &Layer<'_>, right: &Layer<'_>) -> bool {
    let same = |a: &Map<String, Value>, b: &Map<String, Value>| {
        a.iter().all(|(key, value)| {
            matches!(key.as_str(), "x" | "y" | "name" | "children")
                || ARRANGEMENT.contains(&key.as_str())
                || b.get(key) == Some(value)
        })
    };
    same(left.fields, right.fields) && same(right.fields, left.fields)
}

fn neutral_group(layer: &Layer<'_>) -> bool {
    matches!(
        layer.fields.get("type").and_then(Value::as_str),
        Some("frame" | "group")
    ) && layer.fields.keys().all(|key| {
        matches!(
            key.as_str(),
            "id" | "type" | "x" | "y" | "name" | "children"
        ) || ARRANGEMENT.contains(&key.as_str())
    })
}

pub(super) fn validate_mode(
    before: &[PenNode],
    after: &[PenNode],
    mode: IterationMode,
) -> Result<(), IterationError> {
    let old = serde_json::to_value(before).map_err(|_| IterationError::BadContext)?;
    let new = serde_json::to_value(after).map_err(|_| IterationError::BadContext)?;
    let (mut before, mut after) = (BTreeMap::new(), BTreeMap::new());
    flatten(&old, None, &mut before);
    flatten(&new, None, &mut after);
    let mut rearranged = false;
    let mut restyled = false;
    let mut layout_preserved = after
        .iter()
        .all(|(id, layer)| before.contains_key(id) || neutral_group(layer));
    let layers_changed = before.keys().ne(after.keys());
    let mut authored_change = layers_changed;
    for (id, left) in before {
        let Some(right) = after.get(id) else {
            layout_preserved &= neutral_group(&left);
            continue;
        };
        let moved = left.parent != right.parent
            || left.index != right.index
            || different(&left, right, ARRANGEMENT)
            || (left.parent.is_some() && different(&left, right, &["x", "y"]));
        rearranged |= moved;
        restyled |= different(&left, right, APPEARANCE);
        layout_preserved &= layout_only(&left, right);
        authored_change |= moved || other_authored_change(&left, right);
    }
    if !authored_change {
        return Err(IterationError::NoChanges);
    }
    match mode {
        IterationMode::Layout if (rearranged || layers_changed) && layout_preserved => Ok(()),
        IterationMode::Style if restyled => Ok(()),
        IterationMode::Creative => Ok(()),
        _ => Err(IterationError::WrongMode(mode)),
    }
}
