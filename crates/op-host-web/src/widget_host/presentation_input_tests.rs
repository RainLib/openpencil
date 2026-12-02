//! Regress the Web host's inverse device transform and live Play ownership.

use super::WidgetHost;
use op_editor_core::EditorState;
use op_preview_core::PreviewSession;

const SOURCE: &str =
    include_str!("../../../op-preview-core/tests/fixtures/motion/routed_shader_clock.op");

fn remembered(session: &PreviewSession) -> bool {
    session
        .debug_snapshot()
        .state
        .iter()
        .any(|row| row.key == "remembered" && row.value.as_bool() == Some(true))
}

#[test]
fn r6_web_play_routes_a_bound_control_and_both_authored_buttons() {
    let mut host = WidgetHost::new();
    host.editor_state =
        EditorState::from_document(jian_ops_schema::load_str(SOURCE).unwrap().value);
    let authored = host.editor_state.doc.clone();
    let camera = host.editor_state.viewport;
    let (w, h) = (1298.0, 1029.0);
    host.editor_state.editor_ui.enter_preview();
    host.preview = Some(
        PreviewSession::enter(
            &authored,
            (w, h),
            &Default::default(),
            0,
            false,
            false,
            jian_core::layout::measure::default_backend(),
            1_000,
        )
        .unwrap(),
    );
    host.initialize_device_preview(w, h);
    host.preview.as_mut().unwrap().begin_lifecycle(1_000);

    let click = |host: &mut WidgetHost, x, y| {
        let frame = host.preview_device_frame.as_ref().expect("phone geometry");
        let x = frame.content_origin.x + x * frame.fit;
        let y = frame.content_origin.y + y * frame.fit;
        assert!(host.apply_press(x, y, w, h));
        assert!(host.apply_release_with_viewport(w, h));
    };
    host.set_clocks(1_600, 0);
    click(&mut host, 268.0, 312.0);
    assert!(remembered(host.preview.as_ref().unwrap()));
    host.set_clocks(1_650, 0);
    click(&mut host, 160.0, 432.0);
    let session = host.preview.as_mut().unwrap();
    assert!(session.reconcile(1_650).switched);
    assert_eq!(session.framed_root().unwrap().0, "screen-b");
    session.set_now_ms(2_600);
    host.set_clocks(2_600, 0);
    host.on_preview_screen_switched(w, h);
    click(&mut host, 160.0, 432.0);
    let session = host.preview.as_mut().unwrap();
    assert!(session.reconcile(2_600).switched);
    assert_eq!(session.framed_root().unwrap().0, "screen-a");
    assert!(remembered(session));
    assert_eq!(host.editor_state.viewport, camera);
    assert_eq!(host.editor_state.doc, authored);
}
