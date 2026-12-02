use super::*;
use crate::test_support::{rect, state_with};

fn selected() -> EditorState {
    let mut state = state_with(vec![
        rect("first", "A", 0.0, 0.0, 120.0, 80.0),
        rect("other", "B", 0.0, 0.0, 40.0, 40.0),
    ]);
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    state.set_single_selection(NodeId::new("first"));
    state
}

#[test]
fn inner_shadow_fields_preserve_subtype_and_siblings_and_commit_one_undo_each() {
    let mut state = selected();
    assert!(state.add_drop_shadow_to_selected());
    assert!(state.add_inner_shadow_to_selected());
    assert!(open(&mut state, 1));
    let baseline = state.doc.clone();
    let outer = crate::fills::node_effects(state.selected_node().unwrap())[0].clone();
    let history = state.history.past.len();
    assert!(!commit_color(&mut state, ColorField::Opacity, "25"));
    assert!(!commit_color(&mut state, ColorField::Hex, "#00000"));
    assert!(!commit_param(&mut state, 1, EffectField::OffsetY, 4.0));
    assert!(!commit_param(&mut state, 1, EffectField::Spread, 8.0));
    assert_eq!(state.history.past.len(), history);
    assert_eq!(state.doc, baseline);

    for (field, value) in [
        (EffectField::OffsetX, -3.5),
        (EffectField::OffsetY, 9.0),
        (EffectField::Blur, 11.0),
    ] {
        let before = state.history.past.len();
        assert!(commit_param(&mut state, 1, field, value));
        assert_eq!(state.history.past.len(), before + 1);
        assert_eq!(scalar(shadow(&state).unwrap(), field), Some(value));
    }
    assert!(commit_color(&mut state, ColorField::Hex, "336699"));
    assert_eq!(shadow(&state).unwrap().color, "#33669940");
    assert!(commit_color(&mut state, ColorField::Opacity, "50"));
    assert_eq!(shadow(&state).unwrap().color, "#33669980");
    assert_eq!(state.history.past.len(), history + 5);
    assert_eq!(
        crate::fills::node_effects(state.selected_node().unwrap())[0],
        outer
    );

    let saved = serde_json::to_string(&state.doc).unwrap();
    let doc = jian_ops_schema::load_str(&saved).unwrap().value;
    let mut reopened = EditorState::from_document(doc);
    reopened.editor_ui.home.hide();
    reopened.set_single_selection(NodeId::new("first"));
    assert!(index(&reopened).is_none());
    let shadow = at(&reopened, 1).unwrap();
    assert_eq!(
        (shadow.inner, shadow.offset_x, shadow.offset_y, shadow.blur),
        (Some(true), -3.5, 9.0, 11.0)
    );
    assert_eq!(shadow.spread, 0.0);
    assert_eq!(shadow.color, "#33669980");

    assert!(state.undo());
    assert!(index(&state).is_none());
    assert_eq!(at(&state, 1).unwrap().color, "#33669940");
    assert!(state.undo());
    assert_eq!(at(&state, 1).unwrap().color, "#00000040");
    for _ in 0..3 {
        assert!(state.undo());
    }
    assert_eq!(state.doc, baseline);
}

#[test]
fn inner_shadow_reorder_remove_switch_and_undo_retire_stale_targets() {
    let mut state = selected();
    assert!(state.add_inner_shadow_to_selected());
    assert!(state.add_inner_shadow_to_selected());
    assert!(open(&mut state, 1));
    assert!(commit_param(&mut state, 1, EffectField::Blur, 10.0));
    assert!(open(&mut state, 0));
    assert!(state.open_color_picker(ColorTarget::EffectColor(0), 0.0));
    assert!(state.move_selected_effect(0, 1));
    let reordered = state.doc.clone();
    assert!(!commit_param(&mut state, 0, EffectField::Blur, 50.0));
    assert!(!state.color_picker_set_hsv(120.0, 1.0, 1.0));
    assert!(state.ui.color_picker.is_none());
    assert_eq!(state.doc, reordered);
    assert!(open(&mut state, 1));
    assert!(state.remove_selected_effect(0));
    assert!(index(&state).is_none());
    assert!(state.undo());
    assert!(state.ui.inner_shadow_inspector.is_none());
    assert!(open(&mut state, 1));
    state.set_single_selection(NodeId::new("other"));
    assert!(state.ui.inner_shadow_inspector.is_none());
    assert!(!commit_color(&mut state, ColorField::Hex, "FFBBCC"));
}

