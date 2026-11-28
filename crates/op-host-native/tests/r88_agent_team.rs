//! Native Skia host pointer and AccessKit routing over deterministic team receipts.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use accesskit::{Node, TreeUpdate};
use op_editor_core::agent_team::{
    TeamAssignment, TeamEvent, TeamKind, TeamMemberId, TeamOutcome, TeamUpdate,
};
use op_editor_core::{ChatMessage, EditorState, Locale, NodeId};
use op_editor_ui::widgets::ai_chat_team_navigation::JUMP_ID;
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};

const SAMPLE: &str = include_str!("../../../docs/testing/fixtures/editor-ux-pair.op");

fn render(host: &mut WidgetHostNative, (w, h): (f32, f32), now: u64) {
    host.set_now_ms(now);
    let mut backend = NativeBackend::with_dpi(1.0);
    let mut surface = skia_safe::surfaces::raster_n32_premul((w as i32, h as i32)).unwrap();
    host.paint(
        &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
        w,
        h,
    );
}

fn emit(state: &mut EditorState, id: &TeamMemberId, update: TeamUpdate) {
    assert!(state.chat.record_team_event(TeamEvent::new(
        id.clone(),
        TeamKind::WholeDesignVariants,
        update
    )));
}

fn member(state: &mut EditorState, session: &str, index: usize, name: &str) -> TeamMemberId {
    let id = TeamMemberId {
        session_id: session.into(),
        index,
    };
    emit(
        state,
        &id,
        TeamUpdate::Queued {
            assignment: TeamAssignment {
                name: name.into(),
                color: "#4ECDC4".into(),
                label: "Library".into(),
                tasks: vec!["Library".into()],
                model: Some("fixture-local".into()),
            },
        },
    );
    id
}

fn begin(state: &mut EditorState) {
    state
        .chat
        .messages
        .push(ChatMessage::user("Design a library"));
    state.chat.messages.push(ChatMessage::assistant_streaming());
}

fn find(tree: &TreeUpdate, label: &str) -> Option<(u64, Node)> {
    tree.nodes
        .iter()
        .find(|(_, node)| node.label().is_some_and(|value| value.starts_with(label)))
        .map(|(id, node)| (id.0, node.clone()))
}

