use super::*;
use crate::{own_bounds, Tool};
use serde_json::{json, Value};

fn seed(locked: bool) -> EditorState {
    let doc = json!({"version":"1.0.0", "children":[{
        "type":"frame","id":"board","x":100,"y":120,"width":200,"height":150,"layout":"none",
        "children":[
            {"type":"rectangle","id":"box","x":22,"y":24,"width":40,"height":32,
                "cornerRadius":[2,4,6,8],"locked":locked,
                "stroke":{"thickness":8,"align":"inside","dashPattern":[3,6],"dashOffset":2,
                    "fill":[{"type":"solid","color":"#000000"}]}},
            {"type":"text","id":"label","x":36,"y":74,"fontSize":16,"lineHeight":1.4,
                "letterSpacing":1,"content":"R82 text","textGrowth":"auto"}
        ]
    }]});
    let mut state =
        EditorState::from_document(jian_ops_schema::load_str(&doc.to_string()).unwrap().value);
    state.set_single_selection(NodeId::new("board"));
    state.tool = Tool::Scale;
    state
}

fn fixture_selection(state: &EditorState) -> Option<ScaleSelection> {
    ScaleSelection::capture(state, |id| {
        find_node(state.active_children(), id).map(own_bounds)
    })
}

#[test]
fn scale_preview_is_detached_and_one_undo_restores_the_entire_frame() {
    let mut state = seed(false);
    let original = state.doc.clone();
    let revision = state.document_revision();
    let source = fixture_selection(&state).unwrap();
    let preview = source
        .prepare(&state, 1.5, ScaleAnchor { x: 0.5, y: 0.5 })
        .unwrap();
    let staged = preview.preview_roots(&state).unwrap();
    assert_eq!(state.doc, original);
    assert_eq!(state.document_revision(), revision);
    assert!(!state.history.can_undo());
    assert!(preview.commit(&mut state));
    assert_eq!(state.active_children(), staged.as_slice());
    let v: Value = serde_json::to_value(state.selected_node().unwrap()).unwrap();
    assert_eq!((v["x"].as_f64(), v["y"].as_f64()), (Some(50.0), Some(82.5)));
    assert_eq!(
        (v["width"].as_f64(), v["height"].as_f64()),
        (Some(300.0), Some(225.0))
    );
    let rect = &v["children"][0];
    assert_eq!(
        (rect["x"].as_f64(), rect["y"].as_f64()),
        (Some(33.0), Some(36.0))
    );
    assert_eq!(
        (rect["width"].as_f64(), rect["height"].as_f64()),
        (Some(60.0), Some(48.0))
    );
    assert_eq!(rect["cornerRadius"], json!([3.0, 6.0, 9.0, 12.0]));
    assert_eq!(rect["stroke"]["thickness"], json!(12.0));
    assert_eq!(rect["stroke"]["dashPattern"], json!([4.5, 9.0]));
    assert_eq!(rect["stroke"]["dashOffset"], json!(3.0));
    let text = &v["children"][1];
    assert_eq!(
        (text["x"].as_f64(), text["y"].as_f64()),
        (Some(54.0), Some(111.0))
    );
    assert_eq!(text["fontSize"], json!(24.0));
    assert_eq!(text["lineHeight"], json!(1.4));
    assert_eq!(text["letterSpacing"], json!(1.5));
    assert_eq!(text["textGrowth"], json!("auto"));
    assert!(text.get("width").is_none());
    assert_eq!(state.history.past.len(), 1);
    let reopened = jian_ops_schema::load_str(&serde_json::to_string(&state.doc).unwrap())
        .unwrap()
        .value;
    assert_eq!(reopened, state.doc);
    assert!(state.undo());
    assert_eq!(state.doc, original);
    assert_eq!(state.tool, Tool::Scale);
    assert!(!state.history.can_undo());
}

#[test]
fn scale_rejects_uneditable_or_stale_targets_without_a_partial_edit() {
    let mut locked = seed(true);
    assert!(fixture_selection(&locked).is_none());
    assert!(!locked.history.can_undo());
    assert_eq!(locked.document_revision(), 0);
    locked = seed(false);
    let source = fixture_selection(&locked).unwrap();
    let anchor = ScaleAnchor { x: 0.0, y: 0.0 };
    assert!(source.prepare(&locked, 1.0, anchor).is_none());
    assert!(source.prepare(&locked, f64::MAX, anchor).is_none());
    let edit = source.prepare(&locked, 2.0, anchor).unwrap();
    locked.set_single_selection(NodeId::new("box"));
    assert!(edit.preview_roots(&locked).is_none());
    assert!(!edit.commit(&mut locked));
    assert!(!locked.history.can_undo());
}

