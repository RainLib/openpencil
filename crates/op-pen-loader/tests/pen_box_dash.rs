use std::collections::BTreeMap;

use jian_ops_schema::PenDocument;
use op_editor_core::render_backend::{PathDashPlacement, PathStrokeCap, PathStrokeJoin};
use op_pen_loader::{
    load_canonical, load_canonical_with_compatibility, pen_document_to_layout_scene,
    write_normalized_source_with_current_schema, write_source_with_current_schema,
};
use serde_json::{json, Value};

const NATIVE: &str = include_str!("../fixtures/pen-dev-2.26-side-fit.pen");

fn layer<'a>(value: &'a Value, id: &str) -> &'a Value {
    value["children"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["id"] == id)
        .unwrap()
}

fn assert_native_projection(doc: &PenDocument) {
    let authored = serde_json::to_value(doc).unwrap();
    let scene = pen_document_to_layout_scene(doc, &BTreeMap::new(), 0);
    let page = scene.active_page().unwrap();
    for (id, w, h, radius) in [
        ("r263-rect-137", 137.0, 91.0, 0.0),
        ("r263-rect-154", 154.0, 103.0, 0.0),
        ("r263-rect-rounded", 154.0, 103.0, 13.0),
        ("r263-frame", 154.0, 103.0, 0.0),
    ] {
        let stroke = &layer(&authored, id)["stroke"];
        assert_eq!(stroke["dashPlacement"], "boxSideFit", "{id}");
        assert!(stroke.get("dashOffset").is_none(), "{id}");
        if id != "r263-rect-137" {
            assert!(stroke.get("cap").is_none() && stroke.get("join").is_none());
        }
        let node = page.find(id).expect(id);
        assert_eq!(
            [node.bounds.size.x, node.bounds.size.y, node.corner_radius],
            [w, h, radius]
        );
        let p = node.stroke_pattern.as_ref().expect(id);
        assert!(
            matches!(p.placement(), PathDashPlacement::BoxSideFit),
            "{id}"
        );
        assert_eq!(p.intervals(), &[17.0, 10.0]);
        assert_eq!(p.cap, PathStrokeCap::Butt);
        assert_eq!(p.join, PathStrokeJoin::Miter);
    }
    assert!(page.find("r263-frame").unwrap().clip_content);
}

#[test]
fn native_file_marks_boxes_and_both_canonical_save_routes_preserve_it() {
    let loaded = load_canonical_with_compatibility(NATIVE).unwrap();
    assert!(loaded.compatibility.normalized_legacy);
    assert_native_projection(&loaded.loaded.value);

    let mut migrated = Vec::new();
    write_normalized_source_with_current_schema(&mut migrated, NATIVE, Default::default()).unwrap();
    assert_native_projection(
        &load_canonical(std::str::from_utf8(&migrated).unwrap())
            .unwrap()
            .value,
    );

    let typed = serde_json::to_string(&loaded.loaded.value).unwrap();
    let mut saved = Vec::new();
    write_source_with_current_schema(&mut saved, &typed, Default::default()).unwrap();
    let reopened = load_canonical_with_compatibility(std::str::from_utf8(&saved).unwrap()).unwrap();
    assert!(!reopened.compatibility.normalized_legacy);
    assert_native_projection(&reopened.loaded.value);
}

#[test]
fn only_valid_flat_dashes_on_known_native_boxes_are_marked() {
    let raw = |id: &str, kind: &str, dash: Value| {
        json!({
            "id": id, "type":kind, "width":154, "height":103,
            "stroke":"#f24919", "strokeWidth":6, "strokeDash":dash,
        })
    };
    let doc = json!({ "version":"2.26", "children":[
        raw("odd", "rectangle", json!([17])),
        raw("custom", "frame", json!([0, 6, 8, 3])),
        raw("zero", "rectangle", json!([0, 0])),
        raw("negative", "frame", json!([17, -1])),
        raw("string-interval", "frame", json!([17, "10"])),
        raw("path", "path", json!([17, 10])),
        raw("variant-shell", "variants", json!([17, 10])),
        raw("unknown-alias", "rect", json!([17, 10])),
        {"id":"canonical", "type":"rectangle", "width":154, "height":103,
          "stroke":{"thickness":6,"dashPattern":[17,10],"fill":[{"type":"solid","color":"#f24919"}]}}
    ]});
    let loaded = load_canonical(&doc.to_string()).unwrap().value;
    let authored = serde_json::to_value(&loaded).unwrap();
    for id in ["odd", "custom"] {
        assert_eq!(
            layer(&authored, id)["stroke"]["dashPlacement"],
            "boxSideFit"
        );
    }
    for id in [
        "zero",
        "negative",
        "string-interval",
        "path",
        "variant-shell",
        "unknown-alias",
        "canonical",
    ] {
        assert!(
            layer(&authored, id)["stroke"]
                .get("dashPlacement")
                .is_none(),
            "{id}"
        );
    }

    let scene = pen_document_to_layout_scene(&loaded, &BTreeMap::new(), 0);
    let page = scene.active_page().unwrap();
    for (id, intervals) in [
        ("odd", &[17.0, 17.0][..]),
        ("custom", &[0.0, 6.0, 8.0, 3.0][..]),
    ] {
        let p = page.find(id).unwrap().stroke_pattern.as_ref().unwrap();
        assert!(matches!(p.placement(), PathDashPlacement::Continuous));
        assert_eq!(p.intervals(), intervals);
    }
    let p = page
        .find("canonical")
        .unwrap()
        .stroke_pattern
        .as_ref()
        .unwrap();
    assert!(matches!(p.placement(), PathDashPlacement::Continuous));
    assert_eq!(
        (p.cap, p.join),
        (PathStrokeCap::Round, PathStrokeJoin::Round)
    );
}

#[test]
fn authored_offsets_including_zero_choose_the_nominal_pattern_and_round_trip() {
    for offset in [0.0, 3.0, 27.0, -3.0] {
        let source = json!({"version":"1.0", "children":[{
            "type":"rectangle", "id":"marked-box", "width":154, "height":103,
            "stroke":{"thickness":6,"dashPattern":[17,10],"dashPlacement":"boxSideFit",
                "dashOffset":offset,"fill":[{"type":"solid","color":"#f24919"}]}
        }]});
        let doc = load_canonical(&source.to_string()).unwrap().value;
        let saved = serde_json::to_string(&doc).unwrap();
        let reopened = load_canonical(&saved).unwrap().value;
        let typed = serde_json::to_value(&reopened).unwrap();
        let stroke = &layer(&typed, "marked-box")["stroke"];
        assert_eq!(stroke["dashOffset"], json!(offset));
        assert_eq!(stroke["dashPlacement"], "boxSideFit");
        let scene = pen_document_to_layout_scene(&reopened, &BTreeMap::new(), 0);
        let node = scene.active_page().unwrap().find("marked-box").unwrap();
        let p = node.stroke_pattern.as_ref().unwrap();
        assert!(matches!(p.placement(), PathDashPlacement::Continuous));
        assert_eq!(p.intervals(), &[17.0, 10.0]);
        assert_eq!(p.phase(), (offset as f32).rem_euclid(27.0));
    }
}
