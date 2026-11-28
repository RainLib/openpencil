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