#[test]
fn inner_shadow_swatch_uses_the_effect_picker_and_groups_its_edits() {
    let mut state = selected();
    assert!(state.add_inner_shadow_to_selected());
    assert!(open(&mut state, 0));
    let history = state.history.past.len();
    assert!(state.open_color_picker(ColorTarget::EffectColor(0), 0.0));
    assert!(state.color_picker_set_hsv(120.0, 1.0, 1.0));
    assert!(state.color_picker_set_hsv(240.0, 1.0, 1.0));
    assert_eq!(state.history.past.len(), history);
    assert!(escape(&mut state));
    assert!(state.ui.color_picker.is_none());
    assert_eq!(index(&state), Some(0));
    assert!(shadow(&state)
        .unwrap()
        .color
        .eq_ignore_ascii_case("#0000FF40"));
    assert_eq!(state.history.past.len(), history + 1);
    assert!(state.undo());
    assert_eq!(at(&state, 0).unwrap().color, "#00000040");
    assert!(index(&state).is_none());
}

fn effects(state: &EditorState) -> &[PenEffect] {
    crate::fills::node_effects(state.selected_node().unwrap())
}

#[test]
fn effect_kind_conversion_resets_each_type_in_place_and_preserves_visibility() {
    use EffectInspectorKind::*;

    let mut state = selected();
    assert!(state.add_drop_shadow_to_selected());
    assert!(state.add_inner_shadow_to_selected());
    assert!(state.add_layer_blur_to_selected());
    assert!(open(&mut state, 1));
    assert!(commit_color(&mut state, ColorField::Hex, "3388AA"));
    assert!(commit_param(&mut state, 1, EffectField::OffsetX, -12.0));
    assert!(commit_param(&mut state, 1, EffectField::Blur, 15.0));
    assert!(set_visible(&mut state, 1, false));
    let siblings = [effects(&state)[0].clone(), effects(&state)[2].clone()];
    let history = state.history.past.len();

    for (step, choice) in [DropShadow, LayerBlur, BackgroundBlur, Shader, InnerShadow]
        .into_iter()
        .enumerate()
    {
        assert!(can_set_kind(&state, choice));
        assert!(set_kind(&mut state, choice), "{choice:?}");
        assert_eq!(state.history.past.len(), history + step + 1);
        assert_eq!(index(&state), Some(1));
        assert_eq!(kind(&state), Some(choice));
        let effects = effects(&state);
        assert_eq!(effects.len(), 3);
        assert_eq!(effects[0], siblings[0]);
        assert_eq!(effects[2], siblings[1]);
        match &effects[1] {
            PenEffect::Shadow(body) => {
                assert_eq!(body.inner, (choice == InnerShadow).then_some(true));
                assert_eq!(body.visible, Some(false));
                assert_eq!(body.color, "#00000040");
                assert_eq!(
                    (body.offset_x, body.offset_y, body.blur, body.spread),
                    (0.0, 4.0, 4.0, 0.0)
                );
            }
            PenEffect::Blur(body) | PenEffect::BackgroundBlur(body) => {
                assert_eq!((body.radius, body.visible), (4.0, Some(false)));
            }
            PenEffect::Shader(body) => {
                assert_eq!(body.visible, Some(false));
                assert_eq!(body.preset, None);
                assert_eq!(body.sksl, None);
                assert_eq!(body.uniforms, None);
            }
        }
    }
    assert!(set_visible(&mut state, 1, true));
    assert!(set_kind(&mut state, DropShadow));
    assert_eq!(shadow(&state).unwrap().visible, Some(true));
}

#[test]
fn effect_kind_same_choice_is_noop_and_undo_reaches_the_previous_blur_edit() {
    let mut state = selected();
    assert!(state.add_inner_shadow_to_selected());
    assert!(open(&mut state, 0));
    assert!(commit_param(&mut state, 0, EffectField::Blur, 25.0));
    let before = state.doc.clone();
    let history = state.history.past.len();
    let revision = state.document_revision();
    assert!(can_set_kind(&state, EffectInspectorKind::InnerShadow));
    assert!(!set_kind(&mut state, EffectInspectorKind::InnerShadow));
    assert_eq!(state.history.past.len(), history);
    assert_eq!(state.document_revision(), revision);
    assert_eq!(state.doc, before);

    assert!(state.undo());
    assert_eq!(at(&state, 0).unwrap().blur, 4.0);
    assert!(state.redo());
    assert_eq!(at(&state, 0).unwrap().blur, 25.0);
}