#[test]
fn latest_team_stays_reachable_and_stop_focus_recovers_to_the_same_member() {
    for size @ (w, h) in [(1298.0, 1029.0), (820.0, 640.0)] {
        let doc = jian_ops_schema::load_str(SAMPLE).unwrap().value;
        let mut host = WidgetHostNative::new();
        assert!(host.install_imported_state(EditorState::from_document(doc)));
        {
            let state = host.editor_state_mut();
            state.editor_ui.home.hide();
            state.editor_ui.enter_chat_tab();
            state.editor_ui.set_host_locale_override(Some(Locale::EnUs));
            state.set_single_selection(NodeId::new("square-card"));
            state.chat.set_input_text("Keep this draft");
        }
        render(&mut host, size, 1000);
        assert!(find(
            &host.accessibility_tree_update(w, h),
            "Jump to latest agent team"
        )
        .is_none());
        let stopped = {
            let state = host.editor_state_mut();
            begin(state);
            let prior = member(state, "prior-run", 0, "Prior");
            emit(
                state,
                &prior,
                TeamUpdate::Finished {
                    outcome: TeamOutcome::Completed,
                    detail: None,
                },
            );
            state.chat.messages.last_mut().unwrap().streaming = false;
            begin(state);
            let active = member(state, "current-run", 0, "Current A");
            emit(state, &active, TeamUpdate::Started);
            let stopped = member(state, "current-run", 1, "Current B");
            emit(state, &stopped, TeamUpdate::Started);
            emit(
                state,
                &stopped,
                TeamUpdate::Committed {
                    task: "Library".into(),
                    node_ids: vec!["square-card".into()],
                    node_count: 1,
                },
            );
            state.chat.messages.last_mut().unwrap().content =
                "Continued streaming progress. ".repeat(200);
            stopped
        };
        host.mark_editor_state_dirty();
        render(&mut host, size, 1200);
        let before = host.accessibility_tree_update(w, h);
        assert!(
            find(&before, "Current B · Running").is_none(),
            "the transcript is pinned after the roster"
        );
        let (jump, button) = find(&before, "Jump to latest agent team").unwrap();
        assert_eq!(jump, JUMP_ID);
        let bounds = button.bounds().unwrap();
        let point = (
            ((bounds.x0 + bounds.x1) * 0.5) as f32,
            ((bounds.y0 + bounds.y1) * 0.5) as f32,
        );
        let revision = host.editor_state().document_revision();
        let selection = host.editor_state().selection.set.clone();
        host.apply_cursor_move(point.0, point.1);
        assert!(host.apply_press(point.0, point.1, w, h));
        host.apply_release();
        assert!(!host.editor_state().chat.transcript_pinned);
        assert_eq!(host.editor_state().chat.input.text(), "Keep this draft");
        assert!(host.editor_state().chat.pending_team_stops.is_empty());
        let jumped = host.accessibility_tree_update(w, h);
        let (b, _) = find(&jumped, "Current B · Running").unwrap();
        let (stop, _) = find(&jumped, "Stop · Current B").unwrap();
        assert_ne!(stop, find(&jumped, "Stop · Current A").unwrap().0);

        assert!(host.apply_a11y_action(b, true));
        assert!(host.apply_a11y_action(b, false));
        let expanded = find(&host.accessibility_tree_update(w, h), "Current B · Running")
            .unwrap()
            .1;
        assert_eq!(expanded.is_expanded(), Some(true));
        let detail = expanded.description().unwrap();
        assert!(
            detail.contains("current-run/1")
                && detail.contains("fixture-local")
                && detail.contains("Committed")
        );

        host.editor_state_mut()
            .editor_ui
            .parallel_agents_picker_open = true;
        assert!(
            !host.apply_a11y_action(stop, false),
            "modal Run Settings must block a stale team action"
        );
        assert!(host.editor_state().chat.pending_team_stops.is_empty());
        host.editor_state_mut()
            .editor_ui
            .parallel_agents_picker_open = false;
        assert!(host.apply_a11y_action(stop, true));
        assert!(host.apply_a11y_action(stop, false));
        assert_eq!(
            host.editor_state().chat.pending_team_stops.as_slice(),
            std::slice::from_ref(&stopped)
        );
        assert!(
            !host.apply_a11y_action(stop, false),
            "the consumed Stop is no longer a control"
        );
        let pending = host.accessibility_tree_update(w, h);
        assert_eq!(pending.focus.0, b);
        assert!(find(&pending, "Current B · Stop requested").is_some());
        assert!(find(&pending, "Stop · Current A").is_some());

        emit(
            host.editor_state_mut(),
            &stopped,
            TeamUpdate::Finished {
                outcome: TeamOutcome::Stopped,
                detail: None,
            },
        );
        let settled = host.accessibility_tree_update(w, h);
        let (settled_id, stopped_record) = find(&settled, "Current B · Stopped").unwrap();
        assert_eq!(settled_id, b);
        assert!(stopped_record.description().unwrap().contains("Committed"));
        assert!(find(&settled, "Current A · Running").is_some());
        assert_eq!(host.editor_state().document_revision(), revision);
        assert_eq!(host.editor_state().selection.set, selection);
        assert!(!host.editor_state().is_dirty());

        host.editor_state_mut().chat.new_tab();
        assert!(
            !host.apply_a11y_action(b, false),
            "a different tab cannot reactivate a stale member ID"
        );
        assert!(find(
            &host.accessibility_tree_update(w, h),
            "Jump to latest agent team"
        )
        .is_none());
    }
}
