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
