//! Per-subtask replay regressions for the concurrent screen-group executor.

use super::*;

const TWO_GROUP_MULTI_SUBTASK_PLAN_JSON: &str = r##"{
  "sharedContext": {}, "rootFrame": { "id": "root", "name": "App", "width": 390, "height": 844,
                 "layout": "vertical", "gap": 0,
                 "fill": [{ "type": "solid", "color": "#FFFFFF" }] },
  "subtasks": [
    { "id": "search-one", "label": "Search One", "screen": "Search",
      "region": { "width": 390, "height": 200 } },
    { "id": "search-two", "label": "Search Two", "screen": "Search",
      "region": { "width": 390, "height": 200 } },
    { "id": "library-one", "label": "Library One", "screen": "Library",
      "region": { "width": 390, "height": 200 } }
  ]
}"##;

#[test]
fn successful_subtask_replays_before_its_group_finishes_and_groups_can_interleave() {
    use op_editor_core::agent_team::{TeamKind, TeamOutcome, TeamUpdate};
    // Initial polling starts Search One and Library One. Search One finishes
    // first; Search Two then stays slow while Library lands between the two
    // Search commits. Whole-group buffering would instead produce l1,s1,s2.
    let llm = DelayedLlm::new(vec![
        (0, TWO_GROUP_MULTI_SUBTASK_PLAN_JSON.into()),
        (1, node_json("s1")),
        (4, node_json("l1")),
        (12, node_json("s2")),
    ]);
    let mut sink = VecDocSink::new();
    let mut receipts = Vec::new();
    let mut request = req_with_concurrency(2);
    request.model = Some("scripted-model".into());

    futures::executor::block_on(Orchestrator::new().run(
        request,
        &mut sink,
        &llm,
        &mut |event| {
            if let Progress::Team(event) = event {
                eprintln!("screen team {}", serde_json::to_string(&event).unwrap());
                receipts.push(event);
            }
        },
        &AbortFlag::new(),
        &stub_providers(),
    ))
    .expect("two-group concurrent run ok");

    assert_eq!(
        insert_marker_order(&sink.applied, &["s1", "l1", "s2"]),
        vec!["s1", "l1", "s2"],
        "Search One must commit before its slow sibling finishes, while Library may interleave"
    );
    let session = &receipts[0].member.session_id;
    assert!(receipts.iter().all(|event| {
        event.kind == TeamKind::ScreenSplit && event.member.session_id == *session
    }));
    let search: Vec<_> = receipts
        .iter()
        .filter(|event| event.member.index == 0)
        .map(|event| &event.update)
        .collect();
    assert!(matches!(search.as_slice(), [
        TeamUpdate::Queued { assignment },
        TeamUpdate::Started,
        TeamUpdate::Committed { task: first, node_ids, .. },
        TeamUpdate::Committed { task: second, .. },
        TeamUpdate::Finished { outcome: TeamOutcome::Completed, .. },
    ] if assignment.model.as_deref() == Some("scripted-model")
        && assignment.tasks == ["Search One", "Search Two"]
        && first == "Search One" && second == "Search Two" && !node_ids.is_empty()));
    let starts = receipts
        .iter()
        .filter(|event| matches!(event.update, TeamUpdate::Started))
        .count();
    assert_eq!(starts, 2);
}

fn marker_insert_count(commands: &[EditorCommand], marker: &str) -> usize {
    commands
        .iter()
        .map(|command| match command {
            EditorCommand::InsertSubtree { nodes, .. } => {
                usize::from(nodes.iter().any(|node| contains_text(node, marker)))
            }
            EditorCommand::Batch { commands } => marker_insert_count(commands, marker),
            _ => 0,
        })
        .sum()
}

#[test]
fn stopping_one_screen_worker_preserves_earlier_commits_and_other_screens() {
    use op_editor_core::agent_team::{TeamOutcome, TeamUpdate};
    let llm = DelayedLlm::new(vec![
        (0, TWO_GROUP_MULTI_SUBTASK_PLAN_JSON.into()),
        (1, node_json("first-search")),
        (6, node_json("sibling-library")),
        (40, node_json("must-not-land")),
    ]);
    let mut sink = VecDocSink::new();
    let abort = AbortFlag::new();
    let mut stopped_id = None;
    let mut end_states = Vec::new();
    futures::executor::block_on(Orchestrator::new().run(
        req_with_concurrency(2),
        &mut sink,
        &llm,
        &mut |event| {
            if let Progress::Team(event) = event {
                eprintln!(
                    "screen cancellation {}",
                    serde_json::to_string(&event).unwrap()
                );
                match &event.update {
                    TeamUpdate::Committed { task, .. } if task == "Search One" => {
                        assert!(abort.stop_member(&event.member));
                        stopped_id = Some(event.member);
                    }
                    TeamUpdate::Finished { outcome, .. } => {
                        end_states.push((event.member.index, *outcome))
                    }
                    _ => {}
                }
            }
        },
        &abort,
        &stub_providers(),
    ))
    .expect("sibling and earlier search work should land");
    assert_eq!(marker_insert_count(&sink.applied, "first-search"), 1);
    assert_eq!(marker_insert_count(&sink.applied, "sibling-library"), 1);
    assert_eq!(marker_insert_count(&sink.applied, "must-not-land"), 0);
    assert!(!abort.is_set(), "stop must not cancel the turn");
    assert!(end_states.contains(&(0, TeamOutcome::Stopped)));
    assert!(end_states.contains(&(1, TeamOutcome::Completed)));
    assert!(
        !abort.stop_member(&stopped_id.unwrap()),
        "closed sessions cannot be stopped again"
    );
}

#[test]
fn failed_subtask_does_not_replay_or_duplicate_prior_group_buffer() {
    let blocked = || LlmError {
        message: "content blocked by policy".into(),
        aborted: false,
    };
    let llm = ScriptedLlm::new(vec![
        ScriptResponse::Text(TWO_GROUP_MULTI_SUBTASK_PLAN_JSON.into()),
        ScriptResponse::Text(node_json("s1")),
        ScriptResponse::Text(node_json("l1")),
        ScriptResponse::Fail(blocked()),
        // The policy failure is non-retryable and must skip salvage.
    ]);
    let mut sink = VecDocSink::new();

    let summary = futures::executor::block_on(Orchestrator::new().run(
        req_with_concurrency(2),
        &mut sink,
        &llm,
        &mut |_| {},
        &AbortFlag::new(),
        &stub_providers(),
    ))
    .expect("partial failure must not abort sibling groups");

    assert_eq!(marker_insert_count(&sink.applied, "s1"), 1);
    assert_eq!(marker_insert_count(&sink.applied, "l1"), 1);
    assert_eq!(marker_insert_count(&sink.applied, "s2"), 0);
    assert!(summary
        .subtasks
        .iter()
        .any(|outcome| outcome.id == "search-two" && outcome.node_count == 0));
}
