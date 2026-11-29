use std::thread;
use std::time::{Duration, Instant};

use op_editor_core::agent_team::{MemberRecord, MemberStatus, TeamKind, TeamOutcome};
use op_editor_core::{EditorCommand, EditorState, Locale, PenNodeExt};

use super::*;
use crate::chat_session::launch_if_pending;
use crate::design_session::{pump_commands, pump_progress};

#[path = "../../op-host-services/tests/support/variant_models.rs"]
mod mock;
use mock::{evidence_path, LoopbackModel, AZURE, BRIEF, EMBER, WAIT};

fn setup() -> (WidgetHostNative, LoopbackModel, LoopbackModel) {
    let azure = LoopbackModel::new("Azure Library", "#37538C");
    let ember = LoopbackModel::new("Ember Library", "#8C4937");
    let mut host = WidgetHostNative::new();
    let state = host.editor_state_mut();
    *state = EditorState::new();
    state.editor_ui.locale = Locale::EnUs;
    state.editor_ui.agent_settings.builtin_agents = vec![
        azure.config("test:azure", AZURE),
        ember.config("test:ember", EMBER),
    ];
    state.rebuild_chat_models();
    let azure_row = row(state, AZURE);
    let ember_row = row(state, EMBER);
    state.chat.selected_model = azure_row;
    state.chat.agent_team_size = 2;
    state.chat.team_build_separate = true;
    assert!(state.chat.set_version_model(1, Some(ember_row), false));
    (host, azure, ember)
}

fn row(state: &EditorState, model: &str) -> usize {
    state
        .chat
        .available_models
        .iter()
        .position(|entry| entry.builtin_model_id() == Some(model))
        .unwrap()
}

fn start(host: &mut WidgetHostNative) -> Option<DesignSession> {
    host.editor_state_mut().chat.input.set_text(BRIEF);
    assert!(host.editor_state_mut().chat.begin_send());
    let mut chat = None;
    let mut design = None;
    assert!(launch_if_pending(host, &mut chat, &mut design));
    assert!(
        chat.is_none(),
        "whole-design launches do not classify or start chat"
    );
    design
}

fn pump_until(
    host: &mut WidgetHostNative,
    design: &mut Option<DesignSession>,
    mut done: impl FnMut(&WidgetHostNative, &Option<DesignSession>) -> bool,
) {
    let deadline = Instant::now() + WAIT;
    loop {
        pump_commands(host, design, 1000.0, 720.0);
        pump_progress(host, design, Some(0));
        if done(host, design) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "native design session did not settle"
        );
        thread::sleep(Duration::from_millis(4));
    }
}

fn records(host: &WidgetHostNative) -> &[MemberRecord] {
    host.editor_state()
        .chat
        .messages
        .iter()
        .rev()
        .take_while(|msg| msg.role != op_editor_core::ChatRole::User)
        .find(|msg| !msg.team_members.is_empty())
        .map_or(&[], |msg| &msg.team_members)
}

fn result(host: &WidgetHostNative, index: usize, model: &str, title: &str, color: &str) {
    let all = records(host);
    let member = all
        .iter()
        .find(|member| member.kind == TeamKind::WholeDesignVariants && member.id.index == index)
        .unwrap_or_else(|| panic!("missing direction {index}: {all:?}"));
    assert_eq!(member.assignment.model.as_deref(), Some(model));
    assert_eq!(member.assignment.tasks, [BRIEF]);
    assert!(member
        .results
        .iter()
        .any(|result| result.node_ids.is_none() && result.node_count > 0));
    let ids = member
        .results
        .iter()
        .find_map(|result| result.node_ids.as_ref())
        .unwrap();
    let node = host
        .editor_state()
        .active_children()
        .iter()
        .find(|node| ids.iter().any(|id| id == node.id_str()))
        .expect("real native editor document contains the committed ids");
    let json = serde_json::to_string(node).unwrap();
    assert!(json.contains(title) && json.contains(color), "{json}");
    eprintln!(
        "Desktop direction {index} {} model={model} roots={ids:?} title={title} color={color}",
        member.id.session_id
    );
}

