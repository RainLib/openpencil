use super::*;
use crate::EditorState;
use serde_json::{json, Value};

const BUTTONS: &str = include_str!("../../../../docs/testing/fixtures/component-variants.op");
const AXES: &str = "Size: Small, Large | State: Default, Disabled";
const IDS: [&str; 4] = [
    "small-default",
    "small-disabled",
    "large-default",
    "large-disabled",
];

fn buttons() -> EditorState {
    EditorState::from_document(jian_ops_schema::load_str(BUTTONS).unwrap().value)
}

fn select_all_origins(state: &mut EditorState) {
    // Select in reverse order to show the set uses stable layer order.
    state.selection.set = IDS.iter().rev().map(|id| NodeId::new(*id)).collect();
    state.selection.anchor = state.selection.set.last().unwrap().clone();
}

fn configure(state: &mut EditorState) -> NodeId {
    select_all_origins(state);
    let group = state.create_component_variant_set().unwrap();
    assert!(state.configure_component_variant_axes(AXES));
    group
}

fn reference<'a>(state: &'a EditorState, id: &str) -> &'a RefNode {
    match walkers::find_node(state.active_children(), &NodeId::new(id)).unwrap() {
        PenNode::Ref(reference) => reference,
        _ => panic!("instance must remain a canonical Ref"),
    }
}

fn display(state: &EditorState, id: &str) -> Value {
    let resolved = crate::ref_resolve::resolve_refs_for_canvas_roots_with_components(
        state.active_children(),
        &state.components,
        &state.doc,
    );
    let mut doc = state.doc.clone();
    doc.children = resolved;
    let doc = crate::variables_resolve::resolve_document_for_canvas(
        &doc,
        &state.ui.variables.active_theme,
    );
    serde_json::to_value(walkers::find_node(&doc.children, &NodeId::new(id)).unwrap()).unwrap()
}

#[test]
fn added_properties_and_values_leave_existing_artboards_and_ids_in_place() {
    let mut state = buttons();
    let group = configure(&mut state);
    let original = state.selected_node().unwrap().children().unwrap().clone();
    assert!(state.add_variant_property());
    assert!(state.rename_variant_property(VariantProperty::Axis(2), "Density"));
    assert!(state.rename_variant_property(VariantProperty::Value(2, 0), "Regular"));
    assert!(state.add_variant_value(2));
    assert!(state.rename_variant_property(VariantProperty::Value(2, 1), "Compact"));
    let selected = state.selected_node().unwrap();
    assert_eq!(selected.children().unwrap(), &original);
    let set = ComponentVariantSet::from_group(selected).unwrap();
    assert_eq!(&set.axes[2].name, "Density");
    assert_eq!(set.axes[2].values, ["Regular", "Compact"]);
    assert!(set
        .members
        .iter()
        .all(|member| member.choices[2] == ANY_VARIANT_VALUE));
    assert!(state.undo());
    state.set_single_selection(group);
    assert_eq!(
        ComponentVariantSet::from_group(state.selected_node().unwrap())
            .unwrap()
            .axes[2]
            .values,
        ["Regular", "value"]
    );
}

#[test]
fn exact_wins_over_any_and_selected_fallback_values_survive_reopen_and_rule_changes() {
    let mut state = buttons();
    let group = configure(&mut state);
    assert!(state.add_variant_property());
    assert!(state.add_variant_value(2));
    assert!(state.add_variant_value(2));
    state.set_single_selection(NodeId::new("small-disabled"));
    assert!(state.set_origin_variant_axis(2, 1));
    assert!(state.set_origin_variant_axis(1, 0));

    let id = "checkout-button";
    state.set_single_selection(NodeId::new(id));
    assert!(state.set_instance_variant_axis(2, 1));
    assert_eq!(reference(&state, id).target, "small-disabled");
    assert_eq!(display(&state, id)["children"][1]["content"], "Continue");
    assert!(state.set_instance_variant_axis(2, 2));
    assert_eq!(reference(&state, id).target, "small-default");
    let saved = serde_json::to_string(&state.doc).unwrap();
    let mut state = EditorState::from_document(jian_ops_schema::load_str(&saved).unwrap().value);
    let (_, set) = set_for_component(&state.doc, "small-default").unwrap();
    assert_eq!(
        set.instance_values(reference(&state, id)).unwrap(),
        [0, 0, 2]
    );

    state.set_single_selection(NodeId::new("small-disabled"));
    assert!(state.set_origin_variant_axis(2, 2));
    assert_eq!(reference(&state, id).target, "small-disabled");
    assert_eq!(display(&state, id)["children"][1]["content"], "Continue");
    assert!(state.undo());
    assert_eq!(reference(&state, id).target, "small-default");
    state.set_single_selection(group);
    assert!(state.remove_variant_property(VariantProperty::Value(2, 1)));
    let (_, set) = set_for_component(&state.doc, "small-default").unwrap();
    assert_eq!(
        set.instance_values(reference(&state, id)).unwrap(),
        [0, 0, 1]
    );
}

