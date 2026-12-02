//! pen.dev 2.21 documents load through the canonical loader (issues #270,
//! #272).

use super::*;
use crate::payload::{load_canonical, normalize_legacy_value};
use jian_ops_schema::node::PenNode;
use op_editor_core::PenNodeExt;

fn names(nodes: &[PenNode]) -> Vec<&str> {
    nodes
        .iter()
        .map(|node| node.base().name.as_deref().unwrap_or(""))
        .collect()
}

const PEN_DEV_DOC: &str = include_str!("../../fixtures/pen-dev-2.21-flat.pen");

#[test]
fn pen_shader_effect_does_not_disappear_from_the_ordered_document() {
    let source = r##"{
        "version":"2.26",
        "children":[{"type":"rectangle","id":"layer","effect":[
            {"type":"shadow","shadowType":"outer"},
            {"type":"shader","enabled":false,"url":"./图形/ascii-echo.glsl",
              "uniforms":{"on":true,"u_rows":68.08,"u_backdrop":"pencil:object",
                "shade":"#abcdef","variable":"$ink","point":[0.5,0.2]}},
            {"type":"background_blur","radius":4},
            {"type":"shader","url":""}
        ]}]}"##;
    let doc = load_canonical(source).unwrap().value;
    let node = serde_json::to_value(&doc.children[0]).unwrap();
    let effects = node["effects"].as_array().unwrap();
    assert_eq!(
        effects
            .iter()
            .map(|v| v["type"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["shadow", "shader", "background_blur", "shader"]
    );
    assert_eq!(effects[1]["visible"], false);
    assert_eq!(
        effects[1]["penShader"],
        json!({"url":"./图形/ascii-echo.glsl"})
    );
    assert_eq!(
        effects[1]["uniforms"],
        json!({"on":true,"u_rows":68.08_f32,"u_backdrop":"pencil:object",
        "shade":"#abcdef","variable":"$ink","point":[0.5,0.2_f32]})
    );
    assert_eq!(effects[3]["penShader"], json!({"url":""}));
    let roundtrip = load_canonical(&serde_json::to_string(&doc).unwrap())
        .unwrap()
        .value;
    assert_eq!(
        serde_json::to_value(&roundtrip.children[0]).unwrap()["effects"],
        node["effects"]
    );
}

#[test]
fn only_native_pen_dev_versions_are_detected() {
    assert!(is_pen_dev_document(&json!({"version": "2.21"})));
    assert!(is_pen_dev_document(&json!({"version": "2.8"})));
    assert!(!is_pen_dev_document(&json!({"version": "1.0.0"})));
    assert!(!is_pen_dev_document(
        &json!({"version": "2.21", "formatVersion": "1.0"})
    ));
}

#[test]
fn pen_dev_document_loads_with_op_paint_order() {
    let canonical =
        crate::load_canonical_with_compatibility(PEN_DEV_DOC).expect("pen.dev 2.21 document loads");
    assert!(canonical.compatibility.pen_dev_diagnostics.is_empty());
    let doc = canonical.loaded.value;
    assert!(
        doc.pages.is_none(),
        "legacy documents still use the flat root"
    );
    // Boards: last-on-top → first-on-top.
    assert_eq!(names(&doc.children), ["Screen", "Board A"]);
    let screen = &doc.children[0];
    // Overlays stay topmost; flow children keep their flow order.
    assert_eq!(
        names(screen.children().expect("screen children")),
        ["topNav", "body", "actionSheet", "mask", "label", "memo"]
    );
    let value = serde_json::to_value(screen).expect("serialize");
    assert_eq!(value["height"], "fit_content");
    assert_eq!(value["clipContent"], true);
    // Variable links survive the load (issue #270).
    assert_eq!(value["cornerRadius"], "$radius-md");
    assert_eq!(value["fill"][0]["color"], "$surface-background");
    let child = |name: &str| {
        value["children"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == name)
            .cloned()
            .unwrap()
    };
    assert!(child("mask")["constraints"].is_object());
    assert_eq!(child("actionSheet")["fill"][0]["mode"], "fit");
    let body = child("body");
    assert_eq!(body["stroke"]["thickness"], 2.0);
    assert_eq!(body["stroke"]["align"], "inside");
    assert_eq!(body["effects"][0]["offsetY"], 4.0);
    let label = child("label");
    assert_eq!(label["type"], "text");
    assert_eq!(label["fontSize"], "$font-body");
    assert_eq!(label["content"], "");
    let note = child("memo");
    assert_eq!(note["type"], "frame");
    assert_eq!(note["role"], "canvas_note");
    assert_eq!(note["children"][0]["content"], "Check copy");
}

#[test]
fn pen_dev_shadow_blend_modes_round_trip_without_changing_siblings() {
    let raw_modes = [
        ("normal", "normal"),
        ("darken", "darken"),
        ("multiply", "multiply"),
        ("linearBurn", "linear_burn"),
        ("colorBurn", "color_burn"),
        ("light", "lighten"),
        ("screen", "screen"),
        ("linearDodge", "linear_dodge"),
        ("colorDodge", "color_dodge"),
        ("overlay", "overlay"),
        ("softLight", "soft_light"),
        ("hardLight", "hard_light"),
        ("difference", "difference"),
        ("exclusion", "exclusion"),
        ("hue", "hue"),
        ("saturation", "saturation"),
        ("color", "color"),
        ("luminosity", "luminosity"),
    ];
    let effects: Vec<_> = raw_modes
        .iter()
        .enumerate()
        .map(|(i, (mode, _))| {
            json!({
                "type":"shadow", "shadowType": if i % 2 == 0 { "inner" } else { "outer" },
                "offset":{"x":6,"y":13}, "blur":8, "color":"#E23F74A6", "blendMode":mode,
            })
        })
        .chain([
            json!({"type":"blur","radius":4}),
            json!({"type":"shadow","blendMode":"unrecognized"}),
        ])
        .collect();
    let raw = json!({"version":"2.21","children":[{
        "id":"r","type":"rectangle","width":232,"height":200,"fill":"#CCCCCC","effect":effects,
    }]})
    .to_string();
    let loaded = load_canonical(&raw).expect("Pen shadow modes").value;
    let saved = serde_json::to_string(&loaded).unwrap();
    let wire: Value = serde_json::from_str(&saved).unwrap();
    let effects = wire["children"][0]["effects"].as_array().unwrap();
    assert_eq!(effects.len(), raw_modes.len() + 2);
    for (i, (_, mode)) in raw_modes.into_iter().enumerate() {
        assert_eq!(effects[i]["blendMode"], mode);
        assert_eq!(effects[i]["inner"], i % 2 == 0);
        assert_eq!(effects[i]["offsetY"], 13.0);
        assert_eq!(effects[i]["color"], "#E23F74A6");
    }
    assert_eq!(effects[18]["type"], "blur");
    assert!(effects[19].get("blendMode").is_none());
    assert_eq!(
        load_canonical(&saved)
            .expect("reopened canonical .op")
            .value,
        loaded
    );
}

#[test]
fn pen_dev_linear_gradient_rotation_maps_to_op_angle() {
    let mut fill = json!([{ "type": "gradient", "gradientType": "linear", "rotation": 90 }]);
    assert!(convert_paints(&mut fill));
    assert_eq!(fill[0]["rotation"], 270.0);
    assert_eq!(
        fill[0]["boxGeometry"],
        json!({"center": [0.5, 0.5], "length": 1.0})
    );
}

struct LinearPose {
    rotation: f64,
    center: [Option<f64>; 2],
    length: f64,
    endpoints: [[f64; 2]; 2],
}

// R135's live Copy values from the baseline, start, near-edge end and
// free-end gestures. None is an absent JSON component, not an explicit zero.
const R135_POSES: [LinearPose; 4] = [
    LinearPose {
        rotation: -90.0,
        center: [None, Some(0.0)],
        length: 1.0,
        endpoints: [[0.0, 0.0], [68.0, 0.0]],
    },
    LinearPose {
        rotation: -118.61045966596521,
        center: [Some(0.375), Some(-0.3409090909090909)],
        length: 1.4238595552433715,
        endpoints: [[-17.0, -15.0], [68.0, 0.0]],
    },
    LinearPose {
        rotation: -128.33334010909863,
        center: [Some(0.6323529411764706), None],
        length: 1.6122905969018524,
        endpoints: [[0.0, 0.0], [86.0, 22.0]],
    },
    LinearPose {
        rotation: -138.09097000354052,
        center: [Some(0.6323529411764706), Some(0.7045454545454546)],
        length: 1.8934144181717791,
        endpoints: [[0.0, 0.0], [86.0, 31.0]],
    },
];

fn pen_pose(pose: &LinearPose) -> Value {
    let center: Map<String, Value> = ["x", "y"]
        .into_iter()
        .zip(pose.center)
        .filter_map(|(key, value)| value.map(|value| (key.to_owned(), json!(value))))
        .collect();
    json!({
        "type": "gradient", "gradientType": "linear", "enabled": true,
        "rotation": pose.rotation, "center": center, "size": {"height": pose.length},
        "colors": [{"color": "#08bb68", "position": 0}, {"color": "#d92bfc", "position": 1}],
    })
}

fn pen_path(fill: Value) -> Value {
    json!({
        "type": "path", "id": "path", "x": 22, "y": 98, "width": 68, "height": 22,
        "geometry": "M0 0H68V22H0Z", "fill": fill,
    })
}

fn pen_page(path: Value) -> Value {
    json!({"version": "2.26", "children": [{"type": "page", "id": "page", "children": [path]}]})
}

fn first_fill(value: &Value) -> &Value {
    &value["pages"][0]["children"][0]["fill"][0]
}

fn normalized_pen_paint(paint: Value) -> Value {
    let mut source = pen_page(pen_path(paint));
    let mut diagnostics = Vec::new();
    assert!(normalize_legacy_value(&mut source, &mut diagnostics));
    assert!(diagnostics.is_empty());
    first_fill(&source).clone()
}

fn assert_pose(fill: &Value, pose: &LinearPose) {
    assert_eq!(fill["type"], "linear_gradient");
    assert!(fill.get("rotation").is_none());
    let angle = fill["angle"].as_f64().expect("canonical f64 angle");
    let box_geometry = &fill["boxGeometry"];
    let center: [f64; 2] =
        std::array::from_fn(|axis| box_geometry["center"][axis].as_f64().expect("box center"));
    let length = box_geometry["length"].as_f64().expect("box length");
    // Allow JSON decimal parser roundoff, well below an f32 truncation.
    assert!((angle + pose.rotation).abs() < 1e-12);
    for (actual, expected) in center.into_iter().zip(pose.center) {
        assert!((actual - expected.unwrap_or(0.5)).abs() < 1e-14);
    }
    assert!((length - pose.length).abs() < 1e-14);

    // Convert the normalized line back to the 68 × 22 witness's local
    // coordinates. Do not treat the screen-pixel line as its projection.
    let angle = angle.to_radians();
    let direction = [angle.sin(), -angle.cos()];
    for (sign, expected) in [-1.0, 1.0].into_iter().zip(pose.endpoints) {
        for (axis, extent) in [68.0, 22.0].into_iter().enumerate() {
            let actual = (center[axis] + sign * length * direction[axis] * 0.5) * extent;
            assert!(
                (actual - expected[axis]).abs() < 1e-10,
                "{fill}: {actual} != {expected:?}"
            );
        }
    }
}

#[test]
fn pen_dev_linear_geometry_matches_r135_endpoint_copies_in_raw_normalization() {
    for pose in &R135_POSES {
        let paint = normalized_pen_paint(pen_pose(pose));
        assert_pose(&paint, pose);
        assert_eq!(paint["angle"].as_f64(), Some(-pose.rotation));
        assert_eq!(
            paint["boxGeometry"],
            json!({"center": pose.center.map(|v| v.unwrap_or(0.5)), "length": pose.length}),
        );
        assert_eq!(
            paint["stops"],
            json!([
                {"color": "#08bb68", "offset": 0.0}, {"color": "#d92bfc", "offset": 1.0},
            ])
        );
    }
}

#[test]
fn pen_dev_linear_stroke_uses_the_same_raw_paint_conversion() {
    let pose = &R135_POSES[1];
    let mut path = pen_path(json!("#808080"));
    path["stroke"] = pen_pose(pose);
    path["strokeWidth"] = json!(2);
    let mut source = pen_page(path);
    assert!(normalize_legacy_value(&mut source, &mut Vec::new()));
    let stroke = &source["pages"][0]["children"][0]["stroke"];
    assert_eq!(stroke["thickness"], 2);
    assert_pose(&stroke["fill"][0], pose);
}

#[test]
fn pen_dev_flat_dash_and_butt_cap_keep_editable_stroke_fields() {
    for (dash, effective) in [
        (json!([12, 10]), json!([12.0, 10.0])),
        (json!([0, 8, 6]), json!([0.0, 8.0, 6.0])),
        (json!([0, 0]), Value::Null),
        (json!([12, -1]), Value::Null),
        (json!(["12", 10]), Value::Null),
    ] {
        let mut path = pen_path(json!("none"));
        path["stroke"] = json!("#f24919");
        path["strokeWidth"] = json!(8);
        path["strokeLinecap"] = json!("butt");
        path["strokeLinejoin"] = json!("bevel");
        path["strokeAlignment"] = json!("center");
        path["strokeDash"] = dash;
        let doc = load_canonical(&pen_page(path).to_string()).unwrap().value;
        let value = serde_json::to_value(&doc).unwrap();
        let actual = &value["pages"][0]["children"][0]["stroke"];
        assert_eq!(actual["thickness"].as_f64(), Some(8.0));
        assert_eq!(actual["cap"], "none");
        assert_eq!(actual["join"], "bevel");
        assert_eq!(actual["align"], "center");
        assert_eq!(actual["dashPattern"], effective);
        assert!(actual["dashOffset"].is_null());
    }
}

#[test]
fn pen_dev_linear_defaults_ignore_width_and_preserve_small_literal_angles() {
    // No gradientType, no center or height. Width is ignored even if bound.
    let paint = normalized_pen_paint(json!({"type": "gradient", "size": {"width": "$ignored"}}));
    assert_eq!(paint["angle"], 0.0);
    assert_eq!(
        paint["boxGeometry"],
        json!({"center": [0.5, 0.5], "length": 1.0})
    );

    // Adding 360 before taking the modulus loses this valid f64 angle.
    let tiny = normalized_pen_paint(json!({"type": "gradient", "rotation": -1e-14_f64}));
    assert_eq!(tiny["angle"].as_f64(), Some(1e-14));
}

#[test]
fn pen_dev_linear_geometry_survives_typed_op_save_and_reopen() {
    for pose in &R135_POSES {
        let source = pen_page(pen_path(pen_pose(pose))).to_string();
        let doc = load_canonical(&source).expect("import Pen path").value;
        assert_pose(first_fill(&serde_json::to_value(&doc).unwrap()), pose);

        let mut saved = Vec::new();
        jian_ops_schema::image_table::write_document_with_extension(
            &mut saved,
            &doc,
            &jian_ops_schema::image_thumbs::capture_snapshot(),
            "editorMeta",
            &crate::EditorMeta::default(),
        )
        .expect("typed .op save");
        let saved = std::str::from_utf8(&saved).unwrap();
        let wire: Value = serde_json::from_str(saved).unwrap();
        assert!(!is_pen_dev_document(&wire));
        assert_pose(first_fill(&wire), pose);
        let reopened = crate::load_canonical_with_compatibility(saved).expect("reopen .op");
        assert!(!reopened.compatibility.needs_schema_upgrade());
        assert_pose(
            first_fill(&serde_json::to_value(reopened.loaded.value).unwrap()),
            pose,
        );
    }
}

#[test]
fn native_and_unrecognized_legacy_gradients_remain_angle_only() {
    let paint = json!({"type": "linear_gradient", "angle": 90.0, "stops": []});
    let native = json!({"version": "1.0.0", "children": [{
        "type": "path", "id": "path", "d": "M0 0H68V22H0Z", "fill": [paint.clone()]
    }]});
    let loaded = crate::load_canonical_with_compatibility(&native.to_string()).unwrap();
    assert!(!loaded.compatibility.needs_schema_upgrade());
    let value = serde_json::to_value(loaded.loaded.value).unwrap();
    let fill = &value["children"][0]["fill"][0];
    assert_eq!(fill, &paint);

    let mut unrecognized =
        json!({"version": "1.0.0", "children": [pen_path(pen_pose(&R135_POSES[0]))]});
    assert!(normalize_legacy_value(&mut unrecognized, &mut Vec::new()));
    let fill = &unrecognized["children"][0]["fill"][0];
    assert_eq!(
        fill["angle"], -90.0,
        "only detected Pen files negate rotation"
    );
    assert!(fill.get("boxGeometry").is_none());
}

#[test]
fn pen_dev_non_linear_and_incompatible_geometry_do_not_get_a_box_projection() {
    for (kind, tag) in [
        ("radial", "radial_gradient"),
        ("angular", "linear_gradient"),
    ] {
        let source = json!({
            "type": "gradient", "gradientType": kind, "rotation": 90,
            "center": {"x": 0.375, "y": -0.25}, "size": {"height": 1.4},
        });
        let paint = normalized_pen_paint(source);
        assert_eq!(paint["type"], tag);
        assert!(paint.get("boxGeometry").is_none());
        if kind == "angular" {
            assert_eq!(paint["angle"], 270.0, "keep the legacy fallback");
        } else {
            assert!(paint.get("angle").is_none());
        }
    }
    // A present but unsupported number is not a missing field. Retain
    // the pre-existing angle-only fallback rather than baking a binding.
    for (source, fallback_angle) in [
        (json!({"type": "gradient", "rotation": "$turn"}), 0.0),
        (
            json!({"type": "gradient", "rotation": -90, "size": {"height": "$span"}}),
            90.0,
        ),
        (
            json!({"type": "gradient", "rotation": -90, "center": {"x": null}}),
            90.0,
        ),
    ] {
        let paint = normalized_pen_paint(source);
        assert_eq!(paint["type"], "linear_gradient");
        assert_eq!(paint["angle"], fallback_angle);
        assert!(paint.get("boxGeometry").is_none());
    }
}

#[test]
fn pen_dev_literal_linear_geometry_coexists_with_reversible_stop_color_resolution() {
    let pose = &R135_POSES[1];
    let mut paint = pen_pose(pose);
    paint["colors"][0]["color"] = json!("$accent");
    let mut source = pen_page(pen_path(paint));
    source["variables"] = json!({"accent": {"type": "color", "value": "#ffeecc"}});
    let doc = load_canonical(&source.to_string()).unwrap().value;
    let authored = serde_json::to_value(&doc).unwrap();
    assert_pose(first_fill(&authored), pose);
    let resolved =
        op_editor_core::variables_resolve::resolve_document_for_canvas(&doc, &Default::default());
    let resolved = serde_json::to_value(resolved).unwrap();
    assert_eq!(first_fill(&authored)["stops"][0]["color"], "$accent");
    assert_eq!(first_fill(&resolved)["stops"][0]["color"], "#ffeecc");
    assert_eq!(
        first_fill(&resolved)["boxGeometry"],
        first_fill(&authored)["boxGeometry"]
    );
    assert_eq!(
        first_fill(&resolved)["angle"],
        first_fill(&authored)["angle"]
    );
    let reopened = load_canonical(&serde_json::to_string(&doc).unwrap())
        .unwrap()
        .value;
    assert_eq!(
        first_fill(&serde_json::to_value(reopened).unwrap())["stops"][0]["color"],
        "$accent"
    );
}

/// Issue #270: linked font sizes and radii render at the variable's value
/// and keep the link, so editing the token reaches every node.
#[test]
fn variable_font_size_and_radius_resolve_for_canvas_and_round_trip() {
    let doc = load_canonical(PEN_DEV_DOC).expect("loads").value;
    let resolved =
        op_editor_core::variables_resolve::resolve_document_for_canvas(&doc, &Default::default());
    let screen = serde_json::to_value(&resolved.children[0]).expect("serialize");
    assert_eq!(screen["cornerRadius"], 12.0);
    let label = screen["children"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "label")
        .cloned()
        .unwrap();
    assert_eq!(label["fontSize"], 15.0);
    // The stored document keeps the refs through a save / reload.
    let saved = serde_json::to_string(&doc).expect("save");
    assert!(saved.contains(r#""fontSize":"$font-body""#), "{saved}");
    assert!(saved.contains(r#""cornerRadius":"$radius-md""#), "{saved}");
    let reloaded = load_canonical(&saved).expect("reload").value;
    assert_eq!(reloaded, doc);
}

#[test]
fn canvas_note_preserves_authored_geometry_color_text_and_ids_across_reload() {
    let doc = load_canonical(
        r##"{"version":"2.26","children":[
        {"type":"note","id":"todo","color":"#AEDEFF","x":3828,"y":893,
         "width":400,"height":219,"content":"Inspect the dashboard.","children":[
             {"type":"text","id":"tag","content":"Reviewed"}
         ]},
        {"type":"rectangle","id":"todo-body","width":4,"height":4},
        {"type":"text","id":"ordinary","name":"Note","content":"Just a label"}
    ]}"##,
    )
    .unwrap()
    .value;
    let read = |nodes: &[PenNode]| {
        let json =
            serde_json::to_value(nodes.iter().find(|n| n.base().id == "todo").unwrap()).unwrap();
        assert_eq!(json["fill"][0]["color"], "#AEDEFF");
        assert_eq!(
            (json["x"].as_f64(), json["y"].as_f64()),
            (Some(3828.0), Some(893.0))
        );
        assert_eq!(json["children"][0]["id"], "todo-body-2");
        assert_eq!(json["children"][0]["content"], "Inspect the dashboard.");
        assert_eq!(json["children"][1]["id"], "tag");
        assert!(nodes
            .iter()
            .find(|n| n.base().id == "ordinary")
            .and_then(op_editor_core::canvas_note::body)
            .is_none());
        json
    };
    let before = read(&doc.children);
    let reopened = load_canonical(&serde_json::to_string(&doc).unwrap())
        .unwrap()
        .value;
    assert_eq!(read(&reopened.children), before);
}

#[test]
fn native_note_paper_renders_intrinsic_corners_without_serializing_an_override() {
    let doc = load_canonical(r##"{"version":"2.13","children":[
        {"type":"prompt","id":"legacy","x":3828,"y":893,"width":400,"height":219,"content":"Inspect"},
        {"type":"note","id":"paper","content":"Review"},
        {"type":"prompt","id":"square","color":"#FFAAAA","cornerRadius":0,"content":"Square"},
        {"type":"note","id":"custom","cornerRadius":9,"content":"Custom"},
        {"type":"note","id":"authored","cornerRadius":24,"content":"Authored"},
        {"type":"frame","id":"frame","width":100,"height":100}
    ]}"##).unwrap().value;
    let scene = crate::layout_scene::pen_document_to_layout_scene(&doc, &Default::default(), 0);
    let children = &scene.active_page().unwrap().children;
    let rendered_radius = |id: &str| children.iter().find(|n| n.id == id).unwrap().corner_radius;
    for (id, color, override_radius, rendered) in [
        ("legacy", "#AEDEFF", None, 24.),
        ("paper", "#FEE484", None, 24.),
        ("square", "#FFAAAA", Some(0.), 0.),
        ("custom", "#FEE484", Some(9.), 9.),
        ("authored", "#FEE484", Some(24.), 24.),
    ] {
        let raw =
            serde_json::to_value(doc.children.iter().find(|n| n.base().id == id).unwrap()).unwrap();
        assert_eq!(raw["fill"][0]["color"], color, "{id}");
        assert_eq!(
            raw.get("cornerRadius").and_then(serde_json::Value::as_f64),
            override_radius,
            "{id}"
        );
        assert_eq!(rendered_radius(id), rendered, "{id}");
    }
    assert_eq!(rendered_radius("frame"), 0.);
    let reloaded = load_canonical(&serde_json::to_string(&doc).unwrap())
        .unwrap()
        .value;
    assert_eq!(reloaded, doc);
}
