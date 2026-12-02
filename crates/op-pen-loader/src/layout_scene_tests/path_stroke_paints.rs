use super::*;
use op_editor_core::path_stroke::{Edit, PaintEdit};
use op_editor_core::NodeId;
use serde_json::{json, Value};

fn fixture(fills: Value) -> EditorState {
    let src = json!({
        "version": "1.0.0",
        "variables": {"brand": {"type": "color", "value": "#2fe39c"}},
        "children": [{
            "type": "path", "id": "outline", "width": 45, "height": 29,
            "d": "M0 0H45V29H0Z",
            "stroke": {
                "thickness": 4, "align": "outside", "cap": "square", "join": "bevel",
                "dashPattern": [13, 8], "dashOffset": 3, "dashPlacement": "continuous",
                "fill": fills,
            }
        }]
    });
    let mut state = state_from(&src.to_string());
    state.set_single_selection(NodeId::new("outline"));
    state
}

fn outline(state: &EditorState) -> SceneNode {
    crate::editor_state_to_active_page_layout_scene(state)
        .active_page()
        .unwrap()
        .find("outline")
        .unwrap()
        .clone()
}

fn assert_rgba(node: &SceneNode, expected: [f32; 4]) {
    let color = node.stroke.unwrap().color;
    for (value, expected) in [color.r, color.g, color.b, color.a]
        .into_iter()
        .zip(expected)
    {
        assert!(
            (value - expected).abs() < 1e-6,
            "{color:?}: {value} != {expected}"
        );
    }
}

#[test]
fn literal_path_stroke_stack_matches_pen_colors_without_changing_the_scene_mask() {
    let mut state = fixture(json!([{"type": "solid", "color": "#6419e6"}]));
    let original = outline(&state);
    assert!(original.stroke_pattern.is_some());
    assert_rgba(&original, [100.0 / 255.0, 25.0 / 255.0, 230.0 / 255.0, 1.0]);
    assert!(state.edit_selected_path_stroke(Edit::Add));
    let added = outline(&state);
    assert_rgba(&added, [80.0 / 255.0, 20.0 / 255.0, 184.0 / 255.0, 1.0]);
    assert!(state.edit_selected_path_stroke(Edit::Paint(0, PaintEdit::Color("#2FE39C".into()))));
    let mut edited = outline(&state);
    assert_rgba(&edited, [89.4 / 255.0, 65.4 / 255.0, 215.2 / 255.0, 1.0]);
    edited.stroke.as_mut().unwrap().color = original.stroke.unwrap().color;
    assert_eq!(edited, original);
    assert!(state.undo());
    assert_eq!(outline(&state), added);
    assert!(state.undo());
    assert_eq!(outline(&state), original);
}

#[test]
fn path_stroke_stack_composites_intrinsic_and_body_opacity_over_a_translucent_bottom() {
    let state = fixture(json!([
        {"type": "solid", "color": "#ff0000", "opacity": 0.2, "blendMode": "normal"},
        {"type": "solid", "color": "#0000ff80", "opacity": 0.5}
    ]));
    let bottom = 128.0 / 255.0 * 0.5;
    let alpha = 0.2 + bottom * 0.8;
    assert_rgba(
        &outline(&state),
        [0.2 / alpha, 0.0, bottom * 0.8 / alpha, alpha],
    );
}

#[test]
fn unsupported_or_token_authored_stroke_stacks_keep_the_old_first_paint_projection() {
    let cases = [
        json!({"type": "solid", "color": "#0000ff", "blendMode": "multiply"}),
        json!({"type": "linear_gradient", "stops": [{"offset": 0, "color": "#0000ff"}]}),
        json!({"type": "shader", "sksl": "half4 main(float2 p) { return half4(1); }"}),
        json!({"type": "solid", "color": "$brand"}),
    ];
    for bottom in cases {
        let state = fixture(json!([
            {"type": "solid", "color": "#ff0000", "opacity": 0.2},
            bottom,
        ]));
        assert_rgba(&outline(&state), [1.0, 0.0, 0.0, 0.2]);
        let scene = super::pen_document_to_layout_scene(&state.doc, &Default::default(), 0);
        assert_rgba(
            scene.active_page().unwrap().find("outline").unwrap(),
            [1.0, 0.0, 0.0, 0.2],
        );
        let Some(jian_ops_schema::node::PenNode::Path(path)) = state.selected_node() else {
            panic!("expected Path");
        };
        assert_eq!(
            path.stroke.as_ref().unwrap().fill.as_ref().unwrap().len(),
            2
        );
    }
}
