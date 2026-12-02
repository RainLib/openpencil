//! Generator section: layout agreement, status resolution, and the
//! panel's commit / action paths on a host without a runtime (the only
//! runtime lives in op-mcp; its end-to-end tests are there).

use jian_ops_schema::node::PenNode;
use op_editor_core::generator::{GeneratorError, GeneratorRequest, GENERATOR_STARTERS};
use op_editor_core::{EditorState, NodeId, PropertyFocus};

use super::*;
use crate::widgets::PropertyPanel;

fn one_rect(_: &GeneratorRequest<'_>) -> Result<Vec<PenNode>, GeneratorError> {
    Ok(vec![serde_json::from_value(serde_json::json!({
        "type": "rectangle", "id": "x", "width": 10, "height": 10
    }))
    .unwrap()])
}

fn state_with_starter() -> (EditorState, NodeId) {
    let mut state = EditorState::new();
    let id = state
        .insert_generator_starter(&GENERATOR_STARTERS[0], Some(one_rect))
        .expect("inserted");
    (state, id)
}

#[test]
fn selected_generator_gets_a_summary_with_every_param() {
    let (state, id) = state_with_starter();
    let panel = PropertyPanel::for_selection(&state).expect("panel");
    let summary = panel
        .snapshot
        .generator
        .as_ref()
        .expect("generator summary");
    assert_eq!(summary.node_id, id);
    assert_eq!(summary.params.len(), 5);
    assert_eq!(summary.params[0].label, "Title");
    let rows = summary.rows();
    assert_eq!(rows.count, 5);
    assert_eq!(rows.bool_mask, 1 << 4, "showValues is the only boolean");
}

#[test]
fn input_and_action_rects_follow_the_row_shapes() {
    let (state, _) = state_with_starter();
    let panel = PropertyPanel::for_selection(&state).expect("panel");
    let mut rows = panel.snapshot.generator.as_ref().unwrap().rows();
    rows.can_run = true;
    let mut inputs = Vec::new();
    push_generator_input_rects(&mut inputs, rows, 0.0, 100.0, 260.0);
    let mut actions = Vec::new();
    push_generator_action_rects(&mut actions, rows, 0.0, 100.0, 260.0);
    let focuses: Vec<_> = inputs.iter().map(|(focus, _)| *focus).collect();
    assert_eq!(
        focuses,
        (0..4)
            .map(PropertyFocus::GeneratorParam)
            .collect::<Vec<_>>()
    );
    assert!(actions
        .iter()
        .any(|(action, _)| *action == PropertyPanelAction::ToggleGeneratorParam(4)));
    let bottom = actions
        .iter()
        .map(|(_, rect)| rect.origin.y + rect.size.y)
        .fold(0.0f32, f32::max);
    assert!(bottom <= 100.0 + generator_section_height(rows));
    // Every rect stays below the section's own header + notes.
    assert!(inputs.iter().all(|(_, rect)| rect.origin.y > 100.0));
}

#[test]
fn panel_walkers_include_the_generator_rows() {
    let (state, _) = state_with_starter();
    let panel = PropertyPanel::for_selection(&state).expect("panel");
    let rect = crate::Rect::xywh(0.0, 0.0, 260.0, 4000.0);
    let mut sections = panel.visible_sections();
    sections.generator.as_mut().unwrap().can_run = true;
    let editable = crate::widgets::property_panel_input_layout::editable_input_rects(
        rect,
        sections,
        &panel.snapshot.fills,
        &panel.snapshot.effects,
    );
    assert!(editable
        .iter()
        .any(|(focus, _)| *focus == PropertyFocus::GeneratorParam(2)));
}

#[test]
fn without_a_runtime_edits_are_not_offered_and_the_doc_is_unchanged() {
    let (mut state, _) = state_with_starter();
    let doc = serde_json::to_string(&state.doc).unwrap();
    commit_param(&mut state, 2, "4");
    apply_generator_action(&mut state, &PropertyPanelAction::RegenerateGenerator);
    apply_generator_action(&mut state, &PropertyPanelAction::ToggleGeneratorParam(4));
    assert_eq!(serde_json::to_string(&state.doc).unwrap(), doc);
    let panel = PropertyPanel::for_selection(&state).expect("panel");
    let rows = panel.snapshot.generator.as_ref().unwrap().rows();
    let mut inputs = Vec::new();
    push_generator_input_rects(&mut inputs, rows, 0.0, 100.0, 260.0);
    assert!(inputs.is_empty());
    let mut actions = Vec::new();
    push_generator_action_rects(&mut actions, rows, 0.0, 100.0, 260.0);
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].0, PropertyPanelAction::DetachGenerator);
    assert!(state.ui.generator_error.is_none());
}

#[test]
fn detach_needs_no_runtime_and_removes_the_section() {
    let (mut state, _) = state_with_starter();
    apply_generator_action(&mut state, &PropertyPanelAction::DetachGenerator);
    let panel = PropertyPanel::for_selection(&state).expect("panel");
    assert!(panel.snapshot.generator.is_none());
    assert!(state.undo());
    let panel = PropertyPanel::for_selection(&state).expect("panel");
    assert!(panel.snapshot.generator.is_some());
}

fn pending_runner(_: &GeneratorRequest<'_>) -> Result<Vec<PenNode>, GeneratorError> {
    Err(GeneratorError::Pending)
}

#[test]
fn a_run_waiting_on_the_daemon_shows_running_not_failed() {
    let (mut state, id) = state_with_starter();
    assert_eq!(
        state.regenerate_generator(&id, Some(pending_runner)),
        Err(GeneratorError::Pending)
    );
    let node = op_editor_core::walkers::find_node(state.active_children(), &id).unwrap();
    let summary = summary_with_runner(&state, node, true).unwrap();
    assert_eq!(summary.status, Some(GeneratorStatus::Running));
    assert!(!summary.can_run);
    assert!(state.ui.generator_error.is_none());
}

#[test]
fn without_a_runtime_the_status_is_read_only() {
    // Test processes never install a runner: this is the browser before
    // (or without) the daemon's `generators` capability.
    assert!(op_editor_core::generator::installed_generator_runner().is_none());
    let (state, _) = state_with_starter();
    let panel = PropertyPanel::for_selection(&state).expect("panel");
    let summary = panel.snapshot.generator.as_ref().unwrap();
    assert_eq!(summary.status, Some(GeneratorStatus::ReadOnly));
}

#[test]
fn an_imported_pen_script_has_no_generation_controls_even_with_a_runner() {
    let explain = PenScriptFallback {
        script_uri: Some("./chart.js".into()),
    }
    .to_explain();
    let frame: PenNode = serde_json::from_value(serde_json::json!({
        "type": "frame", "id": "static", "width": 64, "height": 48, "explain": explain
    }))
    .unwrap();
    let summary = summary_with_runner(&EditorState::new(), &frame, true).unwrap();
    assert_eq!(
        summary.pen_script.as_ref().unwrap().script_uri.as_deref(),
        Some("./chart.js")
    );
    let rows = summary.rows();
    let mut actions = Vec::new();
    push_generator_action_rects(&mut actions, rows, 0.0, 100.0, 260.0);
    assert!(actions.is_empty());
    let mut inputs = Vec::new();
    push_generator_input_rects(&mut inputs, rows, 0.0, 100.0, 260.0);
    assert!(inputs.is_empty());
}
