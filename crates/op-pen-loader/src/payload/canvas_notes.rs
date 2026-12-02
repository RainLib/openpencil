//! Convert pen.dev note and prompt entities after all authored IDs are known.

use op_editor_core::canvas_note::{node_value, DEFAULT_COLOR, LEGACY_PROMPT_COLOR};
use serde_json::Value;
use std::collections::HashSet;

pub(super) fn convert(root: &mut Value) {
    let mut taken = HashSet::new();
    let mut stack = vec![&*root];
    while let Some(value) = stack.pop() {
        match value {
            Value::Object(map) => {
                if let Some(id) = map.get("id").and_then(Value::as_str) {
                    taken.insert(id.to_owned());
                }
                stack.extend(map.values());
            }
            Value::Array(items) => stack.extend(items),
            _ => {}
        }
    }
    let mut stack = vec![root];
    while let Some(value) = stack.pop() {
        match value {
            Value::Object(map) => {
                if matches!(
                    map.get("type").and_then(Value::as_str),
                    Some("note" | "prompt")
                ) {
                    if let Some(id) = map.get("id").and_then(Value::as_str).map(str::to_owned) {
                        let mut body_id = format!("{id}-body");
                        let mut suffix = 2;
                        while !taken.insert(body_id.clone()) {
                            body_id = format!("{id}-body-{suffix}");
                            suffix += 1;
                        }
                        let content = map
                            .remove("content")
                            .unwrap_or_else(|| Value::String(String::new()));
                        let default_color =
                            if map.get("type").and_then(Value::as_str) == Some("prompt") {
                                LEGACY_PROMPT_COLOR
                            } else {
                                DEFAULT_COLOR
                            };
                        let color = map.remove("color");
                        let mut frame = node_value(
                            &id,
                            &body_id,
                            content,
                            color
                                .as_ref()
                                .and_then(Value::as_str)
                                .unwrap_or(default_color),
                        );
                        if let Some(Value::Array(children)) = map.remove("children") {
                            frame["children"]
                                .as_array_mut()
                                .expect("note text child")
                                .extend(children);
                        }
                        map.remove("model");
                        map.remove("type");
                        map.remove("role");
                        if color.is_some() {
                            map.remove("fill");
                        }
                        for (key, value) in frame.as_object().unwrap() {
                            map.entry(key.clone()).or_insert_with(|| value.clone());
                        }
                    }
                }
                stack.extend(map.values_mut());
            }
            Value::Array(items) => stack.extend(items),
            _ => {}
        }
    }
}
