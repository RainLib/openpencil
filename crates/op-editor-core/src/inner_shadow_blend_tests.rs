use super::*;

fn editor() -> EditorState {
    let doc = jian_ops_schema::load_str(
        r##"{"version":"1.0.0","children":[
          {"type":"rectangle","id":"target","width":120,"height":80,"effects":[
            {"type":"shadow","inner":false,"visible":false,"blendMode":"normal","offsetX":-3,"offsetY":9,"blur":7,"spread":2,"color":"#33669940"},
            {"type":"blur","radius":9},
            {"type":"shadow","inner":true,"visible":true,"offsetX":6,"offsetY":13,"blur":8,"spread":4,"color":"#E23F74A6"},
            {"type":"shader","preset":"ascii"}
          ]},
          {"type":"rectangle","id":"locked","locked":true,"width":120,"height":80,"effects":[
            {"type":"shadow","offsetX":0,"offsetY":4,"blur":4,"spread":0,"color":"#00000040"}
          ]}
        ]}"##,
    )
    .unwrap()
    .value;
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    state.set_single_selection(NodeId::new("target"));
    state
}

fn effects(state: &EditorState) -> &[PenEffect] {
    crate::fills::node_effects(state.selected_node().unwrap())
}

fn command(id: &str, index: u32, mode: BlendMode) -> EditorCommand {
    EditorCommand::SetEffectBlendMode {
        node_id: NodeId::new(id),
        index,
        mode,
    }
}

#[test]
fn blend_command_changes_only_the_indexed_shadow_and_normal_is_sparse() {
    let mut state = editor();
    let baseline = state.doc.clone();
    let revision = state.document_revision();
    let history = state.history.past.len();
    for row in [0, 2] {
        assert!(!state.apply(command("target", row, BlendMode::Normal)));
    }
    assert_eq!(state.doc, baseline, "explicit and absent Normal are no-ops");
    assert_eq!(state.document_revision(), revision);
    assert_eq!(state.history.past.len(), history);

    let mut expected = effects(&state).to_vec();
    for (row, mode) in [(0, BlendMode::Multiply), (2, BlendMode::LinearDodge)] {
        let PenEffect::Shadow(shadow) = &mut expected[row] else {
            panic!("fixture row must be a shadow");
        };
        shadow.blend_mode = Some(mode.clone());
        assert!(state.apply(command("target", row as u32, mode)));
        assert_eq!(effects(&state), expected.as_slice());
    }
    assert!(state.apply(command("target", 0, BlendMode::Normal)));
    let reset = at(&state, 0).unwrap();
    assert!(reset.blend_mode.is_none());
    assert_eq!(
        (reset.visible, reset.inner, reset.blur, reset.spread),
        (Some(false), Some(false), 7.0, 2.0)
    );
    assert!(serde_json::to_value(reset)
        .unwrap()
        .get("blendMode")
        .is_none());
    assert_eq!(
        state.history.past.len(),
        history,
        "raw command delegates history"
    );
}

#[test]
fn blend_command_rejects_missing_unsupported_locked_and_collab_targets() {
    let mut state = editor();
    let baseline = state.doc.clone();
    let revision = state.document_revision();
    let history = state.history.past.len();
    for (id, row) in [
        ("target", 1),
        ("target", 3),
        ("target", u32::MAX),
        ("missing", 0),
        ("locked", 0),
    ] {
        assert!(!state.apply(command(id, row, BlendMode::Screen)));
    }
    let valid = command("target", 2, BlendMode::Screen);
    assert_eq!(
        valid.collab_gate_action(),
        CollabGateAction::Document(CollabDocumentMutation::Unsupported(
            CollabUnsupportedFeature::Effects
        ))
    );
    assert!(open(&mut state, 2));
    state.editor_ui.collab.phase = crate::CollabConnectionPhase::Active;
    state.editor_ui.collab.authenticated = Some(crate::AuthenticatedCollabSession {
        session_name: "Effect test".into(),
        role: crate::CollabUiRole::Editor,
        share_endpoint: None,
    });
    assert!(!set_blend_mode(&mut state, BlendMode::Screen));
    assert!(!state.apply(valid));
    assert_eq!(state.doc, baseline);
    assert_eq!(state.document_revision(), revision);
    assert_eq!(state.history.past.len(), history);
}

