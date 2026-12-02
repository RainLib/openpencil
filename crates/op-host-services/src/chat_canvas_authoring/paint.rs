use serde_json::{json, Value};

fn valid_color(value: &Value) -> bool {
    value
        .as_str()
        .and_then(|s| s.strip_prefix('#'))
        .is_some_and(|hex| {
            matches!(hex.len(), 3 | 6 | 8) && hex.bytes().all(|c| c.is_ascii_hexdigit())
        })
}

pub(super) fn drawing_fill(value: Value) -> Option<Value> {
    if valid_color(&value) {
        return Some(json!({"type":"solid", "color":value}));
    }
    let fill = value.as_object()?;
    let fields: &[&str] = match fill.get("type")?.as_str()? {
        "linear_gradient" => &["type", "angle", "stops"],
        "radial_gradient" => &["type", "cx", "cy", "radius", "stops"],
        _ => return None,
    };
    if fill.keys().any(|key| !fields.contains(&key.as_str())) {
        return None;
    }
    for (key, min, max) in [
        ("angle", -360.0, 360.0),
        ("cx", 0.0, 1.0),
        ("cy", 0.0, 1.0),
        ("radius", 0.0001, 4.0),
    ] {
        if fill
            .get(key)
            .is_some_and(|v| !v.as_f64().is_some_and(|n| (min..=max).contains(&n)))
        {
            return None;
        }
    }
    let stops = fill.get("stops")?.as_array()?;
    if !(2..=16).contains(&stops.len()) {
        return None;
    }
    let mut previous = 0.0;
    for stop in stops {
        let stop = stop.as_object()?;
        let offset = stop.get("offset")?.as_f64()?;
        if stop.len() != 2
            || !(previous..=1.0).contains(&offset)
            || !valid_color(stop.get("color")?)
        {
            return None;
        }
        previous = offset;
    }
    Some(value)
}
