use super::*;

#[test]
fn batch_reveals_together_and_quiescent_pointer_does_not_spin_frames() {
    let mut feedback = CanvasWriteActivity::default();
    feedback.record(
        None,
        vec!["back".into(), "front".into()],
        "Client".into(),
        "#888888".into(),
        5_000,
    );
    assert_eq!(feedback.content_opacity("back", 5_000), 0.0);
    assert_eq!(feedback.content_opacity("back", 5_180), 0.75);
    assert_eq!(feedback.content_opacity("front", 5_180), 0.75);
    assert_eq!(feedback.content_opacity("existing", 5_010), 1.0);
    assert_eq!(feedback.deadline_ms(5_999), Some(6_015));
    assert_eq!(feedback.deadline_ms(6_100), Some(13_000));
    assert_eq!(feedback.cursor(6_100).unwrap().travel(6_100), 1.0);
    assert!(feedback.cursor(13_300).unwrap().opacity(13_300) < 1.0);
    assert!(feedback.cursor(13_550).is_none());
    assert_eq!(feedback.deadline_ms(13_550), None);
}

#[test]
fn page_and_client_boundaries_do_not_teleport_or_replay_stale_nodes() {
    let mut feedback = CanvasWriteActivity::default();
    feedback.record(
        Some("p1".into()),
        vec!["first".into()],
        "A".into(),
        "#888888".into(),
        10,
    );
    feedback.record(
        Some("p1".into()),
        vec!["second".into()],
        "B".into(),
        "#888888".into(),
        30,
    );
    let cursor = feedback.cursor(31).unwrap();
    assert_eq!(cursor.name, "B");
    assert_eq!(cursor.from, None);
    assert!(feedback.highlight_progress("first", 31).is_some());
    feedback.record(
        Some("p2".into()),
        vec!["new-page".into()],
        "B".into(),
        "#888888".into(),
        40,
    );
    assert!(feedback.highlight_progress("first", 41).is_none());
    assert!(feedback.highlight_progress("second", 41).is_none());
    assert_eq!(feedback.cursor(41).unwrap().from, None);
    assert_eq!(feedback.cursor(41).unwrap().target, "new-page");
}

#[test]
fn stacked_children_do_not_reverse_the_cursor_target() {
    let mut feedback = CanvasWriteActivity::default();
    feedback.record(
        None,
        vec!["n11".into(), "n9".into()],
        "MCP Client".into(),
        "#888888".into(),
        15,
    );
    assert_eq!(feedback.cursor(20).unwrap().target, "n11");
    assert!(feedback.highlight_progress("n9", 20).is_some());
}

#[test]
fn modification_inspects_a_real_frame_and_only_reveals_confirmed_new_layers() {
    let mut state = EditorState::from_document(serde_json::from_value(serde_json::json!({
        "version":"2.8", "children":[{"id":"frame","type":"frame","children":[{"type":"rectangle","id":"old"}]}]
    })).unwrap());
    assert!(!state.inspect_canvas_frame("old", "Echo".into(), "#74cdf2".into(), 10));
    assert!(state.inspect_canvas_frame("frame", "Echo".into(), "#74cdf2".into(), 20));
    let activity = state.canvas_write_activity().unwrap();
    let cursor = activity.cursor(50_000).unwrap();
    assert_eq!(
        (cursor.mode, cursor.target.as_str()),
        (CursorMode::Inspect, "frame")
    );
    assert_eq!(activity.deadline_ms(50_000), None);
    assert_eq!(activity.content_opacity("frame", 20), 1.0);
    // A Web receipt may beat the live document to the browser.
    state.commit_canvas_modification("frame".into(), vec!["new".into()], 30);
    state.finish_canvas_modification();
    let inspection = state.take_canvas_modification().unwrap();
    let next = serde_json::from_value(serde_json::json!({
        "version":"2.8","children":[{"id":"frame","type":"frame","children":[{"type":"rectangle","id":"old"},{"type":"rectangle","id":"new"}]}]
    })).unwrap();
    state.replace_document(next);
    state.restore_synced_canvas_modification(inspection, 120);
    let writing = state.canvas_write_activity().unwrap();
    let cursor = writing.cursor(120).unwrap();
    assert_eq!(
        (cursor.mode, cursor.name.as_str(), cursor.target.as_str()),
        (CursorMode::Write, "Echo", "new")
    );
    assert_eq!(cursor.from.as_deref(), Some("frame"));
    assert_eq!(writing.content_opacity("new", 120), 0.0);
    assert_eq!(writing.content_opacity("old", 120), 1.0);
    assert!(writing.cursor(3_000).is_none());
    state.cancel_canvas_modification();
    assert!(state.canvas_write_activity().is_none());
    assert!(state.inspect_canvas_frame("frame", "Echo".into(), "#74cdf2".into(), 4_000));
    state.commit_canvas_modification("old".into(), Vec::new(), 4_055);
    let writing = state.canvas_write_activity().unwrap();
    assert_eq!(writing.cursor(4_060).unwrap().target, "old");
    assert_eq!(writing.content_opacity("old", 4_060), 1.0);
}