fn complex() -> EditorState {
    let doc = json!({"version":"1.0.0", "children":[
        {"type":"rectangle","id":"a","x":-83,"y":-126,"width":100,"height":60,
            "rotation":-30, "stroke":{"thickness":2,"fill":[{"type":"solid","color":"#ffffff"}]}},
        {"type":"rectangle","id":"b","x":48,"y":-46,"width":58,"height":40},
        {"type":"rectangle","id":"c","x":250,"y":120,"width":20,"height":40}
    ]});
    let mut state =
        EditorState::from_document(jian_ops_schema::load_str(&doc.to_string()).unwrap().value);
    state.set_single_selection(NodeId::new("a"));
    state.tool = Tool::Scale;
    state
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 0.005, "{a} differs from {b}");
}

#[test]
fn scale_rotated_rect_uses_display_aabb_and_local_handle_anchor() {
    let mut state = complex();
    let center = ScaleAnchor { x: 0.5, y: 0.5 };
    let original = state.doc.clone();
    let source = fixture_selection(&state).unwrap();
    near(source.bounds().w, 116.60254);
    near(source.bounds().h, 101.96152);
    assert_eq!(source.handle_geometry().0.w, 100.0);
    assert!(source
        .prepare(&state, 2.0, center)
        .unwrap()
        .commit(&mut state));
    let scaled = own_bounds(state.selected_node().unwrap());
    assert_eq!(
        (scaled.x, scaled.y, scaled.w, scaled.h),
        (-133.0, -156.0, 200.0, 120.0)
    );
    let transformed = fixture_selection(&state).unwrap().bounds();
    near(transformed.x - source.bounds().x, -58.30127);
    near(transformed.y - source.bounds().y, -50.98076);
    let value = serde_json::to_value(state.selected_node().unwrap()).unwrap();
    assert_eq!(value["stroke"]["thickness"], json!(4.0));
    assert_eq!(value["rotation"], json!(-30.0));
    assert!(state.undo());
    let next = fixture_selection(&state).unwrap();
    let edit = next
        .prepare_from_handle(&state, 1.5, ScaleAnchor { x: 0.0, y: 0.0 })
        .unwrap();
    assert!(edit.commit(&mut state));
    let r = fixture_selection(&state).unwrap().bounds();
    near(r.x, source.bounds().x);
    near(r.y - source.bounds().y, -25.0);
    assert!(state.undo());
    assert_eq!(state.doc, original);
}

#[test]
fn scale_fractional_geometry_does_not_rebase_on_rounded_layout() {
    let mut state = complex();
    let source = fixture_selection(&state).unwrap();
    let factor = 1.497767;
    let edit = source
        .prepare(&state, factor, ScaleAnchor { x: 0.5, y: 0.5 })
        .unwrap();
    assert!(edit.commit(&mut state));
    let result = ScaleSelection::capture(&state, |_| {
        Some(DocRect {
            x: -108.0,
            y: -141.0,
            w: 150.0,
            h: 90.0,
        })
    })
    .unwrap();
    near(result.bounds().w, source.bounds().w * factor);
    near(result.bounds().h, source.bounds().h * factor);
    near(
        result.bounds().x + result.bounds().w * 0.5,
        source.bounds().x + source.bounds().w * 0.5,
    );
    near(
        result.bounds().y + result.bounds().h * 0.5,
        source.bounds().y + source.bounds().h * 0.5,
    );
}

#[test]
fn scale_multiple_roots_uses_one_pivot_and_one_undo() {
    let mut state = complex();
    state.active_children_mut()[0].base_mut().rotation = None;
    state.toggle_selection(NodeId::new("b"));
    let original = state.doc.clone();
    let source = fixture_selection(&state).unwrap();
    assert_eq!(
        source.bounds(),
        DocRect {
            x: -83.0,
            y: -126.0,
            w: 189.0,
            h: 120.0
        }
    );
    let edit = source
        .prepare(&state, 2.0, ScaleAnchor { x: 0.5, y: 0.5 })
        .unwrap();
    let preview = edit.preview_roots(&state).unwrap();
    let geometry = |i: usize| {
        let r = own_bounds(&preview[i]);
        (r.x, r.y, r.w, r.h)
    };
    assert_eq!(geometry(0), (-177.5, -186.0, 200.0, 120.0));
    assert_eq!(geometry(1), (84.5, -26.0, 116.0, 80.0));
    assert_eq!(preview[2], state.active_children()[2]);
    assert_eq!(state.doc, original);
    assert!(edit.commit(&mut state));
    assert_eq!(state.history.past.len(), 1);
    assert_eq!(state.active_children(), preview.as_slice());
    assert!(state.undo());
    assert_eq!(state.doc, original);
    assert!(state.redo());
    assert_eq!(state.active_children(), preview.as_slice());
}