#[test]
fn existing_origins_and_overrides_remain_live_across_two_axes_theme_history_and_reopen() {
    let mut state = buttons();
    let group = configure(&mut state);
    let wrapper = state.selected_node().unwrap();
    let set = ComponentVariantSet::from_group(wrapper).unwrap();
    assert_eq!(set.definition(), AXES);
    assert_eq!(
        set.members
            .iter()
            .map(|m| m.component_id.as_str())
            .collect::<Vec<_>>(),
        IDS
    );
    assert_eq!(wrapper.base().x, Some(44.0));
    assert_eq!(wrapper.base().y, Some(65.0));
    let id = "checkout-button";
    state.set_single_selection(NodeId::new(id));
    assert!(state.set_instance_variant_axis(0, 1));
    assert_eq!(reference(&state, id).target, "large-default");
    let large = display(&state, id);
    assert_eq!(large["width"].as_f64(), Some(176.0));
    assert_eq!(large["height"].as_f64(), Some(54.0));
    assert_eq!(large["children"][0]["content"], "Continue");
    assert_eq!(large["children"][0]["fontSize"].as_f64(), Some(19.0));
    assert!(state.set_instance_variant_axis(1, 1));
    let r = reference(&state, id);
    assert_eq!(r.target, "large-disabled");
    assert_eq!(r.base.x, Some(44.0));
    assert_eq!(r.base.y, Some(255.0));
    assert_eq!(r.descendants.as_ref().unwrap().len(), 3);
    assert_eq!(
        r.descendants.as_ref().unwrap()["lx-label"],
        json!({"content":"Continue"})
    );
    assert_eq!(
        r.descendants.as_ref().unwrap()["lx-dot"]["fill"][0]["color"],
        "#F9BC51"
    );
    assert_eq!(display(&state, id)["cornerRadius"].as_f64(), Some(20.0));
    assert_eq!(display(&state, id)["fill"][0]["color"], "#788291");
    state
        .ui
        .variables
        .active_theme
        .insert("Mode".into(), "Dark".into());
    assert_eq!(display(&state, id)["fill"][0]["color"], "#504471");
    assert_eq!(reference(&state, id).target, "large-disabled");
    let history = state.history.past.len();
    assert!(!state.set_instance_variant_axis(1, 1));
    assert_eq!(state.history.past.len(), history);
    assert!(state.undo());
    assert_eq!(reference(&state, id).target, "large-default");
    assert!(state.redo());
    assert_eq!(reference(&state, id).target, "large-disabled");
    assert_eq!(state.selection.anchor.as_str(), id);

    let saved = serde_json::to_string(&state.doc).unwrap();
    let mut reopened = EditorState::from_document(jian_ops_schema::load_str(&saved).unwrap().value);
    assert!(ComponentVariantSet::from_group(
        walkers::find_node(reopened.active_children(), &group).unwrap(),
    )
    .is_some());
    assert_eq!(reference(&reopened, id).target, "large-disabled");
    assert_eq!(display(&reopened, id)["children"][1]["content"], "Continue");
    reopened.set_single_selection(NodeId::new(id));
    assert!(reopened.set_instance_variant_axis(0, 0));
    assert_eq!(reference(&reopened, id).target, "small-disabled");
    assert_eq!(display(&reopened, id)["width"].as_f64(), Some(126.0));
    assert_eq!(display(&reopened, id)["children"][1]["content"], "Continue");
    let origin =
        walkers::find_node(reopened.active_children(), &NodeId::new("small-disabled")).unwrap();
    assert_eq!(
        serde_json::to_value(origin).unwrap()["children"][1]["content"],
        "Button"
    );
}

