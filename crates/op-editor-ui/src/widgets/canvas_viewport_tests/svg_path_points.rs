use super::*;

#[test]
fn svg_path_point_edit_shows_rainlib_points_without_touching_paint() {
    let _guard = crate::agent_indicator_test_support::lock();
    op_editor_core::agent_indicators::clear();
    let d = include_str!("../../../../op-editor-core/tests/fixtures/rainlib_logo_path.d").trim();
    let doc = serde_json::json!({"version":"1.0.0","children":[
        {"type":"path","id":"logo","x":125,"y":115,"width":167.2999899,"height":232.1829276,
         "d":d,"closed":true,"fillRule":"evenodd","fill":[{"type":"solid","color":"#373832"}]}
    ]});
    let mut state =
        EditorState::from_document(jian_ops_schema::load_str(&doc.to_string()).unwrap().value);
    state.set_single_selection(op_editor_core::NodeId::new("logo"));
    let scene = op_pen_loader::editor_state_to_layout_scene(&state);
    let draw = |state: &EditorState| {
        let view = CanvasViewport::from_editor(state, &scene);
        let mut backend = RecordingBackend::default();
        view.paint(
            &mut PaintCx {
                backend: &mut backend,
            },
            Rect::xywh(0.0, 0.0, 700.0, 500.0),
        );
        backend
    };
    let selected = draw(&state);
    assert!(selected
        .svg_clips
        .iter()
        .any(|(path, _, rule)| path == d && *rule));
    assert_eq!(
        selected
            .ops
            .iter()
            .filter(|&op| *op == Op::StrokeOval)
            .count(),
        0
    );

    assert!(state.begin_svg_path_point_edit());
    let editing = draw(&state);
    assert_eq!(
        selected.svg_clips, editing.svg_clips,
        "same authored geometry and fill rule"
    );
    assert_eq!(
        editing
            .ops
            .iter()
            .filter(|&op| *op == Op::StrokeOval)
            .count(),
        73
    );
    assert!(state.finish_svg_path_point_edit());
    assert_eq!(
        draw(&state).ops,
        selected.ops,
        "normal selection chrome is restored"
    );
}
