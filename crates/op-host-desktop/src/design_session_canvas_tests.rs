use super::super::{pump_commands, DesignSession};
use op_editor_core::EditorCommand;
use op_editor_host_core::design::{DesignCmdOp, DesignCmdReq, DesignDelta};
use op_host_native::WidgetHostNative;
use std::sync::mpsc;

#[test]
fn design_session_canvas_acknowledges_while_revealing_and_preserves_manual_camera() {
    use op_editor_core::{agent_indicators, command::CanvasLayerIds, NodeId};
    let _guard = agent_indicators::test_guard();
    let (_delta_tx, delta_rx) = mpsc::channel::<DesignDelta>();
    let (cmd_tx, cmd_rx) = mpsc::channel::<DesignCmdReq>();
    let mut host = WidgetHostNative::new();
    let state = host.editor_state_mut();
    state.doc.children.clear();
    state.editor_ui.workspace.visible = false;
    state.editor_ui.home.visible = false;
    assert!(state.editor_ui.professional_canvas_visible());
    let initial_camera = state.viewport;
    let session =
        DesignSession::from_channels(delta_rx, cmd_rx).with_canvas_authoring(host.document_epoch());
    agent_indicators::confirm_cursor_agent(session.indicator_epoch(), "#4ECDC4", "Agent");
    let mut current = Some(session);
    let publish = |id: &str, abort| {
        let node = serde_json::from_value(serde_json::json!({
            "type": "frame", "id": id, "width": 300, "height": 200, "layout": "none"
        }))
        .unwrap();
        let (ack, receive) = mpsc::sync_channel(1);
        cmd_tx
            .send(DesignCmdReq {
                op: DesignCmdOp::Apply(EditorCommand::InsertCanvasLayers {
                    nodes: vec![node],
                    parent_id: NodeId::NONE,
                    page_id: None,
                    ids: CanvasLayerIds::Authored {
                        replace_empty_root: false,
                    },
                }),
                target_page_id: None,
                member_abort: abort,
                ack,
            })
            .unwrap();
        receive
    };
    let first = publish("first", None);
    assert!(pump_commands(&mut host, &mut current, 1440.0, 900.0));
    assert!(first.try_recv().unwrap().applied);
    assert!(agent_indicators::snapshot().reveals.contains_key("first"));
    assert_eq!(host.editor_state().viewport, initial_camera);
    host.editor_state_mut().viewport.zoom = 0.5;
    host.editor_state_mut().viewport.pan_x = 400.0;
    let manual_camera = host.editor_state().viewport;
    let second = publish("second", None);
    // The first reveal is still live when the second write is acknowledged.
    assert!(agent_indicators::snapshot().reveals.contains_key("first"));
    assert!(pump_commands(&mut host, &mut current, 1440.0, 900.0));
    assert!(second.try_recv().unwrap().applied);
    assert_eq!(host.editor_state().viewport, manual_camera);
    let scheduled = agent_indicators::snapshot();
    assert!(
        scheduled.reveals["second"]
            >= scheduled.reveals["first"] + agent_indicators::REVEAL_STAGGER_MS
    );

    let abort = op_orchestrator::AbortFlag::new();
    let cancelled = publish("cancelled", Some(abort.clone()));
    abort.set();
    assert!(!pump_commands(&mut host, &mut current, 1440.0, 900.0));
    assert!(!cancelled.try_recv().unwrap().applied);
    assert!(!agent_indicators::snapshot()
        .reveals
        .contains_key("cancelled"));
    assert_eq!(host.editor_state().active_children().len(), 2);
    assert!(host.editor_state_mut().undo());
    assert_eq!(host.editor_state().active_children().len(), 1);
    assert!(host.editor_state_mut().redo());
    assert_eq!(host.editor_state().active_children().len(), 2);
    drop(current);
    assert!(agent_indicators::snapshot().cursor_agent.is_none());
}