#[test]
fn native_models_cross_slots_then_stop_one_member_without_losing_prior_edits() {
    let (mut host, azure, ember) = setup();
    let before = host.editor_state().doc.clone();
    assert!(
        !host.editor_state().is_dirty(),
        "settings edits are not document edits"
    );
    let mut design = start(&mut host);
    assert!(design.is_some());
    pump_until(&mut host, &mut design, |_, design| design.is_none());
    result(&host, 0, AZURE, "Azure Library", "#37538C");
    result(&host, 1, EMBER, "Ember Library", "#8C4937");
    let first = host.editor_state().doc.clone();
    assert_ne!(first, before);
    {
        let variants: Vec<_> = records(&host)
            .iter()
            .filter(|record| record.has_conversation())
            .cloned()
            .collect();
        let [first_member, second_member] = variants.as_slice() else {
            panic!("two real whole-design conversations expected");
        };
        assert!(first_member.narration.contains("Planning"));
        assert!(second_member.narration.contains("Planning"));
        let chat = &mut host.editor_state_mut().chat;
        assert!(chat.select_team_conversation(Some(second_member.id.clone())));
        let messages = chat.transcript_messages();
        assert_eq!(messages[0].content, BRIEF);
        assert_eq!(messages[1].content, second_member.narration);
        assert!(!messages[1]
            .content
            .contains(&format!("• {} ·", first_member.assignment.name)));
        assert!(messages[1]
            .team_members
            .iter()
            .all(|record| record.id == second_member.id
                || record.parent.as_ref() == Some(&second_member.id)));
        assert!(chat.select_team_conversation(None));
    }
    assert_eq!(host.editor_state().doc, first);
    let previous_roots = host.editor_state().active_children().to_vec();

    let row = row(host.editor_state(), EMBER);
    let chat = &mut host.editor_state_mut().chat;
    chat.reset_version_models();
    assert!(chat.set_version_model(0, Some(row), false));
    azure.hold_generation(true);
    ember.hold_generation(true);
    let (azure_before, ember_before) = (azure.calls().len(), ember.calls().len());
    let mut design = start(&mut host);
    pump_until(&mut host, &mut design, |_, _| {
        azure
            .calls()
            .iter()
            .skip(azure_before)
            .any(|call| !call.planner)
            && ember
                .calls()
                .iter()
                .skip(ember_before)
                .any(|call| !call.planner)
    });
    let stopped = records(&host)
        .iter()
        .find(|member| member.kind == TeamKind::WholeDesignVariants && member.id.index == 1)
        .unwrap()
        .id
        .clone();
    assert!(host.editor_state_mut().chat.request_member_stop(&stopped));
    let pending = std::mem::take(&mut host.editor_state_mut().chat.pending_team_stops);
    assert_eq!(pending, [stopped.clone()]);
    assert!(design.as_ref().unwrap().stop_member(&stopped));
    pump_until(&mut host, &mut design, |host, _| {
        records(host).iter().any(|member| {
            member.id == stopped && member.status == MemberStatus::Finished(TeamOutcome::Stopped)
        })
    });
    assert!(records(&host)
        .iter()
        .any(|member| member.kind == TeamKind::WholeDesignVariants
            && member.id.index == 0
            && member.status == MemberStatus::Running));
    ember.hold_generation(false);
    pump_until(&mut host, &mut design, |_, design| design.is_none());
    azure.hold_generation(false);
    result(&host, 0, EMBER, "Ember Library", "#8C4937");
    let roots = host.editor_state().active_children();
    assert_eq!(roots.len(), previous_roots.len() + 1);
    for root in previous_roots {
        assert!(roots.contains(&root));
    }
    azure.assert_transport(AZURE);
    ember.assert_transport(EMBER);
    let state = host.editor_state_mut();
    let after = state.doc.clone();
    let choices = state.chat.version_models(2).to_vec();
    let mut undos = 0;
    while state.doc != first {
        assert!(undos < 16 && state.apply(EditorCommand::Undo));
        undos += 1;
    }
    assert!(undos > 0);
    assert_eq!(state.chat.version_models(2), choices);
    for _ in 0..undos {
        assert!(state.apply(EditorCommand::Redo));
    }
    assert_eq!(state.doc, after);
    if let Some(file) = evidence_path("desktop-after-stop.op") {
        op_host_services::doc_io::save_to_path_without_thumbnails(state, &file).unwrap();
        let reopened =
            op_host_services::doc_io::load_editor_state_without_thumbnails(&file, Locale::EnUs)
                .unwrap();
        assert_eq!(reopened.active_children(), state.active_children());
        assert!(reopened.chat.version_models(2).iter().all(Option::is_none));
    }
    eprintln!(
        "Desktop stopped direction 1; {} document undo/redo steps preserve the model choices.",
        undos
    );
}

