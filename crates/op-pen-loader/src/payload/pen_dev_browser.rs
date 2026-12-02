//! Project a native Pen Browser as an authored OpenPencil Browser layer. The
//! projector is inert: it does not open, resolve, or rewrite the source URL.

use op_editor_core::browser_layer::{BrowserProperties, BrowserSource, BROWSER_LAYER_ROLE};
use serde_json::{json, Map, Value};

use super::compatibility::drop_json_value_iteratively;
use super::PenDevImportIssue;

pub(super) fn project(map: &mut Map<String, Value>) -> PenDevImportIssue {
    let mut unsupported = Vec::new();
    let mut raw = Map::new();
    for key in ["url", "deviceId", "zoom", "scrollX", "scrollY"] {
        let Some(value) = map.remove(key) else {
            continue;
        };
        let known = if matches!(key, "url" | "deviceId") {
            value.is_string()
        } else {
            value.is_number()
        };
        if known {
            raw.insert(key.into(), value);
        } else if !value.is_null() {
            unsupported.push(key);
            drop_json_value_iteratively(value);
        }
    }
    let mut props: BrowserProperties =
        serde_json::from_value(Value::Object(raw)).expect("checked Browser field types");
    if props
        .url
        .as_deref()
        .is_some_and(|url| !url.trim().is_empty() && BrowserSource::parse(url).is_none())
    {
        unsupported.push("url (kept, not loadable)");
    }
    if props
        .device_id
        .as_deref()
        .is_some_and(|id| id != "responsive")
        && props.device().is_none()
    {
        unsupported.push("deviceId (kept, uses Responsive)");
    }
    if props.zoom.is_some_and(|zoom| zoom != props.page_zoom()) {
        unsupported.push("zoom (kept, clamped for preview)");
    }
    if props.scroll_x.is_some_and(|x| x != 0.0) {
        unsupported.push("scrollX (kept, not applied)");
    }
    if props.scroll_y.is_some_and(|y| y != 0.0) {
        unsupported.push("scrollY (kept, not applied)");
    }
    // Numeric, uniform-variable and four numeric radii are native canonical
    // shapes. Mixed per-corner expressions cannot be rendered by Rectangle.
    if map
        .get("cornerRadius")
        .and_then(Value::as_array)
        .is_some_and(|radii| radii.len() != 4 || !radii.iter().all(Value::is_number))
    {
        if let Some(value) = map.remove("cornerRadius") {
            // Only the documented scalar/variable tuple is retained.
            if value.as_array().is_some_and(|items| {
                items.len() == 4
                    && items
                        .iter()
                        .all(|item| item.is_number() || item.is_string())
            }) {
                props.pen_corner_radius = Some(value.to_string());
            }
            drop_json_value_iteratively(value);
        }
        unsupported.push(if props.pen_corner_radius.is_some() {
            "cornerRadius (per-corner expressions kept, not rendered)"
        } else {
            "cornerRadius (invalid tuple)"
        });
    }
    map.insert("type".into(), json!("rectangle"));
    map.insert("role".into(), json!(BROWSER_LAYER_ROLE));
    map.insert("explain".into(), json!(props.to_explain()));
    map.entry("name").or_insert_with(|| json!("Browser"));
    map.entry("layout").or_insert_with(|| json!("none"));
    map.entry("fill").or_insert_with(|| json!("#E9EEF7"));
    PenDevImportIssue::BrowserProjection { unsupported }
}