#[test]
fn scale_deduplicates_selected_descendants_and_rejects_invalid_members() {
    let mut state = seed(false);
    state.toggle_selection(NodeId::new("box"));
    let original = state.doc.clone();
    let source = fixture_selection(&state).unwrap();
    let anchor = ScaleAnchor { x: 0.0, y: 0.0 };
    let edit = source.prepare(&state, 2.0, anchor).unwrap();
    let id = NodeId::new("box");
    let staged = edit.preview_roots(&state).unwrap();
    let child = own_bounds(find_node(&staged, &id).unwrap());
    assert_eq!(
        (child.x, child.y, child.w, child.h),
        (44.0, 48.0, 80.0, 64.0)
    );
    // Keep the same anchor, but drop another selection member.
    state.set_single_selection(id.clone());
    assert!(!edit.commit(&mut state));
    assert_eq!(state.doc, original);
    assert!(!state.history.can_undo());
    let mut mixed = complex();
    mixed.toggle_selection(NodeId::new("b"));
    mixed.active_children_mut()[1].base_mut().locked = Some(true);
    assert!(fixture_selection(&mixed).is_none());
    assert!(!mixed.history.can_undo());
}

#[test]
fn scale_resizes_fixed_flex_and_vector_ink_without_moving_flow_children() {
    let doc = json!({"version":"1.0.0","children":[{
        "id":"flex","type":"frame","x":25,"y":50,"width":160,"height":80,
        "layout":"horizontal","gap":8,"padding":[10,12],
        "children":[
            {"id":"arc","type":"ellipse","width":40,"height":20,"innerRadius":0.5,
             "startAngle":20,"sweepAngle":90,"stroke":{"thickness":2},
             "effects":[{"type":"shadow","offsetX":2,"offsetY":4,"blur":6,"spread":1,"color":"#000000"}]},
            {"id":"curve","type":"path","width":30,"height":20,"d":"M0 0 L30 5 L5 20 Z",
             "effects":[{"type":"blur","radius":4}]},
            {"id":"poly","type":"polygon","polygonCount":4,"width":12,"height":10,"cornerRadius":2}
        ]
    }]});
    let mut state =
        EditorState::from_document(jian_ops_schema::load_str(&doc.to_string()).unwrap().value);
    state.set_single_selection(NodeId::new("flex"));
    let original = state.doc.clone();
    let edit = fixture_selection(&state)
        .unwrap()
        .prepare(&state, 1.5, ScaleAnchor { x: 0.0, y: 0.0 })
        .unwrap();
    assert_eq!(
        edit.handle_geometry().0,
        DocRect {
            x: 25.,
            y: 50.,
            w: 240.,
            h: 120.
        }
    );
    assert!(edit.commit(&mut state));
    let v = serde_json::to_value(state.selected_node().unwrap()).unwrap();
    assert_eq!(v["gap"], json!(12.0));
    assert_eq!(v["padding"], json!([15.0, 18.0]));
    let circle = &v["children"][0];
    assert!(circle.get("x").is_none() && circle.get("y").is_none());
    assert_eq!(circle["width"], json!(60.0));
    assert_eq!(circle["height"], json!(30.0));
    assert_eq!(circle["innerRadius"], json!(0.5));
    assert_eq!(circle["startAngle"], json!(20.0));
    assert_eq!(circle["sweepAngle"], json!(90.0));
    assert_eq!(circle["stroke"]["thickness"], json!(3.0));
    assert_eq!(circle["effects"][0]["blur"], json!(9.0));
    assert_eq!(circle["effects"][0]["offsetY"], json!(6.0));
    assert_eq!(v["children"][1]["d"], "M0 0 L30 5 L5 20 Z");
    assert_eq!(v["children"][1]["width"], json!(45.0));
    assert_eq!(v["children"][1]["effects"][0]["radius"], json!(6.0));
    assert_eq!(v["children"][2]["cornerRadius"], json!(3.0));
    assert!(state.undo());
    assert_eq!(state.doc, original);
}

