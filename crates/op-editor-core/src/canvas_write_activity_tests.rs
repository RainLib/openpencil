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