#[test]
fn native_rejects_disabled_or_foreign_epoch_slot_before_worker_start() {
    let (mut host, azure, ember) = setup();
    let state = host.editor_state_mut();
    assert!(
        resolve_version_models(state, state.chat.version_models(2), Some(123), false).is_none()
    );
    state.editor_ui.agent_settings.builtin_agents[1].enabled = false;
    state.doc = EditorState::starter().doc;
    let before = state.doc.clone();
    assert!(start(&mut host).is_none());
    let state = host.editor_state();
    assert_eq!(
        state.doc, before,
        "invalid selection must not clear the starter"
    );
    let bubble = state.chat.messages.last().unwrap();
    assert!(!bubble.streaming && bubble.content.contains("unavailable in this session"));
    assert!(azure.calls().is_empty());
    assert!(ember.calls().is_empty());
}

#[test]
fn native_sequential_route_skips_a_queued_direction_and_lands_the_others_in_order() {
    let (mut host, azure, ember) = setup();
    assert!(host.editor_state_mut().set_sequential_exploration(3, false));
    azure.hold_generation(true);
    let mut design = start(&mut host);
    pump_until(&mut host, &mut design, |host, _| {
        records(host)
            .iter()
            .any(|m| m.kind == TeamKind::WholeDesignVariants && m.id.index == 2)
            && azure.calls().iter().any(|call| !call.planner)
    });
    let queued = records(&host)
        .iter()
        .find(|m| m.kind == TeamKind::WholeDesignVariants && m.id.index == 1)
        .unwrap();
    assert_eq!(queued.status, MemberStatus::Queued);
    let stopped = queued.id.clone();
    assert!(ember.calls().is_empty());
    assert!(host.editor_state_mut().chat.request_member_stop(&stopped));
    let pending = std::mem::take(&mut host.editor_state_mut().chat.pending_team_stops);
    assert_eq!(pending, [stopped.clone()]);
    assert!(design.as_ref().unwrap().stop_member(&stopped));
    azure.hold_generation(false);
    pump_until(&mut host, &mut design, |_, design| design.is_none());
    assert!(ember.calls().is_empty());
    result(&host, 0, AZURE, "Azure Library", "#37538C");
    result(&host, 2, AZURE, "Azure Library", "#37538C");
    assert!(records(&host).iter().any(|record| record.id == stopped
        && record.status == MemberStatus::Finished(TeamOutcome::Stopped)));
    let boards = host.editor_state().active_children();
    assert_eq!(boards.len(), 2);
    let evidence = serde_json::to_string(&host.editor_state().doc).unwrap();
    assert!(evidence.contains("Direction A") && evidence.contains("Direction C"));
    if let Some(path) = evidence_path("native-sequential.op") {
        std::fs::write(path, &evidence).unwrap();
    }
}

#[test]
fn native_style_exploration_uses_the_previous_committed_layers_on_the_override() {
    let (mut host, azure, ember) = setup();
    assert!(host.editor_state_mut().set_sequential_exploration(2, false));
    host.editor_state_mut().chat.iteration_mode = op_editor_core::chat::IterationMode::Style;
    let mut design = start(&mut host);
    pump_until(&mut host, &mut design, |_, design| design.is_none());
    result(&host, 0, AZURE, "Azure Library", "#37538C");
    result(&host, 1, EMBER, "Azure Library", "#8C4937");
    assert!(azure.calls().iter().all(|call| !call.uses_predecessor));
    let calls = ember.calls();
    assert!(calls.iter().any(|call| call.planner));
    assert!(calls.iter().any(|call| !call.planner));
    assert!(calls
        .iter()
        .all(|call| call.uses_predecessor && call.inherits_azure_content));
}