#[test]
fn effect_inspector_exposes_only_the_fields_of_the_active_type() {
    use EffectInspectorKind::*;

    let mut state = selected();
    assert!(state.add_drop_shadow_to_selected());
    assert!(state.add_background_blur_to_selected());
    assert!(open(&mut state, 0));
    assert_eq!(kind(&state), Some(DropShadow));
    // The existing Effects + defaults are independent of conversion.
    assert_eq!(param(&state, EffectField::Blur), Some(8.0));
    assert_eq!(param(&state, EffectField::OffsetX), Some(0.0));
    assert_eq!(param(&state, EffectField::OffsetY), Some(4.0));
    assert_eq!(param(&state, EffectField::Spread), None);
    assert_eq!(param(&state, EffectField::Radius), None);
    assert!(commit_color(&mut state, ColorField::Opacity, "50"));
    assert_eq!(shadow(&state).unwrap().color, "#00000080");
    assert!(state.open_color_picker(ColorTarget::EffectColor(0), 0.0));
    assert!(set_kind(&mut state, LayerBlur));
    assert!(state.ui.color_picker.is_none());
    assert_eq!(param(&state, EffectField::Radius), Some(4.0));
    assert_eq!(param(&state, EffectField::Blur), None);
    assert_eq!(param(&state, EffectField::OffsetY), None);
    assert!(shadow(&state).is_none());
    let history = state.history.past.len();
    assert!(!state.open_color_picker(ColorTarget::EffectColor(0), 0.0));
    assert!(!commit_color(&mut state, ColorField::Hex, "AA33CC"));
    assert!(!commit_param(&mut state, 0, EffectField::Blur, 6.0));
    assert!(!commit_param(&mut state, 1, EffectField::Radius, 6.0));
    assert!(!commit_param(&mut state, 0, EffectField::Radius, f32::NAN));
    assert_eq!(state.history.past.len(), history);
    assert!(commit_param(&mut state, 0, EffectField::Radius, -6.0));
    assert_eq!(param(&state, EffectField::Radius), Some(0.0));
    assert!(!commit_param(&mut state, 0, EffectField::Radius, -10.0));

    assert!(open(&mut state, 1));
    assert_eq!(kind(&state), Some(BackgroundBlur));
    assert_eq!(param(&state, EffectField::Radius), Some(10.0));
    assert!(commit_param(&mut state, 1, EffectField::Radius, 7.5));
    assert_eq!(param(&state, EffectField::Radius), Some(7.5));
    assert!(set_kind(&mut state, Shader));
    assert!(param(&state, EffectField::Radius).is_none());
    assert!(!commit_param(&mut state, 1, EffectField::Radius, 8.0));
    assert!(!state.open_color_picker(ColorTarget::EffectColor(1), 0.0));
}

#[test]
fn same_shader_choice_preserves_an_authored_shader_and_its_specialized_controls() {
    let mut state = selected();
    assert!(state.add_selected_shader_effect(crate::ascii_motion::ADD_KIND));
    assert!(state.set_selected_effect_texture(
        0,
        "sampleInput",
        Some(jian_ops_schema::style::ShaderTexture::Object),
    ));
    let shader = effects(&state)[0].clone();
    assert!(open(&mut state, 0));
    assert!(can_set_kind(&state, EffectInspectorKind::Shader));
    assert!(!set_kind(&mut state, EffectInspectorKind::Shader));
    assert_eq!(effects(&state)[0], shader);
    close(&mut state);
    assert!(state.open_ascii_motion_pane(0));
    assert!(state.focused_ascii_motion_effect().is_some());
}

