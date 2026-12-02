//! Same Pen witnesses through canonical parsing, native Skia and File SVG.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::PathBuf;

use jian_ops_schema::PenDocument;
use op_editor_ui::layout_scene::LayoutScene;
use serde_json::{json, Value};
use skia_safe::{surfaces, Color, Data, EncodedImageFormat};

const NATIVE_BOXES: &str = include_str!("../../op-pen-loader/fixtures/pen-dev-2.26-side-fit.pen");
const BOX_REFERENCE: &str =
    include_str!("../../../docs/testing/r262-closed-strokes/reference/rectangle.json");
const CORNER_REFERENCE: &str =
    include_str!("../../../docs/testing/r265-corner-caps/reference.json");
const PATH_REFS: &[(&str, &str, &str, &[u8], usize)] = &[
    (
        "none-center",
        "none",
        "center",
        include_bytes!(
            "../../../docs/testing/r262-closed-strokes/reference/path/canvas-none-center.png"
        ),
        4,
    ),
    (
        "none-inside",
        "none",
        "inside",
        include_bytes!(
            "../../../docs/testing/r262-closed-strokes/reference/path/canvas-none-inside.png"
        ),
        4,
    ),
    (
        "none-outside",
        "none",
        "outside",
        include_bytes!(
            "../../../docs/testing/r262-closed-strokes/reference/path/canvas-none-outside.png"
        ),
        4,
    ),
    (
        "round-center",
        "round",
        "center",
        include_bytes!(
            "../../../docs/testing/r262-closed-strokes/reference/path/canvas-round-center.png"
        ),
        64,
    ),
    (
        "round-inside",
        "round",
        "inside",
        include_bytes!(
            "../../../docs/testing/r262-closed-strokes/reference/path/canvas-round-inside.png"
        ),
        48,
    ),
    (
        "round-outside",
        "round",
        "outside",
        include_bytes!(
            "../../../docs/testing/r262-closed-strokes/reference/path/canvas-round-outside.png"
        ),
        64,
    ),
    (
        "square-center",
        "square",
        "center",
        include_bytes!(
            "../../../docs/testing/r262-closed-strokes/reference/path/canvas-square-center.png"
        ),
        0,
    ),
    (
        "square-inside",
        "square",
        "inside",
        include_bytes!(
            "../../../docs/testing/r262-closed-strokes/reference/path/canvas-square-inside.png"
        ),
        0,
    ),
    (
        "square-outside",
        "square",
        "outside",
        include_bytes!(
            "../../../docs/testing/r262-closed-strokes/reference/path/canvas-square-outside.png"
        ),
        0,
    ),
];

const DPR: i32 = 2;

fn doc(source: &str) -> PenDocument {
    op_pen_loader::load_canonical(source).unwrap().value
}

fn scene(doc: &PenDocument) -> LayoutScene {
    op_pen_loader::pen_document_to_layout_scene(doc, &BTreeMap::new(), 0)
}

fn pixel_is(rgb: &[u8], color: [u8; 3]) -> bool {
    rgb.iter()
        .zip(color)
        .all(|(value, wanted)| value.abs_diff(wanted) <= 3)
}

fn rgb_mask(png: &[u8], color: [u8; 3]) -> Vec<bool> {
    let mut reader = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let decoded = reader.next_frame(&mut data).unwrap();
    assert_eq!(decoded.bit_depth, png::BitDepth::Eight);
    assert!(matches!(
        decoded.color_type,
        png::ColorType::Rgb | png::ColorType::Rgba
    ));
    data[..decoded.buffer_size()]
        .chunks_exact(decoded.color_type.samples())
        .map(|p| pixel_is(p, color))
        .collect()
}

fn png(scene: &LayoutScene, [w, h]: [i32; 2]) -> Data {
    let mut surface = surfaces::raster_n32_premul((w * DPR, h * DPR)).unwrap();
    let canvas = surface.canvas();
    canvas.clear(Color::from_rgb(24, 24, 27));
    canvas.scale((DPR as f32, DPR as f32));
    op_render_export::paint_nodes(canvas, &scene.active_page().unwrap().children);
    surface
        .image_snapshot()
        .encode(None, EncodedImageFormat::PNG, 100)
        .unwrap()
}