#[test]
fn one_origin_adds_a_second_and_matrix_expansion_inserts_a_real_editable_ref() {
    let mut state = buttons();
    state.set_single_selection(NodeId::new("small-default"));
    let group = state.create_component_variant_set().unwrap();
    let wrapper = walkers::find_node(state.active_children(), &group).unwrap();
    let set = ComponentVariantSet::from_group(wrapper).unwrap();
    assert_eq!(set.members.len(), 2);
    assert_eq!(
        state.selected_node().unwrap().id_str(),
        set.members[1].component_id
    );
    assert_ne!(
        set.members[0].links["sd-label"],
        set.members[1].links["sd-label"]
    );
    state.set_single_selection(group.clone());
    assert!(state.configure_component_variant_axes(AXES));
    let set = ComponentVariantSet::from_group(state.selected_node().unwrap()).unwrap();
    let large_disabled = set.for_choices(&[1, 1]).unwrap();
    assert_eq!(set.members.len(), 4);
    assert!(state
        .components
        .find_by_id(&NodeId::new(&large_disabled.component_id))
        .is_some());
    let id = state.insert_component_variant_instance().unwrap();
    assert_eq!(reference(&state, id.as_str()).target, "small-default");
    assert!(state.set_variant_instance_text(0, "Save now"));
    assert_eq!(state.selection.anchor, id);
    state.set_single_selection(id.clone());
    assert!(state.set_instance_variant_axis(0, 1));
    assert!(state.set_instance_variant_axis(1, 1));
    assert_eq!(
        reference(&state, id.as_str()).target,
        large_disabled.component_id
    );
    assert_eq!(
        display(&state, id.as_str())["children"][1]["content"],
        "Save now"
    );
    assert_eq!(reference(&state, "checkout-button").target, "small-default");
    assert_ne!(group, id);
    assert!(state.validate().is_ok());
}

#[test]
fn canvas_add_clones_the_member_under_selection_and_is_one_atomic_edit() {
    let mut state = buttons();
    let source = NodeId::new("small-default");
    state.set_single_selection(source.clone());
    let wrapper = state.create_component_variant_set().unwrap();
    let second = state.selection.anchor.clone();
    let current = state.selected_node().unwrap();
    assert_eq!(current.base().name.as_deref(), Some("Small / Default"));
    assert!(current.base().x.is_none());
    assert_eq!(state.canvas_variant_selection(), Some(true));
    walkers::find_node_mut(state.active_children_mut(), &second)
        .unwrap()
        .set_width_px(141.0);
    let before = state.doc.clone();
    let third = state.append_component_variant().unwrap();
    assert_eq!(state.selection.anchor, third);
    let new = state.selected_node().unwrap();
    assert_eq!(new.width_px(), Some(141.0));
    assert_eq!(new.base().name.as_deref(), Some("Small / Default"));
    let group = walkers::find_node(state.active_children(), &wrapper).unwrap();
    let spec = ComponentVariantSet::from_group(group).unwrap();
    assert_eq!(spec.axes[0].values[2], "Small / Default-2-2");
    let link = &spec.member(third.as_str()).unwrap().links["sd-label"];
    assert_ne!(
        link,
        &spec.member(second.as_str()).unwrap().links["sd-label"]
    );
    assert!(descendant_by_id(new, link).is_some());
    assert_eq!(reference(&state, "checkout-button").target, source.as_str());
    assert!(state.components.find_by_id(&third).is_some());
    let after = state.doc.clone();
    assert!(state.undo());
    assert_eq!(state.selection.anchor, second);
    assert_eq!(state.doc, before);
    assert!(state.redo());
    assert_eq!(state.selection.anchor, third);
    assert_eq!(state.doc, after);
    state.set_single_selection(wrapper);
    assert!(state.append_component_variant().is_some());
    assert_eq!(state.selected_node().unwrap().width_px(), Some(126.0));
    assert!(state.validate().is_ok());
}

#[test]
fn invalid_axes_and_missing_member_are_non_mutating() {
    let mut state = buttons();
    configure(&mut state);
    let revision = state.revision;
    assert!(!state.configure_component_variant_axes("Size: Small, small"));
    assert!(!state.configure_component_variant_axes("Size: Small, Large"));
    assert!(!state.configure_component_variant_axes(AXES));
    assert_eq!(state.revision, revision);
    assert!(walkers::remove_from_children(
        state.active_children_mut(),
        &NodeId::new("large-default")
    ));
    state.set_single_selection(NodeId::new("checkout-button"));
    assert!(!state.set_instance_variant_axis(0, 1));
    assert!(state.set_instance_variant_axis(1, 1));
    assert!(state.set_instance_variant_axis(0, 1));
    assert_eq!(
        reference(&state, "checkout-button").target,
        "large-disabled"
    );
}

#[test]
fn a_role_without_a_counterpart_is_retained_for_the_original_variant() {
    let mut state = buttons();
    walkers::find_node_mut(state.active_children_mut(), &NodeId::new("lx-label"))
        .unwrap()
        .base_mut()
        .name = Some("Unrelated label".into());
    configure(&mut state);
    let id = "checkout-button";
    state.set_single_selection(NodeId::new(id));
    assert!(state.set_instance_variant_axis(1, 1));
    assert!(state.set_instance_variant_axis(0, 1));
    assert_eq!(display(&state, id)["children"][1]["content"], "Button");
    assert!(reference(&state, id)
        .descendants
        .as_ref()
        .unwrap()
        .contains_key("sx-label"));
    assert!(state.set_instance_variant_axis(1, 0));
    assert_eq!(display(&state, id)["children"][0]["content"], "Continue");
}