#[test]
fn indexed_effect_kind_command_checks_capabilities_and_does_not_bypass_collab() {
    use EffectInspectorKind::*;
    let doc = jian_ops_schema::load_str(
        r#"{"version":"1.0.0","children":[
          {"type":"line","id":"line","width":120,"height":1,"effects":[{"type":"blur","radius":9}]},
          {"type":"rectangle","id":"rect","width":120,"height":80,"effects":[{"type":"blur","radius":9}]},
          {"type":"rectangle","id":"locked","locked":true,"width":120,"height":80,"effects":[{"type":"blur","radius":9}]}
        ]}"#,
    )
    .unwrap()
    .value;
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    state.set_single_selection(NodeId::new("line"));
    assert!(
        !available(&state),
        "legacy Inner Shadow add still needs a silhouette"
    );
    assert!(open(&mut state, 0));
    assert!(can_set_kind(&state, LayerBlur));
    assert!(can_set_kind(&state, DropShadow));
    assert!(!can_set_kind(&state, InnerShadow));
    assert!(!open(&mut state, usize::MAX));
    assert_eq!(index(&state), Some(0));

    let conversion = |id, index, kind| EditorCommand::SetEffectKind {
        node_id: NodeId::new(id),
        index,
        kind,
    };
    let before = state.doc.clone();
    let revision = state.document_revision();
    let history = state.history.past.len();
    assert!(!set_kind(&mut state, InnerShadow));
    assert!(!state.apply(conversion("line", 0, InnerShadow)));
    assert!(!state.apply(conversion("line", 0, LayerBlur)));
    assert!(!state.apply(conversion("missing", 0, InnerShadow)));
    assert!(!state.apply(conversion("rect", u32::MAX, InnerShadow)));
    assert!(!state.apply(conversion("locked", 0, InnerShadow)));
    let allowed = conversion("rect", 0, InnerShadow);
    assert_eq!(
        allowed.collab_gate_action(),
        CollabGateAction::Document(CollabDocumentMutation::Unsupported(
            CollabUnsupportedFeature::Effects
        ))
    );
    state.editor_ui.collab.phase = crate::CollabConnectionPhase::Active;
    state.editor_ui.collab.authenticated = Some(crate::AuthenticatedCollabSession {
        session_name: "Effect test".into(),
        role: crate::CollabUiRole::Editor,
        share_endpoint: None,
    });
    assert!(!can_set_kind(&state, DropShadow));
    assert!(!state.apply(allowed.clone()));
    assert_eq!(state.doc, before);
    assert_eq!(state.document_revision(), revision);
    assert_eq!(state.history.past.len(), history);

    state.editor_ui.collab.phase = crate::CollabConnectionPhase::Idle;
    state.editor_ui.collab.authenticated = None;
    assert!(state.apply(allowed));
    state.set_single_selection(NodeId::new("rect"));
    assert!(open(&mut state, 0));
    assert_eq!(kind(&state), Some(InnerShadow));
    assert_eq!(param(&state, EffectField::Blur), Some(4.0));
    assert_eq!(
        state.history.past.len(),
        history,
        "raw commands leave history to the caller"
    );
}

fn configured_card() -> EditorState {
    let mut state = selected();
    assert!(state.add_drop_shadow_to_selected());
    assert!(state.add_inner_shadow_to_selected());
    assert!(open(&mut state, 1));
    assert!(commit_color(&mut state, ColorField::Hex, "336699"));
    assert!(commit_param(&mut state, 1, EffectField::Blur, 21.0));
    state
}

#[test]
fn effect_kind_undo_redo_rebinds_the_card_but_not_its_picker_or_drafts() {
    use EffectInspectorKind::*;
    let mut state = configured_card();
    assert_eq!(
        live_owner(&state).unwrap().type_picker,
        EffectTypePicker::Idle
    );
    let shadow_doc = state.doc.clone();
    let history = state.history.past.len();
    state.ui.property_focus = Some(PropertyFocus::InnerShadowColor(ColorField::Hex));
    state.ui.property_input.set_text("AA5533");
    state.ui.property_input_draft = "AA5533".into();
    state
        .ui
        .inner_shadow_inspector
        .as_mut()
        .unwrap()
        .type_picker = EffectTypePicker::Menu(LayerBlur);
    assert!(set_kind(&mut state, LayerBlur));
    assert_eq!(state.history.past.len(), history + 1);
    assert_eq!(
        live_owner(&state).unwrap().type_picker,
        EffectTypePicker::Idle
    );
    assert!(state.ui.property_focus.is_none());
    assert!(state.ui.property_input_draft.is_empty());
    let blur_doc = state.doc.clone();
    assert!(set_kind(&mut state, Shader));
    let shader_doc = state.doc.clone();
    state
        .ui
        .inner_shadow_inspector
        .as_mut()
        .unwrap()
        .type_picker = EffectTypePicker::Trigger;

    for (redo, expected, document) in [
        (false, LayerBlur, &blur_doc),
        (false, InnerShadow, &shadow_doc),
        (true, LayerBlur, &blur_doc),
        (true, Shader, &shader_doc),
    ] {
        assert!(if redo { state.redo() } else { state.undo() });
        assert_eq!(&state.doc, document);
        assert_eq!(index(&state), Some(1));
        assert_eq!(kind(&state), Some(expected));
        assert_eq!(
            live_owner(&state).unwrap().type_picker,
            EffectTypePicker::Idle
        );
    }
    assert_eq!(state.history.past.len(), history + 2);
}

