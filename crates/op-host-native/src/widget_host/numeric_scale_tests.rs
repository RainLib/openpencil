//! Native input and transaction coverage for the numeric Scale inspector.

use super::{authored_geometry, seed, three_rects, NodeId, WidgetHostNative};

#[test]
fn scale_inspector_numeric_edit_uses_one_native_history_entry() {
    use op_editor_core::selection_scale::ScaleField;
    use op_editor_core::{PropertyFocus, Tool};
    let mut host = WidgetHostNative::new();
    seed(
        &mut host,
        r#"{"version":"1.0.0","children":[
            {"type":"rectangle","id":"sample","x":100,"y":80,"width":120,"height":80}
        ]}"#,
    );
    host.editor_state_mut().editor_ui.home.hide();
    host.editor_state_mut()
        .set_single_selection(NodeId::new("sample"));
    host.apply_selection_tool_shortcut(Tool::Scale);
    assert_eq!(
        host.editor_state().ui.property_focus,
        Some(PropertyFocus::Scale(ScaleField::Factor)),
    );
    assert_eq!(host.editor_state().ui.property_input.text(), "1x");
    assert!(host.editor_state().ui.property_input.is_select_all());
    for ch in "200%".chars() {
        assert!(host.apply_text(ch));
    }
    assert_eq!(authored_geometry(&host, "sample").2, Some(120.0));
    assert!(host.apply_send());
    assert_eq!(host.editor_state().tool, Tool::Select);
    assert_eq!(
        authored_geometry(&host, "sample"),
        (Some(40.0), Some(40.0), Some(240.0), Some(160.0))
    );
    assert_eq!(host.editor_state().history.past.len(), 1);
    assert!(host.apply_undo());
    assert_eq!(
        authored_geometry(&host, "sample"),
        (Some(100.0), Some(80.0), Some(120.0), Some(80.0))
    );
    assert!(!host.editor_state().history.can_undo());
}

#[test]
fn scale_inspector_draft_cannot_follow_a_different_native_selection() {
    use op_editor_core::{PropertyFocus, Tool};
    let mut host = WidgetHostNative::new();
    seed(
        &mut host,
        &three_rects(
            [
                (100., 100., 120., 80.),
                (10., 20., 30., 40.),
                (10., 40., 10., 10.),
            ],
            ["first", "second", "other"],
        ),
    );
    host.editor_state_mut().editor_ui.home.hide();
    host.editor_state_mut()
        .set_single_selection(NodeId::new("first"));
    host.apply_selection_tool_shortcut(Tool::Scale);
    assert!(host.apply_text('2'));
    host.editor_state_mut()
        .set_single_selection(NodeId::new("second"));
    host.refresh_layout_scene();
    assert!(!matches!(
        host.editor_state().ui.property_focus,
        Some(PropertyFocus::Scale(_))
    ));
    host.commit_property_focus_if_any();
    assert_eq!(authored_geometry(&host, "first").2, Some(120.0));
    assert_eq!(authored_geometry(&host, "second").2, Some(30.0));
    assert!(!host.editor_state().history.can_undo());
}

#[test]
fn scale_inspector_and_union_handle_edit_the_same_native_multi_selection() {
    use op_editor_core::{selection_scale::ScaleField, PropertyFocus, Tool};
    let mut host = WidgetHostNative::new();
    seed(
        &mut host,
        &three_rects(
            [
                (100.0, 100.0, 100.0, 60.0),
                (231.0, 180.0, 58.0, 40.0),
                (18.0, 42.0, 16.0, 12.0),
            ],
            ["first", "second", "untouched"],
        ),
    );
    host.editor_state_mut().editor_ui.home.hide();
    host.editor_state_mut().viewport.pan_x = 330.0;
    host.editor_state_mut()
        .set_single_selection(NodeId::new("first"));
    host.editor_state_mut()
        .toggle_selection(NodeId::new("second"));
    host.apply_selection_tool_shortcut(Tool::Scale);
    assert_eq!(
        host.editor_state().ui.property_focus,
        Some(PropertyFocus::Scale(ScaleField::Factor))
    );
    assert!(host.editor_state().ui.property_input.is_select_all());
    let original = host.editor_state().doc.clone();
    for ch in "2x".chars() {
        assert!(host.apply_text(ch));
    }
    assert_eq!(host.editor_state().doc, original);
    assert!(host.apply_send());
    assert_eq!(
        authored_geometry(&host, "first"),
        (Some(5.5), Some(40.0), Some(200.0), Some(120.0))
    );
    assert_eq!(
        authored_geometry(&host, "second"),
        (Some(267.5), Some(200.0), Some(116.0), Some(80.0))
    );
    assert_eq!(host.editor_state().history.past.len(), 1);
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().doc, original);
    host.apply_set_tool(Tool::Scale);
    // This compares the two ways of applying exactly 1.5x. A separate
    // Scale gesture case checks grid snapping on fractional pointer deltas.
    let settings = &mut host.editor_state_mut().editor_ui.agent_settings;
    settings.snap_to_pixel_grid = false;
    settings.snap_to_objects = false;
    let (w, h) = (1200.0, 800.0);
    let (left, top, _, _) = host.canvas_region(w, h);
    let (x, y) = (left + 619.0, top + 220.0);
    assert!(host.apply_press(x, y, w, h));
    assert!(host.scale_gesture.is_some());
    assert!(host.apply_cursor_move(x + 94.5, y + 60.0));
    assert_eq!(host.editor_state().doc, original);
    assert!(host.apply_release_with_viewport(w, h));
    assert_eq!(
        authored_geometry(&host, "first"),
        (Some(100.0), Some(100.0), Some(150.0), Some(90.0))
    );
    assert_eq!(
        authored_geometry(&host, "second"),
        (Some(296.5), Some(220.0), Some(87.0), Some(60.0))
    );
    assert_eq!(host.editor_state().history.past.len(), 1);
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().doc, original);
}