fn svg(scene: LayoutScene) -> String {
    op_editor_ui::svg_export::serialize_file_svg(scene, None, |_| {
        panic!("editable stroke geometry must not rasterize")
    })
    .unwrap()
}

fn capture(name: &str, bytes: &[u8]) {
    if let Some(out) = std::env::var_os("OPENPENCIL_PEN_STROKE_CAPTURE") {
        let out = PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join(name), bytes).unwrap();
    }
}

fn coverage_difference(actual: &[u8], reference: &[u8]) -> (usize, usize) {
    let actual = rgb_mask(actual, [100, 25, 230]);
    let expected = rgb_mask(reference, [100, 25, 230]);
    assert_eq!(actual.len(), expected.len());
    let (mut added, mut missing) = (0, 0);
    for (got, want) in actual.into_iter().zip(expected) {
        added += usize::from(got && !want);
        missing += usize::from(!got && want);
    }
    (added, missing)
}

#[test]
fn closed_path_keeps_cadence_on_both_sides_on_native_skia() {
    for &(name, cap, align, reference, tolerance) in PATH_REFS {
        let fixture = json!({"version":"1.1", "children":[{
            "type":"path","id":"r262-path","x":10,"y":10,"width":45,"height":29,
            "d":"M0 0H45V29H0Z",
            "stroke":{"thickness":4,"align":align,"cap":cap,"join":"miter",
                "dashPattern":[13,8],"fill":[{"type":"solid","color":"#6419e6"}]}
        }]});
        let original = doc(&fixture.to_string());
        let saved = serde_json::to_string(&original).unwrap();
        let reopened = doc(&saved);
        assert_eq!(reopened, original);
        let scene = scene(&reopened);
        let rendered = png(&scene, [65, 49]);
        let vector = svg(scene);
        capture(&format!("{name}.op"), saved.as_bytes());
        capture(&format!("{name}-native.png"), rendered.as_bytes());
        capture(&format!("{name}.svg"), vector.as_bytes());
        assert!(!vector.contains("<image"));
        assert_eq!(vector.contains("<mask "), align == "outside");
        assert_eq!(vector.contains("<clipPath "), align == "inside");
        assert!(vector.contains(r#"stroke-dasharray="13 8""#));
        let (added, missing) = coverage_difference(rendered.as_bytes(), reference);
        eprintln!("{name}: added {added}, missing {missing} exact-colour pixels");
        assert!(
            added + missing <= tolerance,
            "{name}: {added} + {missing} > {tolerance}"
        );
    }
}

#[test]
fn caps_keep_true_join_shape_through_convex_and_concave_turns() {
    let suite: Value = serde_json::from_str(CORNER_REFERENCE).unwrap();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/testing/r265-corner-caps/reference");
    let cases = suite["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 34);
    for case in cases {
        let name = case["id"].as_str().unwrap();
        let cap = case["cap"].as_str().unwrap();
        let join = case["join"].as_str().unwrap();
        let align = case["position"].as_str().unwrap();
        let d = &suite["shapes"][case["shape"].as_str().unwrap()];
        let fixture = json!({"version":"1.1", "children":[{
            "type":"path","id":name,"x":10,"y":10,"width":45,"height":29,"d":d,
            "stroke":{"thickness":4,"align":align,"cap":cap,"join":join,
                "dashPattern":case["dash"],"fill":[{"type":"solid","color":"#6419e6"}]}
        }]});
        let original = doc(&fixture.to_string());
        let saved = serde_json::to_string(&original).unwrap();
        let reopened = doc(&saved);
        assert_eq!(reopened, original);
        let scene = scene(&reopened);
        let rendered = png(&scene, [65, 49]);
        let vector = svg(scene);
        capture(&format!("{name}-native.png"), rendered.as_bytes());
        capture(&format!("{name}.svg"), vector.as_bytes());
        assert!(!vector.contains("<image"));
        assert_eq!(vector.contains("<mask "), align == "outside");
        assert_eq!(vector.contains("<clipPath "), align == "inside");
        assert!(vector.contains(&format!(r#"stroke-linejoin="{join}""#)));
        let reference = std::fs::read(path.join(format!("{name}.png"))).unwrap();
        let (added, missing) = coverage_difference(rendered.as_bytes(), &reference);
        eprintln!("{name}: added {added}, missing {missing} exact-colour pixels");
        // CPU Skia and the same WebGL-backed contour agree in pixel positions,
        // but may have different coverage around antialiased round/bevel edges.
        let tolerance = match (cap, join) {
            ("round", _) => 64,
            ("square", "round") => 12,
            _ => 0,
        };
        assert!(added + missing <= tolerance, "{name}: {added} + {missing}");
    }
}

#[test]
fn plus_changes_only_the_shared_stroke_mask_color_and_reopens_editably() {
    use op_editor_core::path_stroke::{Edit, PaintEdit};
    use op_editor_core::{EditorState, NodeId};

    let input = json!({"version":"1.1","children":[{
        "type":"path","id":"painted-path","x":10,"y":10,"width":45,"height":29,
        "d":"M0 0H45V29H0Z",
        "stroke":{"thickness":4,"align":"center","cap":"none","join":"miter",
            "fill":[{"type":"solid","color":"#6419e6"}]}
    }]});
    let original = doc(&input.to_string());
    let mut state = EditorState::from_document(original.clone());
    state.set_single_selection(NodeId::new("painted-path"));
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/testing/r264-stroke-paints/reference");
    let compare = |state: &EditorState, name: &str, ink| {
        let resolved = scene(&state.doc);
        let image = png(&resolved, [65, 49]);
        let reference = std::fs::read(path.join(format!("{name}.png"))).unwrap();
        let expected = rgb_mask(&reference, ink);
        let actual = rgb_mask(image.as_bytes(), ink);
        assert_eq!(expected.iter().filter(|v| **v).count(), 2368);
        assert!(actual == expected, "shared mask or color changed at {name}");
        capture(&format!("stroke-stack-{name}-native.png"), image.as_bytes());
        let vector = svg(resolved);
        assert_eq!(vector.matches("stroke-width=").count(), 1);
        capture(&format!("stroke-stack-{name}.svg"), vector.as_bytes());
    };
    compare(&state, "before-plus", [100, 25, 230]);
    assert!(state.edit_selected_path_stroke(Edit::Add));
    compare(&state, "after-plus", [80, 20, 184]);
    assert!(state.edit_selected_path_stroke(Edit::Paint(0, PaintEdit::Color("2fe39c".into()))));
    compare(&state, "added-color", [89, 65, 215]);
    let saved = serde_json::to_string(&state.doc).unwrap();
    let reopened = EditorState::from_document(doc(&saved));
    assert_eq!(reopened.doc, state.doc);
    compare(&reopened, "added-color", [89, 65, 215]);
    assert!(state.undo());
    compare(&state, "undo-color", [80, 20, 184]);
    assert!(state.undo());
    compare(&state, "undo-plus", [100, 25, 230]);
    assert_eq!(state.doc, original);
}

#[test]
fn native_boxes_match_measured_pen_intervals_on_all_straight_edges() {
    let original = doc(NATIVE_BOXES);
    let canonical = serde_json::to_string(&original).unwrap();
    let reopened = doc(&canonical);
    assert_eq!(reopened, original);
    let scene = scene(&reopened);
    let dimensions = [400, 395];
    let rendered = png(&scene, dimensions);
    let mask = rgb_mask(rendered.as_bytes(), [242, 73, 25]);
    let pen: Value = serde_json::from_str(BOX_REFERENCE).unwrap();
    let node = |id| scene.active_page().unwrap().find(id).unwrap();
    let pixel = |x: i32, y: i32| mask[(y * dimensions[0] * DPR + x) as usize];
    for (pose, id, limit) in [
        ("137x91", "r263-rect-137", 20),
        ("154x103", "r263-rect-154", 24),
        ("rounded-154x103", "r263-rect-rounded", 24),
    ] {
        let bounds = node(id).bounds;
        let [x, y] = bounds.origin.to_array().map(|v| v as i32 * DPR);
        let [w, h] = bounds.size.to_array().map(|v| v as i32 * DPR);
        let reference = &pen["poses"][pose];
        let margin = reference["radius"].as_i64().unwrap().max(7) as i32 * DPR;
        let mut samples = 0;
        let mut mismatched = 0;
        for (axis, key, span) in [(0, "top", w), (1, "right", h)] {
            let runs: Vec<[f32; 2]> =
                serde_json::from_value(reference[key]["fullEdgeRuns"].clone()).unwrap();
            let origin = reference["geometry"][axis].as_f64().unwrap() as f32;
            for p in margin..(span - margin) {
                let at = origin + p as f32 / DPR as f32;
                let expected = runs.iter().any(|&[a, b]| a <= at && at < b);
                let both = if axis == 0 {
                    [pixel(x + p, y), pixel(x + p, y + h)]
                } else {
                    [pixel(x, y + p), pixel(x + w, y + p)]
                };
                samples += 2;
                mismatched += both.iter().filter(|got| **got != expected).count();
            }
        }
        eprintln!("{pose}: {mismatched}/{samples} straight samples differ");
        assert!(mismatched <= limit, "{pose}: {mismatched}/{samples}");
    }
    let vector = svg(scene);
    assert!(!vector.contains("stroke-dasharray"));
    assert!(vector.matches(r#"stroke-width="6""#).count() >= 4);
    assert!(!vector.contains("<image"));
    capture("boxes-native.png", rendered.as_bytes());
    capture("boxes.op", canonical.as_bytes());
    capture("boxes.svg", vector.as_bytes());
}

#[test]
fn closed_clips_keep_holes_and_composite_translucent_stems_with_caps_once() {
    for (align, inner_painted, inner_clear) in [("inside", 19, 23), ("outside", 23, 19)] {
        let source = json!({"version":"1.1", "children":[{
            "type":"path","id":"donut","x":5,"y":5,"width":60,"height":50,"fillRule":"evenodd",
            "d":"M0 0H60V50H0Z M20 16H40V34H20Z",
            "stroke":{"thickness":4,"align":align,"cap":"none","join":"miter",
                "fill":[{"type":"solid","color":"#6419e6"}]}
        }]});
        let scene = scene(&doc(&source.to_string()));
        let rendered = png(&scene, [70, 60]);
        let mask = rgb_mask(rendered.as_bytes(), [100, 25, 230]);
        let check = |y| mask[(y * DPR * 70 * DPR + 35 * DPR) as usize];
        assert!(check(inner_painted));
        assert!(!check(inner_clear));
        let rendered_svg = svg(scene);
        assert!(rendered_svg.contains(if align == "inside" {
            r#"clip-rule="evenodd""#
        } else {
            r#"fill="black" fill-rule="evenodd""#
        }));
    }
    let source = json!({"version":"1.1","children":[{
        "type":"path","id":"translucent","x":10,"y":10,"width":45,"height":29,
        "d":"M0 0H45V29H0Z",
        "stroke":{"thickness":4,"align":"inside","cap":"round","join":"miter",
            "dashPattern":[13,8],"fill":[{"type":"solid","color":"#6419e6","opacity":0.5}]}
    }]});
    let scene = scene(&doc(&source.to_string()));
    let rendered = png(&scene, [65, 49]);
    let half_alpha = rgb_mask(rendered.as_bytes(), [62, 24, 129]);
    let at = |x, y| half_alpha[(y * 130 + x) as usize];
    assert!(at(44, 24) && at(45, 24) && at(46, 24));
    assert!(svg(scene).contains(r#"opacity="0.5"><path"#));
}