#[test]
fn scale_derived_group_pins_visual_corner_instead_of_group_origin() {
    let doc = json!({"version":"1.0.0","children":[{
        "id":"group","type":"group","x":10,"y":20,"children":[
            {"id":"box","type":"rectangle","x":30,"y":40,"width":80,"height":50}
        ]
    }]});
    let mut state =
        EditorState::from_document(jian_ops_schema::load_str(&doc.to_string()).unwrap().value);
    state.set_single_selection(NodeId::new("group"));
    let source = ScaleSelection::capture(&state, |_| {
        Some(DocRect {
            x: 40.,
            y: 60.,
            w: 80.,
            h: 50.,
        })
    })
    .unwrap();
    let edit = source
        .prepare_from_handle(&state, 2.0, ScaleAnchor { x: 0.0, y: 0.0 })
        .unwrap();
    assert_eq!(
        edit.handle_geometry().0,
        DocRect {
            x: 40.,
            y: 60.,
            w: 160.,
            h: 100.
        }
    );
    assert!(edit.commit(&mut state));
    let group = state.selected_node().unwrap();
    let child = &group.children().unwrap()[0];
    assert_eq!(group.base().x.unwrap() + child.base().x.unwrap(), 40.0);
    assert_eq!(group.base().y.unwrap() + child.base().y.unwrap(), 60.0);
    assert!(group.width_px().is_none());
}

#[test]
fn scale_crossing_reflects_union_and_keeps_preview_detached() {
    let mut state = complex();
    state.active_children_mut()[0].base_mut().rotation = None;
    state.toggle_selection(NodeId::new("b"));
    let original = state.doc.clone();
    let source = fixture_selection(&state).unwrap();
    let edit = source
        .prepare_pointer(
            &state,
            ScalePointerTransform {
                factor: 1.0,
                anchor: ScaleAnchor { x: 0.0, y: 0.0 },
                flip_x: true,
                flip_y: false,
            },
        )
        .unwrap();
    let (bounds, angle) = edit.handle_geometry();
    assert_eq!(
        bounds,
        DocRect {
            x: -272.0,
            y: -126.0,
            w: 189.0,
            h: 120.0
        }
    );
    assert_eq!(angle, 0.0);
    let draft = edit.preview_roots(&state).unwrap();
    assert_eq!(draft[0].base().flip_x, Some(true));
    assert_eq!(draft[1].base().flip_x, Some(true));
    assert_eq!(draft[2], state.active_children()[2]);
    assert_eq!(state.doc, original);
    assert!(edit.commit(&mut state));
    assert!(state.undo());
    assert_eq!(state.doc, original);
}

#[test]
fn scale_different_parent_offsets_resolve_in_the_same_document_plane() {
    let mut state = seed(false);
    let label = state.active_children_mut()[0]
        .children_mut()
        .unwrap()
        .remove(1);
    let second_parent = json!({"version":"1.0.0", "children":[{
        "type":"frame", "id":"second", "x":200, "y":50, "width":160, "height":180,
        "layout":"none", "children":[label]
    }]});
    state.active_children_mut().extend(
        jian_ops_schema::load_str(&second_parent.to_string())
            .unwrap()
            .value
            .children,
    );
    state.set_single_selection(NodeId::new("box"));
    state.toggle_selection(NodeId::new("label"));
    let source = ScaleSelection::capture(&state, |id| match id.as_str() {
        "box" => Some(DocRect {
            x: 122.0,
            y: 144.0,
            w: 40.0,
            h: 32.0,
        }),
        "label" => Some(DocRect {
            x: 236.0,
            y: 124.0,
            w: 64.0,
            h: 16.0,
        }),
        _ => None,
    })
    .unwrap();
    assert!(source
        .prepare(&state, 2.0, ScaleAnchor { x: 0.0, y: 0.0 })
        .unwrap()
        .commit(&mut state));
    let get = |id| own_bounds(find_node(state.active_children(), &NodeId::new(id)).unwrap());
    assert_eq!(
        (get("box").x, get("box").y, get("label").x, get("label").y),
        (22.0, 44.0, 150.0, 74.0)
    );
    assert_eq!((get("board").x, get("board").y), (100.0, 120.0));
    assert_eq!((get("second").x, get("second").y), (200.0, 50.0));
}