#[test]
fn inspected_shadow_blends_have_one_undo_and_redo_with_exact_values() {
    for (row, shadow_kind, initial) in [
        (0, EffectInspectorKind::DropShadow, Some(BlendMode::Normal)),
        (2, EffectInspectorKind::InnerShadow, None),
    ] {
        let mut state = editor();
        assert!(open(&mut state, row));
        assert_eq!(blend_mode(&state), initial.as_ref());
        assert_eq!(
            live_owner(&state).unwrap().blend_picker,
            EffectBlendPicker::Idle
        );
        for mode in [
            BlendMode::Multiply,
            BlendMode::Screen,
            BlendMode::LinearBurn,
            BlendMode::LinearDodge,
            BlendMode::Normal,
        ] {
            let before = state.doc.clone();
            let history = state.history.past.len();
            let mut expected = effects(&state).to_vec();
            let PenEffect::Shadow(active) = &mut expected[row] else {
                panic!("fixture row must be a shadow");
            };
            active.blend_mode = if mode == BlendMode::Normal {
                None
            } else {
                Some(mode.clone())
            };
            let inspector = state.ui.inner_shadow_inspector.as_mut().unwrap();
            inspector.type_picker = EffectTypePicker::Trigger;
            inspector.blend_picker = EffectBlendPicker::Menu {
                highlight: 15,
                top: 6,
            };
            assert!(set_blend_mode(&mut state, mode.clone()));
            assert_eq!(effects(&state), expected.as_slice());
            assert_eq!(state.history.past.len(), history + 1);
            assert_eq!(
                live_owner(&state).unwrap().blend_picker,
                EffectBlendPicker::Idle
            );
            let after = state.doc.clone();
            let revision = state.document_revision();
            assert!(!set_blend_mode(&mut state, mode));
            assert_eq!(state.document_revision(), revision);

            state
                .ui
                .inner_shadow_inspector
                .as_mut()
                .unwrap()
                .blend_picker = EffectBlendPicker::Trigger;
            assert!(state.undo());
            assert_eq!(state.doc, before);
            assert_eq!(index(&state), Some(row));
            assert_eq!(kind(&state), Some(shadow_kind));
            assert_eq!(
                live_owner(&state).unwrap().blend_picker,
                EffectBlendPicker::Idle
            );
            assert_eq!(
                live_owner(&state).unwrap().type_picker,
                EffectTypePicker::Idle
            );
            assert!(state.redo());
            assert_eq!(state.doc, after);
            assert_eq!(index(&state), Some(row));
            assert_eq!(kind(&state), Some(shadow_kind));
            assert_eq!(
                live_owner(&state).unwrap().blend_picker,
                EffectBlendPicker::Idle
            );
            assert_eq!(state.history.past.len(), history + 1);
        }
    }
}

#[test]
fn inspected_blend_does_not_write_from_an_unsupported_or_stale_owner() {
    fn assert_rejected(state: &mut EditorState) {
        let before = state.doc.clone();
        let history = state.history.past.len();
        let revision = state.document_revision();
        assert!(blend_mode(state).is_none());
        assert!(!set_blend_mode(state, BlendMode::Multiply));
        assert_eq!(state.doc, before);
        assert_eq!(state.history.past.len(), history);
        assert_eq!(state.document_revision(), revision);
    }

    let mut state = editor();
    for row in [1, 3] {
        assert!(open(&mut state, row));
        assert_rejected(&mut state);
    }
    assert!(open(&mut state, 0));
    state.mark_document_changed();
    assert_rejected(&mut state);
    assert!(open(&mut state, 0));
    state.document_generation += 1;
    assert_rejected(&mut state);
    assert!(open(&mut state, 0));
    state.set_single_selection(NodeId::new("locked"));
    assert!(!open(&mut state, 0));
    assert_rejected(&mut state);

    let other_page = state.add_page().unwrap();
    assert!(state.set_active_page(0));
    state.set_single_selection(NodeId::new("target"));
    assert!(open(&mut state, 0));
    assert!(state.set_active_page(other_page));
    assert_rejected(&mut state);
}

#[test]
fn blend_history_does_not_resurrect_closed_cards_or_bind_other_history() {
    let mut state = editor();
    assert!(open(&mut state, 2));
    assert!(set_blend_mode(&mut state, BlendMode::Screen));
    assert!(commit_param(&mut state, 2, EffectField::Blur, 15.0));
    assert!(state.undo());
    assert!(
        state.ui.inner_shadow_inspector.is_none(),
        "ordinary blur edit"
    );
    assert_eq!(at(&state, 2).unwrap().blend_mode, Some(BlendMode::Screen));
    assert!(state.undo());
    assert!(
        state.ui.inner_shadow_inspector.is_none(),
        "closed before blend undo"
    );
    assert!(state.redo());
    assert!(
        state.ui.inner_shadow_inspector.is_none(),
        "closed before blend redo"
    );

    let mut state = editor();
    assert!(open(&mut state, 2));
    assert!(set_blend_mode(&mut state, BlendMode::Screen));
    assert!(open(&mut state, 0));
    assert!(state.undo());
    assert!(
        state.ui.inner_shadow_inspector.is_none(),
        "another row was inspected"
    );
}

#[test]
fn blend_history_requires_an_unchanged_shadow_and_siblings() {
    for row in [0, 2] {
        let mut state = editor();
        assert!(open(&mut state, 2));
        assert!(set_blend_mode(&mut state, BlendMode::LinearBurn));
        // Simulate mismatched content at a matching history revision.
        let PenNode::Rectangle(rect) = &mut state.active_children_mut()[0] else {
            panic!("fixture rectangle missing");
        };
        let PenEffect::Shadow(shadow) = &mut rect.container.effects.as_mut().unwrap()[row] else {
            panic!("fixture shadow missing");
        };
        shadow.offset_x += 1.0;
        assert_eq!(index(&state), Some(2));
        assert!(state.undo());
        assert!(state.ui.inner_shadow_inspector.is_none());
    }
}

#[test]
fn changing_shadow_kind_resets_blend_without_losing_the_blend_undo_edge() {
    let mut state = editor();
    assert!(open(&mut state, 2));
    assert!(set_blend_mode(&mut state, BlendMode::Screen));
    assert!(set_kind(&mut state, EffectInspectorKind::DropShadow));
    assert!(blend_mode(&state).is_none());
    assert_eq!(kind(&state), Some(EffectInspectorKind::DropShadow));
    assert!(state.undo());
    assert_eq!(kind(&state), Some(EffectInspectorKind::InnerShadow));
    assert_eq!(blend_mode(&state), Some(&BlendMode::Screen));
    assert!(state.undo());
    assert_eq!(kind(&state), Some(EffectInspectorKind::InnerShadow));
    assert!(blend_mode(&state).is_none());
}