#[test]
fn effect_kind_conversion_keeps_prior_picker_edits_in_their_own_undo_step() {
    let mut state = configured_card();
    let initial = shadow(&state).unwrap().clone();
    let history = state.history.past.len();
    assert!(state.open_color_picker(ColorTarget::EffectColor(1), 0.0));
    assert!(state.color_picker_set_hsv(120.0, 1.0, 1.0));
    let picked = shadow(&state).unwrap().clone();
    assert_ne!(picked.color, initial.color);
    assert!(!set_kind(&mut state, EffectInspectorKind::InnerShadow));
    assert!(state.ui.color_picker.is_some());
    assert_eq!(state.history.past.len(), history);
    assert!(set_kind(&mut state, EffectInspectorKind::LayerBlur));
    assert_eq!(state.history.past.len(), history + 2);
    assert!(state.undo());
    assert_eq!(shadow(&state), Some(&picked));
    assert!(state.ui.color_picker.is_none());
    assert!(state.undo());
    assert_eq!(at(&state, 1), Some(&initial));
    assert!(index(&state).is_none());
}

#[test]
fn unrelated_and_lookalike_history_steps_do_not_reattach_an_effect_card() {
    use EffectInspectorKind::*;
    let mut state = configured_card();
    assert!(set_kind(&mut state, LayerBlur));
    assert!(state.move_selected_effect(1, 0));
    assert!(open(&mut state, 0));
    assert!(state.undo());
    assert!(index(&state).is_none());
    assert!(open(&mut state, 1));
    assert!(state.remove_selected_effect(0));
    assert!(open(&mut state, 0));
    assert!(state.undo());
    assert!(index(&state).is_none());

    let mut state = configured_card();
    // Same row, same siblings, new kind. This was remove + add, not conversion.
    state.with_history_group(|state| {
        assert!(state.remove_selected_effect(1));
        assert!(state.add_background_blur_to_selected());
    });
    assert!(open(&mut state, 1));
    assert_eq!(kind(&state), Some(BackgroundBlur));
    assert!(state.undo());
    assert!(state.ui.inner_shadow_inspector.is_none());
}

#[test]
fn effect_kind_history_requires_unchanged_siblings_even_at_a_matching_revision() {
    let mut state = configured_card();
    assert!(set_kind(&mut state, EffectInspectorKind::LayerBlur));
    // Defend the history edge against a mismatched snapshot even if its
    // revision still looks valid. An unannotated sibling must not move it.
    let PenNode::Rectangle(rect) = &mut state.active_children_mut()[0] else {
        panic!("fixture's first node is a rectangle");
    };
    let PenEffect::Shadow(sibling) = &mut rect.container.effects.as_mut().unwrap()[0] else {
        panic!("fixture's first effect is a shadow");
    };
    sibling.blur += 1.0;
    assert_eq!(index(&state), Some(1));
    assert!(state.undo());
    assert!(state.ui.inner_shadow_inspector.is_none());
}

#[test]
fn effect_kind_history_will_not_reopen_a_different_or_stale_owner() {
    use EffectInspectorKind::*;
    let mut state = configured_card();
    assert!(set_kind(&mut state, LayerBlur));
    assert!(open(&mut state, 0));
    assert!(state.undo());
    assert!(state.ui.inner_shadow_inspector.is_none());
    assert!(state.redo());
    assert!(state.ui.inner_shadow_inspector.is_none());

    let mut state = configured_card();
    assert!(set_kind(&mut state, LayerBlur));
    assert!(state.apply(EditorCommand::SetSelectionSet {
        node_ids: vec![NodeId::new("other")]
    }));
    assert!(state.ui.inner_shadow_inspector.is_none());
    assert!(state.undo());
    assert!(state.ui.inner_shadow_inspector.is_none());

    let mut state = configured_card();
    assert!(set_kind(&mut state, LayerBlur));
    state.mark_document_changed();
    assert!(!can_set_kind(&state, Shader));
    assert!(!set_kind(&mut state, Shader));
    assert!(state.undo());
    assert!(state.ui.inner_shadow_inspector.is_none());

    let mut state = configured_card();
    let other_page = state.add_page().unwrap();
    assert!(state.set_active_page(0));
    state.set_single_selection(NodeId::new("first"));
    assert!(open(&mut state, 1));
    assert!(set_kind(&mut state, BackgroundBlur));
    assert!(state.set_active_page(other_page));
    assert!(state.undo());
    assert_eq!(state.ui.active_page_index, 0);
    assert!(state.ui.inner_shadow_inspector.is_none());
}
